// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { create } from "zustand";
import { useApp } from "@/lib/app";
import { ipc } from "@/lib/ipc";
import { Timeline } from "@/lib/timeline";
import type { Derived, Edit, Opened, Project, Style } from "@/lib/types";
import type { Strip } from "./lanes";
import { player } from "./player";

export type Selection = { kind: "clip" | "zoom" | "step"; id: string } | null;
/** A look through the whole recording that takes a while. */
export type Job = { kind: "tidy" | "private" | "steps"; part: number } | null;
export type Range = { from: number; to: number } | null;

type Editor = {
	project: Project | null;
	clicks: number[];
	keys: [number, string][];
	typing: [number, number][];
	edit: Edit | null;
	derived: Derived | null;
	tl: Timeline;
	past: Edit[];
	future: Edit[];
	selection: Selection;
	range: Range;
	job: Job;
	/** True while the next drag on the picture draws a cover. */
	drawing: boolean;
	/** Open tab of the inspector. */
	tab: string;
	saved: boolean;
	strip: Strip | null;
	open: (o: Opened) => void;
	close: () => void;
	/** `key` groups a run of small changes, such as one slider drag, into one undo step. */
	change: (e: Edit, key?: string) => void;
	/** Steps the app found by itself. They were never absent, as far as undo knows. */
	found: (steps: Edit["steps"]) => void;
	style: (p: Partial<Style>, key?: string) => void;
	undo: () => void;
	redo: () => void;
	select: (s: Selection) => void;
	setRange: (r: Range) => void;
	rename: (name: string) => void;
};

let lastKey = "";
let lastAt = 0;
let sending = false;
let waiting: { edit: Edit; sound: boolean } | null = null;

export const useEditor = create<Editor>((set, get) => {
	// Only the newest edit is worth sending, so a fast drag never builds a queue.
	const push = async () => {
		const p = get().project;
		if (sending || !waiting || !p) return;
		sending = true;
		const { edit, sound } = waiting;
		waiting = null;
		try {
			const derived = await ipc.updateEdit(p.id, edit);
			if (get().project?.id === p.id) {
				set({ derived });
				player.changed(derived.duration, sound);
			}
		} catch (e) {
			useApp.getState().fail(e);
		} finally {
			sending = false;
		}
		if (waiting) void push();
		else set({ saved: true });
	};
	const show = (edit: Edit, rest: Partial<Editor>) => {
		const old = get().edit;
		const sound = !!old && (old.clips !== edit.clips || old.audio !== edit.audio || !!waiting?.sound);
		const tl = old?.clips === edit.clips ? get().tl : new Timeline(edit.clips);
		const s = get().selection;
		const alive = s && { clip: edit.clips, zoom: edit.zooms, step: edit.steps }[s.kind].some((x) => x.id === s.id);
		set({ edit, tl, saved: false, selection: alive ? s : null, ...rest });
		waiting = { edit, sound };
		void push();
	};
	return {
		project: null,
		clicks: [],
		keys: [],
		typing: [],
		edit: null,
		derived: null,
		tl: new Timeline([]),
		past: [],
		future: [],
		selection: null,
		range: null,
		job: null,
		drawing: false,
		tab: "frame",
		saved: true,
		strip: null,
		open: ({ project, clicks, keys, typing, derived }) => {
			waiting = null;
			lastKey = "";
			const edit = project.edit;
			set({
				...{ project, clicks, keys, typing, derived, edit, tl: new Timeline(edit.clips) },
				...{ past: [], future: [], selection: null, range: null, saved: true, strip: null, job: null, drawing: false },
			});
			player.open(project.id, derived.duration, useApp.getState().fail);
		},
		close: () => {
			player.close();
			set({ project: null, edit: null, derived: null, past: [], future: [], selection: null, range: null });
		},
		change: (edit, key = "") => {
			const old = get().edit;
			if (!old || old === edit) return;
			const now = performance.now();
			const same = key !== "" && key === lastKey && now - lastAt < 900;
			lastKey = key;
			lastAt = now;
			show(edit, { past: same ? get().past : [...get().past.slice(-199), old], future: [] });
		},
		style: (p, key) => {
			const e = get().edit;
			if (e) get().change({ ...e, style: { ...e.style, ...p } }, key);
		},
		found: (steps) => {
			const { edit, past } = get();
			if (edit) show({ ...edit, steps }, { past: past.map((e) => ({ ...e, steps })) });
		},
		undo: () => {
			const { past, future, edit } = get();
			const prev = past[past.length - 1];
			if (!prev || !edit) return;
			lastKey = "";
			show(prev, { past: past.slice(0, -1), future: [edit, ...future] });
		},
		redo: () => {
			const { past, future, edit } = get();
			const [next, ...rest] = future;
			if (!next || !edit) return;
			lastKey = "";
			show(next, { past: [...past, edit], future: rest });
		},
		select: (selection) => set({ selection }),
		setRange: (range) => set({ range }),
		rename: (name) => {
			const p = get().project;
			if (p) set({ project: { ...p, name } });
		},
	};
});
