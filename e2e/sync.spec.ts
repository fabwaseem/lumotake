// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

// Records the generated window and its beeps, exports, and measures picture against sound in the finished file.
import { execFileSync } from "node:child_process";
import { resolve } from "node:path";
import { expect, test } from "@playwright/test";
import { App } from "./app";

// The stage beeps on whole seconds. In core/demo.rs its dialog dims the window over 0.2 s from 2.2 and
// clears over 0.15 s from 7.8, so these are the half-way moments of its 16 second loop.
const OPEN = 2.3;
const CLOSE = 7.875;

test("picture and sound line up in an exported recording", async () => {
	test.setTimeout(100_000);
	const app = await App.start("sync");
	const { page } = app;
	try {
		await app.set({ countdown: 0, autoZoom: false });
		await page.getByRole("button", { name: "Window", exact: true }).click();
		await page.getByRole("button", { name: /^Lumotake test stage/ }).click();
		await page.getByTestId("record").click();
		const hud = await app.hud();
		await hud.getByTestId("elapsed").waitFor();
		await hud.waitForTimeout(12_000);
		await hud.getByRole("button", { name: "Stop" }).click();
		await page.getByTestId("clip").waitFor({ timeout: 20_000 });
		const to = resolve(app.data, "sync.mp4");
		await app.answer(to);
		await page.keyboard.press("Control+e");
		await page.getByRole("radio", { name: /^Smooth/ }).click();
		await page.getByRole("button", { name: "Export..." }).click();
		await expect(page.getByRole("button", { name: "Show in folder" })).toBeVisible({ timeout: 45_000 });

		const raw = execFileSync("ffmpeg", ["-v", "error", "-i", to, "-ac", "1", "-ar", "8000", "-f", "f32le", "-"], {
			maxBuffer: 1e8,
		});
		const pcm = new Float32Array(raw.buffer.slice(raw.byteOffset, raw.byteOffset + raw.length));
		const beeps: number[] = [];
		let quiet = 0;
		pcm.forEach((v, i) => {
			if (Math.abs(v) < 0.1) quiet++;
			else {
				if (quiet > 2400) beeps.push(i / 8000);
				quiet = 0;
			}
		});
		// A plain patch of the stage's side bar, away from the pointer and the dialog.
		const crop = "crop=iw*0.06:ih*0.15:iw*0.11:ih*0.6,scale=8:8";
		const grey = execFileSync("ffmpeg", ["-v", "error", "-i", to, "-vf", crop, "-pix_fmt", "gray", "-f", "rawvideo", "-"], {
			maxBuffer: 1e8,
		});
		const light: number[] = [];
		for (let i = 0; i + 64 <= grey.length; i += 64) light.push(grey.subarray(i, i + 64).reduce((a, b) => a + b, 0) / 64);
		const half = (Math.min(...light) + Math.max(...light)) / 2;
		const offs: number[] = [];
		for (let i = 1; i < light.length; i++) {
			if (light[i] > half === light[i - 1] > half) continue;
			const at = (i - 1 + (half - light[i - 1]) / (light[i] - light[i - 1])) / 60;
			const beep = beeps.filter((b) => b <= at).at(-1);
			if (beep !== undefined) offs.push((at - beep - ((light[i] < half ? OPEN : CLOSE) % 1)) * 1000);
		}
		console.log("beeps", beeps.length, "picture minus sound, ms:", offs.map((o) => o.toFixed(0)).join(", "));
		expect(beeps.length).toBeGreaterThan(9);
		expect(offs.length).toBeGreaterThan(0);
		// Most of what is left is the stage itself, which needs about 40 ms to draw each step of the fade. The proof example
		// in src-tauri/examples measures the recorder alone with a marker that is drawn at once.
		for (const o of offs) expect(Math.abs(o)).toBeLessThan(100);
	} finally {
		await app.stop();
	}
});
