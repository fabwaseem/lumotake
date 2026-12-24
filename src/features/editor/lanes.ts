// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

// Canvas drawing for the picture and sound lanes. Only the visible part is painted.
import type { Timeline } from "@/lib/timeline";

export type Strip = { image: ImageBitmap; count: number; w: number; h: number };
export type Peaks = Uint8Array;

type Paint = { c: CanvasRenderingContext2D; width: number; height: number; left: number; pps: number; tl: Timeline };

function prepare(canvas: HTMLCanvasElement, width: number, height: number) {
	const k = window.devicePixelRatio;
	const [w, h] = [Math.round(width * k), Math.round(height * k)];
	if (canvas.width !== w || canvas.height !== h) {
		canvas.width = w;
		canvas.height = h;
		canvas.style.width = `${width}px`;
		canvas.style.height = `${height}px`;
	}
	const c = canvas.getContext("2d");
	c?.setTransform(k, 0, 0, k, 0, 0);
	c?.clearRect(0, 0, width, height);
	return c;
}

export function drawFilm(canvas: HTMLCanvasElement, p: Omit<Paint, "c">, strip: Strip | null, duration: number, fill: string) {
	const c = prepare(canvas, p.width, p.height);
	if (!c) return;
	for (const s of p.tl.segs) {
		const x0 = s.outStart * p.pps - p.left;
		const x1 = x0 + s.outLen * p.pps;
		if (x1 < 0 || x0 > p.width) continue;
		c.save();
		c.beginPath();
		c.roundRect(x0 + 0.5, 0, Math.max(x1 - x0 - 1, 1), p.height, 5);
		c.clip();
		c.fillStyle = fill;
		c.fillRect(x0, 0, x1 - x0, p.height);
		if (strip) {
			const tile = (p.height * strip.w) / strip.h;
			for (let x = x0 + Math.max(0, Math.floor(-x0 / tile)) * tile; x < Math.min(x1, p.width); x += tile) {
				const src = p.tl.srcAt((x + tile / 2 + p.left) / p.pps);
				const i = Math.min(strip.count - 1, Math.floor((src / duration) * strip.count));
				c.drawImage(strip.image, i * strip.w, 0, strip.w, strip.h, x, 0, tile, p.height);
			}
		}
		c.restore();
	}
}

export function drawWave(
	canvas: HTMLCanvasElement,
	p: Omit<Paint, "c">,
	peaks: Peaks | null,
	duration: number,
	gain: number,
	color: string,
	base: string,
) {
	const c = prepare(canvas, p.width, p.height);
	if (!c) return;
	const mid = p.height / 2;
	for (const s of p.tl.segs) {
		const x0 = s.outStart * p.pps - p.left;
		const x1 = x0 + s.outLen * p.pps;
		if (x1 < 0 || x0 > p.width) continue;
		c.fillStyle = base;
		c.beginPath();
		c.roundRect(x0 + 0.5, 0, Math.max(x1 - x0 - 1, 1), p.height, 4);
		c.fill();
		if (!peaks) continue;
		c.fillStyle = color;
		const per = peaks.length / duration;
		for (let x = Math.max(0, Math.ceil(x0) + 2); x < Math.min(x1 - 2, p.width); x += 2) {
			const a = Math.floor(p.tl.srcAt((x + p.left) / p.pps) * per);
			const b = Math.max(a + 1, Math.floor(p.tl.srcAt((x + 2 + p.left) / p.pps) * per));
			let top = 0;
			for (let i = a; i < b && i < peaks.length; i++) top = Math.max(top, peaks[i]);
			// A gentle curve keeps quiet speech visible.
			const h = Math.max(0.5, Math.min(1, Math.sqrt(top / 255) * Math.sqrt(gain)) * (mid - 3));
			c.fillRect(x, mid - h, 1.2, h * 2);
		}
	}
}
