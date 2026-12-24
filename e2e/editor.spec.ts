// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { existsSync, readFileSync } from "node:fs";
import { resolve } from "node:path";
import { expect, test } from "@playwright/test";
import { App, probe } from "./app";

test.describe.configure({ mode: "serial" });
let app: App;
test.beforeAll(async () => {
	app = await App.start("e2e-editor");
});
test.afterAll(() => app?.stop());

test("the sample opens with zooms and plays smoothly", async () => {
	await app.sample();
	expect((await app.editor((s) => s.edit.zooms)).length).toBeGreaterThan(1);
	await app.seek(0);
	await app.page.keyboard.press("Space");
	await app.page.waitForTimeout(3000);
	await app.page.keyboard.press("Space");
	const r = await app.page.evaluate("({ t: lumotake.player.time, ...lumotake.player.stats })");
	const { t, frames } = r as { t: number; frames: number };
	expect(t).toBeGreaterThan(2.5);
	expect(t).toBeLessThan(3.8);
	// This PC runs many builds at once during tests, so the bar is below the usual 60.
	expect(frames).toBeGreaterThan(75);
});

test("split, trim, delete a range, change speed, and undo it all", async () => {
	const { page } = app;
	const before = await app.editor((s) => s.edit);
	await app.seek(6);
	await page.keyboard.press("s");
	expect((await app.editor((s) => s.edit.clips)).length).toBe(2);

	await app.seek(2);
	await page.keyboard.press("i");
	await app.seek(3);
	await page.keyboard.press("o");
	await page.keyboard.press("Delete");
	expect(await app.editor((s) => s.segs.reduce((n, x) => n + x.outLen, 0))).toBeCloseTo(15, 1);

	// Drag the end of the last clip to the left.
	const last = page.getByTestId("clip").last();
	await last.click();
	const h = await last.getByTestId("trim-end").boundingBox();
	if (!h) throw new Error("no trim handle");
	await page.mouse.move(h.x + 5, h.y + 20);
	await page.mouse.down();
	await page.mouse.move(h.x - 95, h.y + 20, { steps: 6 });
	await page.mouse.up();
	const trimmed = await app.editor((s) => s.segs.reduce((n, x) => n + x.outLen, 0));
	expect(trimmed).toBeLessThan(14.8);

	// Let go near the playhead: the cut lands exactly on it.
	await app.seek(11);
	const from = await last.getByTestId("trim-end").boundingBox();
	const line = await page.getByTestId("playhead").boundingBox();
	if (!from || !line) throw new Error("no trim handle");
	await page.mouse.move(from.x + 5, from.y + 20);
	await page.mouse.down();
	// The handle was taken 5 px inside the edge, so the edge itself stops 4 px past the playhead.
	await page.mouse.move(line.x - 1, from.y + 20, { steps: 6 });
	await page.mouse.up();
	// One second was cut out earlier, so 11 seconds in is 12 seconds into the recording.
	expect((await app.editor((s) => s.edit.clips)).at(-1)?.end).toBeCloseTo(12, 3);

	await page.getByLabel("Speed", { exact: true }).click();
	await page.getByRole("option", { name: "2x", exact: true }).click();
	await page.getByRole("switch", { name: /Ease in and out/ }).click();
	const c = (await app.editor((s) => s.edit.clips)).at(-1);
	expect(c).toMatchObject({ speed: 2, ramp: true });

	for (let i = 0; i < 12; i++) await page.keyboard.press("Control+z");
	expect(await app.editor((s) => s.edit)).toEqual(before);
	await page.keyboard.press("Control+y");
	expect((await app.editor((s) => s.edit.clips)).length).toBe(2);
	await page.keyboard.press("Control+z");
});

test("zoom blocks can be added, reshaped, aimed and removed", async () => {
	const { page } = app;
	const n = (await app.editor((s) => s.edit.zooms)).length;
	await app.seek(13);
	await page.keyboard.press("z");
	const zooms = await app.editor((s) => s.edit.zooms);
	expect(zooms.length).toBe(n + 1);
	const block = page.getByTestId("zoom").last();
	await expect(block).toHaveAttribute("aria-pressed", "true");

	// Pull the top of the curve up for a closer view.
	const top = await block.getByTestId("lens-top").boundingBox();
	if (!top) throw new Error("no lens handle");
	await page.mouse.move(top.x + 28, top.y + 6);
	await page.mouse.down();
	await page.mouse.move(top.x + 28, top.y - 14, { steps: 5 });
	await page.mouse.up();
	expect((await app.editor((s) => s.edit.zooms)).at(-1)?.scale ?? 0).toBeGreaterThan(2.2);

	// Move the whole block.
	const at = (await app.editor((s) => s.edit.zooms)).at(-1)?.start ?? 0;
	const b = await block.boundingBox();
	if (!b) throw new Error("no block");
	await page.mouse.move(b.x + 20, b.y + b.height - 5);
	await page.mouse.down();
	await page.mouse.move(b.x - 25, b.y + b.height - 5, { steps: 5 });
	await page.mouse.up();
	expect((await app.editor((s) => s.edit.zooms)).at(-1)?.start ?? 0).toBeLessThan(at - 0.2);

	await page.getByRole("button", { name: "One spot" }).click();
	await page.getByTestId("aim").click({ position: { x: 30, y: 20 } });
	const z = (await app.editor((s) => s.edit.zooms)).at(-1);
	expect(z?.mode).toBe("fixed");
	expect(z?.x ?? 1).toBeLessThan(0.2);

	await block.click();
	await page.keyboard.press("Delete");
	expect((await app.editor((s) => s.edit.zooms)).length).toBe(n);
});

test("frame, pointer and saved styles change the picture", async () => {
	const { page } = app;
	await page.keyboard.press("Escape");
	const look = () =>
		page.getByTestId("monitor").evaluate((c: HTMLCanvasElement) => c.toDataURL("image/jpeg", 0.5).length + c.width / c.height);
	const first = await look();
	await page.getByRole("button", { name: "Clay background" }).click();
	await expect.poll(look).not.toBe(first);
	await page.getByRole("button", { name: "Styles" }).click();
	await page.getByRole("menuitem", { name: "Save this style..." }).click();
	await page.getByLabel("Style name").fill("Warm");
	await page.getByRole("button", { name: "Save style" }).click();
	await expect(page.getByText('Style "Warm" saved.')).toBeVisible();

	await page.getByRole("button", { name: "9:16" }).click();
	await expect.poll(() => app.editor((s) => s.derived.height > s.derived.width)).toBe(true);
	await expect.poll(() => page.getByTestId("monitor").evaluate((c: HTMLCanvasElement) => c.height > c.width)).toBe(true);
	await page.getByRole("button", { name: "Styles" }).click();
	await page.getByRole("menuitem", { name: "Warm" }).click();
	await expect.poll(() => app.editor((s) => s.edit.style.aspect)).toBe("source");

	await page.getByRole("tab", { name: "Pointer" }).click();
	await page.getByRole("switch", { name: "Show the pointer" }).click();
	expect(await app.editor((s) => (s.edit.style.cursor as { visible: boolean }).visible)).toBe(false);
	await page.keyboard.press("Control+z");
	await page.getByRole("tab", { name: "Camera" }).click();
	await expect(page.getByText("This recording has no camera.")).toBeVisible();
	await page.getByRole("tab", { name: "Frame" }).click();
});

test("exports MP4 and GIF that other programs can read", async () => {
	const { page } = app;
	const mp4 = resolve(app.data, "out.mp4");
	await page.keyboard.press("Control+e");
	await page.getByRole("radio", { name: /^Web/ }).click();
	await app.answer(mp4);
	await page.getByRole("button", { name: "Export..." }).click();
	await expect(page.getByRole("button", { name: "Show in folder" })).toBeVisible({ timeout: 45_000 });
	const v = probe(mp4);
	const video = v.streams.find((s) => s.codec_type === "video");
	expect(video).toMatchObject({ codec_name: "h264", width: 1920, height: 1080, avg_frame_rate: "30/1", pix_fmt: "yuv420p" });
	expect(v.streams.find((s) => s.codec_type === "audio")).toMatchObject({ codec_name: "aac", sample_rate: "48000" });
	expect(Number(v.format.duration)).toBeCloseTo(16, 0);

	await page.getByRole("button", { name: "Export another" }).click();
	await page.getByRole("radio", { name: /^GIF/ }).click();
	const gif = resolve(app.data, "out.gif");
	await app.answer(gif);
	await page.getByRole("button", { name: "Export..." }).click();
	await expect(page.getByRole("button", { name: "Show in folder" })).toBeVisible({ timeout: 45_000 });
	const g = probe(gif);
	expect(g.streams[0]).toMatchObject({ codec_name: "gif", width: 960, height: 540 });
	expect(Number(g.format.duration)).toBeCloseTo(16, 0);

	await page.getByRole("button", { name: "Export another" }).click();
	await page.getByRole("radio", { name: /^4K/ }).click();
	await page.getByRole("button", { name: "60 fps" }).click();
	const big = resolve(app.data, "big.mp4");
	await app.answer(big);
	await page.getByRole("button", { name: "Export..." }).click();
	await expect(page.getByRole("button", { name: "Show in folder" })).toBeVisible({ timeout: 60_000 });
	const b = probe(big).streams.find((s) => s.codec_type === "video");
	expect(b).toMatchObject({ width: 3840, height: 2160, avg_frame_rate: "60/1" });
	expect(Number(b?.nb_read_packets)).toBeGreaterThan(955);
});

test("an export can be cancelled and leaves nothing behind", async () => {
	const { page } = app;
	await page.getByRole("button", { name: "Export another" }).click();
	await page.getByRole("radio", { name: /^4K/ }).click();
	const to = resolve(app.data, "never.mp4");
	await app.answer(to);
	await page.getByRole("button", { name: "Export..." }).click();
	await expect(page.getByText(/%/).first()).toBeVisible({ timeout: 20_000 });
	await page.getByRole("button", { name: "Cancel export" }).click();
	await expect(page.getByRole("radio", { name: /^4K/ })).toBeVisible();
	expect(existsSync(to)).toBe(false);
	await page.keyboard.press("Escape");
});

test("edits and the name are still there after a restart", async () => {
	const { page } = app;
	await page.getByTestId("project-name").click();
	await page.getByLabel("Name").fill("Renamed sample");
	await page.keyboard.press("Enter");
	await expect(page.getByTestId("project-name")).toHaveText("Renamed sample");
	await app.seek(5);
	await page.keyboard.press("s");
	const edit = await app.editor((s) => s.edit);
	const id = await app.editor((s) => s.project.id);
	// Autosave writes within a second, without being asked.
	const file = resolve(app.data, "library", id, "project.json");
	await expect.poll(() => (existsSync(file) ? JSON.parse(readFileSync(file, "utf8")).edit.clips.length : 0)).toBe(2);
	await app.crash();
	app = await App.start("e2e-editor", true);
	await app.page.getByRole("button", { name: /^Open Renamed sample/ }).click();
	await expect(app.page.getByTestId("clip")).toHaveCount(2);
	expect((await app.editor((s) => s.edit)).clips).toEqual(edit.clips);
});
