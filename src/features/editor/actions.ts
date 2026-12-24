// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

// Everything the editor can do, in one list used by keys, menus and the command palette.
import type { IconName } from "@/components/ui/icons";
import { beginRetake, undoRetake, useConsole } from "@/features/record/record";
import { useApp } from "@/lib/app";
import {
	addStep,
	addZoom,
	removeClip,
	removeRange,
	removeStep,
	removeZoom,
	setFound,
	shownSteps,
	splitAt,
	trimClip,
} from "@/lib/edit";
import { cancelled, ipc } from "@/lib/ipc";
import { clock } from "@/lib/time";
import { player } from "./player";
import { useEditor } from "./store";
import { useTimelineView } from "./view";

export type Action = {
	id: string;
	label: string;
	keys?: string;
	icon?: IconName;
	group: "Playback" | "Edit" | "Zoom" | "Timeline" | "Project";
	run: () => void;
};

const ed = () => useEditor.getState();
const step = (s: number) => {
	player.pause();
	player.seek(player.time + s);
};

export function split() {
	const { edit, change } = ed();
	if (!edit) return;
	const next = splitAt(edit, player.time);
	if (next === edit) useApp.getState().toast({ text: "Too close to a cut to split here." });
	change(next);
}

export function removeSelected() {
	const { edit, selection, range, change, setRange, tl } = ed();
	if (!edit) return;
	if (range) {
		const from = Math.min(range.from, range.to);
		const next = removeRange(edit, range.from, range.to);
		if (next === edit) return useApp.getState().toast({ text: "At least one piece of the recording has to stay." });
		change(next);
		setRange(null);
		player.seek(from);
	} else if (selection?.kind === "step") change(removeStep(edit, selection.id));
	else if (selection?.kind === "zoom") change(removeZoom(edit, selection.id));
	else if (selection?.kind === "clip") {
		if (edit.clips.length < 2) return useApp.getState().toast({ text: "At least one piece of the recording has to stay." });
		const at = tl.segs.find((s) => s.id === selection.id)?.outStart ?? 0;
		change(removeClip(edit, selection.id));
		player.seek(at);
	}
}

export function zoomHere() {
	const { edit, project, change, select } = ed();
	if (!edit || !project) return;
	const r = addZoom(edit, player.time, project.media.duration);
	if (!r) return useApp.getState().toast({ text: "There is already a zoom here." });
	change(r.edit);
	select({ kind: "zoom", id: r.id });
}

/** From a clip, zoom or step on the timeline into its settings. Escape goes back. */
export function openPanel() {
	setTimeout(() => {
		const panel = document.querySelector('[aria-label="Inspector"]');
		panel?.querySelector<HTMLElement>("section input, section button, section [role=slider], section [tabindex='0']")?.focus();
	});
}

export function clearSelection() {
	const inside = document.activeElement?.closest('[aria-label="Inspector"]');
	if (inside) document.querySelector<HTMLElement>('[data-testid="timeline"] [aria-pressed="true"]')?.focus();
	ed().select(null);
	ed().setRange(null);
	useEditor.setState({ drawing: false });
}

export async function autoZoom() {
	const { project } = ed();
	if (!project) return;
	try {
		const zooms = await ipc.suggestZooms(project.id);
		const { edit, change } = ed();
		if (!edit) return;
		if (!zooms.length) return useApp.getState().toast({ text: "No clicks or typing were found to zoom in on." });
		change({ ...edit, zooms });
		useApp.getState().toast({ text: `${zooms.length} ${zooms.length === 1 ? "zoom" : "zooms"} added from clicks and typing.` });
	} catch (e) {
		useApp.getState().fail(e);
	}
}

/** Run a job that looks through the whole recording, with progress and a way to stop it. */
async function look<T>(
	kind: "tidy" | "private" | "steps",
	run: (id: string, on: (part: number) => void) => Promise<T>,
): Promise<T | null> {
	const { project, job } = ed();
	if (!project || job) return null;
	player.pause();
	useEditor.setState({ job: { kind, part: 0 } });
	try {
		const r = await run(project.id, (part) => ed().job && useEditor.setState({ job: { kind, part } }));
		return ed().project?.id === project.id ? r : null;
	} catch (e) {
		if (!cancelled(e)) useApp.getState().fail(e);
		return null;
	} finally {
		if (ed().project?.id === project.id) useEditor.setState({ job: null });
	}
}

const times = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;

export async function tidy() {
	const from = ed().tl.duration;
	const edit = ed().edit;
	const r = await look("tidy", ipc.tidy);
	if (!r || !edit) return;
	const { toast } = useApp.getState();
	if (ed().edit?.clips !== edit.clips)
		return toast({ text: "The cuts changed while this ran, so nothing was tidied. Try again." });
	if (!r.cut && !r.sped) return toast({ text: "Nothing to tidy. There are no long pauses or waits." });
	const next = { ...(ed().edit ?? edit), clips: r.clips };
	ed().change(next);
	ed().setRange(null);
	player.seek(0);
	const did = [r.cut && `${times(r.cut, "pause", "pauses")} cut`, r.sped && `${times(r.sped, "wait", "waits")} sped up`];
	toast({
		text: `${clock(from)} is now ${clock(ed().tl.duration)}: ${did.filter(Boolean).join(", ")}.`,
		action: { label: "Undo", run: () => ed().undo() },
	});
}

export async function findPrivate() {
	const r = await look("private", ipc.findPrivate);
	const { edit, project, change } = ed();
	if (!r || !edit || !project) return;
	change(setFound(edit, r, project.media.duration));
	useApp.getState().toast({
		text: r.length
			? `${times(r.length, "place is", "places are")} now hidden. Look through the list before you share the video.`
			: "Nothing private was recognised. Text recognition can miss things, so watch the video once yourself.",
	});
}

export async function findSteps(quiet = false) {
	const r = await look("steps", ipc.findSteps);
	const { edit, change, found, select } = ed();
	if (!r || !edit) return;
	// Someone who already began naming steps by hand keeps them.
	if (quiet) return edit.steps.length ? undefined : found(r);
	const { toast } = useApp.getState();
	if (!r.length) return toast({ text: "No clicks, typing or shortcuts were found. Add a step at the playhead with N." });
	change({ ...edit, steps: r });
	if (quiet) return;
	select(null);
	toast({
		text: `${times(r.length, "step", "steps")} found and named. Select one to change its name or record it again.`,
		action: edit.steps.length ? { label: "Undo", run: () => ed().undo() } : undefined,
	});
}

export function stepHere() {
	const { edit, change, select } = ed();
	if (!edit) return;
	const r = addStep(edit, player.time);
	if (!r) return useApp.getState().toast({ text: "A step already begins here." });
	change(r.edit);
	select({ kind: "step", id: r.id });
}

/** Record the marked range, the selected step or the selected clip again, or add a new part at the playhead. */
export function retake() {
	const { project, range, selection, tl, edit } = ed();
	if (!project || !edit) return;
	const seg = selection?.kind === "clip" ? tl.segs.find((s) => s.id === selection.id) : undefined;
	const step = selection?.kind === "step" ? shownSteps(edit.steps, tl).find((s) => s.step.id === selection.id) : undefined;
	const a = range?.from ?? step?.from ?? seg?.outStart ?? player.time;
	const b = range?.to ?? step?.to ?? (seg ? seg.outStart + seg.outLen : a);
	const long = b - a > 0.05;
	const from = tl.srcAt(a);
	const to = long ? tl.srcAt(b - 1e-6) : from;
	player.pause();
	const { id, name, media } = project;
	const voice = long && (media.hasMic || !!media.webcam);
	const what = range ? null : (step?.step.title ?? null);
	void beginRetake({ id, name, from, to, at: a, length: b - a, voice, keep: voice, step: what }, media.sourceLabel);
}

function trim(edge: "start" | "end") {
	const { edit, tl, project, change } = ed();
	const s = tl.segAt(player.time);
	if (!edit || !s || !project) return;
	change(trimClip(edit, s.id, edge, tl.srcAt(player.time), project.media.duration));
	if (edge === "start") player.seek(s.outStart);
}

function undo() {
	if (!ed().past.length && useConsole.getState().replaced === ed().project?.id) void undoRetake();
	else ed().undo();
}

function mark(side: "from" | "to") {
	const { range, setRange } = ed();
	const t = player.time;
	const other = range ? (side === "from" ? range.to : range.from) : side === "from" ? player.duration : 0;
	setRange(side === "from" ? { from: t, to: Math.max(other, t) } : { from: Math.min(other, t), to: t });
}

export const actions: Action[] = [
	{ id: "play", label: "Play or pause", keys: "Space", icon: "play", group: "Playback", run: () => player.toggle() },
	{ id: "prev", label: "Back one frame", keys: "Left", group: "Playback", run: () => step(-1 / 30) },
	{ id: "next", label: "Forward one frame", keys: "Right", group: "Playback", run: () => step(1 / 30) },
	{ id: "prev1", label: "Back one second", keys: "Shift+Left", group: "Playback", run: () => step(-1) },
	{ id: "next1", label: "Forward one second", keys: "Shift+Right", group: "Playback", run: () => step(1) },
	{ id: "home", label: "Go to start", keys: "Home", icon: "start", group: "Playback", run: () => player.seek(0) },
	{ id: "end", label: "Go to end", keys: "End", icon: "end", group: "Playback", run: () => player.seek(player.duration) },
	{ id: "undo", label: "Undo", keys: "Ctrl+Z", icon: "undo", group: "Edit", run: undo },
	{ id: "redo", label: "Redo", keys: "Ctrl+Y", icon: "redo", group: "Edit", run: () => ed().redo() },
	{ id: "split", label: "Split at playhead", keys: "S", icon: "split", group: "Edit", run: split },
	{ id: "delete", label: "Delete selection", keys: "Delete", icon: "trash", group: "Edit", run: removeSelected },
	{ id: "trimStart", label: "Trim start to playhead", keys: "[", group: "Edit", run: () => trim("start") },
	{ id: "trimEnd", label: "Trim end to playhead", keys: "]", group: "Edit", run: () => trim("end") },
	{ id: "markIn", label: "Mark range start", keys: "I", group: "Edit", run: () => mark("from") },
	{ id: "markOut", label: "Mark range end", keys: "O", group: "Edit", run: () => mark("to") },
	{
		id: "clear",
		label: "Clear selection",
		keys: "Esc",
		group: "Edit",
		run: clearSelection,
	},
	{ id: "tidy", label: "Tidy: cut pauses, speed up waits", keys: "T", icon: "tidy", group: "Edit", run: () => void tidy() },
	{ id: "retake", label: "Record this part again", keys: "R", icon: "retake", group: "Edit", run: retake },
	{
		id: "private",
		label: "Find private information",
		keys: "P",
		icon: "hide",
		group: "Edit",
		run: () => {
			ed().select(null);
			useEditor.setState({ tab: "private" });
			void findPrivate();
		},
	},
	{ id: "steps", label: "Find and name the steps", icon: "steps", group: "Edit", run: () => void findSteps() },
	{ id: "step", label: "New step at playhead", keys: "N", icon: "steps", group: "Edit", run: stepHere },
	{ id: "zoom", label: "Add zoom at playhead", keys: "Z", icon: "lens", group: "Zoom", run: zoomHere },
	{ id: "auto", label: "Find zooms from clicks and typing", icon: "lens", group: "Zoom", run: () => void autoZoom() },
	{
		id: "in",
		label: "Zoom timeline in",
		keys: "+",
		icon: "plus",
		group: "Timeline",
		run: () => useTimelineView.getState().by(1.4),
	},
	{
		id: "out",
		label: "Zoom timeline out",
		keys: "-",
		icon: "minus",
		group: "Timeline",
		run: () => useTimelineView.getState().by(1 / 1.4),
	},
	{
		id: "fit",
		label: "Fit timeline to window",
		keys: "\\",
		icon: "fit",
		group: "Timeline",
		run: () => useTimelineView.getState().fit(),
	},
	{
		id: "export",
		label: "Export video",
		keys: "Ctrl+E",
		icon: "export",
		group: "Project",
		run: () => {
			player.pause();
			useApp.getState().set({ exportOpen: true });
		},
	},
];

/** "Ctrl+Shift+Z" for a key press, matching the names used above. */
export function keyName(e: KeyboardEvent): string {
	const names: Record<string, string> = {
		" ": "Space",
		ArrowLeft: "Left",
		ArrowRight: "Right",
		ArrowUp: "Up",
		ArrowDown: "Down",
		Escape: "Esc",
		Backspace: "Delete",
		"=": "+",
		_: "-",
	};
	const k = names[e.key] ?? (e.key.length === 1 ? e.key.toUpperCase() : e.key);
	const shifted = e.shiftKey && (e.key.length > 1 || /[a-z]/i.test(e.key));
	return `${e.ctrlKey ? "Ctrl+" : ""}${e.altKey ? "Alt+" : ""}${shifted ? "Shift+" : ""}${k}`;
}
