// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

// The three jobs that make the app worth paying for, done in the running app.
import { existsSync, readdirSync } from "node:fs";
import { resolve } from "node:path";
import { expect, test } from "@playwright/test";
import { App, probe } from "./app";

test.describe.configure({ mode: "serial" });
let app: App;
test.beforeAll(async () => {
	app = await App.start("e2e-value");
});
test.afterAll(() => app?.stop());

const covers = () =>
	app.page.evaluate("lumotake.useEditor.getState().edit.covers") as Promise<
		{ on: boolean; kind: string; path: { x: number; w: number }[] }[]
	>;
const length = () => app.editor((s) => s.derived.duration);

test("finds the private address, hides it, and says so at export", async () => {
	const { page } = app;
	await app.sample();
	await page.getByRole("button", { name: "Export", exact: true }).first().click();
	await expect(page.getByText("Not checked for addresses")).toBeVisible();
	await page.getByRole("button", { name: "Check now" }).click();
	await expect(page.getByText(/now hidden/)).toBeVisible({ timeout: 120_000 });
	await expect(page.getByTestId("cover")).toHaveCount(1);
	await expect(page.getByTestId("cover")).toContainText("Email address mi...@...");
	// The found text itself is never stored.
	expect(JSON.stringify(await covers())).not.toContain("trailhead");
	await page.getByRole("switch", { name: /Hide Email/ }).click();
	expect((await covers())[0].on).toBe(false);
	await page.keyboard.press("Control+z");
	expect((await covers())[0].on).toBe(true);
});

test("a cover drawn on the zoomed picture lands on the right place", async () => {
	const { page } = app;
	// Fully zoomed in, so the picture and the recording do not line up.
	const z = await app.editor((s) => s.edit.zooms[0]);
	await app.seek((z.start + z.end) / 2);
	await page.waitForTimeout(400);
	const place = (await page.evaluate(
		`__TAURI_INTERNALS__.invoke("frame_place", { id: lumotake.useEditor.getState().project.id, t: lumotake.player.time })`,
	)) as { content: number[]; view: number[] };
	expect(place.view[2]).toBeLessThan(0.9);
	await page.getByRole("button", { name: "Draw a cover" }).click();
	const b = await page.getByTestId("draw-cover").boundingBox();
	if (!b) throw new Error("no drawing area");
	await page.mouse.move(b.x + b.width * 0.4, b.y + b.height * 0.4);
	await page.mouse.down();
	await page.mouse.move(b.x + b.width * 0.6, b.y + b.height * 0.5, { steps: 5 });
	await page.mouse.up();
	await expect(page.getByTestId("cover")).toHaveCount(2);
	const c = (await covers()).find((c) => c.kind === "drawn");
	if (!c) throw new Error("no cover");
	const x = place.view[0] + ((0.4 - place.content[0]) / place.content[2]) * place.view[2];
	expect(c.path[0].x).toBeCloseTo(x, 1);
	expect(c.path[0].w).toBeCloseTo((0.2 / place.content[2]) * place.view[2], 1);
	await page.keyboard.press("Control+z");
	await expect(page.getByTestId("cover")).toHaveCount(1);
});

test("tidy shortens the video and one undo brings it back", async () => {
	const { page } = app;
	const before = await length();
	await page.getByRole("button", { name: "Tidy" }).click();
	await expect(page.getByText(/is now/)).toBeVisible({ timeout: 60_000 });
	await expect.poll(length).toBeLessThan(before - 0.5);
	await page.getByRole("button", { name: "Undo" }).last().click();
	await expect.poll(length).toBeCloseTo(before, 2);
});

test("a marked part is recorded again and everything around it stays", async () => {
	const { page } = app;
	const id = await app.editor((s) => s.project.id);
	const before = await length();
	await app.set({
		countdown: 0,
		record: { mode: "window", fps: 30, mic: true, micId: null, system: "off", camera: false, cameraId: null, keys: true },
	});
	await app.seek(4);
	await page.keyboard.press("i");
	await app.seek(6);
	await page.keyboard.press("o");
	await page.getByRole("button", { name: "Retake", exact: true }).click();
	await expect(page.getByTestId("retake")).toContainText("Replaces 2.0 s at 0:04");
	await page
		.getByRole("button", { name: /Lumotake test/ })
		.first()
		.click();
	await page.getByTestId("record").click();
	const hud = await app.hud();
	await expect(hud.getByTestId("elapsed")).toBeVisible({ timeout: 15_000 });
	await hud.waitForTimeout(3500);
	await hud.getByRole("button", { name: "Stop" }).click();
	await expect(page.getByText("The new take is in place.")).toBeVisible({ timeout: 30_000 });
	await expect(page.getByTestId("zoom").first()).toBeVisible({ timeout: 20_000 });

	const s = await app.editor((s) => ({ id: s.project.id, media: s.project.media, clips: s.edit.clips, d: s.derived.duration }));
	expect(s.id).toBe(id);
	const take = (s.media.takes as { len: number; dir: string }[])[1];
	expect(take.len).toBeGreaterThan(1.5);
	expect(s.d).toBeCloseTo(before - 2 + take.len, 1);
	expect(s.media.hasMic).toBe(true);
	expect(existsSync(resolve(app.data, "library", id, take.dir, "screen.mp4"))).toBe(true);

	// The cover still hides the address on both sides of the new take, and the check is asked for again.
	await page.getByRole("tab", { name: "private" }).click();
	await expect(page.getByText("The recording changed since the last check.")).toBeVisible();
	expect((await covers()).length).toBe(2);

	// And it exports as one video, with sound only the new take has.
	const file = resolve(app.data, "joined.mp4");
	await app.answer(file);
	await page.keyboard.press("Control+e");
	await page.getByRole("button", { name: "Export..." }).click();
	await expect(page.getByText("Export finished")).toBeVisible({ timeout: 120_000 });
	expect(Number(probe(file).format.duration)).toBeCloseTo(s.d, 0);
	await page.keyboard.press("Escape");
	await expect(page.getByRole("dialog")).toBeHidden();
});

test("undoing a retake gives back the old part and keeps the new recording", async () => {
	const { page } = app;
	// Nothing was edited since, so the ordinary undo reaches the retake too, long after its message has gone.
	await page.keyboard.press("Control+z");
	await expect(page.getByText("The old part is back.")).toBeVisible({ timeout: 15_000 });
	await expect
		.poll(() => app.editor((s) => (s.project?.media.takes as unknown[] | undefined)?.length), { timeout: 20_000 })
		.toBe(0);
	expect(await length()).toBeCloseTo(16, 1);
	expect(readdirSync(resolve(app.data, "library")).filter((d) => /^[a-z0-9-]+$/i.test(d)).length).toBe(2);
});
