// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { Tabs } from "@base-ui/react/tabs";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect, useRef, useState } from "react";
import { Button, Color, Group, IconButton, Modal, Segments, Select, Slider, Switch } from "@/components/ui/controls";
import { Icon } from "@/components/ui/icons";
import { DropMenu } from "@/components/ui/menu";
import { useApp } from "@/lib/app";
import { moveStep, removeStep, removeZoom, SPEEDS, setClip, setStep, setZoom, shownSteps } from "@/lib/edit";
import { askOpen } from "@/lib/files";
import { ipc } from "@/lib/ipc";
import { timecode } from "@/lib/time";
import type { Background, Style } from "@/lib/types";
import { autoZoom, clearSelection, removeSelected, retake, zoomHere } from "./actions";
import { PrivateTab } from "./Private";
import { player } from "./player";
import { useEditor } from "./store";

const LOOKS: { name: string; bg: Background }[] = [
	{ name: "Pine", bg: { kind: "gradient", from: "#2b3a42", to: "#8a9a8f", angle: 135 } },
	{ name: "Harbour", bg: { kind: "gradient", from: "#0f2f3a", to: "#4c8fa0", angle: 150 } },
	{ name: "Clay", bg: { kind: "gradient", from: "#5b2f22", to: "#d99a6c", angle: 140 } },
	{ name: "Moss", bg: { kind: "gradient", from: "#22301c", to: "#93a86a", angle: 130 } },
	{ name: "Dawn", bg: { kind: "gradient", from: "#d98f7a", to: "#f3dcc0", angle: 160 } },
	{ name: "Fjord", bg: { kind: "gradient", from: "#a9c0cc", to: "#eef2f1", angle: 145 } },
	{ name: "Ember", bg: { kind: "gradient", from: "#1b1412", to: "#7d3b26", angle: 120 } },
	{ name: "Steel", bg: { kind: "gradient", from: "#3a4046", to: "#9aa3aa", angle: 135 } },
	{ name: "Coal", bg: { kind: "solid", color: "#17191a" } },
	{ name: "Stone", bg: { kind: "solid", color: "#8f9496" } },
	{ name: "Paper", bg: { kind: "solid", color: "#eceae4" } },
	{ name: "White", bg: { kind: "solid", color: "#ffffff" } },
];

const paint = (b: Background) =>
	b.kind === "solid" ? b.color : b.kind === "gradient" ? `linear-gradient(${b.angle}deg, ${b.from}, ${b.to})` : "";

const same = (a: Background, b: Background) => JSON.stringify(a) === JSON.stringify(b);

export function Inspector() {
	const selection = useEditor((s) => s.selection);
	const tab = useEditor((s) => s.tab);
	const setTab = (tab: string) => useEditor.setState({ tab });
	const hasCam = useEditor((s) => !!s.project?.media.webcam);
	if (selection?.kind === "zoom") return <ZoomPanel id={selection.id} />;
	if (selection?.kind === "step") return <StepPanel key={selection.id} id={selection.id} />;
	if (selection) return <ClipPanel id={selection.id} />;
	return (
		<Tabs.Root value={tab} onValueChange={(v) => setTab(String(v))} className="flex h-full flex-col">
			<h2 className="sr-only">Look, sound and privacy</h2>
			<Tabs.List className="flex h-10 shrink-0 items-stretch border-b border-line px-2" aria-label="Look, sound and privacy">
				{(["frame", "pointer", "camera", "sound", "private"] as const).map((t) => (
					<Tabs.Tab
						key={t}
						value={t}
						className="flex-1 border-b-2 border-transparent pt-[2px] font-mid capitalize text-ink2 -outline-offset-2 transition-colors duration-[120ms] hover:text-ink data-[active]:border-ink data-[active]:text-ink"
					>
						{t}
					</Tabs.Tab>
				))}
			</Tabs.List>
			<div className="min-h-0 flex-1 overflow-y-auto">
				<Tabs.Panel value="frame">
					<FrameTab />
				</Tabs.Panel>
				<Tabs.Panel value="pointer">
					<PointerTab />
				</Tabs.Panel>
				<Tabs.Panel value="camera">
					{hasCam ? (
						<CameraTab />
					) : (
						<Empty text="This recording has no camera. Turn the camera on in the recording console to include one next time." />
					)}
				</Tabs.Panel>
				<Tabs.Panel value="sound">
					<SoundTab />
				</Tabs.Panel>
				<Tabs.Panel value="private">
					<PrivateTab />
				</Tabs.Panel>
			</div>
		</Tabs.Root>
	);
}

const Empty = ({ text }: { text: string }) => <p className="px-4 py-5 text-ink2">{text}</p>;

function useStyle() {
	return [useEditor((s) => s.edit?.style), useEditor((s) => s.style)] as const;
}

function FrameTab() {
	const [st, set] = useStyle();
	const id = useEditor((s) => s.project?.id);
	const [image, setImage] = useState<string | null>(null);
	if (!st || !id) return null;
	const bg = st.background;
	const choose = async () => {
		try {
			const path = await askOpen({
				title: "Choose a background picture",
				filters: [{ name: "Pictures", extensions: ["png", "jpg", "jpeg", "webp", "bmp"] }],
			});
			if (typeof path !== "string") return;
			const file = await ipc.importBackground(id, path);
			setImage(file);
			set({ background: { kind: "image", file, blur: 0 } });
		} catch (e) {
			useApp.getState().fail(e);
		}
	};
	const last = bg.kind === "image" ? bg.file : image;
	return (
		<>
			<Group title="Look" action={<Looks />}>
				<Segments
					label="Shape"
					value={st.aspect}
					// A wide recording inside a tall frame is too small to read, so tall starts filled.
					onChange={(aspect) => set({ aspect, fit: aspect === "tall" ? "fill" : "fit" })}
					items={[
						{ value: "source", label: "Original" },
						{ value: "wide", label: "16:9" },
						{ value: "tall", label: "9:16" },
						{ value: "square", label: "1:1" },
					]}
				/>
				{st.aspect !== "source" && (
					<Segments
						label="Fit"
						value={st.fit}
						onChange={(fit) => set({ fit })}
						items={[
							{ value: "fit", label: "Show everything" },
							{ value: "fill", label: "Fill the frame" },
						]}
					/>
				)}
			</Group>
			<Group title="Background">
				<div className="grid grid-cols-6 gap-1.5">
					{LOOKS.map((l) => (
						<button
							key={l.name}
							type="button"
							title={l.name}
							aria-label={`${l.name} background`}
							aria-pressed={same(bg, l.bg)}
							className={`aspect-[4/3] rounded-ctl shadow-[inset_0_0_0_1px_rgb(128_128_128/0.35)] outline-offset-2 transition-[outline-color] duration-[120ms] ${same(bg, l.bg) ? "outline-2 outline-ink" : "outline-2 outline-transparent hover:outline-ink3"}`}
							style={{ background: paint(l.bg) }}
							onClick={() => set({ background: l.bg })}
						/>
					))}
				</div>
				<Segments
					className="mt-2"
					label="Background kind"
					value={bg.kind}
					onChange={(kind) => {
						if (kind === "image") {
							if (last) set({ background: { kind, file: last, blur: 0 } });
							else void choose();
						} else if (kind === "solid") set({ background: { kind, color: bg.kind === "gradient" ? bg.from : "#17191a" } });
						else set({ background: { kind, from: bg.kind === "solid" ? bg.color : "#2b3a42", to: "#8a9a8f", angle: 135 } });
					}}
					items={[
						{ value: "solid", label: "Colour" },
						{ value: "gradient", label: "Blend" },
						{ value: "image", label: "Picture" },
					]}
				/>
				{bg.kind === "solid" && (
					<Color label="Colour" value={bg.color} onChange={(color) => set({ background: { ...bg, color } }, "bg")} />
				)}
				{bg.kind === "gradient" && (
					<>
						<Color label="From" value={bg.from} onChange={(from) => set({ background: { ...bg, from } }, "bg-from")} />
						<Color label="To" value={bg.to} onChange={(to) => set({ background: { ...bg, to } }, "bg-to")} />
						<Slider
							label="Angle"
							value={bg.angle}
							max={360}
							step={1}
							reset={135}
							format={(v) => `${Math.round(v)}°`}
							onChange={(angle) => set({ background: { ...bg, angle } }, "bg-angle")}
						/>
					</>
				)}
				{bg.kind === "image" && (
					<>
						<Slider label="Blur" value={bg.blur} reset={0} onChange={(blur) => set({ background: { ...bg, blur } }, "bg-blur")} />
						<Button icon="image" onClick={choose}>
							Choose another picture
						</Button>
					</>
				)}
			</Group>
			<Group title="Edges">
				<Slider label="Padding" value={st.padding} reset={0.4} onChange={(padding) => set({ padding }, "padding")} />
				<Slider label="Corners" value={st.radius} reset={0.35} onChange={(radius) => set({ radius }, "radius")} />
				<Slider label="Shadow" value={st.shadow} reset={0.5} onChange={(shadow) => set({ shadow }, "shadow")} />
				<Switch label="Motion blur on camera moves" checked={st.motionBlur} onChange={(motionBlur) => set({ motionBlur })} />
			</Group>
		</>
	);
}

/** Saved styles: apply, save, delete, or make the current one the default. */
function Looks() {
	const { data } = useQuery({ queryKey: ["styles"], queryFn: ipc.styles });
	const client = useQueryClient();
	const project = useEditor((s) => s.project?.id);
	const style = useEditor((s) => s.edit?.style);
	const { saveSettings, toast, fail } = useApp.getState();
	const [naming, setNaming] = useState(false);
	const [managing, setManaging] = useState(false);
	const [name, setName] = useState("");
	if (!project || !style) return null;
	const save = async () => {
		try {
			await ipc.saveStyle(project, name.trim(), style);
			await client.invalidateQueries({ queryKey: ["styles"] });
			setNaming(false);
			toast({ text: `Style "${name.trim()}" saved.` });
		} catch (e) {
			fail(e);
		}
	};
	const apply = (id: string) => ipc.applyStyle(project, id).then((s: Style) => useEditor.getState().style(s), fail);
	return (
		<>
			<DropMenu
				trigger={
					<button type="button" className="ctl ctl-plain -mr-2 px-2! text-ink2">
						Styles <Icon name="down" size={12} />
					</button>
				}
				items={[
					...(data?.length
						? [{ heading: "Your styles" }, ...data.map((s) => ({ label: s.name, run: () => void apply(s.id) })), "line" as const]
						: []),
					{
						label: "Save this style...",
						icon: "plus",
						run: () => {
							setName("");
							setNaming(true);
						},
					},
					{
						label: "Use for new recordings",
						icon: "star",
						// A picture belongs to one project, so the default keeps everything except the picture.
						run: () => {
							const plain = style.background.kind === "image" ? { ...style, background: LOOKS[0].bg } : style;
							saveSettings({ defaultStyle: plain });
							toast({ text: "New recordings will start with this style." });
						},
					},
					...(data?.length ? [{ label: "Delete styles...", icon: "trash" as const, run: () => setManaging(true) }] : []),
				]}
			/>
			<Modal
				open={naming}
				onOpenChange={setNaming}
				title="Save style"
				description="Frame, pointer, camera and key settings."
				width={360}
			>
				<form
					onSubmit={(e) => {
						e.preventDefault();
						if (name.trim()) void save();
					}}
				>
					<input
						autoFocus
						className="field"
						aria-label="Style name"
						placeholder="Product demo"
						maxLength={60}
						value={name}
						onChange={(e) => setName(e.target.value)}
					/>
					<div className="mt-4 flex justify-end">
						<Button type="submit" look="main" disabled={!name.trim()}>
							Save style
						</Button>
					</div>
				</form>
			</Modal>
			<Modal
				open={managing}
				onOpenChange={setManaging}
				title="Delete styles"
				description="Projects keep the look they already have."
				width={360}
			>
				<ul className="flex flex-col">
					{data?.map((s) => (
						<li key={s.id} className="flex h-9 items-center justify-between gap-2 border-b border-line last:border-0">
							<span className="truncate">{s.name}</span>
							<IconButton
								icon="trash"
								label={`Delete ${s.name}`}
								onClick={async () => {
									try {
										await ipc.deleteStyle(s.id);
										await client.invalidateQueries({ queryKey: ["styles"] });
										toast({
											text: `Style "${s.name}" deleted.`,
											action: {
												label: "Undo",
												run: () =>
													void ipc
														.saveStyle(project, s.name, s.style)
														.then(() => client.invalidateQueries({ queryKey: ["styles"] }), fail),
											},
										});
									} catch (e) {
										fail(e);
									}
								}}
							/>
						</li>
					))}
					{!data?.length && <li className="text-ink2">No saved styles left.</li>}
				</ul>
			</Modal>
		</>
	);
}

function PointerTab() {
	const [st, set] = useStyle();
	const n = useEditor((s) => s.keys.length);
	if (!st) return null;
	const c = st.cursor;
	const k = st.keys;
	const cur = (p: Partial<typeof c>, key?: string) => set({ cursor: { ...c, ...p } }, key);
	const keys = (p: Partial<typeof k>, key?: string) => set({ keys: { ...k, ...p } }, key);
	return (
		<>
			<Group title="Pointer">
				<Switch label="Show the pointer" checked={c.visible} onChange={(visible) => cur({ visible })} />
				<Slider
					label="Size"
					value={c.size}
					min={0.5}
					max={4}
					step={0.1}
					reset={1.6}
					disabled={!c.visible}
					format={(v) => `${v.toFixed(1)}x`}
					onChange={(size) => cur({ size }, "cur-size")}
				/>
				<Slider
					label="Smoothing"
					value={c.smoothing}
					reset={0.5}
					disabled={!c.visible}
					onChange={(smoothing) => cur({ smoothing }, "cur-smooth")}
				/>
				<Switch
					label="Hide it when it rests"
					checked={c.hideIdle}
					disabled={!c.visible}
					onChange={(hideIdle) => cur({ hideIdle })}
				/>
			</Group>
			<Group title="Clicks">
				<Switch label="Mark each click with a ring" checked={c.clicks} onChange={(clicks) => cur({ clicks })} />
				{c.clicks && <Color label="Ring" value={c.clickColor} onChange={(clickColor) => cur({ clickColor }, "ring")} />}
			</Group>
			<Group title="Shortcuts">
				<Switch
					label="Show pressed shortcuts"
					hint={n ? `${n} in this recording` : "None were pressed in this recording"}
					checked={k.visible}
					onChange={(visible) => keys({ visible })}
				/>
				<Switch
					label="Also show Enter, Tab and arrows"
					checked={k.special}
					disabled={!k.visible}
					onChange={(special) => keys({ special })}
				/>
				<Slider
					label="Size"
					value={k.size}
					min={0.6}
					max={2}
					step={0.1}
					reset={1}
					disabled={!k.visible}
					format={(v) => `${v.toFixed(1)}x`}
					onChange={(size) => keys({ size }, "key-size")}
				/>
				<p className="text-label text-ink3">Lumotake never stores what you type, only shortcuts such as Ctrl+S.</p>
			</Group>
		</>
	);
}

function CameraTab() {
	const [st, set] = useStyle();
	if (!st) return null;
	const w = st.webcam;
	const cam = (p: Partial<typeof w>, key?: string) => set({ webcam: { ...w, ...p } }, key);
	const corners = [
		["topLeft", "Top left"],
		["topRight", "Top right"],
		["bottomLeft", "Bottom left"],
		["bottomRight", "Bottom right"],
	] as const;
	return (
		<Group title="Camera">
			<Switch label="Show the camera" checked={w.visible} onChange={(visible) => cam({ visible })} />
			{w.visible && (
				<>
					<Segments
						label="Camera shape"
						value={w.shape}
						onChange={(shape) => cam({ shape })}
						items={[
							{ value: "circle", label: "Circle" },
							{ value: "rounded", label: "Rounded" },
							{ value: "rectangle", label: "Wide" },
						]}
					/>
					<div className="my-1 flex items-center gap-2">
						<span className="w-[88px] text-ink2">Position</span>
						<div className="grid h-[60px] w-24 grid-cols-2 gap-x-7 gap-y-3 rounded-ctl bg-track p-1.5 shadow-[inset_0_0_0_1px_var(--line)]">
							{corners.map(([c, label]) => (
								<button
									key={c}
									type="button"
									aria-label={label}
									title={label}
									aria-pressed={w.corner === c}
									className={`rounded-[3px] transition-colors duration-[120ms] ${w.corner === c ? "bg-ink" : "bg-raised-hi hover:bg-ink3"}`}
									onClick={() => cam({ corner: c })}
								/>
							))}
						</div>
					</div>
					<Slider label="Size" value={w.size} min={0.1} max={0.5} reset={0.24} onChange={(size) => cam({ size }, "cam-size")} />
					<Switch label="Mirror" checked={w.mirror} onChange={(mirror) => cam({ mirror })} />
					<Switch label="Shrink while zoomed in" checked={w.shrinkOnZoom} onChange={(shrinkOnZoom) => cam({ shrinkOnZoom })} />
				</>
			)}
		</Group>
	);
}

function SoundTab() {
	const edit = useEditor((s) => s.edit);
	const media = useEditor((s) => s.project?.media);
	const change = useEditor((s) => s.change);
	if (!edit || !media) return null;
	const a = edit.audio;
	const set = (p: Partial<typeof a>, key?: string) => change({ ...edit, audio: { ...a, ...p } }, key);
	if (!media.hasMic && !media.hasSystem) {
		return (
			<Empty text="This recording has no sound. Turn on the microphone or computer sound in the recording console next time." />
		);
	}
	return (
		<Group title="Levels">
			{media.hasMic && (
				<Slider label="Voice" value={a.mic} max={2} reset={1} disabled={a.micMuted} onChange={(mic) => set({ mic }, "mic")} />
			)}
			{media.hasSystem && (
				<Slider
					label="Computer"
					value={a.system}
					max={2}
					reset={0.8}
					disabled={a.systemMuted}
					onChange={(system) => set({ system }, "system")}
				/>
			)}
			{media.hasMic && <Switch label="Mute voice" checked={a.micMuted} onChange={(micMuted) => set({ micMuted })} />}
			{media.hasSystem && (
				<Switch label="Mute computer sound" checked={a.systemMuted} onChange={(systemMuted) => set({ systemMuted })} />
			)}
			<Switch
				label="Silence sped-up parts"
				hint="Otherwise they play faster at the same pitch."
				checked={a.muteFast}
				onChange={(muteFast) => set({ muteFast })}
			/>
		</Group>
	);
}

function PanelHead({ title, sub }: { title: string; sub: string }) {
	return (
		<header className="flex h-10 shrink-0 items-center gap-1 border-b border-line pr-2 pl-1.5">
			<IconButton icon="back" label="Back to look and sound" keys="Esc" onClick={() => useEditor.getState().select(null)} />
			<h2 className="flex-1 text-body font-strong">{title}</h2>
			<span className="tc text-[10.5px] text-ink3">{sub}</span>
		</header>
	);
}

function ZoomPanel({ id }: { id: string }) {
	const edit = useEditor((s) => s.edit);
	const tl = useEditor((s) => s.tl);
	const change = useEditor((s) => s.change);
	const z = edit?.zooms.find((z) => z.id === id);
	if (!edit || !z) return null;
	const set = (p: Partial<typeof z>, key?: string) => change(setZoom(edit, id, p), key && `${key}-${id}`);
	return (
		<div className="flex h-full flex-col">
			<PanelHead title="Zoom" sub={`${timecode(tl.outAt(z.start))} - ${timecode(tl.outAt(z.end))}`} />
			<div className="min-h-0 flex-1 overflow-y-auto">
				<Group title="Closeness">
					<Slider
						label="Zoom"
						value={z.scale}
						min={1.1}
						max={6}
						step={0.05}
						reset={2}
						format={(v) => `${v.toFixed(2)}x`}
						onChange={(scale) => set({ scale }, "scale")}
					/>
					<Slider
						label="Move in"
						value={z.easeIn}
						min={0.1}
						max={3}
						step={0.05}
						reset={0.8}
						format={(v) => `${v.toFixed(2)}s`}
						onChange={(easeIn) => set({ easeIn }, "in")}
					/>
					<Slider
						label="Move out"
						value={z.easeOut}
						min={0.1}
						max={3}
						step={0.05}
						reset={0.8}
						format={(v) => `${v.toFixed(2)}s`}
						onChange={(easeOut) => set({ easeOut }, "out")}
					/>
				</Group>
				<Group title="Aim">
					<Segments
						label="Aim"
						value={z.mode}
						onChange={(mode) => set({ mode })}
						items={[
							{ value: "follow", label: "Follow pointer" },
							{ value: "fixed", label: "One spot" },
						]}
					/>
					{z.mode === "fixed" ? (
						<Aim x={z.x} y={z.y} at={(z.start + z.end) / 2} onChange={(x, y) => set({ x, y }, "aim")} />
					) : (
						<p className="text-label text-ink3">The view keeps the pointer inside and moves only when it has to.</p>
					)}
				</Group>
				<div className="flex gap-2 px-4 py-3.5">
					<Button icon="lens" className="flex-1" onClick={() => void autoZoom()}>
						Redo all zooms
					</Button>
					<Button icon="trash" onClick={() => change(removeZoom(edit, id))}>
						Delete
					</Button>
				</div>
			</div>
		</div>
	);
}

function StepPanel({ id }: { id: string }) {
	const edit = useEditor((s) => s.edit);
	const tl = useEditor((s) => s.tl);
	const change = useEditor((s) => s.change);
	const s = edit?.steps.find((s) => s.id === id);
	const place = edit && shownSteps(edit.steps, tl).find((s) => s.step.id === id);
	if (!edit || !s) return null;
	return (
		// biome-ignore lint/a11y/noStaticElementInteractions: only listens for Escape from the fields inside
		<div
			className="flex h-full flex-col"
			onKeyDown={(e) => {
				if (e.key !== "Escape") return;
				e.preventDefault();
				clearSelection();
			}}
		>
			<PanelHead
				title={place ? `Step ${place.n}` : "Step"}
				sub={place ? `${timecode(place.from)} - ${timecode(place.to)}` : "Cut out"}
			/>
			<div className="min-h-0 flex-1 overflow-y-auto">
				<Group title="Name">
					<input
						aria-label="Step name"
						className="field"
						maxLength={120}
						value={s.title}
						onChange={(e) => change(setStep(edit, id, { title: e.target.value }), `step-${id}`)}
					/>
					<textarea
						aria-label="Note for the written guide"
						placeholder="Note for the written guide"
						className="field h-20! resize-none py-1.5!"
						maxLength={1000}
						value={s.note}
						onChange={(e) => change(setStep(edit, id, { note: e.target.value }), `note-${id}`)}
					/>
					<Switch
						label="Show step names in the video"
						checked={edit.style.steps}
						onChange={(steps) => useEditor.getState().style({ steps })}
					/>
				</Group>
				<Group title="Record it again">
					<p className="text-ink2">When your product changes, do only this step again. The rest of the video stays.</p>
					<Button look="main" icon="retake" className="mt-1 self-start" disabled={!place} onClick={retake}>
						Record this step
					</Button>
				</Group>
				<Group title="Picture for the guide">
					<div className="flex gap-2">
						<Button onClick={() => player.seek(tl.outAt(s.shot))}>Show it</Button>
						<Button onClick={() => change(setStep(edit, id, { shot: tl.srcAt(player.time) }))}>Use this moment</Button>
					</div>
				</Group>
				<div className="flex gap-2 px-4 py-3.5">
					<Button
						className="flex-1"
						disabled={edit.steps[0]?.id === id}
						onClick={() => change(moveStep(edit, id, tl.srcAt(player.time)))}
					>
						Begin at playhead
					</Button>
					<Button icon="trash" onClick={() => change(removeStep(edit, id))}>
						Delete
					</Button>
				</div>
			</div>
		</div>
	);
}

/** Pick the spot on a still of that moment. */
function Aim({ x, y, at, onChange }: { x: number; y: number; at: number; onChange: (x: number, y: number) => void }) {
	const strip = useEditor((s) => s.strip);
	const media = useEditor((s) => s.project?.media);
	const ref = useRef<HTMLCanvasElement>(null);
	useEffect(() => {
		const c = ref.current;
		if (!c || !strip || !media) return;
		c.width = strip.w;
		c.height = strip.h;
		const i = Math.min(strip.count - 1, Math.floor((at / media.duration) * strip.count));
		c.getContext("2d")?.drawImage(strip.image, i * strip.w, 0, strip.w, strip.h, 0, 0, strip.w, strip.h);
	}, [strip, media, at]);
	if (!media) return null;
	const put = (e: React.PointerEvent) => {
		const r = e.currentTarget.getBoundingClientRect();
		const k = (v: number) => Math.round(Math.min(Math.max(v, 0), 1) * 1000) / 1000;
		onChange(k((e.clientX - r.left) / r.width), k((e.clientY - r.top) / r.height));
	};
	return (
		<button
			type="button"
			data-testid="aim"
			aria-label={`Zoom target at ${Math.round(x * 100)}% across, ${Math.round(y * 100)}% down. Arrow keys move it.`}
			className="relative w-full cursor-crosshair overflow-hidden rounded-ctl bg-well"
			style={{ aspectRatio: `${media.width} / ${media.height}` }}
			onPointerDown={(e) => {
				e.currentTarget.setPointerCapture(e.pointerId);
				put(e);
			}}
			onPointerMove={(e) => e.buttons === 1 && put(e)}
			onKeyDown={(e) => {
				const d = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key];
				if (!d) return;
				e.preventDefault();
				e.stopPropagation();
				const k = e.shiftKey ? 0.1 : 0.02;
				onChange(Math.min(Math.max(x + d[0] * k, 0), 1), Math.min(Math.max(y + d[1] * k, 0), 1));
			}}
		>
			<canvas ref={ref} className="size-full" />
			<span
				className="absolute -mt-2.5 -ml-2.5 size-5 rounded-full border-2 border-white shadow-[0_0_0_1.5px_rgb(0_0_0/0.7),inset_0_0_0_1.5px_rgb(0_0_0/0.5)]"
				style={{ left: `${x * 100}%`, top: `${y * 100}%` }}
			/>
		</button>
	);
}

function ClipPanel({ id }: { id: string }) {
	const edit = useEditor((s) => s.edit);
	const tl = useEditor((s) => s.tl);
	const change = useEditor((s) => s.change);
	const c = edit?.clips.find((c) => c.id === id);
	const seg = tl.segs.find((s) => s.id === id);
	if (!edit || !c || !seg) return null;
	return (
		<div className="flex h-full flex-col">
			<PanelHead
				title="Clip"
				sub={c.speed === 1 ? timecode(seg.outLen) : `${timecode(c.end - c.start)} in ${timecode(seg.outLen)}`}
			/>
			<div className="min-h-0 flex-1 overflow-y-auto">
				<Group title="Speed">
					<div className="flex items-center gap-2">
						<span className="w-[88px] text-ink2">Play at</span>
						<Select
							className="flex-1"
							label="Speed"
							value={String(c.speed)}
							items={SPEEDS.map((s) => ({ value: String(s), label: s === 1 ? "Normal speed" : `${s}x` }))}
							onChange={(v) => change(setClip(edit, id, { speed: Number(v) }))}
						/>
					</div>
					<Switch
						label="Ease in and out of the speed"
						hint="Starts and ends at normal speed."
						checked={c.ramp}
						disabled={c.speed === 1}
						onChange={(ramp) => change(setClip(edit, id, { ramp }))}
					/>
				</Group>
				<Group title="Do it again">
					<p className="text-ink2">Record only this part again. Everything around it stays.</p>
					<Button icon="retake" className="mt-1 self-start" onClick={retake}>
						Record this part again
					</Button>
				</Group>
				<div className="flex gap-2 px-4 py-3.5">
					<Button icon="lens" className="flex-1" onClick={zoomHere}>
						Add zoom here
					</Button>
					<Button icon="trash" disabled={edit.clips.length < 2} onClick={removeSelected}>
						Delete
					</Button>
				</div>
			</div>
		</div>
	);
}
