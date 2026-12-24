// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { create } from "zustand";
import { player } from "./player";

type View = {
	/** Pixels per second. Zero means "fit to the window". */
	pps: number;
	width: number;
	scroller: HTMLElement | null;
	setWidth: (w: number) => void;
	setScroller: (e: HTMLElement | null) => void;
	/** Zoom while keeping `at` (output seconds) where it is on screen. */
	by: (factor: number, at?: number) => void;
	fit: () => void;
};

export const TAIL = 48;
export const scaleOf = (pps: number, width: number, duration: number) =>
	pps || Math.max(width - TAIL, 100) / Math.max(duration, 0.1);

export const useTimelineView = create<View>((set, get) => ({
	pps: 0,
	width: 800,
	scroller: null,
	setWidth: (width) => set({ width }),
	setScroller: (scroller) => set({ scroller }),
	by: (factor, at = player.time) => {
		const { pps, width, scroller } = get();
		const old = scaleOf(pps, width, player.duration);
		const least = scaleOf(0, width, player.duration);
		const next = Math.min(old * factor, 600);
		const x = at * old - (scroller?.scrollLeft ?? 0);
		set({ pps: next <= least ? 0 : next });
		requestAnimationFrame(() => {
			if (scroller) scroller.scrollLeft = at * Math.max(next, least) - x;
		});
	},
	fit: () => set({ pps: 0 }),
}));
