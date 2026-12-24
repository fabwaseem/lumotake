// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

// Starts the built debug app with generated sources and its own data folder, and drives it over CDP.
import { type ChildProcess, execFileSync, spawn } from "node:child_process";
import { existsSync, mkdirSync, rmSync } from "node:fs";
import { resolve } from "node:path";
import { type Browser, chromium, expect, type Page } from "@playwright/test";

export const root = resolve(import.meta.dirname, "..");
const exe = resolve(root, "src-tauri/target/debug/lumotake.exe");
const PORT = 9331;

export class App {
	private constructor(
		readonly data: string,
		private child: ChildProcess,
		private browser: Browser,
		readonly page: Page,
	) {}

	static async start(name: string, keep = false): Promise<App> {
		const data = resolve(root, ".fixtures", name);
		if (!keep) rmSync(data, { recursive: true, force: true });
		mkdirSync(data, { recursive: true });
		if (!existsSync(exe)) throw new Error("Build the app first: cargo build in src-tauri.");
		const child = spawn(exe, [], {
			stdio: "ignore",
			env: {
				...process.env,
				LUMOTAKE_TEST_RIG: "1",
				LUMOTAKE_DATA_DIR: data,
				WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${PORT}`,
				WEBVIEW2_USER_DATA_FOLDER: resolve(root, ".fixtures/webview"),
			},
		});
		let browser: Browser | undefined;
		for (let i = 0; i < 80 && !browser; i++) {
			browser = await chromium.connectOverCDP(`http://127.0.0.1:${PORT}`).catch(() => undefined);
			if (!browser) await new Promise((r) => setTimeout(r, 250));
		}
		if (!browser) {
			child.kill();
			throw new Error("The app did not open its debugging port.");
		}
		const app = new App(data, child, browser, await find(browser, (u) => !u.includes("view=")));
		await expect(app.page.getByTestId("record")).toBeVisible({ timeout: 45_000 });
		await app.set({ volume: 0 });
		return app;
	}

	/** Change settings through the app's own store. */
	set(p: object) {
		return this.page.evaluate((p) => (window as never as Dev).lumotake.useApp.getState().saveSettings(p), p);
	}

	editor<T>(f: (s: EditorState) => T): Promise<T> {
		return this.page.evaluate(
			`(${f.toString()})(((e) => ({ ...e, segs: e.tl.segs, time: lumotake.player.time, tl: undefined, strip: undefined }))(lumotake.useEditor.getState()))`,
		) as Promise<T>;
	}

	seek(t: number) {
		return this.page.evaluate((t) => (window as never as Dev).lumotake.player.seek(t), t);
	}

	/** What the next Windows file dialog would return. Test runs never open the real one. */
	answer(path: string | null) {
		return this.page.evaluate((path) => {
			(window as never as { lumotakeFiles: { path: string | null } }).lumotakeFiles.path = path;
		}, path);
	}

	hud(view = "hud") {
		return find(this.browser, (u) => u.includes(`view=${view}`));
	}

	async sample() {
		await this.page.getByRole("button", { name: "Open the sample" }).click();
		await expect(this.page.getByTestId("zoom").first()).toBeVisible({ timeout: 60_000 });
	}

	async stop() {
		const gone = new Promise((r) => this.child.once("exit", r));
		await this.page
			.evaluate(() => {
				setTimeout(
					() => (window as never as { __TAURI_INTERNALS__: { invoke: (c: string) => void } }).__TAURI_INTERNALS__.invoke("quit"),
					30,
				);
			})
			.catch(() => {});
		await Promise.race([gone, new Promise((r) => setTimeout(r, 6000))]);
		if (this.child.exitCode === null) this.child.kill();
		await this.browser.close().catch(() => {});
	}

	/** End the process at once, as a crash or a power cut would. */
	async crash() {
		const gone = new Promise((r) => this.child.once("exit", r));
		this.child.kill("SIGKILL");
		await gone;
		await this.browser.close().catch(() => {});
		// The web view's own processes need a moment to let go of the port.
		await new Promise((r) => setTimeout(r, 1500));
	}
}

type Dev = {
	lumotake: {
		useApp: { getState: () => { saveSettings: (p: object) => void } };
		player: { seek: (t: number) => void };
	};
};
export type EditorState = {
	edit: {
		clips: { id: string; start: number; end: number; speed: number; ramp: boolean }[];
		zooms: { id: string; start: number; end: number; scale: number; mode: string; x: number; y: number }[];
		style: Record<string, unknown> & { aspect: string; padding: number };
		audio: { micMuted: boolean };
	};
	derived: { duration: number; width: number; height: number };
	project: {
		id: string;
		name: string;
		media: Record<string, unknown> & { duration: number; hasMic: boolean; hasSystem: boolean };
	};
	segs: { outStart: number; outLen: number }[];
	clicks: number[];
	keys: [number, string][];
	saved: boolean;
	time: number;
};

async function find(b: Browser, is: (url: string) => boolean): Promise<Page> {
	for (let i = 0; i < 450; i++) {
		const p = b
			.contexts()
			.flatMap((c) => c.pages())
			.find((p) => is(p.url()));
		if (p) return p;
		await new Promise((r) => setTimeout(r, 100));
	}
	throw new Error("The window did not open.");
}

type Probe = { format: { duration: string }; streams: Record<string, string | number>[] };

/** What the PC's own ffprobe says about a finished file. */
export function probe(file: string): Probe {
	const out = execFileSync("ffprobe", ["-v", "error", "-show_streams", "-show_format", "-count_packets", "-of", "json", file]);
	return JSON.parse(out.toString());
}
