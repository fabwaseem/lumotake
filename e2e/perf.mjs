// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

// Measures the release build with a 30 minute project. Not part of the tests.
//   node e2e/perf.mjs
import { execFileSync, spawn } from "node:child_process";
import { cpSync, existsSync, mkdirSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { cpus } from "node:os";
import { resolve } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { chromium } from "@playwright/test";

const root = resolve(import.meta.dirname, "..");
const exe = resolve(root, "src-tauri/target/release/lumotake.exe");
const data = resolve(root, ".fixtures/perf");
rmSync(data, { recursive: true, force: true });
mkdirSync(data, { recursive: true });
// The release build has no test rig. Starting on "Area" with none chosen keeps it from looking at any
// screen or window for the picker, and everything that records is off.
const db = new DatabaseSync(resolve(data, "lumotake.db"));
db.exec(`CREATE TABLE projects (
  id TEXT PRIMARY KEY, name TEXT NOT NULL, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL,
  duration REAL NOT NULL, width INTEGER NOT NULL, height INTEGER NOT NULL,
  sample INTEGER NOT NULL DEFAULT 0, trashed_at INTEGER
);
CREATE INDEX projects_updated ON projects(updated_at DESC);
CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE styles (id TEXT PRIMARY KEY, name TEXT NOT NULL, style TEXT NOT NULL, created_at INTEGER NOT NULL);
PRAGMA user_version = 1;`);
db.prepare("INSERT INTO settings VALUES ('settings', ?)").run(
	JSON.stringify({
		background: false,
		volume: 0,
		record: { mode: "region", fps: 30, mic: false, system: "off", camera: false, keys: false },
	}),
);
db.close();
const env = {
	...process.env,
	LUMOTAKE_DATA_DIR: data,
	WEBVIEW2_USER_DATA_FOLDER: resolve(data, "webview"),
	WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: "--remote-debugging-port=9331",
};
delete env.LUMOTAKE_TEST_RIG;
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const out = new Proxy(
	{},
	{
		set(o, k, v) {
			console.log(k, JSON.stringify(v));
			o[k] = v;
			return true;
		},
	},
);
const load = async () => {
	const sum = () => cpus().reduce((a, c) => [a[0] + c.times.idle, a[1] + Object.values(c.times).reduce((x, y) => x + y)], [0, 0]);
	const a = sum();
	await wait(1000);
	const b = sum();
	return Math.round(100 - ((b[0] - a[0]) / (b[1] - a[1])) * 100);
};

async function launch() {
	const t = performance.now();
	const child = spawn(exe, [], { env, stdio: "ignore" });
	for (;;) {
		try {
			const browser = await chromium.connectOverCDP("http://127.0.0.1:9331");
			const page = browser
				.contexts()[0]
				.pages()
				.find((p) => p.url().startsWith("http") && !p.url().includes("view="));
			if (page) {
				await page.getByTestId("record").waitFor({ timeout: 30_000 });
				const ms = Math.round(performance.now() - t);
				if ((await page.getByRole("button", { name: "Area", exact: true }).getAttribute("aria-pressed")) !== "true") {
					child.kill();
					throw new Error("Not on Area. Stopped so that no screen is looked at.");
				}
				return { child, browser, page, ms };
			}
			await browser.close();
		} catch (e) {
			if (`${e}`.includes("Not on Area")) throw e;
		}
		if (performance.now() - t > 60_000) throw new Error("the app did not start");
		await wait(40);
	}
}
async function quit(a) {
	const gone = new Promise((r) => a.child.once("exit", r));
	await a.page.evaluate("window.__TAURI_INTERNALS__.invoke('quit')").catch(() => {});
	await Promise.race([gone, wait(10_000).then(() => a.child.kill())]);
	await a.browser.close().catch(() => {});
	await wait(600);
}
const memory = (pid) =>
	JSON.parse(
		execFileSync(
			"powershell",
			[
				"-NoProfile",
				"-Command",
				`$all=Get-CimInstance Win32_Process|select ProcessId,ParentProcessId,PrivatePageCount;$ids=@(${pid});do{$n=$ids.Count;$ids=@($all|?{$ids -contains $_.ProcessId -or $ids -contains $_.ParentProcessId}|% ProcessId)}while($ids.Count -gt $n);$app=($all|?{$_.ProcessId -eq ${pid}}).PrivatePageCount;$sum=($all|?{$ids -contains $_.ProcessId}|measure PrivatePageCount -Sum).Sum;"[$([int]($app/1MB)),$([int]($sum/1MB))]"`,
			],
			{ encoding: "utf8" },
		),
	);

out.load = [await load()];
out.start = [];
let a = await launch();
out.firstStart = a.ms;
await quit(a);
for (let i = 0; i < 5; i++) {
	a = await launch();
	out.start.push(a.ms);
	if (i < 4) await quit(a);
}
console.log("start", JSON.stringify(out.start));
out.idleMemory = memory(a.child.pid);

// The policy that only the built app has.
out.csp = await a.page.evaluate(async () => {
	const r = {};
	// The debugging channel lifts the rule against eval while it runs, so the attempt is made later, by the page.
	await new Promise((done) =>
		setTimeout(() => {
			try {
				new Function("return 1")();
				r.eval = "allowed";
			} catch {
				r.eval = "blocked";
			}
			done();
		}, 50),
	);
	const s = document.createElement("script");
	s.textContent = "window.inline=1";
	document.head.append(s);
	r.inline = window.inline ? "allowed" : "blocked";
	try {
		await fetch("https://example.com", { mode: "no-cors" });
		r.web = "allowed";
	} catch {
		r.web = "blocked";
	}
	return r;
});
out.testHooks = await a.page.evaluate("typeof window.lumotake");

let t = performance.now();
await a.page.getByRole("button", { name: "Open the sample" }).click();
await a.page.getByTestId("clip").waitFor({ timeout: 60_000 });
out.makeSample = Math.round(performance.now() - t);
await wait(1500);
await quit(a);

if (process.argv.includes("--short")) process.exit();

// Thirty minutes at 1080p30: the sample again and again, with its pointer log.
const lib = resolve(data, "library");
const id = execFileSync("cmd", ["/c", "dir", "/b", "/ad", lib], { encoding: "utf8" })
	.split(/\r?\n/)
	.find((d) => /^[0-9a-f]+-/.test(d));
const long = resolve(lib, "19a00000000-0001");
mkdirSync(long);
const p = JSON.parse(readFileSync(resolve(lib, id, "project.json"), "utf8"));
const len = p.media.duration;
const n = Math.ceil(1800 / len);
execFileSync("ffmpeg", [
	"-v",
	"error",
	"-stream_loop",
	String(n - 1),
	"-i",
	resolve(lib, id, "screen.mp4"),
	"-c",
	"copy",
	resolve(long, "screen.mp4"),
]);
for (const f of ["system.wav", "mic.wav"])
	if (existsSync(resolve(lib, id, f)))
		execFileSync("ffmpeg", [
			"-v",
			"error",
			"-stream_loop",
			String(n - 1),
			"-i",
			resolve(lib, id, f),
			"-c",
			"copy",
			resolve(long, f),
		]);
if (existsSync(resolve(lib, id, "thumb.jpg"))) cpSync(resolve(lib, id, "thumb.jpg"), resolve(long, "thumb.jpg"));
const events = readFileSync(resolve(lib, id, "events.jsonl"), "utf8")
	.trim()
	.split("\n")
	.map((l) => JSON.parse(l));
writeFileSync(
	resolve(long, "events.jsonl"),
	Array.from({ length: n }, (_, i) =>
		events.map((e) => JSON.stringify({ ...e, t: e.t + i * len, ...(e.end ? { end: e.end + i * len } : {}) })).join("\n"),
	).join("\n"),
);
const z = p.edit.zooms;
p.media.duration = n * len;
writeFileSync(
	resolve(long, "project.json"),
	JSON.stringify({
		...p,
		id: "19a00000000-0001",
		name: "Thirty minutes",
		sample: false,
		edit: {
			...p.edit,
			steps: [],
			covers: [],
			clips: [{ ...p.edit.clips[0], start: 0, end: n * len }],
			zooms: Array.from({ length: n }, (_, i) =>
				z.map((x) => ({ ...x, id: `${x.id}-${i}`, start: x.start + i * len, end: x.end + i * len })),
			).flat(),
		},
	}),
);
out.long = {
	minutes: +((n * len) / 60).toFixed(1),
	zooms: n * z.length,
	events: n * events.length,
	videoMB: +(statSync(resolve(long, "screen.mp4")).size / 1048576).toFixed(1),
};

a = await launch();
const { page } = a;
t = performance.now();
await page.getByRole("button", { name: /^Open Thirty/ }).click();
await page.getByTestId("clip").waitFor({ timeout: 60_000 });
out.openLong = Math.round(performance.now() - t);
await wait(6000);
/** Time from an input until the screen has been painted with the answer, measured in the page. */
const act = async (key, times) => {
	await page.evaluate(() => {
		window.took = [];
		window.watch = (e) => {
			const t0 = e.timeStamp;
			requestAnimationFrame(() => requestAnimationFrame(() => window.took.push(performance.now() - t0)));
		};
		window.addEventListener("keydown", window.watch, true);
	});
	for (let i = 0; i < times; i++) {
		await page.keyboard.press(key);
		await wait(160);
	}
	const l = (await page.evaluate("window.removeEventListener('keydown',window.watch,true),window.took")).sort((x, y) => x - y);
	return { middle: Math.round(l[l.length >> 1]), worst: Math.round(l.at(-1)) };
};
out.step = await act("Shift+ArrowRight", 25);
out.split = await act("s", 1);
out.undo = await act("Control+z", 1);
for (let i = 0; i < 5; i++) await page.getByRole("button", { name: "Zoom timeline in" }).click();
out.scroll = await page.evaluate(async () => {
	const box = [...document.querySelectorAll('[data-testid="timeline"], [data-testid="timeline"] *')].find(
		(e) => e.scrollWidth > e.clientWidth + 200 && getComputedStyle(e).overflowX !== "visible",
	);
	if (!box) return "nothing scrolls";
	const gaps = [];
	let last = performance.now();
	for (let i = 0; i < 120; i++) {
		box.scrollLeft += 60;
		await new Promise(requestAnimationFrame);
		const n = performance.now();
		gaps.push(n - last);
		last = n;
	}
	gaps.sort((a, b) => a - b);
	return { middle: +gaps[60].toFixed(1), worst: +gaps[119].toFixed(1) };
});
t = performance.now();
await page.getByRole("button", { name: "Find the steps" }).click();
await page.getByTestId("step").first().waitFor({ timeout: 900_000 });
out.findSteps = Math.round(performance.now() - t);
await page.getByRole("tab", { name: "private" }).click();
t = performance.now();
await page.getByRole("button", { name: "Check recording" }).click();
await page.getByTestId("cover").first().waitFor({ timeout: 3_000_000 });
out.privacyCheck = Math.round(performance.now() - t);
out.longMemory = memory(a.child.pid);
out.stepAfter = await act("Shift+ArrowRight", 25);
await quit(a);
out.load.push(await load());
rmSync(data, { recursive: true, force: true });
