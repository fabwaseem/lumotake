// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { useEffect, useLayoutEffect, useRef, useState, useSyncExternalStore } from "react";
import { IconButton, Tip } from "@/components/ui/controls";
import { Icon } from "@/components/ui/icons";
import { useApp } from "@/lib/app";
import { drawCover } from "@/lib/edit";
import { ipc } from "@/lib/ipc";
import { timecode } from "@/lib/time";
import type { Aspect } from "@/lib/types";
import { player } from "./player";
import { useEditor } from "./store";

const ratio: Record<Exclude<Aspect, "source">, number> = { wide: 16 / 9, tall: 9 / 16, square: 1 };

export function Monitor() {
	const box = useRef<HTMLDivElement>(null);
	const canvas = useRef<HTMLCanvasElement>(null);
	const aspect = useEditor((s) => s.edit?.style.aspect ?? "source");
	const media = useEditor((s) => s.project?.media);
	const r = aspect === "source" ? (media ? media.width / media.height : 16 / 9) : ratio[aspect];

	useEffect(() => {
		player.attach(canvas.current);
		return () => player.attach(null);
	}, []);

	useEffect(() => {
		const el = box.current;
		if (!el) return;
		const resize = () => {
			const w = Math.min(el.clientWidth - 32, (el.clientHeight - 32) * r);
			const c = canvas.current;
			if (!c || w < 20) return;
			c.style.width = `${Math.floor(w)}px`;
			c.style.height = `${Math.floor(w / r)}px`;
			// Full sharpness up to 1080 lines; more costs frame rate and cannot be seen here.
			const k = Math.min(window.devicePixelRatio, 1920 / Math.max(w, w / r));
			const even = (v: number) => Math.max(2, Math.round((v * k) / 2) * 2);
			player.resize(even(w), even(w / r));
		};
		resize();
		const o = new ResizeObserver(resize);
		o.observe(el);
		return () => o.disconnect();
	}, [r]);

	return (
		<div ref={box} className="relative flex min-h-0 flex-1 items-center justify-center overflow-hidden bg-well p-4">
			<button
				type="button"
				tabIndex={-1}
				aria-label="Play or pause the preview"
				className="max-h-full max-w-full outline-none"
				onClick={() => player.toggle()}
			>
				<canvas ref={canvas} data-testid="monitor" className="block" />
			</button>
			<DrawCover canvas={canvas} />
		</div>
	);
}

/** Draw a box on the picture to hide what is under it. Enter puts one in the middle instead. */
function DrawCover({ canvas }: { canvas: React.RefObject<HTMLCanvasElement | null> }) {
	const on = useEditor((s) => s.drawing);
	const el = useRef<HTMLButtonElement>(null);
	const from = useRef<{ x: number; y: number } | null>(null);
	const [box, setBox] = useState<{ x: number; y: number; w: number; h: number } | null>(null);
	useLayoutEffect(() => {
		const c = canvas.current;
		if (!on || !c || !el.current) return;
		player.pause();
		Object.assign(el.current.style, {
			left: `${c.offsetLeft}px`,
			top: `${c.offsetTop}px`,
			width: `${c.offsetWidth}px`,
			height: `${c.offsetHeight}px`,
		});
		el.current.focus();
	}, [on, canvas]);
	if (!on) return null;
	const at = (e: React.PointerEvent) => {
		const r = e.currentTarget.getBoundingClientRect();
		const k = (v: number) => Math.min(Math.max(v, 0), 1);
		return { x: k((e.clientX - r.left) / r.width), y: k((e.clientY - r.top) / r.height) };
	};
	const finish = async (b: { x: number; y: number; w: number; h: number }) => {
		setBox(null);
		from.current = null;
		useEditor.setState({ drawing: false });
		const { project } = useEditor.getState();
		if (!project) return;
		try {
			const { content: c, view: v } = await ipc.framePlace(project.id, player.time);
			// From the finished picture back to a place in the recording, whatever the zoom is.
			const k = (x: number) => Math.min(Math.max(x, 0), 1);
			const x = k(v[0] + ((b.x - c[0]) / c[2]) * v[2]);
			const y = k(v[1] + ((b.y - c[1]) / c[3]) * v[3]);
			const x2 = k(v[0] + ((b.x + b.w - c[0]) / c[2]) * v[2]);
			const y2 = k(v[1] + ((b.y + b.h - c[1]) / c[3]) * v[3]);
			const { edit, change } = useEditor.getState();
			if (!edit || x2 - x < 0.002 || y2 - y < 0.002) return;
			change(drawCover(edit, { x, y, w: x2 - x, h: y2 - y }, project.media.duration).edit);
			useEditor.setState({ tab: "private" });
		} catch (e) {
			useApp.getState().fail(e);
		}
	};
	return (
		<button
			ref={el}
			type="button"
			data-testid="draw-cover"
			aria-label="Drag over the picture to hide a place. Enter adds a cover in the middle, Escape stops."
			className="absolute cursor-crosshair touch-none outline-2 outline-ink"
			onPointerDown={(e) => {
				e.currentTarget.setPointerCapture(e.pointerId);
				from.current = at(e);
			}}
			onPointerMove={(e) => {
				const a = from.current;
				if (!a) return;
				const b = at(e);
				setBox({ x: Math.min(a.x, b.x), y: Math.min(a.y, b.y), w: Math.abs(a.x - b.x), h: Math.abs(a.y - b.y) });
			}}
			onPointerUp={() => {
				if (box && box.w > 0.004 && box.h > 0.004) void finish(box);
				else setBox(null);
				from.current = null;
			}}
			onKeyDown={(e) => {
				if (e.key !== "Enter") return;
				e.preventDefault();
				void finish({ x: 0.4, y: 0.45, w: 0.2, h: 0.1 });
			}}
		>
			{box && (
				<span
					className="absolute border-2 border-white bg-black/60 shadow-[0_0_0_1px_rgb(0_0_0/0.7)]"
					style={{ left: `${box.x * 100}%`, top: `${box.y * 100}%`, width: `${box.w * 100}%`, height: `${box.h * 100}%` }}
				/>
			)}
		</button>
	);
}

export const usePlaying = () => useSyncExternalStore(player.watchState, player.isPlaying);

function Clock() {
	const ref = useRef<HTMLSpanElement>(null);
	useEffect(() => {
		const show = (t: number) => {
			if (ref.current) ref.current.textContent = timecode(t);
		};
		show(player.time);
		return player.watchTime(show);
	}, []);
	return <span ref={ref} data-testid="timecode" className="tc w-[84px] text-[14px] font-mid text-ink" />;
}

export function Transport() {
	const playing = usePlaying();
	const duration = useEditor((s) => s.derived?.duration ?? 0);
	const volume = useApp((s) => s.boot?.settings.volume ?? 1);
	const save = useApp((s) => s.saveSettings);
	useEffect(() => player.setVolume(volume), [volume]);
	return (
		<div className="flex items-center gap-1">
			<IconButton icon="start" label="Go to start" keys="Home" onClick={() => player.seek(0)} />
			<IconButton
				icon={playing ? "pause" : "play"}
				label={playing ? "Pause" : "Play"}
				keys="Space"
				look="raised"
				className="w-9!"
				onClick={() => player.toggle()}
			/>
			<IconButton icon="end" label="Go to end" keys="End" onClick={() => player.seek(player.duration)} />
			<div className="ml-3 flex items-baseline gap-1.5">
				<Clock />
				<span className="tc text-[11px] text-ink3">/ {timecode(duration)}</span>
			</div>
			<Tip label={volume ? "Preview volume. Exports are not affected." : "Preview is muted"}>
				<div className="ml-2 flex items-center gap-1.5">
					<button
						type="button"
						aria-label={volume ? "Mute preview" : "Unmute preview"}
						className="ctl ctl-plain w-7 px-0!"
						onClick={() => save({ volume: volume ? 0 : 1 })}
					>
						<Icon name={volume ? "sound" : "muted"} />
					</button>
					<input
						type="range"
						aria-label="Preview volume"
						min={0}
						max={1}
						step={0.05}
						value={volume}
						onChange={(e) => save({ volume: Number(e.target.value) })}
						className="range w-16"
						style={{ "--at": `${volume * 100}%` } as React.CSSProperties}
					/>
				</div>
			</Tip>
		</div>
	);
}
