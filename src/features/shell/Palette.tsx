// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { Dialog } from "@base-ui/react/dialog";
import { useQuery } from "@tanstack/react-query";
import { useMemo, useState } from "react";
import { Modal } from "@/components/ui/controls";
import { Icon, type IconName } from "@/components/ui/icons";
import { actions } from "@/features/editor/actions";
import { setPrefs, startRecording } from "@/features/record/record";
import { useApp } from "@/lib/app";
import { ipc } from "@/lib/ipc";

type Command = { id: string; label: string; group: string; keys?: string; icon?: IconName; run: () => void };

function useCommands(): Command[] {
	const view = useApp((s) => s.view);
	const hotkey = useApp((s) => s.boot?.settings.hotkeyRecord);
	const { data } = useQuery({ queryKey: ["projects", false], queryFn: () => ipc.projects(false) });
	const { set, saveSettings } = useApp.getState();
	return useMemo(() => {
		const mode = (m: "display" | "window" | "region", label: string, icon: IconName): Command => ({
			id: m,
			label,
			icon,
			group: "Record",
			run: () => {
				setPrefs({ mode: m });
				set({ view: { name: "library" } });
			},
		});
		const theme = (t: "light" | "dark" | "system", label: string): Command => ({
			id: `theme-${t}`,
			label,
			group: "Lumotake",
			run: () => saveSettings({ theme: t }),
		});
		return [
			...(view.name === "editor" ? actions.map((a) => ({ ...a })) : []),
			{
				id: "record",
				label: "Start recording",
				group: "Record",
				keys: hotkey,
				icon: "display",
				run: () => void startRecording(),
			},
			mode("display", "Record a screen", "display"),
			mode("window", "Record a window", "window"),
			mode("region", "Record an area", "region"),
			...(view.name === "editor"
				? [
						{
							...{ id: "library", label: "All recordings", keys: "Ctrl+L", icon: "back" as const, group: "Lumotake" },
							run: () => set({ view: { name: "library" } }),
						},
					]
				: []),
			{
				...{ id: "settings", label: "Settings", keys: "Ctrl+,", icon: "settings", group: "Lumotake" },
				run: () => set({ settingsOpen: "general" }),
			},
			{
				...{ id: "keys", label: "Keyboard shortcuts", keys: "F1", icon: "help", group: "Lumotake" },
				run: () => set({ shortcutsOpen: true }),
			},
			theme("light", "Use light theme"),
			theme("dark", "Use dark theme"),
			theme("system", "Use the Windows theme"),
			...(data ?? []).map((p) => ({
				...{ id: p.id, label: p.name, group: "Open", icon: "play" as const },
				run: () => set({ view: { name: "editor", id: p.id } }),
			})),
		];
	}, [view, hotkey, data, set, saveSettings]);
}

export function Palette() {
	const open = useApp((s) => s.paletteOpen);
	const set = useApp((s) => s.set);
	return (
		<Dialog.Root open={open} onOpenChange={(v) => set({ paletteOpen: v })}>
			<Dialog.Portal>
				<Dialog.Backdrop className="fixed inset-0 z-40 bg-black/40" />
				<Dialog.Popup
					aria-label="Commands"
					className="pop fixed top-[14vh] transition-none left-1/2 z-40 flex max-h-[min(440px,72vh)] w-[min(540px,calc(100vw-32px))] -translate-x-1/2 flex-col"
				>
					<List />
				</Dialog.Popup>
			</Dialog.Portal>
		</Dialog.Root>
	);
}

function List() {
	const all = useCommands();
	const [q, setQ] = useState("");
	const [at, setAt] = useState(0);
	const set = useApp((s) => s.set);
	const found = useMemo(() => {
		const words = q.toLowerCase().split(/\s+/).filter(Boolean);
		return all.filter((c) => words.every((w) => `${c.group} ${c.label}`.toLowerCase().includes(w))).slice(0, 60);
	}, [all, q]);
	const i = Math.min(at, found.length - 1);
	const go = (c: Command) => {
		set({ paletteOpen: false });
		// Let the dialog return focus first.
		setTimeout(c.run, 0);
	};
	return (
		<>
			<div className="flex shrink-0 items-center gap-2.5 border-b border-line px-4">
				<Icon name="search" className="text-ink3" />
				<input
					autoFocus
					role="combobox"
					aria-expanded
					aria-controls="commands"
					aria-activedescendant={found[i] ? `cmd-${found[i].id}` : undefined}
					aria-label="Find a command or recording"
					placeholder="Find a command or recording"
					className="h-11 flex-1 bg-transparent outline-none placeholder:text-ink3"
					value={q}
					onChange={(e) => {
						setQ(e.target.value);
						setAt(0);
					}}
					onKeyDown={(e) => {
						const d = { ArrowDown: 1, ArrowUp: -1 }[e.key];
						if (d && found.length) {
							e.preventDefault();
							const next = (i + d + found.length) % found.length;
							setAt(next);
							document.getElementById(`cmd-${found[next].id}`)?.scrollIntoView({ block: "nearest" });
						} else if (e.key === "Enter" && found[i]) {
							e.preventDefault();
							go(found[i]);
						}
					}}
				/>
			</div>
			<div id="commands" role="listbox" aria-label="Commands" className="min-h-0 overflow-y-auto p-1.5">
				{found.map((c, n) => (
					<div key={c.id}>
						{c.group !== found[n - 1]?.group && <p className="px-2.5 pt-2 pb-1 text-label text-ink3">{c.group}</p>}
						{/* biome-ignore lint/a11y/useKeyWithClickEvents: the text box above handles the keys */}
						<div
							id={`cmd-${c.id}`}
							role="option"
							tabIndex={-1}
							aria-selected={n === i}
							data-highlighted={n === i ? "" : undefined}
							className="item"
							onPointerMove={() => setAt(n)}
							onClick={() => go(c)}
						>
							<span className="w-4 shrink-0 text-ink2">{c.icon && <Icon name={c.icon} size={15} />}</span>
							<span className="min-w-0 flex-1 truncate">{c.label}</span>
							{c.keys && <span className="kbd">{c.keys}</span>}
						</div>
					</div>
				))}
				{!found.length && <p className="px-2.5 py-4 text-ink2">Nothing matches "{q}".</p>}
			</div>
		</>
	);
}

export function Shortcuts() {
	const open = useApp((s) => s.shortcutsOpen);
	const set = useApp((s) => s.set);
	const s = useApp((s) => s.boot?.settings);
	const groups: [string, [string, string][]][] = [
		...(["Playback", "Edit", "Zoom", "Timeline"] as const).map((g): [string, [string, string][]] => [
			g,
			actions.filter((a) => a.group === g && a.keys).map((a) => [a.label, a.keys ?? ""]),
		]),
		[
			"Mouse",
			[
				["Scrub", "Drag the ruler"],
				["Mark a range", "Shift+drag the ruler"],
				["Zoom the timeline", "Ctrl+wheel"],
				["Add a zoom", "Double-click the lane"],
			],
		],
		[
			"Everywhere",
			[
				["Start or stop recording", s?.hotkeyRecord || "Not set"],
				["Pause recording", s?.hotkeyPause || "Not set"],
				["Find a command", "Ctrl+K"],
				["All recordings", "Ctrl+L"],
				["Export video", "Ctrl+E"],
				["Settings", "Ctrl+,"],
				["This list", "F1"],
			],
		],
	];
	return (
		<Modal open={open} onOpenChange={(v) => set({ shortcutsOpen: v })} title="Keyboard shortcuts" width={720}>
			<div className="columns-2 gap-10">
				{groups.map(([name, list]) => (
					<section key={name} className="mb-5 break-inside-avoid">
						<h3 className="mb-1 font-strong">{name}</h3>
						<dl>
							{list.map(([label, keys]) => (
								<div key={label} className="flex min-h-7 items-center justify-between gap-3 border-b border-line">
									<dt className="text-ink2">{label}</dt>
									<dd className="kbd shrink-0 text-ink!">{keys}</dd>
								</div>
							))}
						</dl>
					</section>
				))}
			</div>
		</Modal>
	);
}
