// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

// One project is open at a time. Opening and closing wait for each other, or a late close would shut the next project.
import { useApp } from "@/lib/app";
import { ipc } from "@/lib/ipc";
import type { Opened } from "@/lib/types";

let turn: Promise<unknown> = Promise.resolve();

export function openProject(id: string): Promise<Opened> {
	const r = turn.then(() => ipc.open(id));
	turn = r.catch(() => {});
	return r;
}

export function closeProject() {
	turn = turn.then(ipc.close).catch(useApp.getState().fail);
}

/** Resolves when an editor that is leaving the screen has let go of its files. */
export async function editorClosed() {
	await new Promise((r) => setTimeout(r, 60));
	await turn;
}
