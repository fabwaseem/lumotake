// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

// One hand-drawn set: 16 px grid, 1.5 px strokes, square joins softened by round caps.
import type { SVGProps } from "react";

const d = {
	play: "M5 3.2v9.6l7.6-4.8z",
	pause: "M5.2 3.5v9M10.8 3.5v9",
	start: "M4 3.5v9M12 3.8 6.6 8l5.4 4.2z",
	end: "M12 3.5v9M4 3.8 9.4 8 4 12.2z",
	split: "M8 2v12M5.5 5 2.5 8l3 3M10.5 5l3 3-3 3",
	trash: "M3 4.5h10M6.2 4.5V3h3.6v1.5M4.4 4.5l.6 8.5h6l.6-8.5M6.8 7v3.6M9.2 7v3.6",
	undo: "M5.5 3 2.8 5.7l2.7 2.7M3 5.7h6.2a3.6 3.6 0 0 1 0 7.2H6",
	redo: "M10.5 3l2.7 2.7-2.7 2.7M13 5.7H6.8a3.6 3.6 0 0 0 0 7.2H10",
	lens: "M1.8 12.5c3.4 0 3-8 6.2-8s2.8 8 6.2 8",
	plus: "M8 3.2v9.6M3.2 8h9.6",
	minus: "M3.2 8h9.6",
	fit: "M2.5 4v8M13.5 4v8M5 8h6M6.5 6.2 4.8 8l1.7 1.8M9.5 6.2 11.2 8 9.5 9.8",
	mic: "M8 2.2a2 2 0 0 1 2 2v3.4a2 2 0 0 1-4 0V4.2a2 2 0 0 1 2-2zM3.8 7.4a4.2 4.2 0 0 0 8.4 0M8 11.6v2.2",
	sound: "M2.8 6.2v3.6h2.4L8.4 12.6V3.4L5.2 6.2zM10.8 5.8a3 3 0 0 1 0 4.4M12.6 4a5.6 5.6 0 0 1 0 8",
	muted: "M2.8 6.2v3.6h2.4L8.4 12.6V3.4L5.2 6.2zM11 6.2l3 3.6M14 6.2l-3 3.6",
	camera: "M2 4.8h8.2v6.4H2zM10.2 7.2 14 5.2v5.6l-3.8-2",
	keys: "M2 4.2h12v7.6H2zM4.4 6.6h.1M6.8 6.6h.1M9.2 6.6h.1M11.6 6.6h.1M5 9.4h6",
	display: "M2 3h12v8H2zM6 13.4h4M8 11v2.4",
	window: "M2.2 3h11.6v10H2.2zM2.2 5.8h11.6",
	region: "M2.5 5V2.5H5M11 2.5h2.5V5M13.5 11v2.5H11M5 13.5H2.5V11",
	settings:
		"M2.4 4.6h6.2M11.6 4.6h2M2.4 11.4h2M7.4 11.4h6.2M10.1 3.1a1.5 1.5 0 1 1 0 3 1.5 1.5 0 0 1 0-3zM5.9 9.9a1.5 1.5 0 1 1 0 3 1.5 1.5 0 0 1 0-3z",
	back: "M9.6 3.4 5 8l4.6 4.6",
	down: "M3.8 6.2 8 10.4l4.2-4.2",
	right: "M6.2 3.8 10.4 8l-4.2 4.2",
	check: "M3.2 8.4 6.6 11.6 12.8 4.6",
	close: "M4 4l8 8M12 4l-8 8",
	max: "M3.5 3.5h9v9h-9z",
	unmax: "M3.5 5.5h7v7h-7zM5.5 5.5v-2h7v7h-2",
	min: "M3.5 8h9",
	search: "M7 2.8a4.2 4.2 0 1 1 0 8.4 4.2 4.2 0 0 1 0-8.4zM10.2 10.2l3.2 3.2",
	export: "M8 9.8V2.4M5.2 5 8 2.2 10.8 5M3 9.4v4h10v-4",
	folder: "M2 4h4l1.4 1.6H14V12.6H2z",
	copy: "M5.4 5.4h7.4v7.4H5.4zM10.6 5.4V3.2H3.2v7.4h2.2",
	edit: "M3 13l.6-2.8 6.8-6.8 2.2 2.2-6.8 6.8zM9 4.8 11.2 7",
	more: "M3.6 8h.1M8 8h.1M12.4 8h.1",
	warn: "M8 2.6 14.2 13H1.8zM8 6.6v3M8 11.2v.1",
	help: "M8 2.2a5.8 5.8 0 1 1 0 11.6A5.8 5.8 0 0 1 8 2.2zM6.2 6.4a1.8 1.8 0 1 1 2.6 1.6c-.6.3-.8.6-.8 1.2M8 11.2v.1",
	image: "M2.2 3.2h11.6v9.6H2.2zM2.4 11l3.4-3.4 2.6 2.6 1.8-1.6 3.4 3M10.6 6.2h.1",
	pointer: "M4 2.6v9.6l2.5-2.3 1.5 3.4 1.7-.8-1.5-3.3h3.5z",
	restore: "M3 8a5 5 0 1 0 1.6-3.7M3 2.8v2.8h2.8",
	star: "M8 2.4l1.7 3.6 3.9.5-2.9 2.7.8 3.9L8 11.2l-3.5 1.9.8-3.9L2.4 6.5l3.9-.5z",
	frames: "M2.2 4.4h8.4v7.2H2.2zM12.4 4.8v6.4M14.2 5.6v4.8",
	tidy: "M2.6 8h1.8M11.6 8h1.8M6.2 3v10M9.8 3v10M4.4 8l-1.3-1.3M4.4 8 3.1 9.3M11.6 8l1.3-1.3M11.6 8l1.3 1.3",
	retake: "M12.9 6.2A5.2 5.2 0 1 0 13.2 8M13.4 3v3.3h-3.3M8 6.6a1.4 1.4 0 1 1 0 2.8 1.4 1.4 0 0 1 0-2.8z",
	hide: "M2 6.2h12v3.6H2zM4.6 12.8h6.8M4.6 3.2h6.8",
	steps: "M2.4 3.6h.1M2.4 8h.1M2.4 12.4h.1M5.6 3.6h8M5.6 8h8M5.6 12.4h8",
	mark: "M4 2.5v11M4 3h8l-2 2.6L12 8.2H4",
} as const;

export type IconName = keyof typeof d;

export function Icon({ name, size = 16, ...p }: { name: IconName; size?: number } & SVGProps<SVGSVGElement>) {
	const solid = name === "play" || name === "start" || name === "end";
	const dots = name === "more" || name === "keys" || name === "warn" || name === "help" || name === "image" || name === "steps";
	return (
		<svg
			aria-hidden="true"
			width={size}
			height={size}
			viewBox="0 0 16 16"
			fill={solid ? "currentColor" : "none"}
			stroke="currentColor"
			strokeWidth={name === "more" ? 2 : name === "pause" ? 2.2 : dots ? 1.4 : 1.4}
			strokeLinecap="round"
			strokeLinejoin="round"
			className="shrink-0"
			{...p}
		>
			<path d={d[name]} />
		</svg>
	);
}

/** The app mark: a lens curve over a tally light. */
export function Mark({ size = 18 }: { size?: number }) {
	return (
		<svg aria-hidden="true" width={size} height={size} viewBox="0 0 512 512" fill="none">
			<path d="M60 356C166 356 164 144 256 144S346 356 452 356" stroke="currentColor" strokeWidth="46" strokeLinecap="round" />
			<circle cx="256" cy="318" r="58" fill="var(--tally)" />
		</svg>
	);
}
