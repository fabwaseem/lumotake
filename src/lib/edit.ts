// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

// Pure edit operations. Each takes an edit and returns a new one, or the same one when nothing changes.
import { Timeline } from "./timeline";
import type { Clip, Cover, Edit, Spot, Step, Zoom } from "./types";

/** Shortest piece worth keeping, in seconds of source time. */
export const MIN_CLIP = 0.1;
export const MIN_ZOOM = 0.4;
export const SPEEDS = [0.5, 0.75, 1, 1.25, 1.5, 2, 3, 4, 8, 16];

let n = 0;
export const newId = (prefix: string) => `${prefix}${Date.now().toString(36)}${(n++).toString(36)}`;

export function splitAt(e: Edit, out: number): Edit {
	const t = new Timeline(e.clips);
	const s = t.segAt(out);
	if (!s) return e;
	const src = t.srcAt(out);
	if (src - s.start < MIN_CLIP || s.end - src < MIN_CLIP) return e;
	return {
		...e,
		clips: e.clips.flatMap((c) =>
			c.id === s.id
				? [
						{ ...c, end: src },
						{ ...c, id: newId("c"), start: src },
					]
				: [c],
		),
	};
}

/** Cut everything between two output times. Refuses to remove the whole video. */
export function removeRange(e: Edit, from: number, to: number): Edit {
	const t = new Timeline(e.clips);
	const a = t.srcAt(Math.min(from, to));
	const b = t.srcAt(Math.max(from, to) - 1e-6);
	if (b - a < 0.01) return e;
	const clips = e.clips.flatMap((c): Clip[] => {
		if (c.end <= a || c.start >= b) return [c];
		const parts: Clip[] = [];
		if (a - c.start >= MIN_CLIP) parts.push({ ...c, end: a });
		if (c.end - b >= MIN_CLIP) parts.push({ ...c, id: parts.length ? newId("c") : c.id, start: b });
		return parts;
	});
	return clips.length ? { ...e, clips } : e;
}

export function removeClip(e: Edit, id: string): Edit {
	return e.clips.length > 1 ? { ...e, clips: e.clips.filter((c) => c.id !== id) } : e;
}

/** Move one end of a clip. It can grow back into removed material but not into its neighbours. */
export function trimClip(e: Edit, id: string, edge: "start" | "end", src: number, duration: number): Edit {
	const i = e.clips.findIndex((c) => c.id === id);
	const c = e.clips[i];
	if (!c) return e;
	const lo = e.clips[i - 1]?.end ?? 0;
	const hi = e.clips[i + 1]?.start ?? duration;
	const next =
		edge === "start"
			? { ...c, start: Math.min(Math.max(src, lo), c.end - MIN_CLIP) }
			: { ...c, end: Math.max(Math.min(src, hi), c.start + MIN_CLIP) };
	return { ...e, clips: e.clips.with(i, next) };
}

export function setClip(e: Edit, id: string, patch: Partial<Clip>): Edit {
	return { ...e, clips: e.clips.map((c) => (c.id === id ? { ...c, ...patch } : c)) };
}

/** New results replace old ones. Covers drawn by hand and switched-off covers of the same place stay as they were. */
export function setFound(e: Edit, found: Cover[], duration: number): Edit {
	const old = e.covers.filter((c) => c.kind !== "drawn");
	const near = (a: Cover, b: Cover) =>
		a.kind === b.kind && a.hint === b.hint && Math.abs(a.start - b.start) < 0.5 && Math.abs(a.path[0].y - b.path[0].y) < 0.03;
	const next = found.map((c) => ({ ...c, id: newId("p"), on: old.find((o) => near(o, c))?.on ?? true }));
	return { ...e, checked: duration, covers: [...next, ...e.covers.filter((c) => c.kind === "drawn")] };
}

/** A cover drawn by hand hides one place for the whole recording until its ends are moved. */
export function drawCover(e: Edit, at: Omit<Spot, "t">, duration: number): { edit: Edit; id: string } {
	const c: Cover = { id: newId("h"), kind: "drawn", hint: "", start: 0, end: duration, path: [{ t: 0, ...at }], on: true };
	return { edit: { ...e, covers: [...e.covers, c] }, id: c.id };
}

export function setCover(e: Edit, id: string, patch: Partial<Cover>): Edit {
	return { ...e, covers: e.covers.map((c) => (c.id === id ? { ...c, ...patch } : c)) };
}

export const removeCover = (e: Edit, id: string): Edit => ({ ...e, covers: e.covers.filter((c) => c.id !== id) });

export type Shown = { step: Step; n: number; from: number; to: number };

/** Steps still in the video, with their output times. Mirrors `shown` in core/steps.rs. */
export function shownSteps(steps: Step[], t: Timeline): Shown[] {
	const out: Shown[] = [];
	steps.forEach((step, i) => {
		const from = t.outAt(step.at);
		const next = steps[i + 1];
		const to = next ? t.outAt(next.at) : t.duration;
		if (to - from > 0.05) out.push({ step, n: out.length + 1, from, to });
	});
	return out;
}

/** Begin a new step at an output time. */
export function addStep(e: Edit, out: number): { edit: Edit; id: string } | null {
	const at = new Timeline(e.clips).srcAt(out);
	if (e.steps.some((s) => Math.abs(s.at - at) < 0.3)) return null;
	const s: Step = { id: newId("s"), at: e.steps.length ? at : 0, shot: at, title: "New step", note: "" };
	return { edit: { ...e, steps: [...e.steps, s].sort((a, b) => a.at - b.at) }, id: s.id };
}

export function setStep(e: Edit, id: string, patch: Partial<Step>): Edit {
	return { ...e, steps: e.steps.map((s) => (s.id === id ? { ...s, ...patch } : s)) };
}

/** Move the beginning of a step, between its neighbours. */
export function moveStep(e: Edit, id: string, at: number): Edit {
	const i = e.steps.findIndex((s) => s.id === id);
	if (i < 1) return e;
	const lo = e.steps[i - 1].at + 0.2;
	const hi = (e.steps[i + 1]?.at ?? Number.POSITIVE_INFINITY) - 0.2;
	return setStep(e, id, { at: Math.max(lo, Math.min(at, hi)) });
}

/** The time of a removed step joins the one before it, so the first step passes on its beginning. */
export function removeStep(e: Edit, id: string): Edit {
	const first = e.steps[0]?.id === id;
	const steps = e.steps.filter((s) => s.id !== id);
	return { ...e, steps: first ? steps.map((s, i) => (i ? s : { ...s, at: 0 })) : steps };
}

const sorted = (z: Zoom[]) => [...z].sort((a, b) => a.start - b.start);

/** Add a zoom at an output time, fitted into the free space there. */
export function addZoom(e: Edit, out: number, duration: number): { edit: Edit; id: string } | null {
	const t = new Timeline(e.clips);
	const at = t.srcAt(out);
	const zs = sorted(e.zooms);
	if (zs.some((z) => at >= z.start && at < z.end)) return null;
	const lo = Math.max(0, ...zs.filter((z) => z.end <= at).map((z) => z.end));
	const hi = Math.min(duration, ...zs.filter((z) => z.start > at).map((z) => z.start));
	const end = Math.min(hi, at + 3);
	const start = Math.max(lo, Math.min(at, end - 3));
	if (end - start < MIN_ZOOM) return null;
	const z: Zoom = {
		id: newId("z"),
		start,
		end,
		scale: 2,
		mode: "follow",
		x: 0.5,
		y: 0.5,
		hold: false,
		easeIn: 0.8,
		easeOut: 0.8,
		auto: false,
	};
	return { edit: { ...e, zooms: sorted([...zs, z]) }, id: z.id };
}

/** Move or resize a zoom in source time, kept clear of its neighbours. */
export function placeZoom(e: Edit, id: string, start: number, end: number, duration: number): Edit {
	const zs = sorted(e.zooms);
	const i = zs.findIndex((z) => z.id === id);
	const z = zs[i];
	if (!z) return e;
	const lo = zs[i - 1]?.end ?? 0;
	const hi = zs[i + 1]?.start ?? duration;
	const moving = Math.abs(end - start - (z.end - z.start)) < 1e-6;
	let a = start;
	let b = end;
	if (moving) {
		const len = z.end - z.start;
		a = Math.min(Math.max(start, lo), hi - len);
		b = a + len;
	} else {
		a = Math.min(Math.max(start, lo), (start === z.start ? hi : z.end) - MIN_ZOOM);
		b = Math.max(Math.min(end, hi), a + MIN_ZOOM);
	}
	return { ...e, zooms: zs.with(i, { ...z, start: a, end: b, auto: false }) };
}

export function setZoom(e: Edit, id: string, patch: Partial<Zoom>): Edit {
	return { ...e, zooms: e.zooms.map((z) => (z.id === id ? { ...z, ...patch, auto: false } : z)) };
}

export const removeZoom = (e: Edit, id: string): Edit => ({ ...e, zooms: e.zooms.filter((z) => z.id !== id) });
