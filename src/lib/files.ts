// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { open, save } from "@tauri-apps/plugin-dialog";
import { useApp } from "./app";

/** Test runs answer here, so an automated check never opens a window on the user's desktop. */
const planned: { path?: string | null } = {};
if (import.meta.env.DEV) Object.assign(window, { lumotakeFiles: planned });
const testing = () => import.meta.env.DEV && useApp.getState().boot?.rig;

export async function askSave(o: Parameters<typeof save>[0]): Promise<string | null> {
	return testing() ? (planned.path ?? null) : save(o);
}

export async function askOpen(o: { title: string; directory?: boolean; filters?: { name: string; extensions: string[] }[] }) {
	return testing() ? (planned.path ?? null) : open({ ...o, multiple: false });
}
