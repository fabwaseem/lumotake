// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { create } from "zustand";
import { ipc, message } from "./ipc";
import type { Boot, Settings } from "./types";

export type Toast = { id: number; text: string; bad?: boolean; action?: { label: string; run: () => void } };
/** `fresh` marks a recording that was just made, so its steps are looked for once. */
type View = { name: "library" } | { name: "editor"; id: string; fresh?: boolean };

type App = {
	boot: Boot | null;
	view: View;
	settingsOpen: false | "general" | "recording" | "storage" | "about";
	paletteOpen: boolean;
	shortcutsOpen: boolean;
	exportOpen: boolean;
	recording: boolean;
	toasts: Toast[];
	set: (p: Partial<App>) => void;
	toast: (t: Omit<Toast, "id">) => void;
	dismiss: (id: number) => void;
	fail: (e: unknown) => void;
	saveSettings: (p: Partial<Settings>) => void;
};

let next = 1;
let saving: ReturnType<typeof setTimeout> | undefined;

export const useApp = create<App>((set, get) => ({
	boot: null,
	view: { name: "library" },
	settingsOpen: false,
	paletteOpen: false,
	shortcutsOpen: false,
	exportOpen: false,
	recording: false,
	toasts: [],
	set: (p) => set(p),
	toast: (t) => {
		const id = next++;
		set({ toasts: [...get().toasts.slice(-2), { ...t, id }] });
		setTimeout(() => get().dismiss(id), t.action || t.bad ? 12_000 : 7000);
	},
	dismiss: (id) => set({ toasts: get().toasts.filter((t) => t.id !== id) }),
	fail: (e) => get().toast({ text: message(e), bad: true }),
	saveSettings: (p) => {
		const boot = get().boot;
		if (!boot) return;
		set({ boot: { ...boot, settings: { ...boot.settings, ...p } } });
		// Dragging a splitter changes this many times a second.
		clearTimeout(saving);
		saving = setTimeout(() => {
			const s = get().boot?.settings;
			if (!s) return;
			ipc
				.saveSettings(s)
				.then((hotkeyProblem) => {
					const b = get().boot;
					if (b) set({ boot: { ...b, hotkeyProblem } });
				})
				.catch(get().fail);
		}, 200);
	},
}));
