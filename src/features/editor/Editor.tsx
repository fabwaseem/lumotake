// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { useEffect, useState } from "react";
import { Button } from "@/components/ui/controls";
import { Splitter } from "@/components/ui/split";
import { useConsole } from "@/features/record/record";
import { useApp } from "@/lib/app";
import { message } from "@/lib/ipc";
import { actions, findSteps, keyName } from "./actions";
import { ExportDialog } from "./ExportDialog";
import { Inspector } from "./Inspector";
import { Monitor } from "./Monitor";
import { useEditor } from "./store";
import { TimelinePanel } from "./Timeline";
import { closeProject, openProject } from "./turn";

/** True while keys belong to a text box, a menu or a dialog. */
export function typing(e: KeyboardEvent): boolean {
	const el = e.target instanceof HTMLElement ? e.target : null;
	if (el?.closest('[role="dialog"], [role="alertdialog"], [role="menu"], [role="listbox"]')) return true;
	return !!el && (el.isContentEditable || (el instanceof HTMLInputElement && !["range", "checkbox", "color"].includes(el.type)));
}

export function Editor({ id }: { id: string }) {
	const project = useEditor((s) => s.project);
	const [why, setWhy] = useState<string | null>(null);
	const settings = useApp((s) => s.boot?.settings);
	const save = useApp((s) => s.saveSettings);

	useEffect(() => {
		let live = true;
		setWhy(null);
		openProject(id)
			.then((o) => {
				if (!live) return;
				useEditor.getState().open(o);
				const { view, boot, set } = useApp.getState();
				if (view.name !== "editor" || !view.fresh) return;
				set({ view: { name: "editor", id } });
				if (boot?.settings.autoZoom && (o.clicks.length || o.typing.length || o.keys.length)) void findSteps(true);
			})
			.catch((e) => live && setWhy(message(e)));
		return () => {
			live = false;
			useEditor.getState().close();
			const { view } = useApp.getState();
			if (view.name !== "editor" || view.id !== id) useConsole.getState().set({ replaced: null });
			closeProject();
		};
	}, [id]);

	useEffect(() => {
		const down = (e: KeyboardEvent) => {
			const app = useApp.getState();
			if (typing(e) || app.exportOpen || app.settingsOpen || app.paletteOpen || app.shortcutsOpen || e.defaultPrevented) return;
			let name = keyName(e);
			if (name === "Ctrl+Shift+Z") name = "Ctrl+Y";
			const el = document.activeElement;
			// Arrow keys belong to a focused slider, tab or toggle.
			if (/Left|Right|Home|End|Up|Down/.test(name) && el?.closest('input, [role="slider"], [role="tablist"], [role="group"]'))
				return;
			// Enter still presses a focused button, so Space can always mean play.
			if (name === "Space" && el?.closest('[role="switch"], [role="combobox"]')) return;
			const a = actions.find((a) => a.keys === name);
			if (!a) return;
			e.preventDefault();
			a.run();
		};
		const up = (e: KeyboardEvent) => {
			// Buttons fire on Space release; playback already handled the press.
			if (e.key === " " && !typing(e) && !document.activeElement?.closest('[role="switch"], [role="combobox"]'))
				e.preventDefault();
		};
		window.addEventListener("keydown", down);
		window.addEventListener("keyup", up);
		return () => {
			window.removeEventListener("keydown", down);
			window.removeEventListener("keyup", up);
		};
	}, []);

	if (why) {
		return (
			<div role="alert" className="flex flex-1 flex-col items-center justify-center gap-4 bg-well">
				<div className="max-w-md text-center">
					<h2 className="text-head">This project did not open</h2>
					<p className="mt-1 text-ink2">{why}</p>
				</div>
				<Button look="main" onClick={() => useApp.getState().set({ view: { name: "library" } })}>
					Back to recordings
				</Button>
			</div>
		);
	}
	const inspector = settings?.inspectorWidth ?? 312;
	const height = settings?.timelineHeight ?? 334;
	if (!project || project.id !== id) return <Loading inspector={inspector} height={height} />;
	return (
		<main className="flex min-h-0 flex-1 flex-col">
			<h1 className="sr-only">{project.name}</h1>
			<div className="flex min-h-0 flex-1">
				<Monitor />
				<Splitter
					label="Inspector width"
					axis="x"
					value={inspector}
					min={300}
					max={460}
					onChange={(inspectorWidth) => save({ inspectorWidth })}
				/>
				<aside aria-label="Inspector" className="shrink-0 bg-panel" style={{ width: inspector }}>
					<Inspector />
				</aside>
			</div>
			<Splitter
				label="Timeline height"
				axis="y"
				value={height}
				min={180}
				max={520}
				onChange={(timelineHeight) => save({ timelineHeight })}
			/>
			<div className="flex max-h-[60%] shrink-0" style={{ height }}>
				<TimelinePanel />
			</div>
			<ExportDialog />
		</main>
	);
}

function Loading({ inspector, height }: { inspector: number; height: number }) {
	return (
		<div aria-busy="true" role="status" aria-label="Opening the project" className="flex min-h-0 flex-1 flex-col">
			<div className="flex min-h-0 flex-1">
				<div className="flex flex-1 items-center justify-center bg-well p-8">
					<div className="skeleton aspect-video max-h-full w-4/5 rounded-[2px]" />
				</div>
				<div className="shrink-0 border-l border-line bg-panel" style={{ width: inspector }} />
			</div>
			<div className="flex shrink-0 flex-col gap-2 border-t border-line bg-panel px-[124px] pt-[72px]" style={{ height }}>
				<div className="skeleton h-[54px] rounded-ctl" />
				<div className="skeleton h-[70px] rounded-ctl opacity-60" />
			</div>
		</div>
	);
}
