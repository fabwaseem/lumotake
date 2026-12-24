// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { existsSync, readdirSync } from "node:fs";
import { resolve } from "node:path";
import { expect, test } from "@playwright/test";
import { App } from "./app";

test.describe.configure({ mode: "serial" });
let app: App;
test.beforeAll(async () => {
	app = await App.start("e2e-shell");
});
test.afterAll(() => app?.stop());

const theme = () => app.page.evaluate(() => document.documentElement.dataset.theme);

test("first run explains itself and a sample can be made, copied, deleted and brought back", async () => {
	const { page } = app;
	await expect(page.getByRole("heading", { name: /Record a demo once/ })).toBeVisible();
	await app.sample();
	await page.keyboard.press("Control+l");
	const cards = page.getByTestId("project");
	await expect(cards).toHaveCount(1);
	await cards.first().hover();
	await page.getByRole("button", { name: /^More for/ }).click();
	await page.getByRole("menuitem", { name: "Duplicate" }).click();
	await expect(cards).toHaveCount(2);

	await cards.first().focus();
	await page.keyboard.press("F2");
	await page
		.getByLabel("Name")
		.fill("A very long recording name that keeps going well past the width of any card in the library view");
	await page.keyboard.press("Enter");
	await expect(page.getByText(/^A very long recording name/)).toBeVisible();

	await cards.first().focus();
	await page.keyboard.press("Delete");
	await expect(cards).toHaveCount(1);
	await page.getByRole("button", { name: "Undo", exact: true }).click();
	await expect(cards).toHaveCount(2);

	await cards.first().focus();
	await page.keyboard.press("Delete");
	await page.getByRole("button", { name: "Deleted (1)" }).click();
	await page.getByRole("button", { name: "Delete for good..." }).click();
	await page.getByRole("button", { name: "Delete for good", exact: true }).click();
	await expect(page.getByRole("heading", { name: "Recordings", exact: true })).toBeVisible();
	await expect(cards).toHaveCount(1);
});

test("the command palette and shortcut list work from the keyboard", async () => {
	const { page } = app;
	await page.keyboard.press("Control+k");
	await page.keyboard.type("dark theme");
	await page.keyboard.press("Enter");
	await expect.poll(theme).toBe("dark");
	await page.keyboard.press("Control+k");
	await page.keyboard.type("light theme");
	await page.keyboard.press("Enter");
	await expect.poll(theme).toBe("light");
	await page.keyboard.press("F1");
	await expect(page.getByRole("dialog", { name: "Keyboard shortcuts" })).toBeVisible();
	await page.keyboard.press("Escape");
	await expect(page.getByRole("dialog")).toHaveCount(0);
});

test("settings: shortcut capture and exporting all data", async () => {
	const { page } = app;
	await page.keyboard.press("Control+,");
	await page.getByRole("tab", { name: "Recording" }).click();
	const field = page.getByRole("button", { name: /^Start and stop shortcut/ });
	await field.click();
	await page.keyboard.press("a");
	await expect(field).toHaveText("Add Ctrl or Alt");
	await page.keyboard.press("Control+Alt+Shift+F11");
	await expect(field).toHaveText("Ctrl+Alt+Shift+F11");

	await page.getByRole("tab", { name: "Storage" }).click();
	await app.answer(app.data);
	await page.getByRole("button", { name: "Export all data..." }).click();
	await expect(page.getByText(/^Everything was copied to/)).toBeVisible({ timeout: 20_000 });
	const copy = readdirSync(app.data).find((n) => n.startsWith("Lumotake export"));
	expect(copy && existsSync(resolve(app.data, copy, "settings.json"))).toBeTruthy();
	expect(copy && readdirSync(resolve(app.data, copy, "projects")).length).toBeGreaterThan(0);

	await app.answer(resolve(app.data, "logs"));
	await page.getByRole("button", { name: "Move..." }).click();
	await expect(page.getByText(/^The library is now in/)).toBeVisible({ timeout: 20_000 });
	expect(existsSync(resolve(app.data, "logs", "Lumotake"))).toBe(true);
	await page.keyboard.press("Escape");
	await expect(page.getByTestId("project")).toHaveCount(1);
	await page.getByTestId("project").first().click();
	await expect(page.getByTestId("clip")).toBeVisible();
});

test("the window remembers its settings after a restart", async () => {
	await app.set({ theme: "dark", timelineHeight: 360 });
	await app.page.waitForTimeout(500);
	await app.stop();
	app = await App.start("e2e-shell", true);
	await expect.poll(theme).toBe("dark");
	await app.page.getByTestId("project").first().click();
	await expect(app.page.getByRole("separator", { name: "Timeline height" })).toHaveAttribute("aria-valuenow", "360");
});
