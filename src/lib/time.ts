// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

/** 1:04.27 with hundredths, padded so digits never move. */
export function timecode(s: number, parts: "full" | "short" = "full"): string {
	const cs = Math.max(0, Math.round((Number.isFinite(s) ? s : 0) * 100));
	const h = Math.floor(cs / 360000);
	const m = Math.floor(cs / 6000) % 60;
	const sec = Math.floor(cs / 100) % 60;
	const p = (n: number) => String(n).padStart(2, "0");
	const head = h ? `${h}:${p(m)}:${p(sec)}` : `${parts === "full" ? p(m) : m}:${p(sec)}`;
	return parts === "full" ? `${head}.${p(cs % 100)}` : head;
}

/** 1:04, for sentences. */
export const clock = (s: number) => timecode(s, "short");

export function bytes(n: number): string {
	if (n < 1024 * 1024) return `${Math.max(1, Math.round(n / 1024))} KB`;
	const mb = n / 1024 / 1024;
	return mb < 1024 ? `${mb.toFixed(mb < 10 ? 1 : 0)} MB` : `${(mb / 1024).toFixed(1)} GB`;
}

export function left(s: number): string {
	if (s < 5) return "a few seconds left";
	if (s < 60) return `${Math.ceil(s / 5) * 5} seconds left`;
	const m = Math.ceil(s / 60);
	return m === 1 ? "1 minute left" : `${m} minutes left`;
}

const day = new Intl.DateTimeFormat(undefined, { day: "numeric", month: "short", year: "numeric" });
const hour = new Intl.DateTimeFormat(undefined, { hour: "2-digit", minute: "2-digit" });

export function when(ms: number, now = Date.now()): string {
	const d = new Date(ms);
	const start = (t: number) => new Date(t).setHours(0, 0, 0, 0);
	const days = Math.round((start(now) - start(ms)) / 86_400_000);
	if (days === 0) return `Today, ${hour.format(d)}`;
	if (days === 1) return `Yesterday, ${hour.format(d)}`;
	return day.format(d);
}

/** Ruler labels: whole seconds as 1:04, finer steps as 1:04.5. */
export const tick = (s: number, step: number) => timecode(s + 1e-6, "short") + (step < 1 ? `.${Math.round(s * 10) % 10}` : "");

/** Ruler step in seconds that leaves at least `min` pixels between labels. */
export function rulerStep(pxPerSecond: number, min = 72): number {
	return [0.1, 0.2, 0.5, 1, 2, 5, 10, 15, 30, 60, 120, 300, 600, 1800, 3600].find((s) => s * pxPerSecond >= min) ?? 7200;
}
