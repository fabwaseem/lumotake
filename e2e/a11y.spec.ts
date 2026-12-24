// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

// Automated accessibility rules on every main screen, and the main job by keyboard alone.
import AxeBuilder from "@axe-core/playwright";
import { expect, test } from "@playwright/test";
import { App } from "./app";

test.describe.configure({ mode: "serial" });
let app: App;
test.beforeAll(async () => {
	app = await App.start("e2e-a11y");
});
test.afterAll(() => app?.stop());

const found: string[] = [];
const look = async (screen: string) => {
	for (const theme of ["light", "dark"]) {
		await app.set({ theme });
		await app.page.waitForTimeout(350);
		const r = await new AxeBuilder({ page: app.page as never })
			.setLegacyMode()
			.withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa", "best-practice"])
			.analyze();
		for (const v of r.violations)
			found.push(
				...v.nodes.map(
					(n) => `${screen} ${theme}: ${v.id} ${n.target.join(" ")} ${(n.failureSummary ?? "").split("\n")[1] ?? ""}`,
				),
			);
	}
};

test("no accessibility rule is broken on any main screen", async () => {
	test.setTimeout(240_000);
	const { page } = app;
	await look("first run");
	await app.sample();
	await page.waitForTimeout(800);
	await look("editor");
	await page.getByTestId("step").first().waitFor({ timeout: 60_000 });
	await page.getByTestId("step").nth(1).click();
	await look("step");
	await page.keyboard.press("Escape");
	for (const t of ["pointer", "sound", "private"]) {
		await page.getByRole("tab", { name: t }).click();
		await look(t);
	}
	await page.getByTestId("zoom").first().focus();
	await look("zoom");
	await page.getByTestId("clip").first().focus();
	await look("clip");
	await page.keyboard.press("Escape");
	await page.keyboard.press("Control+e");
	await look("export");
	await page.getByRole("radio", { name: /Written guide/ }).click();
	await look("export guide");
	await page.keyboard.press("Escape");
	for (const t of ["General", "Recording", "Storage", "About"]) {
		await page.keyboard.press("Control+,");
		await page.getByRole("tab", { name: t, exact: true }).click();
		await look(`settings ${t}`);
		await page.keyboard.press("Escape");
		await page.waitForTimeout(250);
	}
	await page.keyboard.press("Control+k");
	await look("palette");
	await page.keyboard.press("Escape");
	await page.waitForTimeout(250);
	await page.keyboard.press("Control+l");
	await page.waitForTimeout(600);
	await look("library");
	expect([...new Set(found)]).toEqual([]);
});

test("a step can be found, renamed and chosen for a new take with the keyboard alone", async () => {
	const { page } = app;
	const active = () =>
		page.evaluate(() => document.activeElement?.getAttribute("aria-label") ?? document.activeElement?.textContent ?? "");
	const tabTo = async (want: RegExp) => {
		for (let i = 0; i < 80; i++) {
			if (want.test(await active())) return;
			await page.keyboard.press("Tab");
		}
		throw new Error(`Tab never reached ${want}`);
	};
	await page.evaluate("document.activeElement?.blur()");
	await tabTo(/^Open Sample/);
	await page.keyboard.press("Enter");
	await page.getByTestId("clip").first().waitFor();
	await tabTo(/^2 Fill in/);
	// Focus has to be visible.
	const ring = await page.evaluate(() => getComputedStyle(document.activeElement as Element).outlineStyle);
	expect(ring).not.toBe("none");
	await page.keyboard.press("Enter");
	// Enter goes into the settings of the step, Escape back to the timeline.
	await expect.poll(active).toBe("Step name");
	await page.keyboard.press("Escape");
	await expect.poll(active).toMatch(/^2 Fill in/);
	await page.keyboard.press("Enter");
	await expect.poll(active).toBe("Step name");
	await page.keyboard.press("Control+a");
	await page.keyboard.type("Describe the task");
	await expect(page.getByTestId("step").nth(1)).toContainText("Describe the task");
	await tabTo(/^Record this step$/);
	await page.keyboard.press("Enter");
	await expect(page.getByTestId("retake")).toContainText("Describe the task");
	await tabTo(/^Keep the old part$/);
	await page.keyboard.press("Enter");
	await page.getByTestId("clip").first().waitFor();
	// A dialog keeps focus inside and gives it back.
	await page.getByRole("button", { name: "Export", exact: true }).focus();
	await page.keyboard.press("Enter");
	await expect(page.getByRole("dialog")).toBeVisible();
	for (let i = 0; i < 25; i++) {
		await page.keyboard.press("Tab");
		expect(
			await page.evaluate(
				() =>
					!!document.activeElement?.closest('[role="dialog"]') ||
					document.activeElement === document.body ||
					!!document.activeElement?.hasAttribute("data-base-ui-focus-guard"),
			),
		).toBe(true);
	}
	await page.keyboard.press("Escape");
	await expect(page.getByRole("dialog")).toBeHidden();
	expect(await active()).toBe("Export");
});

test("high contrast and reduced motion are respected", async () => {
	const { page } = app;
	await page.emulateMedia({ forcedColors: "active", reducedMotion: "reduce" });
	await page.waitForTimeout(300);
	await page.screenshot({ path: ".fixtures/shots/43-high-contrast.png", scale: "css" });
	const slow = await page.evaluate(
		() =>
			[...document.querySelectorAll("*")].filter((e) => {
				const s = getComputedStyle(e);
				return [s.transitionDuration, s.animationDuration].some((d) => d.split(",").some((v) => Number.parseFloat(v) > 0.05));
			}).length,
	);
	await page.emulateMedia({ forcedColors: null, reducedMotion: null });
	expect(slow).toBe(0);
});
