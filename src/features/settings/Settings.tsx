// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { Tabs } from "@base-ui/react/tabs";
import { useQueryClient } from "@tanstack/react-query";
import { type ReactNode, useState } from "react";
import { Bar, Button, IconButton, Modal, Segments, Switch } from "@/components/ui/controls";
import { Icon, Mark } from "@/components/ui/icons";
import { useApp } from "@/lib/app";
import { askOpen } from "@/lib/files";
import { cancelled, ipc } from "@/lib/ipc";
import { bytes } from "@/lib/time";
import type { Page } from "@/lib/types";

const TABS = [
	["general", "General"],
	["recording", "Recording"],
	["storage", "Storage"],
	["about", "About"],
] as const;

export function Settings() {
	const at = useApp((s) => s.settingsOpen);
	const set = useApp((s) => s.set);
	const [last, setLast] = useState<(typeof TABS)[number][0]>("general");
	const tab = at || last;
	return (
		<Modal
			open={!!at}
			width={680}
			title="Settings"
			onOpenChange={(v) => {
				if (at) setLast(at);
				if (!v) set({ settingsOpen: false });
			}}
		>
			<Tabs.Root
				orientation="vertical"
				value={tab}
				onValueChange={(v) => set({ settingsOpen: v as typeof tab })}
				className="grid h-[392px] grid-cols-[136px_1fr] gap-7"
			>
				<Tabs.List className="flex flex-col gap-0.5" aria-label="Settings sections">
					{TABS.map(([v, label]) => (
						<Tabs.Tab
							key={v}
							value={v}
							className="h-8 rounded-ctl px-3 text-left font-mid text-ink2 transition-colors duration-[120ms] hover:text-ink data-[active]:bg-raised-hi data-[active]:text-ink"
						>
							{label}
						</Tabs.Tab>
					))}
				</Tabs.List>
				<div className="-mr-3 min-w-0 overflow-y-auto pr-3">
					<Tabs.Panel value="general" className="flex flex-col gap-4">
						<General />
					</Tabs.Panel>
					<Tabs.Panel value="recording" className="flex flex-col gap-4">
						<Recording />
					</Tabs.Panel>
					<Tabs.Panel value="storage" className="flex flex-col gap-5">
						<Storage />
					</Tabs.Panel>
					<Tabs.Panel value="about">
						<About />
					</Tabs.Panel>
				</div>
			</Tabs.Root>
		</Modal>
	);
}

const Row = ({ label, hint, children }: { label: string; hint?: string; children: ReactNode }) => (
	<div className="flex items-center justify-between gap-4">
		<div className="min-w-0">
			{label}
			{hint && <p className="text-label text-ink3">{hint}</p>}
		</div>
		{children}
	</div>
);

function General() {
	const s = useApp((s) => s.boot?.settings);
	const save = useApp((s) => s.saveSettings);
	if (!s) return null;
	return (
		<>
			<Row label="Theme">
				<Segments
					className="w-60"
					label="Theme"
					value={s.theme}
					onChange={(theme) => save({ theme })}
					items={[
						{ value: "system", label: "Windows" },
						{ value: "light", label: "Light" },
						{ value: "dark", label: "Dark" },
					]}
				/>
			</Row>
			<Switch
				label="Keep running in the tray"
				hint="Closing the window leaves the recording shortcut working."
				checked={s.background}
				onChange={(background) => save({ background })}
			/>
			<Row label="Style of new recordings" hint={s.defaultStyle ? "Your own style" : "Lumotake default"}>
				<Button disabled={!s.defaultStyle} onClick={() => save({ defaultStyle: null })}>
					Reset
				</Button>
			</Row>
		</>
	);
}

function Recording() {
	const s = useApp((s) => s.boot?.settings);
	const problem = useApp((s) => s.boot?.hotkeyProblem);
	const save = useApp((s) => s.saveSettings);
	if (!s) return null;
	return (
		<>
			<Row label="Countdown">
				<Segments
					className="w-60"
					label="Countdown"
					value={String(s.countdown)}
					onChange={(v) => save({ countdown: Number(v) })}
					items={[
						{ value: "0", label: "None" },
						{ value: "3", label: "3 s" },
						{ value: "5", label: "5 s" },
						{ value: "10", label: "10 s" },
					]}
				/>
			</Row>
			<Switch
				label="Add zooms after recording"
				hint="Placed where you click and type. You can change every one."
				checked={s.autoZoom}
				onChange={(autoZoom) => save({ autoZoom })}
			/>
			<Row label="Start and stop" hint="Works in every program">
				<Hotkey
					label="Start and stop shortcut"
					value={s.hotkeyRecord}
					other={s.hotkeyPause}
					onChange={(hotkeyRecord) => save({ hotkeyRecord })}
				/>
			</Row>
			<Row label="Pause and resume" hint="Works in every program">
				<Hotkey
					label="Pause shortcut"
					value={s.hotkeyPause}
					other={s.hotkeyRecord}
					onChange={(hotkeyPause) => save({ hotkeyPause })}
				/>
			</Row>
			{problem && (
				<p role="alert" className="flex gap-2 text-caution">
					<Icon name="warn" className="mt-px shrink-0" />
					{problem}
				</p>
			)}
		</>
	);
}

function Hotkey({
	label,
	value,
	other,
	onChange,
}: {
	label: string;
	value: string;
	other: string;
	onChange: (v: string) => void;
}) {
	const [on, setOn] = useState(false);
	const [hint, setHint] = useState("");
	return (
		<div className="flex shrink-0 items-center gap-1">
			<button
				type="button"
				aria-label={`${label}: ${value || "not set"}. Press to change.`}
				className={`ctl ctl-raised w-44 ${on ? "outline-2 outline-ink" : ""}`}
				onClick={() => {
					setOn(true);
					setHint("");
				}}
				onBlur={() => setOn(false)}
				onKeyDown={(e) => {
					if (!on) return;
					if (e.key === "Tab") return setOn(false);
					e.preventDefault();
					e.stopPropagation();
					if (e.key === "Escape") return setOn(false);
					if (["Control", "Shift", "Alt", "Meta"].includes(e.key)) return;
					const code = e.code.replace(/^Key|^Digit/, "");
					const fn = /^F\d+$/.test(code);
					if (!fn && !e.ctrlKey && !e.altKey) return setHint("Add Ctrl or Alt");
					const v = `${e.ctrlKey ? "Ctrl+" : ""}${e.altKey ? "Alt+" : ""}${e.shiftKey ? "Shift+" : ""}${code}`;
					if (v === other) return setHint("Already used");
					onChange(v);
					setOn(false);
				}}
			>
				{on ? (
					<span className="text-ink2">{hint || "Press the keys"}</span>
				) : (
					<span className="tc text-[11px]">{value || "Not set"}</span>
				)}
			</button>
			<IconButton icon="close" label={`Clear ${label.toLowerCase()}`} disabled={!value} onClick={() => onChange("")} />
		</div>
	);
}

type Job = { name: string; done: number; total: number };

function Storage() {
	const boot = useApp((s) => s.boot);
	const client = useQueryClient();
	const { set, toast, fail } = useApp.getState();
	const [job, setJob] = useState<Job | null>(null);
	if (!boot) return null;
	const run = async (
		name: string,
		title: string,
		go: (folder: string, on: (c: { done: number; total: number }) => void) => Promise<string>,
		said: string,
	) => {
		try {
			const folder = await askOpen({ directory: true, title });
			if (typeof folder !== "string") return;
			setJob({ name, done: 0, total: 0 });
			const to = await go(folder, (c) => setJob({ name, ...c }));
			toast({ text: `${said} ${to}` });
			return to;
		} catch (e) {
			if (!cancelled(e)) fail(e);
		} finally {
			setJob(null);
		}
	};
	const move = async () => {
		const to = await run("Moving the library", "Choose where recordings are kept", ipc.moveLibrary, "The library is now in");
		if (!to) return;
		// An open project belonged to the old place.
		set({ view: { name: "library" }, boot: await ipc.boot() });
		await client.invalidateQueries();
	};
	if (job) {
		return (
			<div aria-live="polite">
				<p className="mb-2 flex justify-between">
					{job.name}
					<span className="tc text-[11px] text-ink2">{job.total ? `${bytes(job.done)} of ${bytes(job.total)}` : ""}</span>
				</p>
				<Bar value={job.total ? job.done / job.total : 0} />
				<Button className="mt-4" onClick={() => void ipc.cancelJob()}>
					Cancel
				</Button>
			</div>
		);
	}
	return (
		<>
			<section>
				<h3 className="font-strong">Library</h3>
				<p className="mt-0.5 break-all text-ink2 select-text">{boot.library}</p>
				<div className="mt-2.5 flex gap-2">
					<Button icon="folder" onClick={() => ipc.openLibrary().catch(fail)}>
						Open folder
					</Button>
					<Button onClick={() => void move()}>Move...</Button>
				</div>
			</section>
			<section>
				<h3 className="font-strong">Take everything with you</h3>
				<p className="mt-0.5 text-ink2">
					Copies every recording, project, saved style and setting to a folder. Videos are plain MP4 and WAV files, projects are
					JSON.
				</p>
				<Button
					className="mt-2.5"
					icon="export"
					onClick={() =>
						void run(
							"Copying your data",
							"Choose where to put the copy",
							(f, on) => ipc.exportAll(f, `Lumotake export ${new Date().toISOString().slice(0, 10)}`, on),
							"Everything was copied to",
						)
					}
				>
					Export all data...
				</Button>
			</section>
			<section>
				<h3 className="font-strong">Settings and logs</h3>
				<p className="mt-0.5 break-all text-ink2 select-text">{boot.data}</p>
			</section>
		</>
	);
}

function About() {
	const boot = useApp((s) => s.boot);
	const { toast, fail } = useApp.getState();
	const [busy, setBusy] = useState(false);
	if (!boot) return null;
	const check = async () => {
		setBusy(true);
		try {
			const v = await ipc.checkUpdate();
			toast({ text: v ? `Version ${v} is installed. Restart Lumotake to use it.` : "You have the newest version." });
		} catch (e) {
			fail(e);
		} finally {
			setBusy(false);
		}
	};
	return (
		<>
			<Mark size={44} />
			<h3 className="mt-3 text-page">Lumotake</h3>
			<p className="tc mt-0.5 text-[11px] text-ink2">Version {boot.version}</p>
			<p className="mt-4 max-w-[52ch] text-ink2">
				Recordings, sound and shortcuts stay on this PC. Lumotake has no account, no analytics and no upload.
			</p>
			{boot.updates ? (
				<Button className="mt-4" busy={busy} onClick={() => void check()}>
					Check for updates
				</Button>
			) : (
				<p className="mt-4 text-ink2">This copy does not update itself.</p>
			)}
			<p className="mt-5 text-ink2">
				Made by Waseem Anjum, <Link to="website">fabwaseem.com</Link>
			</p>
			<p className="mt-1 max-w-[56ch] text-ink2">
				Free software under the <Link to="licence">GNU AGPL, version 3</Link>. Read or change the <Link to="source">source</Link>.
			</p>
			<p className="mt-1 text-label text-ink3">Copyright © 2026 Waseem Anjum</p>
			<p className="mt-4 text-label text-ink3">
				Set in Hanken Grotesk and Martian Mono, both under the SIL Open Font License. Built with Tauri, React and other open
				source software.
			</p>
			<Button className="mt-3" onClick={() => void ipc.openNotices().catch(fail)}>
				Licences of the parts inside
			</Button>
		</>
	);
}

/** Opens one of the app's own pages. The address is chosen in Rust, so the page can only pick a name. */
const Link = ({ to, children }: { to: Page; children: string }) => (
	<button
		type="button"
		className="rounded-[3px] text-ink underline underline-offset-3"
		onClick={() => void ipc.openPage(to).catch(useApp.getState().fail)}
	>
		{children}
	</button>
);
