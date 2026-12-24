// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { listen } from "@tauri-apps/api/event";
import { useEffect, useRef, useState } from "react";
import { Button } from "@/components/ui/controls";
import { Icon } from "@/components/ui/icons";
import { ipc, message } from "@/lib/ipc";
import { bytes, timecode } from "@/lib/time";
import type { RecordStatus } from "@/lib/types";

/** The bar shown while recording. Windows leaves it out of the picture. */
export function Hud() {
	const [count, setCount] = useState<number | null>(null);
	const [st, setSt] = useState<RecordStatus | null>(null);
	const [saving, setSaving] = useState(false);
	const [ask, setAsk] = useState(false);
	const [bad, setBad] = useState<string | null>(null);
	const meter = useRef<HTMLSpanElement>(null);

	useEffect(() => {
		const off = [
			listen<number>("countdown", (e) => setCount(e.payload)),
			listen<RecordStatus>("recording-status", (e) => {
				setCount(0);
				setSt(e.payload);
				const level = Math.max(e.payload.mic ?? 0, e.payload.system ?? 0);
				if (meter.current) meter.current.style.transform = `scaleY(${Math.min(1, Math.sqrt(level) * 1.3)})`;
			}),
			listen("recording-saving", () => setSaving(true)),
		];
		void ipc.showMain();
		return () => {
			for (const o of off) void o.then((f) => f());
		};
	}, []);

	const fail = (e: unknown) => setBad(message(e));
	const live = count === 0 && st;
	const fault = bad ?? st?.fault;
	return (
		<div
			data-tauri-drag-region
			className="flex h-full items-center gap-2 bg-panel pr-2.5 pl-4 shadow-[inset_0_0_0_1px_var(--line)]"
		>
			{saving ? (
				<p role="status" className="flex-1 text-center">
					Saving the recording
				</p>
			) : ask ? (
				<>
					<p className="flex-1">Delete this recording?</p>
					<Button onClick={() => setAsk(false)}>Keep going</Button>
					<Button look="main" onClick={() => ipc.discardRecording().catch(fail)}>
						Delete
					</Button>
				</>
			) : !live ? (
				<>
					<span className="tc w-7 text-[22px] font-strong" data-testid="count">
						{count || ""}
					</span>
					<p className="flex-1 text-ink2">{count ? "Recording starts" : "Getting ready"}</p>
					<Button onClick={() => ipc.discardRecording().catch(fail)}>Cancel</Button>
				</>
			) : (
				<>
					<span className={`size-3 rounded-full ${st.paused ? "bg-ink3" : "tally-pulse bg-tally"}`} />
					<span className="tc w-[86px] pl-1 text-[15px] font-mid" data-testid="elapsed">
						{timecode(st.elapsed)}
					</span>
					{!st.paused && (st.mic !== null || st.system !== null) && (
						<span aria-hidden="true" className="flex h-5 w-1 items-end overflow-hidden rounded-full bg-track">
							<span ref={meter} className="h-full w-full origin-bottom bg-ink2" style={{ transform: "scaleY(0)" }} />
						</span>
					)}
					<p
						className={`min-w-0 flex-1 truncate pl-1 text-label ${fault ? "text-caution" : "text-ink3"}`}
						title={fault ?? undefined}
						role={fault ? "alert" : undefined}
					>
						{fault ?? (st.paused ? "Paused" : bytes(st.bytes))}
					</p>
					<button
						type="button"
						aria-label={st.paused ? "Resume" : "Pause"}
						title={st.paused ? "Resume" : "Pause"}
						className="ctl ctl-plain h-9! w-9 px-0!"
						onClick={() => ipc.pauseRecording(!st.paused).catch(fail)}
					>
						<Icon name={st.paused ? "play" : "pause"} />
					</button>
					<button
						type="button"
						aria-label="Delete recording"
						title="Delete recording"
						className="ctl ctl-plain h-9! w-9 px-0!"
						onClick={() => setAsk(true)}
					>
						<Icon name="trash" />
					</button>
					<button type="button" className="ctl ctl-main h-9! px-3.5!" onClick={() => ipc.stopRecording().catch(fail)}>
						<span className="size-2.5 rounded-[2px] bg-current" />
						Stop
					</button>
				</>
			)}
		</div>
	);
}
