// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

// What a hijacked page or a planted project file could try. Everything here has to fail safely.
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { resolve } from "node:path";
import { expect, test } from "@playwright/test";
import { App } from "./app";

test.describe.configure({ mode: "serial" });
let app: App;
test.beforeAll(async () => {
	app = await App.start("e2e-security");
});
test.afterAll(() => app?.stop());

/** Calls a command from the page and returns why it was refused, or null when it was not. */
const refused = (cmd: string, args: object = {}) =>
	app.page.evaluate(
		async ([cmd, args]) => {
			const i = (window as never as { __TAURI_INTERNALS__: { invoke: (c: string, a: object) => Promise<unknown> } })
				.__TAURI_INTERNALS__;
			try {
				await i.invoke(cmd, args);
				return null;
			} catch (e) {
				return typeof e === "string" ? e : JSON.stringify(e);
			}
		},
		[cmd, args] as const,
	);

test("the page cannot reach files, programs or the web through the app", async () => {
	for (const [cmd, args] of [
		["plugin:fs|read_text_file", { path: "C:/Windows/win.ini" }],
		["plugin:shell|execute", { program: "cmd", args: [] }],
		["plugin:opener|open_url", { url: "https://example.com" }],
		["plugin:opener|open_path", { path: "C:/Windows" }],
		["plugin:updater|check", {}],
		["open_page", { page: "https://example.com" }],
		["plugin:window|create", { options: { label: "x" } }],
	] as const)
		expect(await refused(cmd, args), cmd).not.toBeNull();
});

test("ids and paths that point elsewhere are refused", async () => {
	for (const id of ["..", "..\\..\\Windows", "a/b", "C:", ".deleted", "x".repeat(200)]) {
		expect(await refused("open_project", { id }), id).toContain("not valid");
		expect(await refused("rename_project", { id, name: "x" }), id).not.toBeNull();
		expect(await refused("delete_project", { id }), id).not.toBeNull();
	}
	await app.sample();
	const id = await app.editor((s) => s.project.id);
	const spec = { format: "mp4", height: 1080, fps: 30, quality: "high", hardware: true };
	expect(await refused("export_video", { id, spec, path: "relative.mp4" })).not.toBeNull();
	expect(await refused("export_video", { id, spec, path: resolve(app.data, "run.exe") })).not.toBeNull();
	expect(await refused("export_guide", { id, folder: "..\\x" })).not.toBeNull();
	const text = resolve(app.data, "not-a-picture.png");
	writeFileSync(text, "hello");
	expect(await refused("import_background", { id, path: text })).toContain("could not be opened");
	expect(await refused("import_background", { id, path: "C:/Windows/win.ini" })).toContain("Choose a PNG");
});

test("markup in a project file stays text, and a damaged project does not harm the others", async () => {
	const { page } = app;
	const id = await app.editor((s) => s.project.id);
	const lib = resolve(app.data, "library");
	await page.keyboard.press("Control+l");
	await expect(page.getByTestId("project")).toHaveCount(1);
	const good = JSON.parse(readFileSync(resolve(lib, id, "project.json"), "utf8"));
	const plant = (name: string, text: string) => {
		mkdirSync(resolve(lib, name), { recursive: true });
		writeFileSync(resolve(lib, name, "project.json"), text);
	};
	const shout = '<img src=x onerror="window.hit=1">';
	plant("planted-1", JSON.stringify({ ...good, name: shout }));
	plant("planted-2", '{"version":1,');
	plant("planted-3", JSON.stringify({ ...good, media: { ...good.media, duration: 1e300 } }));
	plant("planted-4", JSON.stringify({ ...good, media: { ...good.media, takes: [{ dir: "../../secret", from: 0, len: 1 }] } }));
	for (const n of [2, 3, 4]) expect(await refused("open_project", { id: `planted-${n}` }), `planted-${n}`).not.toBeNull();
	await app.stop();
	app = await App.start("e2e-security", true);
	await expect(app.page.getByText(shout).first()).toBeVisible();
	expect(await app.page.evaluate("window.hit")).toBeUndefined();
	await app.page.getByRole("button", { name: /^Open Sample/ }).click();
	await expect(app.page.getByTestId("clip")).toBeVisible({ timeout: 20_000 });
	expect(existsSync(resolve(lib, "planted-2"))).toBe(true);
});
