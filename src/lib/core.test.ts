// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { describe, expect, it } from "vitest";
import cases from "../../fixtures/timeline.json";
import { addZoom, placeZoom, removeRange, splitAt, trimClip } from "./edit";
import { rulerStep, timecode } from "./time";
import { Timeline } from "./timeline";
import type { Edit } from "./types";

const edit = (over: Partial<Edit> = {}): Edit =>
	({ clips: [{ id: "a", start: 0, end: 10, speed: 1, ramp: false }], zooms: [], style: {}, audio: {}, ...over }) as Edit;

describe("timeline", () => {
	it("matches the Rust timeline on the shared fixture", () => {
		for (const c of cases) {
			const t = new Timeline(c.clips);
			expect(t.duration).toBeCloseTo(c.duration, 6);
			for (const [o, s] of c.points as [number, number][]) {
				expect(t.srcAt(o)).toBeCloseTo(s, 6);
				expect(t.outAt(s)).toBeCloseTo(o, 5);
			}
		}
	});
});

describe("editing", () => {
	it("splits without changing the video", () => {
		const e = splitAt(edit(), 4);
		expect(e.clips.map((c) => [c.start, c.end])).toEqual([
			[0, 4],
			[4, 10],
		]);
		expect(new Timeline(e.clips).duration).toBeCloseTo(10);
		expect(splitAt(e, 4.02)).toBe(e);
	});

	it("removes a range across clips and speeds", () => {
		const e = edit({
			clips: [
				{ id: "a", start: 0, end: 4, speed: 1, ramp: false },
				{ id: "b", start: 4, end: 12, speed: 2, ramp: false },
			],
		});
		const r = removeRange(e, 3, 6);
		expect(r.clips.map((c) => [c.start, c.end].map((v) => Math.round(v * 1000) / 1000))).toEqual([
			[0, 3],
			[8, 12],
		]);
		expect(removeRange(e, 0, 99)).toBe(e);
	});

	it("trims back into removed material but not into a neighbour", () => {
		const e = removeRange(edit(), 4, 6);
		const second = e.clips[1];
		expect(trimClip(e, second.id, "start", 1, 10).clips[1].start).toBe(4);
		expect(trimClip(e, second.id, "start", 5, 10).clips[1].start).toBe(5);
		expect(trimClip(e, second.id, "end", 0, 10).clips[1].end).toBeGreaterThan(second.start);
	});

	it("never overlaps zooms", () => {
		const a = addZoom(edit(), 2, 10);
		if (!a) throw new Error("no zoom");
		const b = addZoom(a.edit, 6, 10);
		if (!b) throw new Error("no zoom");
		expect(addZoom(b.edit, 3, 10)).toBeNull();
		const moved = placeZoom(b.edit, a.id, 5, 8, 10);
		expect(moved.zooms[0].end).toBeLessThanOrEqual(moved.zooms[1].start + 1e-9);
		expect(moved.zooms[0].end - moved.zooms[0].start).toBeCloseTo(3);
		const wide = placeZoom(b.edit, a.id, 2, 9, 10);
		expect(wide.zooms[0].end).toBeCloseTo(6);
	});
});

describe("time", () => {
	it("formats without rounding surprises", () => {
		expect(timecode(59.999)).toBe("01:00.00");
		expect(timecode(3725.5)).toBe("1:02:05.50");
		expect(timecode(Number.NaN)).toBe("00:00.00");
		expect(timecode(65, "short")).toBe("1:05");
	});
	it("picks ruler steps that fit", () => {
		for (const px of [0.5, 4, 40, 400]) expect(rulerStep(px) * px).toBeGreaterThanOrEqual(72);
	});
});
