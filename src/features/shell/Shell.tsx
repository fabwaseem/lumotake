// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { useQueryClient } from "@tanstack/react-query";
import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";
import { Button } from "@/components/ui/controls";
import { Icon } from "@/components/ui/icons";
import { Editor } from "@/features/editor/Editor";
import { Library } from "@/features/library/Library";
import { finishRetake, setPrefs, startRecording, useConsole } from "@/features/record/record";
import { Settings } from "@/features/settings/Settings";
import { useApp } from "@/lib/app";
import { ipc, message } from "@/lib/ipc";
import type { Pick } from "@/lib/types";
import { Palette, Shortcuts } from "./Palette";
import { TitleBar } from "./TitleBar";

export function Shell() {
	const boot = useApp((s) => s.boot);
	const view = useApp((s) => s.view);
	const set = useApp((s) => s.set);
	const client = useQueryClient();
	const [why, setWhy] = useState<string | null>(null);
	useTheme();

	useEffect(() => {
		ipc
			.boot()
			.then((boot) => set({ boot }))
			.catch((e) => setWhy(message(e)))
			.finally(() => void ipc.showMain());
	}, [set]);

	useEffect(() => {
		const { toast, fail } = useApp.getState();
		const done = () => {
			set({ recording: false });
			void client.invalidateQueries({ queryKey: ["projects"] });
			void client.invalidateQueries({ queryKey: ["unfinished"] });
		};
		const off = [
			listen<{ id: string; note: string | null }>("recording-finished", ({ payload }) => {
				done();
				if (payload.note) toast({ text: payload.note });
				const { retake } = useConsole.getState();
				if (retake) void finishRetake(retake, payload.id);
				else set({ view: { name: "editor", id: payload.id, fresh: true } });
			}),
			listen<string>("recording-failed", ({ payload }) => {
				done();
				fail({ message: payload });
			}),
			listen("recording-cancelled", done),
			listen("new-recording", () => set({ view: { name: "library" } })),
			listen("hotkey-record", () => void startRecording()),
			listen<string>("save-failed", ({ payload }) => fail({ message: payload })),
			listen<Pick | null>("region-picked", ({ payload }) => {
				if (payload?.kind !== "region") return;
				useConsole.getState().set({ region: payload, problem: null });
				setPrefs({ mode: "region" });
			}),
		];
		return () => {
			for (const o of off) void o.then((f) => f());
		};
	}, [client, set]);

	useEffect(() => {
		const down = (e: KeyboardEvent) => {
			const k = `${e.ctrlKey ? "Ctrl+" : ""}${e.key.toLowerCase()}`;
			const app = useApp.getState();
			if (k === "Ctrl+k") app.set({ paletteOpen: !app.paletteOpen });
			else if (k === "Ctrl+,") app.set({ settingsOpen: "general" });
			else if (k === "f1") app.set({ shortcutsOpen: true });
			else if (k === "Ctrl+l" && !app.exportOpen) app.set({ view: { name: "library" } });
			// The page must not reload, search or print like a browser.
			else if (!["f5", "Ctrl+r", "f3", "Ctrl+f", "Ctrl+g", "Ctrl+p", "f7", "Ctrl+j", "Ctrl+u"].includes(k)) return;
			e.preventDefault();
		};
		const menu = (e: MouseEvent) => {
			const el = e.target as HTMLElement;
			if (!el.closest("input, textarea, .select-text")) e.preventDefault();
		};
		window.addEventListener("keydown", down);
		window.addEventListener("contextmenu", menu);
		return () => {
			window.removeEventListener("keydown", down);
			window.removeEventListener("contextmenu", menu);
		};
	}, []);

	return (
		<div className="flex h-full flex-col">
			<TitleBar />
			{why ? (
				<div role="alert" className="flex flex-1 flex-col items-center justify-center gap-4">
					<p className="max-w-md text-center">{why}</p>
					<Button look="main" onClick={() => location.reload()}>
						Try again
					</Button>
				</div>
			) : !boot ? (
				<div className="flex-1" aria-busy="true" />
			) : view.name === "library" ? (
				<Library />
			) : (
				<Editor key={view.id} id={view.id} />
			)}
			<Settings />
			<Palette />
			<Shortcuts />
			<Toasts />
		</div>
	);
}

function useTheme() {
	const theme = useApp((s) => s.boot?.settings.theme ?? "system");
	useEffect(() => {
		const light = matchMedia("(prefers-color-scheme: light)");
		const apply = () => {
			document.documentElement.dataset.theme = theme === "system" ? (light.matches ? "light" : "dark") : theme;
			window.dispatchEvent(new Event("themechange"));
		};
		apply();
		light.addEventListener("change", apply);
		return () => light.removeEventListener("change", apply);
	}, [theme]);
}

function Toasts() {
	const list = useApp((s) => s.toasts);
	const dismiss = useApp((s) => s.dismiss);
	return (
		<div
			aria-live="polite"
			className="pointer-events-none fixed bottom-5 left-1/2 z-50 flex -translate-x-1/2 flex-col items-center gap-2"
		>
			{list.map((t) => (
				<div
					key={t.id}
					role={t.bad ? "alert" : "status"}
					className="toast pointer-events-auto flex max-w-[560px] items-center gap-3 rounded-pop bg-ink py-1.5 pr-1.5 pl-4 text-on-ink shadow-pop"
				>
					{t.bad && <Icon name="warn" className="shrink-0" />}
					<span className="min-w-0 py-1 [overflow-wrap:anywhere]">{t.text}</span>
					{t.action && (
						<button
							type="button"
							className="ctl shrink-0 bg-on-ink/15 hover:bg-on-ink/25"
							onClick={() => {
								t.action?.run();
								dismiss(t.id);
							}}
						>
							{t.action.label}
						</button>
					)}
					<button
						type="button"
						aria-label="Dismiss"
						className="ctl w-7 shrink-0 px-0! hover:bg-on-ink/15"
						onClick={() => dismiss(t.id)}
					>
						<Icon name="close" size={13} />
					</button>
				</div>
			))}
		</div>
	);
}
