// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

// The only file that talks to Rust. Hand-written because tauri-specta 1 targets Tauri 1.
import { Channel, invoke } from "@tauri-apps/api/core";
import type {
	Boot,
	Clip,
	Cover,
	Derived,
	Device,
	Display,
	Edit,
	ExportSpec,
	Opened,
	Page,
	Pick,
	Progress,
	Project,
	RecordOptions,
	Report,
	SavedStyle,
	Settings,
	Step,
	Style,
	Summary,
	Unfinished,
	Win,
	Zoom,
} from "./types";

type Copy = { done: number; total: number };

function channel<T>(f: (v: T) => void) {
	const c = new Channel<T>();
	c.onmessage = f;
	return c;
}

export const ipc = {
	boot: () => invoke<Boot>("boot"),
	saveSettings: (settings: Settings) => invoke<string | null>("save_settings", { settings }),
	showMain: () => invoke("show_main"),
	maximizeArea: (x: number, y: number, width: number, height: number) => invoke("maximize_area", { x, y, width, height }),
	openLibrary: () => invoke("open_library"),
	openPage: (page: Page) => invoke("open_page", { page }),
	openNotices: () => invoke("open_notices"),
	checkUpdate: () => invoke<string | null>("check_update"),

	projects: (trashed: boolean) => invoke<Summary[]>("projects", { trashed }),
	unfinished: () => invoke<Unfinished[]>("unfinished"),
	recover: (id: string) => invoke<Project>("recover", { id }),
	discardUnfinished: (id: string) => invoke("discard_unfinished", { id }),
	createSample: () => invoke<Project>("create_sample"),
	thumb: (id: string) => invoke<ArrayBuffer>("thumb", { id }),
	rename: (id: string, name: string) => invoke("rename_project", { id, name }),
	remove: (id: string) => invoke("delete_project", { id }),
	restore: (id: string) => invoke("restore_project", { id }),
	emptyDeleted: () => invoke<number>("empty_deleted"),
	duplicate: (id: string) => invoke<Project>("duplicate_project", { id }),
	styles: () => invoke<SavedStyle[]>("styles"),
	saveStyle: (project: string, name: string, style: Style) => invoke<SavedStyle>("save_style", { project, name, style }),
	applyStyle: (project: string, id: string) => invoke<Style>("apply_style", { project, id }),
	deleteStyle: (id: string) => invoke("delete_style", { id }),
	exportAll: (folder: string, name: string, on: (c: Copy) => void) =>
		invoke<string>("export_all", { folder, name, tell: channel(on) }),
	moveLibrary: (folder: string, on: (c: Copy) => void) => invoke<string>("move_library", { folder, tell: channel(on) }),

	open: (id: string) => invoke<Opened>("open_project", { id }),
	close: () => invoke("close_project"),
	updateEdit: (id: string, edit: Edit) => invoke<Derived>("update_edit", { id, edit }),
	saveNow: () => invoke("save_now"),
	previewBuffer: (bytes: number) => invoke("preview_buffer", { bytes }),
	frame: (id: string, t: number, width: number, height: number, slot: number, seq: number) =>
		invoke<boolean>("preview_frame", { id, t, width, height, slot, seq }),
	audio: (start: number, frames: number) => invoke<ArrayBuffer>("preview_audio", { start, frames }),
	waveform: (id: string, track: "mic" | "system", buckets: number) => invoke<ArrayBuffer>("waveform", { id, track, buckets }),
	filmstrip: (id: string, count: number, height: number) => invoke<ArrayBuffer>("filmstrip", { id, count, height }),
	suggestZooms: (id: string) => invoke<Zoom[]>("suggest_zooms", { id }),
	tidy: (id: string, on: (part: number) => void) =>
		invoke<{ clips: Clip[]; cut: number; sped: number }>("tidy", { id, tell: channel(on) }),
	findPrivate: (id: string, on: (part: number) => void) => invoke<Cover[]>("find_private", { id, tell: channel(on) }),
	framePlace: (id: string, t: number) => invoke<{ content: number[]; view: number[] }>("frame_place", { id, t }),
	/** Tells whether the old sound could be kept. */
	replacePart: (id: string, take: string, from: number, to: number, keepSound: boolean) =>
		invoke<boolean>("replace_part", { id, take, from, to, keepSound }),
	findSteps: (id: string, on: (part: number) => void) => invoke<Step[]>("find_steps", { id, tell: channel(on) }),
	exportGuide: (id: string, folder: string, on: (part: number) => void) =>
		invoke<string>("export_guide", { id, folder, tell: channel(on) }),
	undoReplace: (id: string) => invoke("undo_replace", { id }),
	importBackground: (id: string, path: string) => invoke<string>("import_background", { id, path }),
	exportVideo: (id: string, spec: ExportSpec, path: string, on: (p: Progress) => void) =>
		invoke<Report>("export_video", { id, spec, path, tell: channel(on) }),
	cancelJob: () => invoke("cancel_job"),
	revealExport: () => invoke("reveal_export"),
	playExport: () => invoke("play_export"),

	sources: () => invoke<{ displays: Display[]; windows: Win[] }>("list_sources"),
	sourceThumb: (pick: Pick) => invoke<ArrayBuffer>("source_thumb", { pick }),
	devices: () => invoke<{ mics: Device[]; cameras: Device[] }>("list_devices"),
	monitor: (mic: boolean, micId: string | null, camera: boolean, cameraId: string | null) =>
		invoke("monitor", { mic, micId, camera, cameraId }),
	levels: () => invoke<{ mic: number; micFault: string | null; cameraFault: string | null }>("monitor_levels"),
	cameraFrame: () => invoke<ArrayBuffer>("camera_frame"),
	pickRegion: (display: string) => invoke("pick_region", { display }),
	regionDone: (pick: Pick | null) => invoke("region_done", { pick }),
	startRecording: (options: RecordOptions, name: string) => invoke("start_recording", { options, name }),
	stopRecording: () => invoke("stop_recording"),
	pauseRecording: (paused: boolean) => invoke("pause_recording", { paused }),
	discardRecording: () => invoke("discard_recording"),
};

/** Every command fails with `{ code, message }`. Anything else is a bug worth a readable sentence. */
export function message(e: unknown): string {
	if (typeof e === "object" && e !== null && "message" in e && typeof e.message === "string") return e.message;
	return typeof e === "string" ? e : "Something went wrong. Try again.";
}

export const cancelled = (e: unknown) => typeof e === "object" && e !== null && "code" in e && e.code === "cancelled";

/** Width and height as two numbers, then RGBA. */
export function picture(buf: ArrayBuffer): ImageData | null {
	if (buf.byteLength < 12) return null;
	const v = new DataView(buf);
	const w = v.getUint32(0, true);
	const h = v.getUint32(4, true);
	if (!w || !h || buf.byteLength < 8 + w * h * 4) return null;
	return new ImageData(new Uint8ClampedArray(buf, 8, w * h * 4), w, h);
}
