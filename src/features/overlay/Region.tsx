// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { useEffect, useRef, useState } from "react";
import { ipc } from "@/lib/ipc";

type Box = { x: number; y: number; w: number; h: number };

/** Full-screen sheet for drawing the area. Sizes are shown and sent in real pixels. */
export function Region() {
	const q = new URLSearchParams(location.search);
	const display = q.get("display") ?? "";
	const real = { w: Number(q.get("w")), h: Number(q.get("h")) };
	const [box, setBox] = useState<Box | null>(null);
	const [drawing, setDrawing] = useState(false);
	const from = useRef<{ x: number; y: number } | null>(null);
	const k = real.w / window.innerWidth;
	const size = (b: Box) => ({ w: Math.round((b.w * k) / 2) * 2, h: Math.round((b.h * k) / 2) * 2 });
	const small = box ? size(box).w < 64 || size(box).h < 64 : true;

	const cancel = () => void ipc.regionDone(null);
	const use = (b: Box) => {
		const s = size(b);
		const x = Math.max(0, Math.round(b.x * k));
		const y = Math.max(0, Math.round(b.y * k));
		void ipc.regionDone({
			...{ kind: "region", id: display, x, y },
			width: Math.min(s.w, real.w - x),
			height: Math.min(s.h, real.h - y),
		});
	};

	useEffect(() => {
		const down = (e: KeyboardEvent) => {
			if (e.key === "Escape") return cancel();
			if (e.key === "Enter") {
				e.preventDefault();
				if (box && !small) use(box);
				return;
			}
			const d = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key];
			if (!d) return;
			e.preventDefault();
			// Without a drag, the arrows start from a centred 16:9 area.
			const b = box ?? { x: innerWidth / 2 - 480, y: innerHeight / 2 - 270, w: 960, h: 540 };
			const n = e.ctrlKey ? 1 : 10;
			const clamp = (v: number, hi: number) => Math.min(Math.max(v, 0), hi);
			setBox(
				e.shiftKey
					? { ...b, w: clamp(b.w + d[0] * n, innerWidth - b.x), h: clamp(b.h + d[1] * n, innerHeight - b.y) }
					: { ...b, x: clamp(b.x + d[0] * n, innerWidth - b.w), y: clamp(b.y + d[1] * n, innerHeight - b.h) },
			);
		};
		window.addEventListener("keydown", down);
		return () => window.removeEventListener("keydown", down);
	});

	const s = box && size(box);
	return (
		<div
			role="application"
			aria-label="Drag to choose the area to record"
			className="fixed inset-0 cursor-crosshair overflow-hidden text-white"
			style={{ background: box ? "transparent" : "rgb(0 0 0 / 0.5)" }}
			onPointerDown={(e) => {
				if (e.button !== 0 || (e.target as HTMLElement).closest("button")) return;
				from.current = { x: e.clientX, y: e.clientY };
				setDrawing(true);
				setBox(null);
				e.currentTarget.setPointerCapture(e.pointerId);
			}}
			onPointerMove={(e) => {
				const f = from.current;
				if (!f) return;
				const x = Math.min(Math.max(e.clientX, 0), innerWidth);
				const y = Math.min(Math.max(e.clientY, 0), innerHeight);
				setBox({ x: Math.min(f.x, x), y: Math.min(f.y, y), w: Math.abs(x - f.x), h: Math.abs(y - f.y) });
			}}
			onPointerUp={() => {
				from.current = null;
				setDrawing(false);
			}}
		>
			{!box && (
				<div className="absolute top-1/2 left-1/2 -translate-x-1/2 -translate-y-1/2 rounded-pop bg-black/85 px-6 py-4 text-center">
					<p className="text-head font-strong">Drag to choose the area to record</p>
					<p className="mt-1 text-white/75">Esc goes back</p>
				</div>
			)}
			{box && s && (
				<>
					<div
						className="pointer-events-none absolute border-2 border-white shadow-[0_0_0_9999px_rgb(0_0_0/0.5),inset_0_0_0_1px_rgb(0_0_0/0.5)]"
						style={{ left: box.x, top: box.y, width: box.w, height: box.h }}
					/>
					<div
						className="absolute flex items-center gap-2 rounded-ctl bg-black/90 py-1.5 pr-1.5 pl-3"
						style={{
							left: Math.min(Math.max(box.x, 8), innerWidth - 320),
							top: box.y + box.h + 52 > innerHeight ? Math.max(box.y + box.h - 48, 8) : box.y + box.h + 10,
						}}
					>
						<span className="tc text-[12px]">
							{s.w} x {s.h}
						</span>
						{!drawing && (
							<>
								<button type="button" className="ctl ml-2 text-white hover:bg-white/15" onClick={cancel}>
									Cancel
								</button>
								<button
									type="button"
									disabled={small}
									className="ctl bg-white text-black hover:bg-white/85"
									onClick={() => use(box)}
								>
									Use this area
								</button>
							</>
						)}
						{small && !drawing && <span className="pr-2 text-label text-white/80">Too small, draw at least 64 x 64</span>}
					</div>
				</>
			)}
		</div>
	);
}
