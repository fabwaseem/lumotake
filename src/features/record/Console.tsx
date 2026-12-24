// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { useQuery } from "@tanstack/react-query";
import { type ReactNode, useEffect, useRef, useState } from "react";
import { Button, Segments, Select, Switch } from "@/components/ui/controls";
import { Icon, type IconName } from "@/components/ui/icons";
import { useApp } from "@/lib/app";
import { useBlobUrl } from "@/lib/blob";
import { ipc, message, picture } from "@/lib/ipc";
import { clock } from "@/lib/time";
import type { Display, Pick, Win } from "@/lib/types";
import { setPrefs, startRecording, useConsole } from "./record";

/** The left rail: everything that decides what the next recording contains. */
export function Console() {
	const prefs = useApp((s) => s.boot?.settings.record);
	const hotkey = useApp((s) => s.boot?.settings.hotkeyRecord);
	const recording = useApp((s) => s.recording);
	const { problem, starting, retake, set, window: win, region } = useConsole();
	const sources = useQuery({ queryKey: ["sources"], queryFn: ipc.sources, refetchInterval: 4000, enabled: !recording });
	if (!prefs) return null;
	const ready =
		prefs.mode === "display" ||
		(prefs.mode === "window" ? !!sources.data?.windows.some((w) => w.id === win && !w.minimized) : !!region);
	return (
		<aside aria-label="New recording" className="flex w-[340px] shrink-0 flex-col border-r border-line bg-panel">
			<div className="shrink-0 px-4 pt-4 pb-3">
				<h2 className="mb-3 text-head">{retake ? "Record it again" : "New recording"}</h2>
				{retake && (
					<div data-testid="retake" className="mb-3 rounded-ctl bg-track px-3 py-2.5 shadow-[inset_0_0_0_1px_var(--line)]">
						{retake.step && <p className="mb-1 font-strong [overflow-wrap:anywhere]">{retake.step}</p>}
						<p>
							{retake.length > 0.05
								? `Replaces ${retake.length.toFixed(1)} s at ${clock(retake.at)} in `
								: `Goes in at ${clock(retake.at)} in `}
							<span className="font-strong [overflow-wrap:anywhere]">{retake.name}</span>
						</p>
						{retake.voice && (
							<div className="mt-1.5">
								<Switch
									label="Keep the voice that is there"
									checked={retake.keep}
									onChange={(keep) => set({ retake: { ...retake, keep } })}
								/>
							</div>
						)}
						<p className="mt-1 text-label text-ink2">
							{retake.keep
								? "Only the screen is recorded. It is fitted to the old voice, so nothing after it moves."
								: "The take can be longer or shorter. Everything around it stays as it is."}
						</p>
						<Button
							className="mt-2"
							disabled={recording}
							onClick={() => {
								set({ retake: null });
								useApp.getState().set({ view: { name: "editor", id: retake.id } });
							}}
						>
							Keep the old part
						</Button>
					</div>
				)}
				<Segments
					label="What to record"
					value={prefs.mode}
					onChange={(mode) => setPrefs({ mode })}
					items={[
						{ value: "display", label: "Screen", icon: "display" },
						{ value: "window", label: "Window", icon: "window" },
						{ value: "region", label: "Area", icon: "region" },
					]}
				/>
			</div>
			<div className="min-h-[132px] flex-1 overflow-y-auto border-y border-line bg-well p-3">
				{sources.isError ? (
					<Note>
						{message(sources.error)}
						<Button className="mt-3" onClick={() => void sources.refetch()}>
							Try again
						</Button>
					</Note>
				) : !sources.data ? (
					<div className="skeleton aspect-video rounded-[3px]" />
				) : prefs.mode === "display" ? (
					<Displays list={sources.data.displays} />
				) : prefs.mode === "window" ? (
					<Windows list={sources.data.windows} />
				) : (
					<Area displays={sources.data.displays} />
				)}
			</div>
			{!retake?.keep && <Inputs />}
			<div className="shrink-0 border-t border-line p-4">
				{problem && (
					<p role="alert" className="mb-3 flex gap-2 text-caution">
						<Icon name="warn" className="mt-px shrink-0" />
						{problem}
					</p>
				)}
				<button
					type="button"
					data-testid="record"
					disabled={!ready || starting || recording}
					className="flex h-11 w-full items-center justify-center gap-2.5 rounded-ctl bg-tally text-head font-strong text-tally-ink transition-[filter,opacity] duration-[120ms] hover:brightness-110 active:brightness-90 disabled:opacity-40 disabled:brightness-100"
					onClick={() => void startRecording()}
				>
					<span className="size-2.5 rounded-full bg-current" />
					{recording ? "Recording" : starting ? "Starting" : retake ? "Record the new take" : "Record"}
				</button>
				<p className="mt-2 text-center text-label text-ink3">
					{ready ? (
						hotkey ? (
							<>
								<span className="kbd text-ink2">{hotkey}</span> starts and stops from anywhere
							</>
						) : (
							"Set a shortcut in Settings to start from anywhere"
						)
					) : prefs.mode === "window" ? (
						"Choose a window above"
					) : (
						"Draw an area above"
					)}
				</p>
			</div>
		</aside>
	);
}

const Note = ({ children }: { children: ReactNode }) => (
	<div className="flex h-full min-h-24 flex-col items-center justify-center px-4 text-center text-ink2">{children}</div>
);

function Shot({ pick, ratio, icon }: { pick: Pick; ratio: number; icon: IconName }) {
	const key = pick.kind === "region" ? JSON.stringify(pick) : pick.id;
	const { data } = useQuery({
		queryKey: ["shot", pick.kind, key],
		queryFn: () => ipc.sourceThumb(pick),
		staleTime: 15_000,
		refetchOnWindowFocus: true,
		retry: false,
	});
	const url = useBlobUrl(data);
	return (
		<span className="flex w-full items-center justify-center overflow-hidden bg-track text-ink3" style={{ aspectRatio: ratio }}>
			{url ? <img src={url} alt="" className="size-full object-contain" draggable={false} /> : <Icon name={icon} size={20} />}
		</span>
	);
}

function Tile({
	on,
	title,
	sub,
	onClick,
	children,
	disabled,
}: {
	on: boolean;
	title: string;
	sub: string;
	onClick: () => void;
	children: ReactNode;
	disabled?: boolean;
}) {
	return (
		<button
			type="button"
			aria-pressed={on}
			disabled={disabled}
			title={title}
			className={`group block w-full overflow-hidden rounded-ctl bg-panel text-left outline-offset-0 transition-[outline-color] duration-[120ms] disabled:opacity-45 ${on ? "outline-2 outline-ink" : "outline-2 outline-transparent enabled:hover:outline-ink3"}`}
			onClick={onClick}
		>
			{children}
			<span className="block px-2 pt-1.5 pb-2">
				<span className="block truncate font-mid">{title}</span>
				<span className="block truncate text-label text-ink3">{sub}</span>
			</span>
		</button>
	);
}

function Displays({ list }: { list: Display[] }) {
	const { display, set } = useConsole();
	const chosen = list.find((d) => d.id === display) ?? list.find((d) => d.primary) ?? list[0];
	if (!list.length) return <Note>No display was found. Connect one and try again.</Note>;
	return (
		<div className={list.length > 2 ? "grid grid-cols-2 gap-2.5" : "flex flex-col gap-2.5"}>
			{list.map((d) => (
				<Tile
					key={d.id}
					on={d.id === chosen?.id}
					title={d.name}
					sub={`${d.width} x ${d.height}${d.primary ? ", main" : ""}`}
					onClick={() => set({ display: d.id })}
				>
					<Shot pick={{ kind: "display", id: d.id }} ratio={16 / 9} icon="display" />
				</Tile>
			))}
		</div>
	);
}

function Windows({ list }: { list: Win[] }) {
	const { window: id, set } = useConsole();
	if (!list.length) return <Note>No open windows to record. Open the app you want to show, then come back.</Note>;
	return (
		<div className="grid grid-cols-2 gap-2.5">
			{list.map((w) => (
				<Tile
					key={w.id}
					on={w.id === id}
					title={w.title}
					sub={w.minimized ? "Minimised, restore it first" : w.app}
					disabled={w.minimized}
					onClick={() => set({ window: w.id, problem: null })}
				>
					<Shot pick={{ kind: "window", id: w.id }} ratio={16 / 10} icon="window" />
				</Tile>
			))}
		</div>
	);
}

function Area({ displays }: { displays: Display[] }) {
	const { region, display } = useConsole();
	const { fail } = useApp.getState();
	const home = displays.find((d) => d.id === (region?.id ?? display)) ?? displays.find((d) => d.primary) ?? displays[0];
	if (!home) return <Note>No display was found. Connect one and try again.</Note>;
	const draw = (d: Display) => ipc.pickRegion(d.id).catch(fail);
	return (
		<div className="flex flex-col gap-2.5">
			<div className="relative overflow-hidden rounded-ctl bg-track" style={{ aspectRatio: home.width / home.height }}>
				{region && (
					<div
						className="absolute border-2 border-ink bg-ink/15"
						style={{
							left: `${(region.x / home.width) * 100}%`,
							top: `${(region.y / home.height) * 100}%`,
							width: `${(region.width / home.width) * 100}%`,
							height: `${(region.height / home.height) * 100}%`,
						}}
					/>
				)}
				{!region && <Note>Draw the part of the screen to record.</Note>}
			</div>
			{region && (
				<p className="tc text-center text-[11px] text-ink2">
					{region.width} x {region.height}
				</p>
			)}
			{displays.map((d) => (
				<Button key={d.id} icon="region" onClick={() => void draw(d)}>
					<span className="truncate">
						{region ? "Draw again" : "Draw area"}
						{displays.length > 1 ? ` on ${d.name}` : ""}
					</span>
				</Button>
			))}
		</div>
	);
}

function Inputs() {
	const prefs = useApp((s) => s.boot?.settings.record);
	const recording = useApp((s) => s.recording);
	const devices = useQuery({ queryKey: ["devices"], queryFn: ipc.devices, enabled: !recording });
	const [fault, setFault] = useState<{ mic: string | null; camera: string | null }>({ mic: null, camera: null });
	const meter = useRef<HTMLSpanElement>(null);
	const shown = useVisible();
	const { mic, micId, camera, cameraId } = prefs ?? { mic: false, micId: null, camera: false, cameraId: null };
	const live = shown && !recording && (mic || camera);

	useEffect(() => {
		if (!live) return;
		let on = true;
		let timer = 0;
		setFault({ mic: null, camera: null });
		const poll = async () => {
			try {
				const l = await ipc.levels();
				if (!on) return;
				if (meter.current) meter.current.style.transform = `scaleX(${Math.min(1, Math.sqrt(l.mic) * 1.3)})`;
				setFault((f) => (f.mic === l.micFault && f.camera === l.cameraFault ? f : { mic: l.micFault, camera: l.cameraFault }));
				timer = window.setTimeout(poll, 60);
			} catch (e) {
				if (on) setFault({ mic: message(e), camera: null });
			}
		};
		ipc.monitor(mic, micId, camera, cameraId).then(poll, (e) => {
			if (on) setFault(mic ? { mic: message(e), camera: null } : { mic: null, camera: message(e) });
		});
		return () => {
			on = false;
			clearTimeout(timer);
			// The microphone and camera are only on while this screen shows them.
			void ipc.monitor(false, null, false, null).catch(() => {});
		};
	}, [live, mic, micId, camera, cameraId]);

	if (!prefs) return null;
	const mics = devices.data?.mics ?? [];
	const cams = devices.data?.cameras ?? [];
	const auto = mics.find((m) => m.default)?.name;
	return (
		<div className="flex max-h-[46%] shrink-0 flex-col gap-1 overflow-y-auto px-4 py-3">
			<Line icon="mic" label="Microphone" on={mic} onChange={(mic) => setPrefs({ mic })} missing={!!devices.data && !mics.length}>
				<Select
					className="w-full"
					label="Microphone"
					value={micId && mics.some((m) => m.id === micId) ? micId : "default"}
					onChange={(v) => setPrefs({ micId: v === "default" ? null : v })}
					items={[
						{ value: "default", label: auto ? `Default: ${auto}` : "Windows default" },
						...mics.map((m) => ({ value: m.id, label: m.name })),
					]}
				/>
				<div aria-hidden="true" className="mt-1.5 h-[3px] overflow-hidden rounded-full bg-track">
					<span ref={meter} className="block h-full origin-left bg-ink2" style={{ transform: "scaleX(0)" }} />
				</div>
				<Fault text={fault.mic} />
			</Line>
			<Line
				icon="camera"
				label="Camera"
				on={camera}
				onChange={(camera) => setPrefs({ camera })}
				missing={!!devices.data && !cams.length}
			>
				<div className="flex gap-2">
					<CameraPreview live={live && camera && !fault.camera} />
					<Select
						className="min-w-0 flex-1"
						label="Camera"
						value={cameraId && cams.some((c) => c.id === cameraId) ? cameraId : (cams[0]?.id ?? "none")}
						onChange={(v) => setPrefs({ cameraId: v })}
						items={cams.map((c) => ({ value: c.id, label: c.name }))}
					/>
				</div>
				<Fault text={fault.camera} />
			</Line>
			<div className="flex min-h-8 items-center gap-2.5">
				<Icon name="sound" className="shrink-0 text-ink2" />
				<span className="flex-1">Computer sound</span>
				<Segments
					className="w-[150px]"
					label="Computer sound"
					value={prefs.system === "app" && prefs.mode !== "window" ? "all" : prefs.system}
					onChange={(system) => setPrefs({ system })}
					items={
						prefs.mode === "window"
							? [
									{ value: "off", label: "Off" },
									{ value: "all", label: "All" },
									{ value: "app", label: "App", tip: "Only the recorded app" },
								]
							: [
									{ value: "off", label: "Off" },
									{ value: "all", label: "On" },
								]
					}
				/>
			</div>
			<div className="flex min-h-8 items-center gap-2.5">
				<Icon name="keys" className="shrink-0 text-ink2" />
				<div className="flex-1">
					<Switch label="Shortcuts, never typing" checked={prefs.keys} onChange={(keys) => setPrefs({ keys })} />
				</div>
			</div>
			<div className="flex min-h-8 items-center gap-2.5">
				<Icon name="frames" className="shrink-0 text-ink2" />
				<span className="flex-1">Frame rate</span>
				<Segments
					className="w-[150px]"
					label="Frame rate"
					value={String(prefs.fps)}
					onChange={(v) => setPrefs({ fps: Number(v) })}
					items={[
						{ value: "30", label: "30 fps" },
						{ value: "60", label: "60 fps" },
					]}
				/>
			</div>
		</div>
	);
}

function Line({
	icon,
	label,
	on,
	onChange,
	missing,
	children,
}: {
	icon: IconName;
	label: string;
	on: boolean;
	onChange: (v: boolean) => void;
	missing: boolean;
	children: ReactNode;
}) {
	return (
		<div>
			<div className="flex min-h-8 items-center gap-2.5">
				<Icon name={icon} className="shrink-0 text-ink2" />
				<div className="flex-1">
					<Switch
						label={missing ? `${label}, none found` : label}
						checked={on && !missing}
						disabled={missing}
						onChange={onChange}
					/>
				</div>
			</div>
			{on && !missing && <div className="pt-0.5 pb-2 pl-[26px]">{children}</div>}
		</div>
	);
}

const Fault = ({ text }: { text: string | null }) =>
	text && (
		<p role="alert" className="mt-1.5 text-label text-caution">
			{text}
		</p>
	);

function CameraPreview({ live }: { live: boolean }) {
	const ref = useRef<HTMLCanvasElement>(null);
	useEffect(() => {
		if (!live) return;
		let on = true;
		let timer = 0;
		const draw = async () => {
			const img = await ipc
				.cameraFrame()
				.then(picture)
				.catch(() => null);
			const c = ref.current;
			if (!on || !c) return;
			if (img) {
				c.width = img.width;
				c.height = img.height;
				c.getContext("2d")?.putImageData(img, 0, 0);
			}
			timer = window.setTimeout(draw, 80);
		};
		void draw();
		return () => {
			on = false;
			clearTimeout(timer);
		};
	}, [live]);
	return (
		<canvas ref={ref} aria-label="Camera preview" className="h-[52px] w-[70px] -scale-x-100 rounded-ctl bg-track object-cover" />
	);
}

function useVisible() {
	const [v, setV] = useState(!document.hidden);
	useEffect(() => {
		const f = () => setV(!document.hidden);
		document.addEventListener("visibilitychange", f);
		return () => document.removeEventListener("visibilitychange", f);
	}, []);
	return v;
}
