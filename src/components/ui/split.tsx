// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { useRef } from "react";

/** A panel edge that can be dragged, or moved with the arrow keys. */
export function Splitter({
	label,
	axis,
	value,
	min,
	max,
	onChange,
}: {
	label: string;
	axis: "x" | "y";
	value: number;
	min: number;
	max: number;
	/** The panel is after the edge, so moving left or up makes it larger. */
	onChange: (v: number) => void;
}) {
	const from = useRef<{ p: number; v: number } | null>(null);
	const set = (v: number) => onChange(Math.round(Math.min(Math.max(v, min), max)));
	const x = axis === "x";
	return (
		// biome-ignore lint/a11y/useSemanticElements: a focusable separator is the ARIA pattern for a splitter
		<div
			role="separator"
			tabIndex={0}
			aria-label={label}
			aria-orientation={x ? "vertical" : "horizontal"}
			aria-valuenow={value}
			aria-valuemin={min}
			aria-valuemax={max}
			className={`relative z-10 shrink-0 bg-line transition-colors duration-[120ms] hover:bg-ink3 active:bg-ink2 ${x ? "w-px cursor-col-resize" : "h-px cursor-row-resize"}`}
			onPointerDown={(e) => {
				from.current = { p: x ? e.clientX : e.clientY, v: value };
				e.currentTarget.setPointerCapture(e.pointerId);
			}}
			onPointerMove={(e) => {
				if (from.current) set(from.current.v - ((x ? e.clientX : e.clientY) - from.current.p));
			}}
			onPointerUp={() => {
				from.current = null;
			}}
			onKeyDown={(e) => {
				const d = { ArrowLeft: 1, ArrowUp: 1, ArrowRight: -1, ArrowDown: -1 }[e.key];
				if (!d) return;
				e.preventDefault();
				e.stopPropagation();
				set(value + d * 16);
			}}
		>
			<span className={`absolute ${x ? "inset-y-0 -inset-x-[3px]" : "inset-x-0 -inset-y-[3px]"}`} />
		</div>
	);
}
