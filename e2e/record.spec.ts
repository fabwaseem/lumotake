// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { existsSync, readdirSync, readFileSync } from "node:fs";
import { resolve } from "node:path";
import { expect, test } from "@playwright/test";
import { App, probe } from "./app";

test.describe.configure({ mode: "serial" });
let app: App;
test.beforeAll(async () => {
	app = await App.start("e2e-record");
	await app.set({ countdown: 0 });
});
test.afterAll(() => app?.stop());

async function choose() {
	const { page } = app;
	await page.getByRole("button", { name: "Window", exact: true }).click();
	await page.getByRole("button", { name: /^Lumotake test stage/ }).click();
}

test("the console shows generated sources, a live level and a camera picture", async () => {
	const { page } = app;
	await expect(page.getByText("Generated test sources")).toBeVisible();
	await choose();
	await page.getByRole("switch", { name: "Microphone" }).click();
	await page.getByRole("switch", { name: "Camera" }).click();
	const cam = page.getByLabel("Camera preview");
	await expect.poll(() => cam.evaluate((c: HTMLCanvasElement) => c.width), { timeout: 10_000 }).toBeGreaterThan(100);
	// Only the test stage may be listed: never the user's own windows.
	await expect(page.locator("aside button[title]")).toHaveCount(1);
});

test("records a window with sound, camera, clicks and a pause", async () => {
	const { page } = app;
	await page.getByTestId("record").click();
	const hud = await app.hud();
	await expect(hud.getByTestId("elapsed")).toBeVisible({ timeout: 15_000 });
	await hud.waitForTimeout(4000);
	await hud.getByRole("button", { name: "Pause" }).click();
	await expect(hud.getByText("Paused")).toBeVisible();
	const at = await hud.getByTestId("elapsed").innerText();
	await hud.waitForTimeout(1200);
	expect(await hud.getByTestId("elapsed").innerText()).toBe(at);
	await hud.getByRole("button", { name: "Resume" }).click();
	// The scripted pointer never goes more than 8.1 seconds without a click.
	await hud.waitForTimeout(6800);
	await hud.getByRole("button", { name: "Stop" }).click();
	await expect(page.getByTestId("clip")).toBeVisible({ timeout: 20_000 });
	await page.waitForFunction("!!lumotake.useEditor.getState().strip", null, { timeout: 8000 });
	const s = await app.editor((s) => ({ media: s.project.media, id: s.project.id, clicks: s.clicks, zooms: s.edit.zooms }));
	expect(s.media).toMatchObject({ hasMic: true, hasSystem: true });
	expect(s.media.webcam).toBeTruthy();
	expect(s.media.duration).toBeGreaterThan(7);
	expect(s.media.duration).toBeLessThan(13);
	expect(s.clicks.length).toBeGreaterThan(0);
	expect(s.zooms.length).toBeGreaterThan(0);
	const dir = resolve(app.data, "library", s.id);
	const v = probe(resolve(dir, "screen.mp4"));
	expect(Math.abs(Number(v.format.duration) - s.media.duration)).toBeLessThan(0.1);
	expect(existsSync(resolve(dir, "mic.wav")) && existsSync(resolve(dir, "system.wav"))).toBe(true);
	// Nothing the user types may ever reach the disk.
	const log = readFileSync(resolve(dir, "events.jsonl"), "utf8")
		.trim()
		.split("\n")
		.map((l) => JSON.parse(l) as Record<string, unknown>);
	const allowed = new Set(["k", "t", "x", "y", "s", "down", "right", "label", "special", "end", "at", "v", "rect", "scale"]);
	for (const e of log) for (const name of Object.keys(e)) expect(allowed.has(name), `${name} in ${JSON.stringify(e)}`).toBe(true);
	for (const e of log.filter((e) => e.k === "key" && !e.special)) expect(e.label).toMatch(/^(Ctrl|Alt|Win|Shift|F\d)/);
});

test("a recording can be thrown away", async () => {
	const { page } = app;
	await page.keyboard.press("Control+l");
	await choose();
	const before = await page.getByTestId("project").count();
	await page.getByTestId("record").click();
	const hud = await app.hud();
	await expect(hud.getByTestId("elapsed")).toBeVisible({ timeout: 15_000 });
	await hud.waitForTimeout(800);
	await hud.getByRole("button", { name: "Delete recording" }).click();
	await hud.getByRole("button", { name: "Delete", exact: true }).click();
	await expect(page.getByTestId("record")).toBeEnabled({ timeout: 10_000 });
	expect(await page.getByTestId("project").count()).toBe(before);
	expect(readdirSync(resolve(app.data, "library")).filter((n) => !n.startsWith(".")).length).toBe(before);
});

test("a recording survives the app being killed", async () => {
	await choose();
	await app.page.getByTestId("record").click();
	const hud = await app.hud();
	await expect(hud.getByTestId("elapsed")).toBeVisible({ timeout: 15_000 });
	await hud.waitForTimeout(6000);
	await app.crash();
	app = await App.start("e2e-record", true);
	await expect(app.page.getByText("This recording was cut off")).toBeVisible();
	await app.page.getByRole("button", { name: "Recover" }).click();
	await expect(app.page.getByTestId("clip")).toBeVisible({ timeout: 20_000 });
	const m = await app.editor((s) => s.project.media);
	expect(m.duration).toBeGreaterThan(4);
	expect(m.hasSystem).toBe(true);
});
