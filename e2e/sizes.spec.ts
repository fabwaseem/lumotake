// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

// Every main screen at the sizes people really use, with long names. Nothing may be cut off.
import { mkdirSync } from "node:fs";
import { resolve } from "node:path";
import { expect, type Page, test } from "@playwright/test";
import { App, root } from "./app";

const out = resolve(root, ".fixtures/shots/sizes");
const LONG = "Quarterly onboarding walkthrough for the enterprise customer success team, take 14 with the corrected pricing page";
const SIZES = [
	[1024, 700],
	[1440, 900],
	[2560, 1440],
] as const;

/** Text that is cut without an ellipsis, and controls that leave the window. */
const cut = (page: Page) =>
	page.evaluate(() => {
		const bad: string[] = [];
		for (const e of document.querySelectorAll<HTMLElement>(
			"button, input, h1, h2, h3, p, span, label, [role=tab], [role=radio]",
		)) {
			const r = e.getBoundingClientRect();
			if (e.matches(".sr-only") || !r.width || !r.height || !e.checkVisibility({ opacityProperty: true })) continue;
			const name = (e.textContent || e.getAttribute("aria-label") || e.tagName).slice(0, 50);
			const s = getComputedStyle(e);
			if (
				e.scrollWidth > e.clientWidth + 1 &&
				s.overflowX !== "visible" &&
				s.textOverflow !== "ellipsis" &&
				e.tagName !== "INPUT"
			)
				bad.push(`cut: ${name}`);
			if (e.closest("[data-testid=timeline], .sr-only")) continue;
			if (e.matches("button, input, [role=tab]") && (r.right > innerWidth + 1 || r.left < -1)) bad.push(`outside: ${name}`);
		}
		if (document.documentElement.scrollWidth > innerWidth || document.documentElement.scrollHeight > innerHeight)
			bad.push("page scrolls");
		return bad;
	});

test("nothing is cut off at small, usual and large sizes, with long names", async () => {
	test.setTimeout(180_000);
	mkdirSync(out, { recursive: true });
	const app = await App.start("sizes");
	const { page } = app;
	const problems: string[] = [];
	const look = async (name: string) => {
		for (const [width, height] of SIZES) {
			await page.setViewportSize({ width, height });
			await page.waitForTimeout(450);
			problems.push(...(await cut(page)).map((p) => `${name} ${width}: ${p}`));
			await page.screenshot({ path: resolve(out, `${name}-${width}.png`), scale: "css" });
		}
	};
	try {
		await look("first-run");
		await app.sample();
		await page.evaluate((n) => {
			const i = (window as never as { __TAURI_INTERNALS__: { invoke: (c: string, a: object) => Promise<unknown> } })
				.__TAURI_INTERNALS__;
			const s = (window as never as { lumotake: { useEditor: { getState: () => { project: { id: string } } } } }).lumotake
				.useEditor;
			return i.invoke("rename_project", { id: s.getState().project.id, name: n });
		}, LONG);
		await page.keyboard.press("Control+l");
		await expect(page.getByRole("button", { name: /^Open Quarterly/ })).toBeVisible();
		await look("library");
		await page.getByTestId("project").first().click();
		await page.getByTestId("clip").waitFor();
		await page.waitForTimeout(1200);
		await look("editor");
		await page.getByTestId("step").nth(1).waitFor({ timeout: 60_000 });
		await page.getByTestId("step").nth(1).click();
		await look("step");
		// A 1536 by 1024 screen at 150% scaling gives a page this many CSS pixels.
		await page.setViewportSize({ width: 1024, height: 683 });
		await page.waitForTimeout(400);
		problems.push(...(await cut(page)).map((p) => `150%: ${p}`));
		await page.keyboard.press("Escape");
		await page.getByRole("tab", { name: "private" }).click();
		await look("private");
		await page.keyboard.press("Control+e");
		await look("export");
		await page.keyboard.press("Escape");
		await page.keyboard.press("Control+,");
		await look("settings");
		await page.keyboard.press("Escape");
		await page.keyboard.press("F1");
		await look("shortcuts");
		await page.keyboard.press("Escape");
		// The area picker, inside the main window so that it never covers the desktop.
		await page.setViewportSize({ width: 1440, height: 900 });
		await page.goto("http://localhost:1431/index.html?view=region&display=none&w=2560&h=1600");
		await page.mouse.move(300, 200);
		await page.mouse.down();
		await page.mouse.move(1000, 640, { steps: 4 });
		await page.mouse.up();
		await page.screenshot({ path: resolve(out, "area-picker.png"), scale: "css" });
		await expect(page.getByText(/1244\s*x\s*782/)).toBeVisible();
		expect(problems).toEqual([]);
	} finally {
		await app.stop();
	}
});
