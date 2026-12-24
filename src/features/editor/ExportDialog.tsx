// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { useEffect, useState } from "react";
import { Bar, Button, Modal, Segments, Select, Switch } from "@/components/ui/controls";
import { Icon } from "@/components/ui/icons";
import { useApp } from "@/lib/app";
import { shownSteps } from "@/lib/edit";
import { askOpen, askSave } from "@/lib/files";
import { cancelled, ipc, message } from "@/lib/ipc";
import { bytes, left, timecode } from "@/lib/time";
import type { ExportSpec, Progress, Report } from "@/lib/types";
import { findPrivate, findSteps } from "./actions";
import { useEditor } from "./store";

const PRESETS: { name: string; use: string; spec: ExportSpec }[] = [
	{ name: "Web", use: "Sites, docs and chat", spec: { format: "mp4", short: 1080, fps: 30, quality: 1, hardware: true } },
	{
		name: "Smooth",
		use: "Launch videos, 1080p at 60",
		spec: { format: "mp4", short: 1080, fps: 60, quality: 1, hardware: true },
	},
	{ name: "4K", use: "YouTube and big screens", spec: { format: "mp4", short: 2160, fps: 60, quality: 1, hardware: true } },
	{ name: "Small file", use: "Email and tickets", spec: { format: "mp4", short: 720, fps: 30, quality: 0.5, hardware: true } },
	{ name: "GIF", use: "Readmes and pull requests", spec: { format: "gif", short: 540, fps: 15, quality: 1, hardware: true } },
];

type State =
	| { at: "setup" }
	| { at: "running"; p: Progress | null }
	| { at: "written"; path: string }
	| { at: "done"; r: Report }
	| { at: "failed"; why: string };

const matches = (a: ExportSpec, b: ExportSpec) =>
	a.format === b.format && a.short === b.short && a.fps === b.fps && a.quality === b.quality;

export function ExportDialog() {
	const open = useApp((s) => s.exportOpen);
	const boot = useApp((s) => s.boot);
	const { set, saveSettings } = useApp.getState();
	const project = useEditor((s) => s.project);
	const derived = useEditor((s) => s.derived);
	const [spec, setSpec] = useState<ExportSpec>(boot?.settings.export ?? PRESETS[0].spec);
	const [st, setSt] = useState<State>({ at: "setup" });
	const [guide, setGuide] = useState(false);

	useEffect(() => {
		if (open) setSt((s) => (s.at === "running" ? s : { at: "setup" }));
	}, [open]);

	if (!project || !derived || !boot) return null;
	const k = spec.short / Math.min(derived.width, derived.height);
	const cap = Math.min(1, 4096 / (Math.max(derived.width, derived.height) * k));
	const even = (v: number) => Math.round((v * k * cap) / 2) * 2;
	const [w, h] = [even(derived.width), even(derived.height)];
	const gif = spec.format === "gif";
	// Same formula as the encoder's target; quiet footage usually comes out smaller.
	const rate = Math.min(Math.max(w * h * spec.fps ** 0.75 * 0.32 * spec.quality, 1.5e6), 1.6e8) + 192e3;

	const put = (p: Partial<ExportSpec>) => setSpec({ ...spec, ...p });
	const start = async () => {
		const ext = spec.format;
		try {
			const path = await askSave({
				title: "Export video",
				defaultPath: `${project.name.replace(/[\\/:*?"<>|]/g, "-").replace(/[. ]+$/, "") || "Recording"}.${ext}`,
				filters: [{ name: gif ? "GIF picture" : "MP4 video", extensions: [ext] }],
			});
			if (!path) return;
			saveSettings({ export: spec });
			setSt({ at: "running", p: null });
			const r = await ipc.exportVideo(project.id, spec, path, (p) =>
				setSt((s) => (s.at === "running" ? { at: "running", p } : s)),
			);
			setSt({ at: "done", r });
		} catch (e) {
			setSt(cancelled(e) ? { at: "setup" } : { at: "failed", why: message(e) });
		}
	};

	const write = async () => {
		try {
			const folder = await askOpen({ title: "Choose where to put the guide", directory: true });
			if (typeof folder !== "string") return;
			setSt({ at: "running", p: null });
			const path = await ipc.exportGuide(project.id, folder, (v) =>
				setSt((s) => (s.at === "running" ? { at: "running", p: { done: Math.round(v * 100), total: 100, fps: 0, left: 0 } } : s)),
			);
			setSt({ at: "written", path });
		} catch (e) {
			setSt(cancelled(e) ? { at: "setup" } : { at: "failed", why: message(e) });
		}
	};

	return (
		<Modal
			open={open}
			width={620}
			onOpenChange={(v) => {
				// Closing the window must not hide a running job.
				if (st.at !== "running") set({ exportOpen: v });
			}}
			title={st.at === "done" ? "Export finished" : st.at === "written" ? "Guide finished" : "Export"}
			description={st.at === "setup" ? `${timecode(derived.duration)} long` : undefined}
		>
			{st.at === "setup" && (
				<div className="grid grid-cols-[212px_1fr] gap-6">
					<div role="radiogroup" aria-label="Presets" className="flex flex-col gap-1">
						{PRESETS.map((p) => {
							const on = !guide && matches(p.spec, spec);
							return (
								// biome-ignore lint/a11y/useSemanticElements: a two-line choice that also previews as a card
								<button
									key={p.name}
									type="button"
									role="radio"
									aria-checked={on}
									className={`rounded-ctl px-3 py-2 text-left transition-colors duration-[120ms] ${on ? "bg-ink text-on-ink" : "hover:bg-raised-hi"}`}
									onClick={() => {
										setGuide(false);
										setSpec({ ...p.spec, hardware: spec.hardware });
									}}
								>
									<span className="block font-strong">{p.name}</span>
									<span className={`block text-label ${on ? "opacity-75" : "text-ink2"}`}>{p.use}</span>
								</button>
							);
						})}
						{/* biome-ignore lint/a11y/useSemanticElements: a two-line choice like the presets above */}
						<button
							type="button"
							role="radio"
							aria-checked={guide}
							className={`mt-1 rounded-ctl px-3 py-2 text-left transition-colors duration-[120ms] ${guide ? "bg-ink text-on-ink" : "hover:bg-raised-hi"}`}
							onClick={() => setGuide(true)}
						>
							<span className="block font-strong">Written guide</span>
							<span className={`block text-label ${guide ? "opacity-75" : "text-ink2"}`}>Help pages and handbooks</span>
						</button>
					</div>
					{guide ? (
						<GuidePanel start={write} />
					) : (
						<div className="flex flex-col gap-3">
							<Row label="Format">
								<Segments
									label="Format"
									value={spec.format}
									onChange={(format) => {
										if (format === spec.format) return;
										put(
											format === "gif" ? { format, fps: 15, short: Math.min(spec.short, 720) } : { format, fps: 30, short: 1080 },
										);
									}}
									items={[
										{ value: "mp4", label: "MP4 video" },
										{ value: "gif", label: "GIF" },
									]}
								/>
							</Row>
							<Row label="Size">
								<Select
									className="w-full"
									label="Size"
									value={String(spec.short)}
									onChange={(v) => put({ short: Number(v) })}
									items={(gif ? [360, 480, 540, 720, 1080] : [720, 1080, 1440, 2160]).map((v) => ({
										value: String(v),
										label: v === 2160 ? "4K" : `${v}p`,
									}))}
								/>
							</Row>
							<Row label="Frame rate">
								<Segments
									label="Frame rate"
									value={String(spec.fps)}
									onChange={(v) => put({ fps: Number(v) })}
									items={(gif ? [10, 15, 25, 50] : [30, 60]).map((v) => ({ value: String(v), label: `${v} fps` }))}
								/>
							</Row>
							{!gif && (
								<>
									<Row label="Quality">
										<Segments
											label="Quality"
											value={String(spec.quality)}
											onChange={(v) => put({ quality: Number(v) })}
											items={[
												{ value: "0.5", label: "Small" },
												{ value: "1", label: "Balanced" },
												{ value: "2", label: "Best" },
											]}
										/>
									</Row>
									<Switch
										label="Use the graphics card"
										hint="Much faster. Turn off if an export looks wrong."
										checked={spec.hardware}
										onChange={(hardware) => put({ hardware })}
									/>
								</>
							)}
							<dl className="mt-1 flex gap-6 border-t border-line pt-3">
								<div>
									<dt className="text-label text-ink3">Picture</dt>
									<dd className="tc" data-testid="export-size">
										{w} x {h}
									</dd>
								</div>
								{!gif && (
									<div>
										<dt className="text-label text-ink3">File, at most about</dt>
										<dd className="tc">{bytes((rate / 8) * derived.duration)}</dd>
									</div>
								)}
							</dl>
							{gif && derived.duration > 30 && (
								<p className="flex gap-2 text-caution">
									<Icon name="warn" />
									Long GIFs get very large. MP4 is a better choice above 30 seconds.
								</p>
							)}
							{gif && spec.fps === 50 && <p className="text-label text-ink3">50 is the fastest rate GIF players support.</p>}
							<Privacy />
							<div className="mt-1 flex justify-end">
								<Button data-focus="" look="main" icon="export" onClick={start}>
									Export...
								</Button>
							</div>
						</div>
					)}
				</div>
			)}
			{st.at === "running" && (
				<div aria-live="polite">
					<div className="mb-2 flex items-baseline justify-between">
						<span>{st.p ? (st.p.done >= st.p.total ? "Finishing the file" : left(st.p.left)) : "Getting ready"}</span>
						<span className="tc text-[11px] text-ink2">
							{st.p ? `${Math.floor((st.p.done / st.p.total) * 100)}%${st.p.fps ? `  ${Math.round(st.p.fps)} fps` : ""}` : ""}
						</span>
					</div>
					<Bar value={st.p ? st.p.done / st.p.total : 0} />
					<div className="mt-5 flex justify-end">
						<Button onClick={() => void ipc.cancelJob()}>Cancel export</Button>
					</div>
				</div>
			)}
			{st.at === "done" && (
				<div>
					<p className="break-all select-text">{st.r.path}</p>
					<p className="tc mt-1 text-[11px] text-ink2">
						{st.r.width} x {st.r.height}, {timecode(derived.duration)}, {bytes(st.r.bytes)}, made in{" "}
						{Math.max(1, Math.round(st.r.seconds))} s
					</p>
					<div className="mt-5 flex justify-end gap-2">
						<Button onClick={() => setSt({ at: "setup" })}>Export another</Button>
						<Button icon="play" onClick={() => ipc.playExport().catch(useApp.getState().fail)}>
							Play
						</Button>
						<Button look="main" icon="folder" onClick={() => ipc.revealExport().catch(useApp.getState().fail)}>
							Show in folder
						</Button>
					</div>
				</div>
			)}
			{st.at === "written" && (
				<div>
					<p className="break-all select-text">{st.path}</p>
					<p className="mt-1 text-ink2">
						A web page, the same text as Markdown for your docs, and one picture per step. Copy the whole folder when you publish
						it.
					</p>
					<div className="mt-5 flex justify-end gap-2">
						<Button onClick={() => setSt({ at: "setup" })}>Export another</Button>
						<Button icon="folder" onClick={() => ipc.revealExport().catch(useApp.getState().fail)}>
							Show in folder
						</Button>
						<Button look="main" onClick={() => ipc.playExport().catch(useApp.getState().fail)}>
							Open the page
						</Button>
					</div>
				</div>
			)}
			{st.at === "failed" && (
				<div role="alert">
					<p className="flex gap-2">
						<Icon name="warn" className="mt-px shrink-0 text-caution" />
						{st.why}
					</p>
					<div className="mt-5 flex justify-end gap-2">
						<Button look="main" onClick={() => setSt({ at: "setup" })}>
							Back to settings
						</Button>
					</div>
				</div>
			)}
		</Modal>
	);
}

/** What the written guide will contain, and how to get steps when there are none. */
function GuidePanel({ start }: { start: () => void }) {
	const edit = useEditor((s) => s.edit);
	const tl = useEditor((s) => s.tl);
	if (!edit) return null;
	const list = shownSteps(edit.steps, tl);
	return (
		<div className="flex min-h-0 flex-col gap-3">
			{list.length ? (
				<ol aria-label="Steps in the guide" className="max-h-56 overflow-y-auto rounded-ctl bg-track py-1.5">
					{list.map(({ step, n }) => (
						<li key={step.id} className="flex gap-3 px-3 py-1">
							<span className="tc w-5 text-right text-[11px] leading-5 text-ink3">{n}</span>
							<span className="min-w-0 flex-1 truncate">{step.title}</span>
						</li>
					))}
				</ol>
			) : (
				<p className="text-ink2">
					The guide needs steps. Lumotake finds them from your clicks and typing, and names them after the words on the screen.
				</p>
			)}
			<p className="text-ink2">Makes a folder with a web page, Markdown text and one zoomed picture for each step.</p>
			<Privacy />
			<div className="mt-1 flex justify-end">
				{list.length ? (
					<Button look="main" icon="export" onClick={start}>
						Choose folder...
					</Button>
				) : (
					<Button
						look="main"
						icon="steps"
						onClick={() => {
							useApp.getState().set({ exportOpen: false });
							void findSteps();
						}}
					>
						Find the steps
					</Button>
				)}
			</div>
		</div>
	);
}

/** The last chance to notice an address or a key in the picture. */
function Privacy() {
	const edit = useEditor((s) => s.edit);
	const media = useEditor((s) => s.project?.media);
	if (!edit || !media) return null;
	const fresh = edit.checked !== null && Math.abs(edit.checked - media.duration) < 0.01;
	const n = edit.covers.filter((c) => c.on).length;
	const open = (run: boolean) => {
		useApp.getState().set({ exportOpen: false });
		useEditor.getState().select(null);
		useEditor.setState({ tab: "private" });
		if (run) void findPrivate();
	};
	return (
		<div className="flex items-center justify-between gap-3 border-t border-line pt-3">
			<span className="text-ink2">
				{fresh
					? n
						? `${n} private ${n === 1 ? "place is" : "places are"} hidden.`
						: "Checked. Nothing is hidden."
					: "Not checked for addresses, keys and other private information."}
			</span>
			<Button onClick={() => open(!fresh)}>{fresh ? "Review" : "Check now"}</Button>
		</div>
	);
}

const Row = ({ label, children }: { label: string; children: React.ReactNode }) => (
	<div className="grid grid-cols-[84px_1fr] items-center gap-2">
		<span className="text-ink2">{label}</span>
		{children}
	</div>
);
