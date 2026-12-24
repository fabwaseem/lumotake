// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { ContextMenu } from "@base-ui/react/context-menu";
import { Fragment, type PointerEvent as PE, type ReactNode, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { Button, IconButton, Tip } from "@/components/ui/controls";
import { Icon, type IconName } from "@/components/ui/icons";
import { useApp } from "@/lib/app";
import { moveStep, placeZoom, removeZoom, SPEEDS, setClip, setZoom, shownSteps, trimClip } from "@/lib/edit";
import { ipc } from "@/lib/ipc";
import { rulerStep, tick, timecode } from "@/lib/time";
import type { Lens, Zoom } from "@/lib/types";
import { findSteps, openPanel, removeSelected, retake, split, tidy, zoomHere } from "./actions";
import { drawFilm, drawWave, type Peaks } from "./lanes";
import { Transport } from "./Monitor";
import { player } from "./player";
import { useEditor } from "./store";
import { scaleOf, TAIL, useTimelineView } from "./view";

const RULER = 26;
const FILM = 54;
const STEPS = 30;
const LENS = 74;
const WAVE = 38;
const TOP_SCALE = 5;
/** Equal steps up look like equal steps closer. */
const rise = (scale: number) => Math.log(Math.min(Math.max(scale, 1), TOP_SCALE)) / Math.log(TOP_SCALE);

/** Follow the pointer until release. Returns movement in pixels from where it began. */
function drag(e: PE, move: (dx: number, dy: number, ev: PointerEvent) => void, done?: () => void) {
	if (e.button !== 0) return;
	e.preventDefault();
	const el = e.currentTarget as HTMLElement;
	const { clientX, clientY, pointerId } = e;
	el.setPointerCapture(pointerId);
	const onMove = (ev: PointerEvent) => move(ev.clientX - clientX, ev.clientY - clientY, ev);
	const stop = () => {
		el.removeEventListener("pointermove", onMove);
		el.removeEventListener("pointerup", stop);
		el.removeEventListener("pointercancel", stop);
		done?.();
	};
	el.addEventListener("pointermove", onMove);
	el.addEventListener("pointerup", stop);
	el.addEventListener("pointercancel", stop);
}

/** The closest point within `reach`, or `t` itself. */
function pull(t: number, points: number[], reach: number): number {
	let best = t;
	let d = reach;
	for (const p of points) {
		if (Math.abs(p - t) < d) {
			d = Math.abs(p - t);
			best = p;
		}
	}
	return best;
}

/** Pull an output time onto the playhead, a cut or a click when it is within a few pixels. */
function snap(t: number, pps: number, skip?: string): number {
	const { tl, clicks, edit } = useEditor.getState();
	const near = 7 / pps;
	const points = [0, player.time, tl.duration, ...tl.segs.map((s) => s.outStart)];
	for (const c of clicks) if (tl.keeps(c)) points.push(tl.outAt(c));
	for (const z of edit?.zooms ?? []) if (z.id !== skip) points.push(tl.outAt(z.start), tl.outAt(z.end));
	return pull(t, points, near);
}

export function TimelinePanel() {
	const wrap = useRef<HTMLDivElement>(null);
	const playhead = useRef<HTMLDivElement>(null);
	const { pps: chosen, width, setWidth, setScroller, by } = useTimelineView();
	const project = useEditor((s) => s.project);
	const edit = useEditor((s) => s.edit);
	const derived = useEditor((s) => s.derived);
	const tl = useEditor((s) => s.tl);
	const selection = useEditor((s) => s.selection);
	const range = useEditor((s) => s.range);
	const { select, setRange, change } = useEditor.getState();
	const [left, setLeft] = useState(0);
	useThemeStamp();
	const strip = useEditor((s) => s.strip);
	const [waves, setWaves] = useState<{ mic: Peaks | null; system: Peaks | null }>({ mic: null, system: null });

	const pps = scaleOf(chosen, width, tl.duration);
	const media = project?.media;
	const id = project?.id;

	useEffect(() => {
		if (!id || !media) return;
		let live = true;
		setWaves({ mic: null, system: null });
		const count = Math.min(60, Math.max(8, Math.ceil(media.duration / 1.5)));
		const h = 96;
		ipc
			.filmstrip(id, count, h)
			.then(async (buf) => {
				const v = new DataView(buf);
				const w = v.getUint32(0, true);
				const rows = v.getUint32(4, true);
				const image = await createImageBitmap(new ImageData(new Uint8ClampedArray(buf, 8), w, rows));
				if (live) useEditor.setState({ strip: { image, count, w: w / count, h: rows } });
			})
			.catch(useApp.getState().fail);
		const buckets = Math.min(400_000, Math.ceil(media.duration * 200));
		for (const track of ["mic", "system"] as const) {
			if (track === "mic" ? !media.hasMic : !media.hasSystem) continue;
			ipc
				.waveform(id, track, buckets)
				.then((b) => live && setWaves((o) => ({ ...o, [track]: new Uint8Array(b) })))
				.catch(useApp.getState().fail);
		}
		return () => {
			live = false;
		};
	}, [id, media]);

	useEffect(() => {
		const el = wrap.current;
		if (!el) return;
		setScroller(el);
		const o = new ResizeObserver(() => setWidth(el.clientWidth));
		o.observe(el);
		setWidth(el.clientWidth);
		const wheel = (e: WheelEvent) => {
			if (e.ctrlKey) {
				e.preventDefault();
				const { pps: p, width: w } = useTimelineView.getState();
				const at = (e.clientX - el.getBoundingClientRect().left + el.scrollLeft) / scaleOf(p, w, player.duration);
				by(Math.exp(-e.deltaY * 0.0022), at);
			} else if (!e.shiftKey && el.scrollWidth > el.clientWidth && el.scrollHeight <= el.clientHeight) {
				e.preventDefault();
				el.scrollLeft += e.deltaY + e.deltaX;
			}
		};
		el.addEventListener("wheel", wheel, { passive: false });
		return () => {
			o.disconnect();
			el.removeEventListener("wheel", wheel);
			setScroller(null);
		};
	}, [by, setScroller, setWidth]);

	useEffect(() => {
		const place = (t: number) => {
			const el = wrap.current;
			if (playhead.current) playhead.current.style.transform = `translateX(${t * pps}px)`;
			if (!el || !player.playing) return;
			const x = t * pps - el.scrollLeft;
			if (x > el.clientWidth - 40 || x < 0) el.scrollLeft = t * pps - 60;
		};
		place(player.time);
		return player.watchTime(place);
	}, [pps]);

	if (!edit || !media || !derived) return null;
	const total = Math.max(tl.duration * pps + TAIL, width);
	const at = (e: { clientX: number }) => {
		const el = wrap.current;
		return el ? (e.clientX - el.getBoundingClientRect().left + el.scrollLeft) / pps : 0;
	};

	const scrub = (e: PE) => {
		if (e.button !== 0) return;
		const from = at(e);
		if (e.shiftKey) {
			drag(e, (_x, _y, ev) => {
				const to = Math.min(Math.max(at(ev), 0), tl.duration);
				setRange({ from: Math.min(from, to), to: Math.max(from, to) });
			});
			return;
		}
		player.pause();
		player.seek(from);
		drag(e, (_x, _y, ev) => player.seek(at(ev)));
	};

	const lanes = { width, left, pps, tl };
	return (
		<section aria-label="Timeline" className="flex min-h-0 min-w-0 flex-1 flex-col bg-panel">
			<div className="flex h-10 shrink-0 items-center justify-between gap-4 border-b border-line px-2">
				<Transport />
				<div className="flex items-center gap-1">
					<JobOr />
					<IconButton icon="retake" label="Record this part again" keys="R" onClick={retake} />
					<span className="mx-1 h-4 w-px bg-line" />
					<IconButton icon="split" label="Split at playhead" keys="S" onClick={split} />
					<IconButton icon="lens" label="Add zoom at playhead" keys="Z" onClick={zoomHere} />
					<IconButton
						icon="trash"
						label="Delete selection"
						keys="Delete"
						disabled={!selection && !range}
						onClick={removeSelected}
					/>
					<span className="mx-1 h-4 w-px bg-line" />
					<IconButton icon="minus" label="Zoom timeline out" keys="-" disabled={!chosen} onClick={() => by(1 / 1.4)} />
					<IconButton icon="fit" label="Fit to window" keys="\" onClick={() => useTimelineView.getState().fit()} />
					<IconButton icon="plus" label="Zoom timeline in" keys="+" onClick={() => by(1.4)} />
				</div>
			</div>
			<div className="flex min-h-0 flex-1 overflow-y-auto overflow-x-hidden">
				<div className="w-[116px] shrink-0 border-r border-line">
					<div style={{ height: RULER }} className="border-b border-line" />
					<Head icon="steps" name="Steps" h={STEPS} />
					<Head icon="display" name="Screen" h={FILM + 10} />
					<Head icon="lens" name="Zoom" h={LENS + 6} />
					{media.hasMic && <SoundHead track="mic" />}
					{media.hasSystem && <SoundHead track="system" />}
				</div>
				<div
					ref={wrap}
					data-testid="timeline"
					className="relative min-w-0 flex-1 overflow-x-auto overflow-y-hidden bg-well"
					onScroll={(e) => setLeft(e.currentTarget.scrollLeft)}
				>
					<div className="relative min-h-full overflow-hidden" style={{ width: total }}>
						<Ruler width={width} left={left} pps={pps} onPointerDown={scrub} />
						<StepLane pps={pps} at={at} />
						<div className="relative" style={{ height: FILM + 10, paddingTop: 5 }}>
							<Lane height={FILM} draw={(c) => drawFilm(c, { ...lanes, height: FILM }, strip, media.duration, css("--clip"))} />
							<CoverMarks pps={pps} />
							{tl.segs.map((s) => (
								<Fragment key={s.id}>
									{clipBlock({
										x: s.outStart * pps,
										w: s.outLen * pps,
										id: s.id,
										selected: selection?.kind === "clip" && selection.id === s.id,
									})}
								</Fragment>
							))}
						</div>
						{/* biome-ignore lint/a11y/noStaticElementInteractions: an empty lane is a drop area; the Z key does the same */}
						<div
							className="relative border-y border-line bg-track"
							style={{ height: LENS + 6 }}
							onDoubleClick={(e) => {
								if (e.target !== e.currentTarget) return;
								player.seek(at(e));
								zoomHere();
							}}
							onPointerDown={(e) => {
								if (e.target === e.currentTarget) select(null);
							}}
						>
							<Marks pps={pps} />
							{!edit.zooms.length && (
								<p className="pointer-events-none sticky left-0 w-max px-4 pt-7 text-ink3">
									Double-click here or press Z to add a zoom.
								</p>
							)}
							{edit.zooms.map((z) => (
								<Fragment key={z.id}>
									{lensBlock({
										zoom: z,
										lens: derived.lenses.find((l) => l.id === z.id),
										selected: selection?.kind === "zoom" && selection.id === z.id,
									})}
								</Fragment>
							))}
						</div>
						{(["mic", "system"] as const).map(
							(t) =>
								(t === "mic" ? media.hasMic : media.hasSystem) && (
									<div key={t} style={{ height: WAVE + 6, paddingTop: 3 }}>
										<Lane
											height={WAVE}
											faded={t === "mic" ? edit.audio.micMuted : edit.audio.systemMuted}
											draw={(c) =>
												drawWave(
													c,
													{ ...lanes, height: WAVE },
													waves[t],
													media.duration,
													edit.audio[t],
													css("--wave"),
													css("--track"),
												)
											}
										/>
									</div>
								),
						)}
						{range && (
							<div
								className="pointer-events-none absolute inset-y-0 border-x border-ink bg-ink/15"
								style={{ left: range.from * pps, width: Math.max((range.to - range.from) * pps, 1) }}
							>
								<div className="pointer-events-auto absolute top-[29px] left-1/2 flex -translate-x-1/2 items-center gap-1 rounded-ctl bg-ink py-0.5 pr-0.5 pl-2 text-on-ink">
									<span className="tc text-[10.5px]">{(range.to - range.from).toFixed(2)}s</span>
									<button
										type="button"
										className="flex h-5 items-center gap-1 rounded-[4px] px-1.5 text-label font-strong hover:bg-on-ink/15"
										onClick={removeSelected}
									>
										Delete
									</button>
									<button
										type="button"
										className="flex h-5 items-center gap-1 rounded-[4px] px-1.5 text-label font-strong hover:bg-on-ink/15"
										onClick={retake}
									>
										Retake
									</button>
									<button
										type="button"
										aria-label="Clear range"
										className="flex size-5 items-center justify-center rounded-[4px] hover:bg-on-ink/15"
										onClick={() => setRange(null)}
									>
										<Icon name="close" size={12} />
									</button>
								</div>
							</div>
						)}
						<div ref={playhead} data-testid="playhead" className="pointer-events-none absolute inset-y-0 left-0 z-10 w-0">
							<div className="absolute inset-y-0 -left-px w-[2px] bg-ink shadow-[0_0_0_1px_var(--well)]" />
							<div className="absolute top-0 -left-px h-[13px] w-[9px] rounded-r-[4px] bg-ink" />
						</div>
					</div>
				</div>
			</div>
		</section>
	);

	// Plain functions, not components: a new component type per render would drop a drag half way.
	function clipBlock({ x, w, id, selected }: { x: number; w: number; id: string; selected: boolean }) {
		const c = edit?.clips.find((c) => c.id === id);
		if (!c || !edit || !media) return null;
		const trim = (edge: "start" | "end") => (e: PE) => {
			e.stopPropagation();
			select({ kind: "clip", id });
			const first = c[edge];
			const base = edit;
			// Points in the recording stay put while the timeline closes up behind the trim.
			const points = [tl.srcAt(player.time), ...useEditor.getState().clicks, ...edit.zooms.flatMap((z) => [z.start, z.end])];
			drag(e, (dx) => {
				// Trimming is measured in source seconds, so the handle tracks the pointer at any speed.
				const src = pull(first + (dx / pps) * c.speed, points, (7 / pps) * c.speed);
				change(trimClip(base, id, edge, src, media.duration), `trim-${id}-${edge}`);
			});
		};
		return (
			<Menu
				items={[
					{ label: "Split at playhead", keys: "S", run: split },
					...SPEEDS.filter((s) => [0.5, 1, 1.5, 2, 4, 8].includes(s)).map((s) => ({
						label: s === 1 ? "Normal speed" : `Play at ${s}x`,
						on: c.speed === s,
						run: () => change(setClip(edit, id, { speed: s })),
					})),
					{
						label: "Delete",
						keys: "Delete",
						off: edit.clips.length < 2,
						run: () => {
							select({ kind: "clip", id });
							removeSelected();
						},
					},
				]}
			>
				<button
					type="button"
					data-testid="clip"
					aria-pressed={selected}
					aria-label={`Clip from ${timecode(c.start)} to ${timecode(c.end)}, speed ${c.speed}x`}
					className={`absolute top-[5px] rounded-[5px] outline-offset-0 ${selected ? "shadow-[inset_0_0_0_2px_var(--ink),0_0_0_1px_var(--well)]" : "shadow-[inset_0_0_0_1px_rgb(0_0_0/0.25)] hover:shadow-[inset_0_0_0_1px_var(--ink2)]"}`}
					style={{ left: x, width: Math.max(w - 1, 3), height: FILM }}
					onPointerDown={(e) => {
						if (e.button !== 0) return;
						setRange(null);
						select({ kind: "clip", id });
						player.pause();
						player.seek(at(e));
					}}
					onClick={(e) => {
						if (e.detail) return;
						setRange(null);
						select({ kind: "clip", id });
						openPanel();
					}}
				>
					{c.speed !== 1 && w > 34 && (
						<span className="tc absolute bottom-1 left-1.5 rounded-[3px] bg-black/75 px-1 text-[10px] text-white">
							{c.speed}x{c.ramp ? " eased" : ""}
						</span>
					)}
					{w > 24 &&
						(["start", "end"] as const).map((edge) => (
							<span
								key={edge}
								data-testid={`trim-${edge}`}
								onPointerDown={trim(edge)}
								className={`group absolute inset-y-0 w-2.5 cursor-ew-resize ${edge === "start" ? "left-0" : "right-0"}`}
							>
								<span
									className={`absolute inset-y-2 w-[3px] rounded-full bg-white shadow-[0_0_2px_rgb(0_0_0/0.8)] transition-opacity duration-[120ms] group-hover:opacity-100 ${selected ? "opacity-90" : "opacity-0"} ${edge === "start" ? "left-[3px]" : "right-[3px]"}`}
								/>
							</span>
						))}
				</button>
			</Menu>
		);
	}

	function lensBlock({ zoom: z, lens, selected }: { zoom: Zoom; lens?: Lens; selected: boolean }) {
		if (!edit || !media) return null;
		const a = tl.outAt(z.start);
		const b = tl.outAt(z.end);
		const w = (b - a) * pps;
		if (w < 1) return null;
		const h = LENS - 4;
		const y = (s: number) => h - 1 - rise(s) * (h - 8);
		const pts = lens?.scale ?? [1, z.scale, 1];
		const line = pts.map((s, i) => `${i ? "L" : "M"}${((i / (pts.length - 1)) * w).toFixed(1)} ${y(s).toFixed(1)}`).join("");
		const base = edit;
		const key = `zoom-${z.id}`;
		const grab = () => {
			setRange(null);
			select({ kind: "zoom", id: z.id });
		};
		const move = (e: PE) => {
			grab();
			drag(e, (dx) => {
				let from = snap(a + dx / pps, pps, z.id);
				const end = snap(b + dx / pps, pps, z.id);
				if (from === a + dx / pps && end !== b + dx / pps) from = end - (b - a);
				const s = tl.srcAt(from);
				change(placeZoom(base, z.id, s, s + (z.end - z.start), media.duration), key);
			});
		};
		const size = (edge: "start" | "end") => (e: PE) => {
			e.stopPropagation();
			grab();
			drag(e, (dx) => {
				const t = tl.srcAt(snap((edge === "start" ? a : b) + dx / pps, pps, z.id));
				change(
					edge === "start" ? placeZoom(base, z.id, t, z.end, media.duration) : placeZoom(base, z.id, z.start, t, media.duration),
					key,
				);
			});
		};
		const lift = (e: PE) => {
			e.stopPropagation();
			grab();
			drag(e, (_x, dy) => {
				const scale = Math.min(Math.max(z.scale * TOP_SCALE ** (-dy / (h - 8)), 1.1), 6);
				change(setZoom(base, z.id, { scale: Math.round(scale * 20) / 20 }), key);
			});
		};
		const nudge = (e: React.KeyboardEvent) => {
			const step = e.shiftKey ? 1 : 0.1;
			const dir = { ArrowLeft: -1, ArrowRight: 1 }[e.key];
			const up = { ArrowUp: 0.1, ArrowDown: -0.1 }[e.key];
			if (!dir && !up) return;
			e.preventDefault();
			e.stopPropagation();
			if (dir) change(placeZoom(edit, z.id, z.start + dir * step, z.end + dir * step, media.duration), key);
			if (up) change(setZoom(edit, z.id, { scale: Math.min(6, Math.max(1.1, Math.round((z.scale + up) * 10) / 10)) }), key);
		};
		// A gentle zoom is too flat to hold its label, so the label sits on top.
		const low = h - y(z.scale) < 22;
		return (
			<Menu
				items={[
					{ label: "Follow the pointer", on: z.mode === "follow", run: () => change(setZoom(edit, z.id, { mode: "follow" })) },
					{ label: "Stay on one spot", on: z.mode === "fixed", run: () => change(setZoom(edit, z.id, { mode: "fixed" })) },
					...[1.5, 2, 3].map((s) => ({
						label: `Zoom to ${s}x`,
						on: z.scale === s,
						run: () => change(setZoom(edit, z.id, { scale: s })),
					})),
					{ label: "Delete", keys: "Delete", run: () => change(removeZoom(edit, z.id)) },
				]}
			>
				<button
					type="button"
					data-testid="zoom"
					aria-pressed={selected}
					aria-label={`Zoom to ${z.scale.toFixed(1)}x from ${timecode(a)} to ${timecode(b)}. Arrow keys move it, up and down change the zoom.`}
					className="group absolute top-[3px] cursor-grab rounded-[4px] outline-offset-0 active:cursor-grabbing"
					style={{ left: a * pps, width: w, height: h + 3 }}
					onPointerDown={move}
					onKeyDown={nudge}
					onFocus={() => select({ kind: "zoom", id: z.id })}
					onClick={(e) => e.detail === 0 && openPanel()}
				>
					<svg aria-hidden="true" className="absolute inset-0 overflow-visible" width={w} height={h + 3}>
						<path
							d={`${line}L${w} ${h + 3}L0 ${h + 3}Z`}
							className={`transition-[fill] duration-[120ms] ${selected ? "fill-ink" : "fill-(--lens) group-hover:fill-ink3"}`}
							fillOpacity={selected ? 0.92 : 0.75}
						/>
						<path d={line} fill="none" stroke="var(--ink)" strokeWidth={selected ? 2 : 1.5} strokeLinejoin="round" />
					</svg>
					{w > 40 && (
						<span
							data-testid="lens-top"
							onPointerDown={lift}
							className="absolute left-1/2 flex h-4 w-14 -translate-x-1/2 cursor-ns-resize items-start justify-center"
							style={{ top: Math.max(y(z.scale) - 5, 0) }}
						>
							<span
								className={`mt-1 h-[3px] w-6 rounded-full bg-ink transition-opacity duration-[120ms] group-hover:opacity-100 ${selected ? "opacity-100" : "opacity-0"}`}
							/>
						</span>
					)}
					{w > 34 && (
						<span
							className={`tc pointer-events-none absolute inset-x-0 text-center text-[11px] leading-4 font-strong ${selected && !low ? "text-on-ink" : "text-ink"}`}
							style={{ top: low ? y(z.scale) - 19 : h - 18 }}
						>
							{z.scale.toFixed(z.scale % 1 && (z.scale * 10) % 1 ? 2 : 1)}x
						</span>
					)}
					{(["start", "end"] as const).map((edge) => (
						<span
							key={edge}
							data-testid={`zoom-${edge}`}
							onPointerDown={size(edge)}
							className={`absolute inset-y-0 w-2 cursor-ew-resize ${edge === "start" ? "left-0" : "right-0"}`}
						/>
					))}
				</button>
			</Menu>
		);
	}
}

const css = (name: string) => getComputedStyle(document.documentElement).getPropertyValue(name).trim();

type Entry = { label: string; keys?: string; on?: boolean; off?: boolean; run: () => void };

export function Menu({ items, children }: { items: Entry[]; children: ReactNode }) {
	return (
		<ContextMenu.Root>
			<ContextMenu.Trigger render={<div className="contents" />}>{children}</ContextMenu.Trigger>
			<ContextMenu.Portal>
				<ContextMenu.Positioner className="z-50">
					<ContextMenu.Popup className="pop min-w-48 p-1">
						{items.map((i) => (
							<ContextMenu.Item key={i.label} disabled={i.off} onClick={i.run} className="item">
								<span className="w-3.5">{i.on && <Icon name="check" size={13} />}</span>
								<span className="flex-1">{i.label}</span>
								{i.keys && <span className="kbd">{i.keys}</span>}
							</ContextMenu.Item>
						))}
					</ContextMenu.Popup>
				</ContextMenu.Positioner>
			</ContextMenu.Portal>
		</ContextMenu.Root>
	);
}

function Lane({ height, draw, faded }: { height: number; draw: (c: HTMLCanvasElement) => void; faded?: boolean }) {
	const ref = useRef<HTMLCanvasElement>(null);
	// Painted with every timeline render: scrolling, edits and theme changes all pass through here.
	useLayoutEffect(() => {
		if (ref.current) draw(ref.current);
	});
	return <canvas ref={ref} className={`sticky left-0 block ${faded ? "opacity-30" : ""}`} style={{ height }} />;
}

function Ruler({
	width,
	left,
	pps,
	onPointerDown,
}: {
	width: number;
	left: number;
	pps: number;
	onPointerDown: (e: PE) => void;
}) {
	const step = rulerStep(pps);
	const from = Math.floor(left / pps / step);
	const to = Math.ceil((left + width) / pps / step);
	const ticks = [];
	for (let i = Math.max(from, 0); i <= to; i++) ticks.push(i * step);
	return (
		<div
			data-testid="ruler"
			onPointerDown={onPointerDown}
			className="relative cursor-text border-b border-line bg-panel"
			style={{ height: RULER }}
			title="Drag to scrub. Hold Shift and drag to mark a range."
		>
			{ticks.map((t) => (
				<div key={t} className="absolute top-0 h-full" style={{ left: t * pps }}>
					<span className="absolute bottom-0 h-2 w-px bg-ink3" />
					<span className="tc absolute top-[5px] left-2.5 text-[10px] text-ink3">{tick(t, step)}</span>
					{[1, 2, 3, 4].map((k) => (
						<span key={k} className="absolute bottom-0 h-1 w-px bg-line" style={{ left: (k * step * pps) / 5 }} />
					))}
				</div>
			))}
		</div>
	);
}

/** The demo as named steps. Dragging an edge moves where a step begins. */
function StepLane({ pps, at }: { pps: number; at: (e: { clientX: number }) => number }) {
	const edit = useEditor((s) => s.edit);
	const tl = useEditor((s) => s.tl);
	const selection = useEditor((s) => s.selection);
	const job = useEditor((s) => s.job);
	if (!edit) return null;
	const { select, change, setRange } = useEditor.getState();
	const list = shownSteps(edit.steps, tl);
	return (
		<div data-testid="steps" className="relative border-b border-line bg-track" style={{ height: STEPS }}>
			{!list.length && (
				<div className="sticky left-0 flex h-full w-max items-center gap-3 px-3 text-ink3">
					{job?.kind === "steps" ? (
						<span role="status">Naming the steps, {Math.round(job.part * 100)}%</span>
					) : (
						<button
							type="button"
							className="h-6 rounded-[4px] px-1 font-mid text-ink underline decoration-ink3 underline-offset-4 hover:decoration-ink"
							disabled={!!job}
							onClick={() => void findSteps()}
						>
							Find the steps
						</button>
					)}
					{!job && <span>to record one of them again later, or to write a guide.</span>}
				</div>
			)}
			{list.map(({ step, n, from, to }) => {
				const on = selection?.kind === "step" && selection.id === step.id;
				return (
					<button
						key={step.id}
						type="button"
						data-testid="step"
						aria-pressed={on}
						aria-label={`${n} ${step.title}, step from ${timecode(from)} to ${timecode(to)}`}
						title={step.title}
						className={`absolute inset-y-[3px] flex items-center gap-1.5 overflow-hidden rounded-[4px] px-2 text-left text-label -outline-offset-2 transition-colors duration-[120ms] ${on ? "bg-ink text-on-ink" : "bg-raised hover:bg-raised-hi"}`}
						style={{ left: from * pps + 1, width: Math.max((to - from) * pps - 2, 2) }}
						onClick={(e) => {
							setRange(null);
							select({ kind: "step", id: step.id });
							player.pause();
							player.seek(from);
							if (e.detail === 0) openPanel();
						}}
					>
						<span className={`tc text-[10.5px] ${on ? "" : "text-ink3"}`}>{n}</span>{" "}
						<span className="truncate">{step.title}</span>
					</button>
				);
			})}
			{list.slice(1).map(({ step, from }) => (
				<span
					key={step.id}
					aria-hidden="true"
					data-testid="step-edge"
					className="absolute inset-y-0 w-2 -translate-x-1 cursor-ew-resize"
					style={{ left: from * pps }}
					onPointerDown={(e) => {
						const base = edit;
						drag(e, (_x, _y, ev) => change(moveStep(base, step.id, tl.srcAt(at(ev))), `edge-${step.id}`));
					}}
				/>
			))}
		</div>
	);
}

function JobOr() {
	const job = useEditor((s) => s.job);
	if (job?.kind !== "tidy")
		return (
			<Tip label="Cut pauses and speed up waits" keys="T">
				<button type="button" className="ctl ctl-plain" disabled={!!job} onClick={() => void tidy()}>
					<Icon name="tidy" />
					Tidy
				</button>
			</Tip>
		);
	return (
		<span role="status" className="flex items-center gap-2 pl-2 text-ink2">
			Looking for pauses <span className="tc text-[11px]">{Math.round(job.part * 100)}%</span>
			<Button onClick={() => void ipc.cancelJob()}>Stop</Button>
		</span>
	);
}

/** Where something is hidden, along the top of the picture lane. */
function CoverMarks({ pps }: { pps: number }) {
	const covers = useEditor((s) => s.edit?.covers);
	const tl = useEditor((s) => s.tl);
	return (
		<div aria-hidden="true" className="pointer-events-none absolute inset-x-0 top-0 z-[1]">
			{covers
				?.filter((c) => c.on)
				.map((c) => ({ id: c.id, a: tl.outAt(c.start), b: tl.outAt(c.end) }))
				.filter((c) => c.b > c.a)
				.map((c) => (
					<span
						key={c.id}
						className="absolute top-px h-[3px] rounded-full bg-ink"
						style={{ left: c.a * pps, width: Math.max((c.b - c.a) * pps, 3) }}
					/>
				))}
		</div>
	);
}

/** Clicks, shortcuts and typing along the floor of the zoom lane: the reasons to zoom. */
function Marks({ pps }: { pps: number }) {
	const { clicks, keys, typing, tl } = useEditor();
	const items = useMemo(
		() => ({
			clicks: clicks.filter((c) => tl.keeps(c)).map((c) => tl.outAt(c)),
			keys: keys.filter((k) => tl.keeps(k[0])).map((k) => [tl.outAt(k[0]), k[1]] as const),
			typing: typing.map(([a, b]) => [tl.outAt(a), tl.outAt(b)] as const).filter(([a, b]) => b > a),
		}),
		[clicks, keys, typing, tl],
	);
	return (
		<div aria-hidden="true" className="pointer-events-none absolute inset-0">
			{items.typing.map(([a, b]) => (
				<span
					key={a}
					className="absolute bottom-1 h-[3px] rounded-full bg-ink3/70"
					style={{ left: a * pps, width: (b - a) * pps }}
				/>
			))}
			{items.clicks.map((t) => (
				<span key={t} className="absolute bottom-[2px] -ml-[2.5px] size-[5px] rounded-full bg-ink2" style={{ left: t * pps }} />
			))}
			{items.keys.map(([t, label]) => (
				<span
					key={`${t}${label}`}
					className="tc absolute top-1 border-l-2 border-ink3 pl-1 text-[10px] leading-3 whitespace-nowrap text-ink3"
					style={{ left: t * pps }}
				>
					{label}
				</span>
			))}
		</div>
	);
}

function Head({ icon, name, h, children }: { icon: IconName; name: string; h: number; children?: ReactNode }) {
	return (
		<div className="flex items-center gap-2 border-b border-line px-3 text-ink2" style={{ height: h }}>
			<Icon name={icon} />
			<span className="flex-1 text-label">{name}</span>
			{children}
		</div>
	);
}

function SoundHead({ track }: { track: "mic" | "system" }) {
	const edit = useEditor((s) => s.edit);
	if (!edit) return null;
	const key = track === "mic" ? "micMuted" : "systemMuted";
	const off = edit.audio[key];
	const name = track === "mic" ? "Voice" : "System";
	return (
		<Head icon={track === "mic" ? "mic" : "sound"} name={name} h={WAVE + 6}>
			<Tip label={off ? `Turn ${name.toLowerCase()} sound on` : `Mute ${name.toLowerCase()} sound`}>
				<button
					type="button"
					aria-pressed={off}
					aria-label={`Mute ${name.toLowerCase()} sound`}
					className={`flex size-5 items-center justify-center rounded-[4px] text-[11px] font-strong ${off ? "bg-ink text-on-ink" : "text-ink3 hover:bg-raised-hi hover:text-ink"}`}
					onClick={() => useEditor.getState().change({ ...edit, audio: { ...edit.audio, [key]: !off } })}
				>
					M
				</button>
			</Tip>
		</Head>
	);
}

/** Changes when the colours do, so the canvases are painted again. */
function useThemeStamp() {
	const [n, setN] = useState(0);
	useEffect(() => {
		const f = () => setN((n) => n + 1);
		window.addEventListener("themechange", f);
		return () => window.removeEventListener("themechange", f);
	}, []);
	return n;
}
