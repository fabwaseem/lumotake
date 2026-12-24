// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { useEffect, useState } from "react";
import { Bar, Button, Group, IconButton, Switch } from "@/components/ui/controls";
import { useApp } from "@/lib/app";
import { removeCover, setCover } from "@/lib/edit";
import { ipc } from "@/lib/ipc";
import { clock } from "@/lib/time";
import type { Cover, Private } from "@/lib/types";
import { findPrivate } from "./actions";
import { player } from "./player";
import { useEditor } from "./store";

const NAMES: Record<Private, string> = {
	email: "Email address",
	phone: "Phone number",
	card: "Card number",
	iban: "Bank account",
	key: "Key or password",
	address: "IP address",
	word: "Your word",
	drawn: "Drawn by you",
};

export function PrivateTab() {
	const edit = useEditor((s) => s.edit);
	const job = useEditor((s) => s.job);
	const drawing = useEditor((s) => s.drawing);
	const duration = useEditor((s) => s.project?.media.duration ?? 0);
	if (!edit) return null;
	const fresh = edit.checked !== null && Math.abs(edit.checked - duration) < 0.01;
	const covers = [...edit.covers].sort((a, b) => a.start - b.start);
	return (
		<>
			<Group title="Private information">
				{job?.kind === "private" ? (
					<div role="status">
						<p className="mb-2 flex justify-between text-ink2">
							Reading the picture <span className="tc text-[11px]">{Math.round(job.part * 100)}%</span>
						</p>
						<Bar value={job.part} />
						<Button className="mt-3" onClick={() => void ipc.cancelJob()}>
							Stop
						</Button>
					</div>
				) : (
					<>
						<p className="text-ink2">
							{fresh
								? "The whole recording was read. Look through the list, because text recognition can miss things."
								: edit.checked !== null
									? "The recording changed since the last check. Check it again."
									: "Reads every part of the recording on this PC and hides email addresses, phone and card numbers, keys and passwords."}
						</p>
						<div className="mt-2 flex gap-2">
							<Button look={fresh ? "raised" : "main"} icon="hide" disabled={!!job} onClick={() => void findPrivate()}>
								{edit.checked === null ? "Check recording" : "Check again"}
							</Button>
							<Button aria-pressed={drawing} onClick={() => useEditor.setState({ drawing: !drawing })}>
								{drawing ? "Drag on the picture" : "Draw a cover"}
							</Button>
						</div>
					</>
				)}
			</Group>
			{covers.length > 0 && (
				<ul aria-label="Hidden places" className="border-b border-line py-1.5">
					{covers.map((c) => (
						<Row key={c.id} c={c} />
					))}
				</ul>
			)}
			<Words />
			<p className="px-4 py-3 text-label text-ink3">
				Covers are painted into the exported video. The original recording in your library still shows everything.
			</p>
		</>
	);
}

function Row({ c }: { c: Cover }) {
	const edit = useEditor((s) => s.edit);
	const tl = useEditor((s) => s.tl);
	const change = useEditor((s) => s.change);
	if (!edit) return null;
	const [a, b] = [tl.outAt(c.start), tl.outAt(c.end)];
	const cut = b - a < 0.01;
	const drawn = c.kind === "drawn";
	const go = () => {
		player.pause();
		player.seek(Math.min(a + Math.min(0.25, (b - a) / 2), player.duration));
	};
	const nudge = (e: React.KeyboardEvent) => {
		const d = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key];
		if (!drawn || !d) return;
		e.preventDefault();
		e.stopPropagation();
		const k = (v: number, hi: number) => Math.min(Math.max(v, 0), hi);
		const path = c.path.map((s) =>
			e.shiftKey
				? { ...s, w: k(s.w + d[0] * 0.01, 1 - s.x), h: k(s.h + d[1] * 0.01, 1 - s.y) }
				: { ...s, x: k(s.x + d[0] * 0.01, 1 - s.w), y: k(s.y + d[1] * 0.01, 1 - s.h) },
		);
		change(setCover(edit, c.id, { path }), `cover-${c.id}`);
	};
	const end = (side: "start" | "end") => {
		const t = tl.srcAt(player.time);
		const next = side === "start" ? { start: t, end: c.end } : { start: c.start, end: t };
		if (next.end - next.start < 0.1) return useApp.getState().toast({ text: "Move the playhead further away first." });
		change(setCover(edit, c.id, next));
	};
	return (
		<li data-testid="cover" className="px-2">
			<div className="flex items-center gap-1 rounded-ctl pr-2 hover:bg-raised-hi">
				<button
					type="button"
					disabled={cut}
					aria-label={`${NAMES[c.kind]} ${c.hint}, go to ${clock(a)}${drawn ? ". Arrow keys move it, Shift and arrows resize it." : ""}`}
					className={`min-w-0 flex-1 rounded-ctl px-2 py-1.5 text-left ${c.on ? "" : "text-ink3"}`}
					onClick={go}
					onKeyDown={nudge}
				>
					<span className="block truncate">
						{NAMES[c.kind]} <span className="text-ink2">{c.hint}</span>
					</span>
					<span className="tc block text-[11px] text-ink3">{cut ? "In a part you cut" : `${clock(a)} - ${clock(b)}`}</span>
				</button>
				{drawn && <IconButton icon="trash" label="Delete this cover" onClick={() => change(removeCover(edit, c.id))} />}
				<Switch
					label=""
					name={`Hide ${NAMES[c.kind]} ${c.hint}`}
					checked={c.on}
					onChange={(on) => change(setCover(edit, c.id, { on }))}
				/>
			</div>
			{drawn && c.on && (
				<div className="flex gap-1.5 px-2 pb-1.5">
					<Button onClick={() => end("start")}>Start at playhead</Button>
					<Button onClick={() => end("end")}>End at playhead</Button>
				</div>
			)}
		</li>
	);
}

/** Names of customers, projects or people that no pattern could know. */
function Words() {
	const words = useApp((s) => s.boot?.settings.privateWords);
	const [text, setText] = useState("");
	const joined = words?.join(", ") ?? "";
	useEffect(() => setText(joined), [joined]);
	const save = () => {
		const list = text
			.split(",")
			.map((w) => w.trim())
			.filter((w) => w.length > 1);
		if (list.join(", ") !== joined) useApp.getState().saveSettings({ privateWords: list });
	};
	return (
		<Group title="Always hide these words">
			<input
				aria-label="Words to hide, separated by commas"
				className="field"
				placeholder="Customer names, project names"
				value={text}
				spellCheck={false}
				onChange={(e) => setText(e.target.value)}
				onBlur={save}
				onKeyDown={(e) => e.key === "Enter" && save()}
			/>
			<p className="text-label text-ink3">Separate them with commas. They apply to every recording at the next check.</p>
		</Group>
	);
}
