// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

// The preview must be the export: the same moment, compared pixel by pixel after decoding the finished file.
import { execFileSync } from "node:child_process";
import { resolve } from "node:path";
import { expect, test } from "@playwright/test";
import { App } from "./app";

const [W, H] = [1920, 1080];

/** Peak signal to noise in dB, over RGB. Above about 35 the eye sees no difference. */
function psnr(a: Uint8Array, b: Uint8Array) {
	let sum = 0;
	for (let i = 0; i < a.length; i++) sum += (a[i] - b[i]) ** 2;
	return 10 * Math.log10(255 ** 2 / Math.max(sum / a.length, 1e-6));
}

test("the preview and the exported file show the same picture at the same moment", async () => {
	test.setTimeout(100_000);
	const app = await App.start("parity");
	const { page } = app;
	try {
		await app.sample();
		await page.evaluate(`lumotake.player.resize(${W}, ${H})`);
		const to = resolve(app.data, "parity.mp4");
		await app.answer(to);
		await page.keyboard.press("Control+e");
		await page.getByRole("radio", { name: /^Smooth/ }).click();
		await page.getByRole("button", { name: "Best" }).click();
		await page.getByRole("button", { name: "Export..." }).click();
		await expect(page.getByRole("button", { name: "Show in folder" })).toBeVisible({ timeout: 45_000 });
		await page.keyboard.press("Escape");

		// At rest, moving in, pointer travelling, typing, moving closer, moving out, with a badge.
		const lines: string[] = [];
		for (const n of [30, 100, 115, 190, 300, 570, 690, 745]) {
			await page.evaluate((t) => {
				const p = (window as never as { lumotake: { player: { stats: { frames: number }; seek: (t: number) => void } } }).lumotake
					.player;
				const was = p.stats.frames;
				p.seek(t);
				return new Promise<void>((ok) => {
					const wait = () => (p.stats.frames > was ? ok() : setTimeout(wait, 10));
					wait();
				});
			}, n / 60);
			const b64 = (await page.evaluate(() => {
				const c = document.querySelector<HTMLCanvasElement>("[data-testid=monitor]");
				const px = c?.getContext("2d")?.getImageData(0, 0, c.width, c.height).data ?? new Uint8ClampedArray();
				let s = "";
				for (let i = 0; i < px.length; i += 4) s += String.fromCharCode(px[i], px[i + 1], px[i + 2]);
				return btoa(s);
			})) as string;
			const seen = new Uint8Array(Buffer.from(b64, "base64"));
			expect(seen.length).toBe(W * H * 3);
			const pick = `select='between(n,${n - 1},${n + 1})',scale=in_color_matrix=bt709:in_range=tv:out_range=pc:flags=accurate_rnd+full_chroma_int`;
			const out = execFileSync(
				"ffmpeg",
				["-v", "error", "-i", to, "-vf", pick, "-fps_mode", "passthrough", "-pix_fmt", "rgb24", "-f", "rawvideo", "-"],
				{ maxBuffer: 1e8 },
			);
			const [before, same, after] = [0, 1, 2].map((k) => psnr(seen, out.subarray(k * seen.length, (k + 1) * seen.length)));
			lines.push(`frame ${n}: same ${same.toFixed(1)} dB, one earlier ${before.toFixed(1)}, one later ${after.toFixed(1)}`);
			expect.soft(same, `frame ${n}`).toBeGreaterThan(35);
			// In a moving picture a neighbour would match better if the export were a frame off.
			expect.soft(same, `frame ${n} timing`).toBeGreaterThan(Math.max(before, after) - 0.3);
		}
		console.log(lines.join("\n"));

		// How evenly playback reaches the screen.
		await page.evaluate("lumotake.useEditor.getState() && lumotake.player.resize(1282, 722)");
		const gaps = (await page.evaluate(async () => {
			const p = (window as never as { lumotake: { player: { seek: (t: number) => void; play: () => void; pause: () => void } } })
				.lumotake.player;
			const proto = CanvasRenderingContext2D.prototype;
			const put = proto.putImageData;
			const at: number[] = [];
			proto.putImageData = function (this: CanvasRenderingContext2D, ...a: unknown[]) {
				at.push(performance.now());
				return (put as (...a: unknown[]) => void).apply(this, a);
			} as typeof put;
			p.seek(0);
			p.play();
			await new Promise((r) => setTimeout(r, 6000));
			p.pause();
			proto.putImageData = put;
			return at
				.slice(10)
				.map((t, i, l) => (i ? t - l[i - 1] : 0))
				.slice(1);
		})) as number[];
		const s = [...gaps].sort((a, b) => a - b);
		const q = (k: number) => s[Math.floor(k * (s.length - 1))].toFixed(1);
		console.log(
			`playback: ${(gaps.length / 6).toFixed(0)} pictures a second, gap median ${q(0.5)}, 95% ${q(0.95)}, worst ${q(1)} ms`,
		);
	} finally {
		await app.stop();
	}
});
