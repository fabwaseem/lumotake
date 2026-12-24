// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

// Photographs every screen in light and dark for review: pnpm shots [name filter]
import { cpSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { resolve } from "node:path";
import { chromium, test } from "@playwright/test";
import { App, root } from "./app";

const out = resolve(root, ".fixtures/shots");
mkdirSync(out, { recursive: true });
test.describe.configure({ mode: "serial" });

test("screens", async () => {
	test.setTimeout(200_000);
	const app = await App.start("shots");
	const { page } = app;
	const pause = (ms = 350) => page.waitForTimeout(ms);
	const both = async (name: string) => {
		for (const theme of ["light", "dark"]) {
			await app.set({ theme });
			await pause(260);
			await page.screenshot({ path: resolve(out, `${name}-${theme}.png`), scale: "css" });
		}
	};
	const esc = async () => {
		await page.keyboard.press("Escape");
		await pause();
	};
	await pause(800);
	await both("01-first-run");
	await page.getByRole("button", { name: "Window", exact: true }).click();
	await page.getByRole("button", { name: /^Lumotake test stage/ }).click();
	await page.getByRole("switch", { name: "Microphone" }).click();
	await page.getByRole("switch", { name: "Camera" }).click();
	await pause(1500);
	await both("02-console-window");
	await page.getByRole("button", { name: "Area" }).click();
	await both("03-console-area");
	await page.getByRole("button", { name: "Window", exact: true }).click();
	await app.set({ countdown: 3 });
	await page.getByRole("button", { name: /^Lumotake test stage/ }).click();
	await page.getByTestId("record").click();
	const hud = await app.hud();
	await hud.getByTestId("count").waitFor();
	await hud.waitForTimeout(700);
	await hud.screenshot({ path: resolve(out, "04-hud-countdown.png") });
	await hud.getByTestId("elapsed").waitFor();
	await hud.waitForTimeout(9000);
	await hud.screenshot({ path: resolve(out, "05-hud-recording.png") });
	await hud.getByRole("button", { name: "Pause" }).click();
	await hud.waitForTimeout(300);
	await hud.screenshot({ path: resolve(out, "06-hud-paused.png") });
	await hud.getByRole("button", { name: "Delete recording" }).click();
	await hud.waitForTimeout(200);
	await hud.screenshot({ path: resolve(out, "07-hud-delete.png") });
	await hud.getByRole("button", { name: "Keep going" }).click();
	await hud.getByRole("button", { name: "Stop" }).click();
	await page.getByTestId("clip").waitFor({ timeout: 20_000 });
	await pause(1800);
	await app.seek(4);
	await pause();
	await both("08-editor-recorded");
	await page.getByRole("tab", { name: "Camera" }).click();
	await both("09-editor-camera");
	await page.getByRole("tab", { name: "Sound" }).click();
	await both("10-editor-sound");
	await page.keyboard.press("Control+l");
	await pause(600);
	await page.getByTestId("project").first().hover();
	await page.getByRole("button", { name: /^More for/ }).click();
	await pause();
	await both("11-library-menu");
	await esc();
	await page.keyboard.press("Control+k");
	await page.keyboard.type("sample");
	await page.keyboard.press("Escape");
	await page.evaluate("lumotake.useApp.getState().toast({ text: 'Style \"Warm\" saved.' })");
	const { id } = (await page.evaluate("window.__TAURI_INTERNALS__.invoke('create_sample')")) as { id: string };
	await page.evaluate(
		(id) =>
			(window as never as { lumotake: { useApp: { getState: () => { set: (p: object) => void } } } }).lumotake.useApp
				.getState()
				.set({ view: { name: "editor", id } }),
		id,
	);
	await page.getByTestId("clip").waitFor({ timeout: 20_000 });
	await pause(1800);
	await app.seek(4.6);
	await pause(500);
	await both("12-editor-sample");
	await page.getByRole("tab", { name: "Pointer" }).click();
	await both("13-editor-pointer");
	await page.getByRole("tab", { name: "Frame" }).click();
	await page.getByRole("button", { name: "Styles" }).click();
	await pause();
	await both("14-styles-menu");
	await esc();
	await page
		.getByTestId("zoom")
		.first()
		.click({ position: { x: 200, y: 66 } });
	await page.getByRole("button", { name: "One spot" }).click();
	await pause();
	await both("15-editor-zoom");
	await page.keyboard.press("Control+z");
	await esc();
	await app.seek(6);
	await page.keyboard.press("s");
	await page
		.getByTestId("clip")
		.last()
		.click({ position: { x: 300, y: 20 } });
	await page.getByLabel("Speed", { exact: true }).click();
	await page.getByRole("option", { name: "2x", exact: true }).click();
	await pause();
	await both("16-editor-clip");
	await esc();
	await app.seek(2);
	await page.keyboard.press("i");
	await app.seek(4);
	await page.keyboard.press("o");
	await pause();
	await both("17-editor-range");
	await esc();
	await page.getByRole("button", { name: "9:16" }).click();
	await pause(700);
	await both("18-editor-vertical");
	await page.keyboard.press("Control+e");
	await pause();
	await both("19-export");
	await page.getByRole("radio", { name: /^GIF/ }).click();
	await pause();
	await both("20-export-gif");
	await app.answer(resolve(app.data, "missing-folder", "x.gif"));
	await page.getByRole("button", { name: "Export..." }).click();
	await pause(500);
	await both("21-export-failed");
	await page.getByRole("button", { name: "Back to settings" }).click();
	await page.getByRole("radio", { name: /^4K/ }).click();
	await app.answer(resolve(app.data, "demo.mp4"));
	await page.getByRole("button", { name: "Export..." }).click();
	await pause(900);
	await page.screenshot({ path: resolve(out, "22-export-running-dark.png"), scale: "css" });
	await page.getByRole("button", { name: "Show in folder" }).waitFor({ timeout: 40_000 });
	await both("23-export-done");
	await esc();
	for (const [i, t] of ["General", "Recording", "Storage", "Licence", "About"].entries()) {
		await page.keyboard.press("Control+,");
		await page.getByRole("tab", { name: t, exact: true }).click();
		await pause();
		await both(`${24 + i}-settings-${t.toLowerCase()}`);
		await esc();
	}
	await page.keyboard.press("F1");
	await pause();
	await both("29-shortcuts");
	await esc();
	await page.keyboard.press("Control+k");
	await pause();
	await both("30-palette");
	await esc();
	await app.stop();
	rmSync(resolve(app.data, "demo.mp4"), { force: true });

	// A library after a busy month: copies of what was just made, with their own names and dates.
	const lib = resolve(app.data, "library");
	const made = readdirSync(lib).filter((d) => existsSync(resolve(lib, d, "project.json")));
	const names = ["Release notes tour", "Billing walkthrough", "Bug: menu closes early", "Weekly update", "New customer setup"];
	for (let i = 0; i < 59; i++) {
		const id = `1a2a6400000-${(0x1000 + i).toString(16)}`;
		cpSync(resolve(lib, made[i % made.length]), resolve(lib, id), { recursive: true });
		const file = resolve(lib, id, "project.json");
		const at = Date.now() - (i + 1) * 11 * 3_600_000;
		const p = {
			...JSON.parse(readFileSync(file, "utf8")),
			id,
			name: names[i % names.length],
			sample: false,
			createdAt: at,
			updatedAt: at,
		};
		writeFileSync(file, JSON.stringify(p));
	}
	const again = await App.start("shots", true);
	await again.page.getByText("Billing walkthrough").first().waitFor();
	await again.page.waitForTimeout(1500);
	for (const theme of ["light", "dark"]) {
		await again.set({ theme });
		await again.page.waitForTimeout(260);
		await again.page.screenshot({ path: resolve(out, `31-library-many-${theme}.png`), scale: "css" });
	}
	await again.stop();
});

test("steps, retake, privacy and guide", async () => {
	test.setTimeout(150_000);
	const app = await App.start("shots-value");
	const { page } = app;
	const pause = (ms = 350) => page.waitForTimeout(ms);
	const both = async (name: string) => {
		for (const theme of ["light", "dark"]) {
			await app.set({ theme });
			await pause(260);
			await page.screenshot({ path: resolve(out, `${name}-${theme}.png`), scale: "css" });
		}
	};
	const quiet = () =>
		page.evaluate("for (const t of lumotake.useApp.getState().toasts) lumotake.useApp.getState().dismiss(t.id)");
	await app.sample();
	await pause(1500);
	await page.evaluate("(({ edit, change }) => change({ ...edit, steps: [] }))(lumotake.useEditor.getState())");
	await both("32-steps-none");
	await page.getByRole("button", { name: "Find the steps" }).click();
	await page.getByTestId("step").first().waitFor({ timeout: 60_000 });
	await pause();
	await both("33-steps-found");
	await quiet();
	await page.getByTestId("step").nth(2).click();
	await page.getByRole("switch", { name: "Show step names in the video" }).click();
	await page.evaluate("lumotake.player.seek(lumotake.player.time + 0.9)");
	await pause(600);
	await both("34-step-selected");
	await page.getByRole("button", { name: "Record this step" }).click();
	await pause(900);
	await both("35-retake-console");
	await page.getByRole("button", { name: "Keep the old part" }).click();
	await page.getByTestId("clip").waitFor({ timeout: 20_000 });
	await pause(1200);
	await page.getByRole("tab", { name: "private" }).click();
	await both("36-private-unchecked");
	await page.getByRole("button", { name: "Check recording" }).click();
	await pause(700);
	await page.screenshot({ path: resolve(out, "37-private-running-dark.png"), scale: "css" });
	await page.getByTestId("cover").first().waitFor({ timeout: 120_000 });
	await quiet();
	await page.getByTestId("cover").getByRole("button").first().click();
	await pause(500);
	await page.getByRole("button", { name: "Draw a cover" }).click();
	const b = await page.getByTestId("draw-cover").boundingBox();
	if (!b) throw new Error("no drawing area");
	await page.mouse.move(b.x + b.width * 0.65, b.y + b.height * 0.26);
	await page.mouse.down();
	await page.mouse.move(b.x + b.width * 0.89, b.y + b.height * 0.56, { steps: 4 });
	await page.mouse.up();
	await page.getByTestId("cover").nth(1).waitFor();
	await pause(500);
	await both("38-private-hidden");
	await page.getByRole("button", { name: "Tidy" }).click();
	await page.getByText(/is now/).waitFor({ timeout: 60_000 });
	await pause();
	await both("39-tidied");
	await quiet();
	await page.keyboard.press("Control+e");
	await page.getByRole("radio", { name: /Written guide/ }).click();
	await pause();
	await both("40-export-guide");
	mkdirSync(resolve(app.data, "guides"), { recursive: true });
	await app.answer(resolve(app.data, "guides"));
	await page.getByRole("button", { name: "Choose folder..." }).click();
	await page.getByText("Guide finished").waitFor({ timeout: 60_000 });
	await both("41-guide-finished");
	// The page itself, as a reader sees it.
	const dir = resolve(app.data, "guides", readdirSync(resolve(app.data, "guides"))[0]);
	const c = await chromium.launch({ channel: "msedge" });
	const reader = await c.newPage({ viewport: { width: 1100, height: 1500 } });
	await reader.goto(`file:///${dir.replaceAll("\\", "/")}/index.html`);
	await reader.screenshot({ path: resolve(out, "42-guide-page.png") });
	await c.close();
	await app.stop();
});
