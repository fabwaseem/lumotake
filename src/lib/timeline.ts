// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

// Source time to output time. Mirrors src-tauri/src/core/timeline.rs; both run fixtures/timeline.json.
import type { Clip } from "./types";

export type Seg = Clip & { outStart: number; outLen: number; ease: number };

const RAMP = 0.8;
const rampOut = (x: number, r: number, q: number) => (r <= 0 ? 0 : x + ((q - 1) * x * x) / (2 * r));
function rampSrc(o: number, r: number, q: number) {
	const a = (q - 1) / (2 * r);
	return Math.abs(a) < 1e-9 ? o : (Math.sqrt(Math.max(0, 1 + 4 * a * o)) - 1) / (2 * a);
}
const clamp = (v: number, lo: number, hi: number) => Math.min(Math.max(v, lo), hi);

function srcOffset(s: Seg, o: number) {
	const q = 1 / s.speed;
	const len = s.end - s.start;
	const x = clamp(o, 0, s.outLen);
	const edge = rampOut(s.ease, s.ease, q);
	if (x < edge) return rampSrc(x, s.ease, q);
	if (x > s.outLen - edge) return len - rampSrc(s.outLen - x, s.ease, q);
	return s.ease + (x - edge) / q;
}

function outOffset(s: Seg, v: number) {
	const q = 1 / s.speed;
	const len = s.end - s.start;
	const x = clamp(v, 0, len);
	if (x < s.ease) return rampOut(x, s.ease, q);
	if (x > len - s.ease) return s.outLen - rampOut(len - x, s.ease, q);
	return rampOut(s.ease, s.ease, q) + (x - s.ease) * q;
}

export class Timeline {
	readonly segs: Seg[];
	readonly duration: number;

	constructor(clips: Clip[]) {
		let out = 0;
		this.segs = clips.map((c) => {
			const len = Math.max(0, c.end - c.start);
			const q = 1 / c.speed;
			const ease = c.ramp && Math.abs(c.speed - 1) > 1e-6 ? Math.min(RAMP, len * 0.3) : 0;
			const outLen = 2 * rampOut(ease, ease, q) + (len - 2 * ease) * q;
			const s = { ...c, outStart: out, outLen, ease };
			out += outLen;
			return s;
		});
		this.duration = out;
	}

	segAt(out: number): Seg | undefined {
		return this.segs.find((s) => out < s.outStart + s.outLen) ?? this.segs[this.segs.length - 1];
	}

	srcAt(out: number): number {
		const s = this.segAt(out);
		return s ? s.start + srcOffset(s, out - s.outStart) : 0;
	}

	outAt(src: number): number {
		for (const s of this.segs) {
			if (src < s.start) return s.outStart;
			if (src <= s.end) return s.outStart + outOffset(s, src - s.start);
		}
		return this.duration;
	}

	keeps(src: number): boolean {
		return this.segs.some((s) => src >= s.start && src <= s.end);
	}
}
