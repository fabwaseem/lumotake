// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

// The signature job: a demo made of named steps, one of which is recorded again under the same voice.
import { existsSync, mkdirSync, readFileSync } from "node:fs";
import { resolve } from "node:path";
import { expect, test } from "@playwright/test";
import { App } from "./app";

test.describe.configure({ mode: "serial" });
let app: App;
test.beforeAll(async () => {
	app = await App.start("e2e-steps");
});
test.afterAll(() => app?.stop());

type Step = { id: string; at: number; shot: number; title: string; note: string };
const steps = () => app.page.evaluate("lumotake.useEditor.getState().edit.steps") as Promise<Step[]>;
const record = async (seconds: number) => {
	await app.page.getByTestId("record").click();
	const hud = await app.hud();
	await expect(hud.getByTestId("elapsed")).toBeVisible({ timeout: 15_000 });
	await hud.waitForTimeout(seconds * 1000);
	await hud.getByRole("button", { name: "Stop" }).click();
};

test("steps are found, named after what was clicked, and can be renamed", async () => {
	const { page } = app;
	await app.sample();
	// The sample opens with its steps. Look for them again, as after a new recording.
	await expect(page.getByTestId("step")).toHaveCount(5);
	await page.keyboard.press("Control+k");
	await page.keyboard.type("find and name");
	await page.keyboard.press("Enter");
	await expect(page.getByText("5 steps found and named.")).toBeVisible({ timeout: 60_000 });
	await expect(page.getByTestId("step")).toHaveCount(5, { timeout: 60_000 });
	expect((await steps()).map((s) => s.title)).toEqual([
		'Click "Add a task"',
		'Fill in "What needs doing?"',
		'Click "Save"',
		'Click "Write the release notes"',
		"Press Ctrl+K",
	]);
	await page.getByTestId("step").nth(2).click();
	await page.getByRole("textbox", { name: "Step name" }).fill("Save the task");
	await page.getByLabel("Note for the written guide").fill("It appears <b>at the top</b> of the list.");
	await page.getByRole("switch", { name: "Show step names in the video" }).click();
	await expect(page.getByTestId("step").nth(2)).toContainText("Save the task");

	// Dragging an edge moves where the step begins.
	const before = (await steps())[2].at;
	const b = await page.getByTestId("step-edge").nth(1).boundingBox();
	if (!b) throw new Error("no edge");
	await page.mouse.move(b.x + 4, b.y + 10);
	await page.mouse.down();
	await page.mouse.move(b.x - 26, b.y + 10, { steps: 4 });
	await page.mouse.up();
	expect((await steps())[2].at).toBeLessThan(before - 0.1);
	await page.keyboard.press("Escape");
});

test("the written guide holds one picture per step and safe text", async () => {
	const { page } = app;
	const out = resolve(app.data, "guides");
	mkdirSync(out, { recursive: true });
	await app.answer(out);
	await page.keyboard.press("Control+e");
	await page.getByRole("radio", { name: /Written guide/ }).click();
	await expect(page.getByRole("list", { name: "Steps in the guide" }).getByRole("listitem")).toHaveCount(5);
	await page.getByRole("button", { name: "Choose folder..." }).click();
	await expect(page.getByText("Guide finished")).toBeVisible({ timeout: 60_000 });
	const dir = resolve(out, "Sample- adding a task guide");
	const html = readFileSync(resolve(dir, "index.html"), "utf8");
	expect(html).toContain("Save the task");
	expect(html).toContain("&lt;b&gt;at the top&lt;/b&gt;");
	expect(readFileSync(resolve(dir, "guide.md"), "utf8")).toContain("## 3. Save the task");
	for (const n of [1, 5]) expect(existsSync(resolve(dir, `images/step-0${n}.jpg`))).toBe(true);
	await page.getByRole("button", { name: "Close" }).last().click();
	await expect(page.getByRole("dialog")).toBeHidden();
});

test("one step recorded again keeps the voice, the length and every other step", async () => {
	const { page } = app;
	await page.evaluate('lumotake.useApp.getState().set({ view: { name: "library" } })');
	await app.set({
		countdown: 0,
		record: { mode: "window", fps: 30, mic: true, micId: null, system: "off", camera: false, cameraId: null, keys: true },
	});
	await page
		.getByRole("button", { name: /Lumotake test/ })
		.first()
		.click();
	await record(11);
	await expect(page.getByTestId("steps")).toBeVisible({ timeout: 20_000 });
	// Nobody asked for them: a new recording gets its steps by itself.
	await expect.poll(async () => (await steps()).length, { timeout: 60_000 }).toBeGreaterThan(2);
	const list = await steps();
	// The app added them, so undo has nothing to take away.
	await expect(page.getByRole("button", { name: "Undo" }).first()).toBeDisabled();
	const before = await app.editor((s) => ({ id: s.project.id, d: s.derived.duration }));

	await page.getByTestId("step").nth(1).click();
	await page.getByRole("button", { name: "Record this step" }).click();
	await expect(page.getByTestId("retake")).toContainText(list[1].title);
	await expect(page.getByRole("switch", { name: "Keep the voice that is there" })).toBeChecked();
	const old = list[2].at - list[1].at;
	await record(Math.max(old * 1.4, 2));
	await expect(page.getByText("The new picture is in place, under the voice you already had.")).toBeVisible({ timeout: 30_000 });
	await expect(page.getByTestId("step").first()).toBeVisible({ timeout: 20_000 });

	const after = await app.editor((s) => ({ id: s.project.id, d: s.derived.duration, media: s.project.media }));
	expect(after.id).toBe(before.id);
	expect(after.d).toBeCloseTo(before.d, 2);
	expect((await steps()).map((s) => s.title)).toEqual(list.map((s) => s.title));
	const takes = after.media.takes as { dir: string; rate: number; sound: { dir: string; from: number } | null }[];
	expect(takes[1].dir).toMatch(/^take-/);
	expect(takes[1].sound).toMatchObject({ dir: "" });
	expect(takes[1].sound?.from).toBeCloseTo(list[1].at, 1);
	expect(existsSync(resolve(app.data, "library", after.id, takes[1].dir, "mic.wav"))).toBe(false);

	await page.keyboard.press("Control+z");
	await expect(page.getByText("The old part is back.")).toBeVisible({ timeout: 15_000 });
});
