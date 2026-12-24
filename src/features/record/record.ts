// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { create } from "zustand";
import { player } from "@/features/editor/player";
import { useEditor } from "@/features/editor/store";
import { editorClosed } from "@/features/editor/turn";
import { useApp } from "@/lib/app";
import { ipc, message } from "@/lib/ipc";
import type { Pick, RecordPrefs } from "@/lib/types";

type Region = Extract<Pick, { kind: "region" }>;
/** The part of a project that the next recording replaces, in the recording's own time. */
export type Retake = {
	id: string;
	name: string;
	from: number;
	to: number;
	at: number;
	length: number;
	/** There is a voice or a camera that could stay. */
	voice: boolean;
	/** Replace only the picture and fit it to the old voice. */
	keep: boolean;
	/** Name of the step being done again. */
	step: string | null;
};
type Console = {
	display: string | null;
	window: string | null;
	region: Region | null;
	starting: boolean;
	retake: Retake | null;
	/** The project whose last retake can still be undone. */
	replaced: string | null;
	/** Why the last start failed, shown next to the button. */
	problem: string | null;
	set: (p: Partial<Console>) => void;
};

export const useConsole = create<Console>((set) => ({
	display: null,
	window: null,
	region: null,
	starting: false,
	retake: null,
	replaced: null,
	problem: null,
	set: (p) => set(p),
}));

export function setPrefs(p: Partial<RecordPrefs>) {
	const { boot, saveSettings } = useApp.getState();
	if (boot) saveSettings({ record: { ...boot.settings.record, ...p } });
	useConsole.getState().set({ problem: null });
}

/** Go to the recording console to do one part again, with the same window chosen when it is open. */
export async function beginRetake(r: Retake, source: string) {
	useConsole.getState().set({ retake: r, problem: null });
	useApp.getState().set({ view: { name: "library" } });
	const { windows } = await ipc.sources().catch(() => ({ windows: [] }));
	const same = windows.find((w) => w.title === source);
	if (!same) return;
	useConsole.getState().set({ window: same.id });
	setPrefs({ mode: "window" });
}

/** Put the finished take in its place and show the result. */
export async function finishRetake(r: Retake, take: string) {
	const app = useApp.getState();
	useConsole.getState().set({ retake: null });
	let kept = false;
	try {
		kept = await ipc.replacePart(r.id, take, r.from, r.to, r.keep);
	} catch (e) {
		// Nothing is lost: the new take opens as a recording of its own.
		app.set({ view: { name: "editor", id: take } });
		return app.fail(e);
	}
	useConsole.getState().set({ replaced: r.id });
	app.set({ view: { name: "editor", id: r.id } });
	app.toast({
		text: kept
			? "The new picture is in place, under the voice you already had."
			: r.keep
				? "The new take is in place, but its length did not fit the old voice, so this part is silent now. Undo brings the old part back."
				: "The new take is in place.",
		action: {
			label: "Undo",
			run: () => void undoRetake(),
		},
	});
}

export async function undoRetake() {
	const id = useConsole.getState().replaced;
	const app = useApp.getState();
	if (!id)
		return app.toast({
			text: "A new take can only be undone while its project stays open. The old part is still behind the cut.",
		});
	// Going back further would silently drop what was edited since.
	if (useEditor.getState().past.length) return app.toast({ text: "Undo your later changes first, with Ctrl+Z." });
	useConsole.getState().set({ replaced: null });
	app.set({ view: { name: "library" } });
	try {
		await editorClosed();
		await ipc.undoReplace(id);
		app.toast({ text: "The old part is back. The new take is in your library." });
	} catch (e) {
		app.fail(e);
	}
	app.set({ view: { name: "editor", id } });
}

export async function startRecording() {
	const { boot, recording, set } = useApp.getState();
	const c = useConsole.getState();
	if (!boot || recording || c.starting) return;
	c.set({ starting: true, problem: null });
	player.pause();
	try {
		const { mode, ...rest } = boot.settings.record;
		const { displays, windows } = await ipc.sources();
		let pick: Pick | null = null;
		// The library shows the date, so the name only says what was recorded.
		let name = "Screen recording";
		if (mode === "region") {
			pick = c.region;
			name = "Area recording";
		} else if (mode === "window") {
			const w = windows.find((w) => w.id === c.window);
			if (w) {
				pick = { kind: "window", id: w.id };
				name = w.title.slice(0, 80);
			}
		} else {
			const d = displays.find((d) => d.id === c.display) ?? displays.find((d) => d.primary) ?? displays[0];
			if (d) pick = { kind: "display", id: d.id };
		}
		if (!pick) {
			throw { message: mode === "region" ? "Draw the area to record first." : "Choose a window to record first." };
		}
		// The old voice and camera stay, so nothing is recorded from the microphone or the camera now.
		const quiet = c.retake?.keep ? { mic: false, camera: false, system: "off" as const } : {};
		await ipc.startRecording({ ...rest, ...quiet, pick }, name);
		set({ recording: true });
	} catch (e) {
		c.set({ problem: message(e) });
		set({ view: { name: "library" } });
	} finally {
		c.set({ starting: false });
	}
}
