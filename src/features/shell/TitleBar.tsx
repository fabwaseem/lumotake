// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useEffect, useRef, useState } from "react";
import { Button, IconButton, Tip } from "@/components/ui/controls";
import { Icon, type IconName, Mark } from "@/components/ui/icons";
import { actions } from "@/features/editor/actions";
import { useEditor } from "@/features/editor/store";
import { Rename } from "@/features/library/Library";
import { useConsole } from "@/features/record/record";
import { useApp } from "@/lib/app";
import { ipc } from "@/lib/ipc";

const act = (id: string) => () => actions.find((a) => a.id === id)?.run();

export function TitleBar() {
	const editor = useApp((s) => s.view.name === "editor");
	const rig = useApp((s) => s.boot?.rig);
	const set = useApp((s) => s.set);
	return (
		<header data-tauri-drag-region className="flex h-10 shrink-0 items-center border-b border-line bg-base pl-3">
			{editor ? (
				<ProjectBar />
			) : (
				<div data-tauri-drag-region className="flex flex-1 items-center gap-2">
					<Mark />
					<span className="pointer-events-none font-strong">Lumotake</span>
					{rig && <span className="pointer-events-none text-label text-caution">Generated test sources</span>}
				</div>
			)}
			<div className="flex items-center gap-0.5 pr-2">
				<IconButton icon="search" label="Find a command" keys="Ctrl+K" onClick={() => set({ paletteOpen: true })} />
				<IconButton icon="help" label="Keyboard shortcuts" keys="F1" onClick={() => set({ shortcutsOpen: true })} />
				<IconButton icon="settings" label="Settings" keys="Ctrl+," onClick={() => set({ settingsOpen: "general" })} />
			</div>
			<WindowButtons />
		</header>
	);
}

function ProjectBar() {
	const project = useEditor((s) => s.project);
	const saved = useEditor((s) => s.saved);
	const past = useEditor((s) => s.past.length > 0);
	const replaced = useConsole((s) => !!project && s.replaced === project.id);
	const future = useEditor((s) => s.future.length > 0);
	const { set, fail } = useApp.getState();
	const [naming, setNaming] = useState(false);
	return (
		<>
			<div data-tauri-drag-region className="flex min-w-0 flex-1 items-center gap-1">
				<Tip label="All recordings" keys="Ctrl+L">
					<button
						type="button"
						className="ctl ctl-plain -ml-1.5 shrink-0 px-2!"
						onClick={() => set({ view: { name: "library" } })}
					>
						<Icon name="back" />
						Recordings
					</button>
				</Tip>
				<span aria-hidden="true" className="h-4 w-px shrink-0 bg-line" />
				{project &&
					(naming ? (
						<Rename
							className="ml-1 max-w-80"
							name={project.name}
							done={(n) => {
								setNaming(false);
								if (n && n !== project.name) {
									ipc.rename(project.id, n).then(() => useEditor.getState().rename(n), fail);
								}
							}}
						/>
					) : (
						<Tip label="Rename">
							<button
								type="button"
								data-testid="project-name"
								className="ctl ctl-plain block! min-w-0 truncate px-2! leading-7"
								onClick={() => setNaming(true)}
							>
								{project.name}
							</button>
						</Tip>
					))}
				{project && (
					<span role="status" className="pointer-events-none shrink-0 pl-1 text-label text-ink3 max-[900px]:hidden">
						{saved ? "Saved" : "Saving"}
					</span>
				)}
			</div>
			<div className="flex items-center gap-0.5 pl-3">
				<IconButton icon="undo" label="Undo" keys="Ctrl+Z" disabled={!past && !replaced} onClick={act("undo")} />
				<IconButton icon="redo" label="Redo" keys="Ctrl+Y" disabled={!future} onClick={act("redo")} />
				<Tip label="Export video" keys="Ctrl+E">
					<Button look="main" icon="export" className="mx-1.5" disabled={!project} onClick={act("export")}>
						Export
					</Button>
				</Tip>
			</div>
		</>
	);
}

function WindowButtons() {
	const [w] = useState(getCurrentWindow);
	const [max, setMax] = useState(false);
	const [over, setOver] = useState(false);
	const button = useRef<HTMLButtonElement>(null);
	useEffect(() => {
		const place = () => {
			const r = button.current?.getBoundingClientRect();
			// Windows shows its snap layouts over this rectangle.
			if (r) void ipc.maximizeArea(r.left, r.top, r.width, r.height).catch(() => {});
			void w.isMaximized().then(setMax);
		};
		place();
		window.addEventListener("resize", place);
		const off = listen<boolean>("max-hover", (e) => setOver(e.payload));
		return () => {
			window.removeEventListener("resize", place);
			void off.then((f) => f());
		};
	}, [w]);
	const all: [IconName, string, () => void][] = [
		["min", "Minimise", () => void w.minimize()],
		[max ? "unmax" : "max", max ? "Restore" : "Maximise", () => void w.toggleMaximize()],
		["close", "Close", () => void w.close()],
	];
	return (
		<div className="flex h-full">
			{all.map(([icon, label, run], i) => (
				<button
					key={label}
					ref={i === 1 ? button : undefined}
					type="button"
					aria-label={label}
					tabIndex={-1}
					className={`flex h-full w-[46px] items-center justify-center text-ink2 transition-colors duration-[80ms] hover:bg-raised-hi hover:text-ink ${i === 1 && over ? "bg-raised-hi text-ink" : ""}`}
					onClick={run}
				>
					<Icon name={icon} size={14} strokeWidth={1.1} />
				</button>
			))}
		</div>
	);
}
