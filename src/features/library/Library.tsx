// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useVirtualizer } from "@tanstack/react-virtual";
import { useEffect, useMemo, useRef, useState } from "react";
import { Button, Confirm, Segments } from "@/components/ui/controls";
import { Icon } from "@/components/ui/icons";
import { DropMenu } from "@/components/ui/menu";
import { Console } from "@/features/record/Console";
import { useApp } from "@/lib/app";
import { useBlobUrl } from "@/lib/blob";
import { ipc, message } from "@/lib/ipc";
import { bytes, timecode, when } from "@/lib/time";
import type { Summary, Unfinished } from "@/lib/types";

const open = (id: string) => useApp.getState().set({ view: { name: "editor", id } });

export function Library() {
	return (
		<main className="flex min-h-0 flex-1">
			<Console />
			<Sheet />
		</main>
	);
}

function useLibrary() {
	const client = useQueryClient();
	const { toast, fail } = useApp.getState();
	const refresh = () => client.invalidateQueries({ queryKey: ["projects"] });
	const run = async <T,>(p: Promise<T>) => {
		try {
			return await p;
		} catch (e) {
			fail(e);
			return null;
		} finally {
			void refresh();
			void client.invalidateQueries({ queryKey: ["unfinished"] });
		}
	};
	return {
		run,
		remove: async (p: Summary) => {
			if ((await run(ipc.remove(p.id).then(() => true))) === null) return;
			toast({ text: `"${p.name}" moved to Deleted.`, action: { label: "Undo", run: () => void run(ipc.restore(p.id)) } });
		},
		restore: (p: Summary) => run(ipc.restore(p.id)),
		duplicate: (p: Summary) => run(ipc.duplicate(p.id)),
		rename: (p: Summary, name: string) => run(ipc.rename(p.id, name)),
	};
}

function Sheet() {
	const [trashed, setTrashed] = useState(false);
	const [find, setFind] = useState("");
	const [emptying, setEmptying] = useState(false);
	const [busy, setBusy] = useState(false);
	const list = useQuery({ queryKey: ["projects", trashed], queryFn: () => ipc.projects(trashed) });
	const deleted = useQuery({ queryKey: ["projects", true], queryFn: () => ipc.projects(true) });
	const lost = useQuery({ queryKey: ["unfinished"], queryFn: ipc.unfinished });
	const lib = useLibrary();
	const shown = useMemo(() => {
		const q = find.trim().toLowerCase();
		return (list.data ?? []).filter((p) => p.name.toLowerCase().includes(q));
	}, [list.data, find]);
	const sample = async () => {
		setBusy(true);
		const p = await lib.run(ipc.createSample());
		setBusy(false);
		if (p) open(p.id);
	};
	const none = list.data?.length === 0;
	const back = deleted.data?.length ?? 0;
	useEffect(() => {
		if (trashed && back === 0 && deleted.isSuccess) setTrashed(false);
	}, [trashed, back, deleted.isSuccess]);
	return (
		<section aria-label="Recordings" className="flex min-w-0 flex-1 flex-col">
			<header className="flex h-[60px] shrink-0 items-center gap-3 px-6">
				<h1 className="text-page">{trashed ? "Deleted" : "Recordings"}</h1>
				<span className="tc pt-1 text-[11px] text-ink3">{list.data?.length || ""}</span>
				<div className="flex-1" />
				{back > 0 && (
					<Segments
						label="Show"
						value={trashed ? "deleted" : "kept"}
						onChange={(v) => setTrashed(v === "deleted")}
						items={[
							{ value: "kept", label: "Recordings" },
							{ value: "deleted", label: `Deleted (${back})` },
						]}
					/>
				)}
				{trashed && back > 0 && <Button onClick={() => setEmptying(true)}>Delete for good...</Button>}
				{(list.data?.length ?? 0) > 5 && (
					<label className="relative w-44">
						<Icon name="search" size={14} className="absolute top-[7px] left-2 text-ink3" />
						<input
							aria-label="Find a recording"
							placeholder="Find"
							className="field pl-7!"
							value={find}
							onChange={(e) => setFind(e.target.value)}
							onKeyDown={(e) => e.key === "Escape" && setFind("")}
						/>
					</label>
				)}
			</header>
			{lost.data?.map((u) => (
				<Recover key={u.id} item={u} />
			))}
			{list.isError ? (
				<div role="alert" className="flex flex-1 flex-col items-center justify-center gap-4">
					<p className="max-w-md text-center text-ink2">{message(list.error)}</p>
					<Button onClick={() => void list.refetch()}>Try again</Button>
				</div>
			) : !list.data ? (
				<div className="grid grid-cols-[repeat(auto-fill,minmax(232px,1fr))] gap-5 px-6" aria-busy="true">
					{[0, 1, 2].map((i) => (
						<div key={i} className="skeleton aspect-video rounded-[3px]" />
					))}
				</div>
			) : none && !trashed ? (
				<First busy={busy} sample={sample} />
			) : !shown.length ? (
				<p className="px-6 pt-4 text-ink2">Nothing is called "{find}".</p>
			) : (
				<Grid items={shown} trashed={trashed} lib={lib} />
			)}
			<Confirm
				open={emptying}
				onClose={() => setEmptying(false)}
				title={`Delete ${back} ${back === 1 ? "recording" : "recordings"} for good?`}
				body="The video files are removed from this PC. This cannot be undone."
				action="Delete for good"
				onConfirm={() => void lib.run(ipc.emptyDeleted())}
			/>
		</section>
	);
}

function First({ busy, sample }: { busy: boolean; sample: () => void }) {
	return (
		<div className="flex flex-1 items-center justify-center px-10 pb-[60px]">
			<div className="w-full max-w-[520px]">
				<svg viewBox="0 0 520 120" className="w-full text-ink" aria-hidden="true">
					<path d="M0 104H520" stroke="var(--line)" />
					<path
						d="M0 104H90C140 104 135 24 185 24H250C300 24 295 104 345 104H365C400 104 398 58 432 58H455C488 58 486 104 520 104V120H0Z"
						fill="var(--lens)"
						fillOpacity="0.45"
					/>
					<path
						d="M0 104H90C140 104 135 24 185 24H250C300 24 295 104 345 104H365C400 104 398 58 432 58H455C488 58 486 104 520 104"
						fill="none"
						stroke="currentColor"
						strokeWidth="2"
					/>
					{[178, 232, 428].map((x) => (
						<circle key={x} cx={x} cy="112" r="3" fill="var(--ink2)" />
					))}
				</svg>
				<h2 className="mt-7 text-page">Record a demo once. Keep it up to date.</h2>
				<p className="mt-2 max-w-[60ch] text-ink2">
					Lumotake does the camera work and splits the demo into steps. When your product changes, record only the step that
					changed.
				</p>
				<Button className="mt-5" icon="play" busy={busy} onClick={sample}>
					{busy ? "Making the sample" : "Open the sample"}
				</Button>
			</div>
		</div>
	);
}

function Recover({ item }: { item: Unfinished }) {
	const lib = useLibrary();
	const [busy, setBusy] = useState(false);
	const [ask, setAsk] = useState(false);
	const save = async () => {
		setBusy(true);
		const p = await lib.run(ipc.recover(item.id));
		setBusy(false);
		if (p) open(p.id);
	};
	return (
		<div
			role="status"
			className="mx-6 mb-4 flex items-center gap-4 rounded-ctl bg-raised px-4 py-3 shadow-[inset_0_0_0_1px_var(--line)]"
		>
			<Icon name="restore" className="shrink-0" />
			<div className="min-w-0 flex-1">
				<p className="truncate font-strong">{item.name}</p>
				<p className="text-ink2">This recording was cut off, but {bytes(item.bytes)} of it is safe.</p>
			</div>
			<Button look="plain" disabled={busy} onClick={() => setAsk(true)}>
				Delete
			</Button>
			<Button look="main" busy={busy} onClick={save}>
				{busy ? "Recovering" : "Recover"}
			</Button>
			<Confirm
				open={ask}
				onClose={() => setAsk(false)}
				title="Delete the cut-off recording?"
				body="It has not been turned into a project, so it cannot be brought back."
				action="Delete"
				onConfirm={() => void lib.run(ipc.discardUnfinished(item.id))}
			/>
		</div>
	);
}

function Grid({ items, trashed, lib }: { items: Summary[]; trashed: boolean; lib: ReturnType<typeof useLibrary> }) {
	const box = useRef<HTMLDivElement>(null);
	const [width, setWidth] = useState(0);
	useEffect(() => {
		const el = box.current;
		if (!el) return;
		const o = new ResizeObserver(() => setWidth(el.clientWidth - 48));
		o.observe(el);
		return () => o.disconnect();
	}, []);
	const cols = Math.max(1, Math.floor((width + 20) / 252));
	const cell = (width - (cols - 1) * 20) / cols;
	const rows = Math.ceil(items.length / cols);
	const height = Math.round((cell * 9) / 16 + 66);
	const v = useVirtualizer({
		count: width ? rows : 0,
		getScrollElement: () => box.current,
		estimateSize: () => height,
		overscan: 2,
	});
	// biome-ignore lint/correctness/useExhaustiveDependencies: a new cell height means every row moved
	useEffect(() => v.measure(), [height]);
	const move = (e: React.KeyboardEvent, i: number) => {
		const d = { ArrowLeft: -1, ArrowRight: 1, ArrowUp: -cols, ArrowDown: cols }[e.key];
		if (!d || e.target !== e.currentTarget) return;
		const to = i + d;
		if (to < 0 || to >= items.length) return;
		e.preventDefault();
		v.scrollToIndex(Math.floor(to / cols));
		requestAnimationFrame(() => box.current?.querySelector<HTMLElement>(`[data-index="${to}"]`)?.focus());
	};
	return (
		<div ref={box} className="min-h-0 flex-1 overflow-y-auto px-6">
			<div className="relative" style={{ height: v.getTotalSize() }}>
				{v.getVirtualItems().map((r) => (
					<div
						key={r.key}
						className="absolute inset-x-0 top-0 grid gap-5"
						style={{ transform: `translateY(${r.start}px)`, gridTemplateColumns: `repeat(${cols}, minmax(0, 1fr))` }}
					>
						{items.slice(r.index * cols, (r.index + 1) * cols).map((p, i) => (
							<Card
								key={p.id}
								p={p}
								index={r.index * cols + i}
								trashed={trashed}
								lib={lib}
								onKey={(e) => move(e, r.index * cols + i)}
							/>
						))}
					</div>
				))}
			</div>
		</div>
	);
}

function Card({
	p,
	index,
	trashed,
	lib,
	onKey,
}: {
	p: Summary;
	index: number;
	trashed: boolean;
	lib: ReturnType<typeof useLibrary>;
	onKey: (e: React.KeyboardEvent) => void;
}) {
	const [naming, setNaming] = useState(false);
	const { data } = useQuery({ queryKey: ["thumb", p.id, p.updatedAt], queryFn: () => ipc.thumb(p.id), staleTime: Infinity });
	const url = useBlobUrl(data);
	const go = () => (trashed ? void lib.restore(p) : open(p.id));
	return (
		<article className="group">
			<button
				type="button"
				data-testid="project"
				data-index={index}
				aria-label={trashed ? `Restore ${p.name}` : `Open ${p.name}, ${timecode(p.duration, "short")} long`}
				className={`relative block aspect-video w-full overflow-hidden rounded-[3px] bg-well outline-2 outline-offset-2 outline-transparent transition-[outline-color] duration-[120ms] hover:outline-ink3 focus-visible:outline-ink ${trashed ? "opacity-60" : ""}`}
				onClick={go}
				onKeyDown={(e) => {
					if (e.key === "Delete" && !trashed) void lib.remove(p);
					else if (e.key === "F2" && !trashed) {
						e.preventDefault();
						setNaming(true);
					} else onKey(e);
				}}
			>
				{url && <img src={url} alt="" draggable={false} className="size-full object-contain" />}
				<span className="tc absolute right-1.5 bottom-1.5 rounded-[3px] bg-black/75 px-1.5 py-px text-[10.5px] text-white">
					{timecode(p.duration, "short")}
				</span>
			</button>
			<div className="flex items-start gap-1 pt-2">
				<div className="min-w-0 flex-1">
					{naming ? (
						<Rename
							name={p.name}
							done={(n) => {
								setNaming(false);
								if (n && n !== p.name) void lib.rename(p, n);
							}}
						/>
					) : (
						<p className="truncate font-mid" title={p.name}>
							{p.name}
						</p>
					)}
					<p className="truncate text-label text-ink3">
						{p.sample ? "Sample" : when(trashed && p.trashedAt ? p.trashedAt : p.createdAt)}
					</p>
				</div>
				<DropMenu
					trigger={
						<button
							type="button"
							aria-label={`More for ${p.name}`}
							className="ctl ctl-plain -mt-0.5 w-7 px-0! text-ink3 opacity-0 group-focus-within:opacity-100 group-hover:opacity-100 data-[popup-open]:opacity-100"
						>
							<Icon name="more" />
						</button>
					}
					items={
						trashed
							? [{ label: "Restore", icon: "restore", run: () => void lib.restore(p) }]
							: [
									{ label: "Open", icon: "play", keys: "Enter", run: go },
									{ label: "Rename", icon: "edit", keys: "F2", run: () => setTimeout(() => setNaming(true), 60) },
									{ label: "Duplicate", icon: "copy", run: () => void lib.duplicate(p) },
									"line",
									{ label: "Delete", icon: "trash", keys: "Delete", run: () => void lib.remove(p) },
								]
					}
				/>
			</div>
		</article>
	);
}

export function Rename({ name, done, className = "" }: { name: string; done: (n: string | null) => void; className?: string }) {
	const over = useRef(false);
	const end = (v: string | null) => {
		if (over.current) return;
		over.current = true;
		done(v?.trim() || null);
	};
	return (
		<input
			autoFocus
			aria-label="Name"
			maxLength={120}
			defaultValue={name}
			className={`field h-6! px-1.5! ${className}`}
			onFocus={(e) => e.target.select()}
			onBlur={(e) => end(e.target.value)}
			onKeyDown={(e) => {
				e.stopPropagation();
				if (e.key === "Enter") end(e.currentTarget.value);
				if (e.key === "Escape") end(null);
			}}
		/>
	);
}
