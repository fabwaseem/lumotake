// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

// Mirrors src-tauri/src/core/model.rs and the command results.
export type Clip = { id: string; start: number; end: number; speed: number; ramp: boolean };
export type ZoomMode = "follow" | "fixed";
export type Zoom = {
	id: string;
	start: number;
	end: number;
	scale: number;
	mode: ZoomMode;
	x: number;
	y: number;
	easeIn: number;
	easeOut: number;
	hold: boolean;
	auto: boolean;
};
export type Background =
	| { kind: "solid"; color: string }
	| { kind: "gradient"; from: string; to: string; angle: number }
	| { kind: "image"; file: string; blur: number };
export type Aspect = "source" | "wide" | "tall" | "square";
export type Style = {
	aspect: Aspect;
	fit: "fit" | "fill";
	background: Background;
	padding: number;
	radius: number;
	shadow: number;
	motionBlur: boolean;
	cursor: { visible: boolean; size: number; smoothing: number; hideIdle: boolean; clicks: boolean; clickColor: string };
	webcam: {
		visible: boolean;
		shape: "circle" | "rounded" | "rectangle";
		corner: "topLeft" | "topRight" | "bottomLeft" | "bottomRight";
		size: number;
		mirror: boolean;
		shrinkOnZoom: boolean;
	};
	keys: { visible: boolean; special: boolean; size: number };
	steps: boolean;
};
export type AudioMix = { mic: number; system: number; micMuted: boolean; systemMuted: boolean; muteFast: boolean };
export type Private = "email" | "phone" | "card" | "iban" | "key" | "address" | "word" | "drawn";
export type Spot = { t: number; x: number; y: number; w: number; h: number };
export type Cover = { id: string; kind: Private; hint: string; start: number; end: number; path: Spot[]; on: boolean };
/** A named part of the demo. It lasts until the next one. Times are in the recording. */
export type Step = { id: string; at: number; shot: number; title: string; note: string };
export type Edit = {
	clips: Clip[];
	zooms: Zoom[];
	steps: Step[];
	covers: Cover[];
	/** Length of the recording when it was last checked, so a new take asks for a new check. */
	checked: number | null;
	style: Style;
	audio: AudioMix;
};
export type Media = {
	width: number;
	height: number;
	duration: number;
	hasMic: boolean;
	hasSystem: boolean;
	webcam: { width: number; height: number } | null;
	sourceLabel: string;
	pointerScale: number;
	takes: { dir: string; from: number; len: number }[];
};
export type Project = {
	id: string;
	name: string;
	createdAt: number;
	updatedAt: number;
	sample: boolean;
	media: Media;
	edit: Edit;
};
export type Summary = {
	id: string;
	name: string;
	createdAt: number;
	updatedAt: number;
	duration: number;
	width: number;
	height: number;
	sample: boolean;
	trashedAt: number | null;
};
export type Lens = { id: string; start: number; end: number; scale: number[] };
export type Derived = { duration: number; width: number; height: number; lenses: Lens[] };
export type Opened = {
	project: Project;
	derived: Derived;
	clicks: number[];
	keys: [number, string][];
	typing: [number, number][];
};
export type Pick =
	| { kind: "display"; id: string }
	| { kind: "window"; id: string }
	| { kind: "region"; id: string; x: number; y: number; width: number; height: number };
export type Display = {
	id: string;
	name: string;
	x: number;
	y: number;
	width: number;
	height: number;
	scale: number;
	primary: boolean;
};
export type Win = { id: string; title: string; app: string; width: number; height: number; minimized: boolean };
export type Device = { id: string; name: string; default?: boolean };
export type SystemSound = "off" | "all" | "app";
export type RecordPrefs = {
	mode: "display" | "window" | "region";
	fps: number;
	mic: boolean;
	micId: string | null;
	system: SystemSound;
	camera: boolean;
	cameraId: string | null;
	keys: boolean;
};
export type RecordOptions = Omit<RecordPrefs, "mode"> & { pick: Pick };
export type RecordStatus = {
	active: boolean;
	paused: boolean;
	elapsed: number;
	mic: number | null;
	system: number | null;
	camera: boolean;
	bytes: number;
	fault: string | null;
	closed: boolean;
};
export type ExportSpec = { format: "mp4" | "gif"; short: number; fps: number; quality: number; hardware: boolean };
export type Progress = { done: number; total: number; fps: number; left: number };
export type Report = { path: string; bytes: number; width: number; height: number; seconds: number; encoder: string };
export type Settings = {
	theme: "system" | "light" | "dark";
	library: string | null;
	countdown: number;
	autoZoom: boolean;
	hotkeyRecord: string;
	hotkeyPause: string;
	background: boolean;
	welcomed: boolean;
	volume: number;
	timelineHeight: number;
	inspectorWidth: number;
	privateWords: string[];
	record: RecordPrefs;
	defaultStyle: Style | null;
	export: ExportSpec | null;
};
export type Boot = {
	settings: Settings;
	version: string;
	library: string;
	data: string;
	updates: boolean;
	rig: boolean;
	hotkeyProblem: string | null;
};
export type SavedStyle = { id: string; name: string; style: Style };
export type Unfinished = { id: string; name: string; startedAt: number; bytes: number };
export type AppError = { code: string; message: string };
/** Pages of the project that About links to. */
export type Page = "website" | "licence" | "source";
