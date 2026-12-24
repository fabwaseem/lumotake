// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

// Plays the finished video. Rust draws each frame and mixes the sound; the sound card is the clock.
import { ipc } from "@/lib/ipc";

const RATE = 48_000;
const CHUNK = 0.25;
const AHEAD = 0.75;
const SLOTS = 3;

type SharedEvent = Event & { getBuffer: () => ArrayBuffer };
type WebView = {
	addEventListener: (n: "sharedbufferreceived", f: (e: SharedEvent) => void, o?: { once: boolean }) => void;
	releaseBuffer: (b: ArrayBuffer) => void;
};
/** The part of WebView2's own page API used here. */
const { webview } = (window as unknown as { chrome: { webview: WebView } }).chrome;

class Player {
	time = 0;
	playing = false;
	duration = 0;
	volume = 1;
	/** Frames drawn and the smoothed time one takes, for tests and diagnosis. */
	stats = { frames: 0, ms: 0 };
	private id = "";
	private canvas: HTMLCanvasElement | null = null;
	private size = { w: 0, h: 0 };
	private flying = new Set<number>();
	private growing = false;
	private shared: ArrayBuffer | null = null;
	private seq = 0;
	private shown = 0;
	private asked = 0;
	private wanted = false;
	private raf = 0;
	private audio: AudioContext | null = null;
	private gain: GainNode | null = null;
	private nodes = new Set<AudioBufferSourceNode>();
	private anchor = { ctx: 0, t: 0 };
	private queued = 0;
	private run = 0;
	private timer = 0;
	private onTime = new Set<(t: number) => void>();
	private onState = new Set<() => void>();
	private failed: (e: unknown) => void = () => {};

	open(id: string, duration: number, failed: (e: unknown) => void) {
		this.pause();
		this.id = id;
		this.duration = duration;
		this.failed = failed;
		this.setTime(0);
		this.redraw();
	}

	close() {
		this.pause();
		this.id = "";
	}

	attach(canvas: HTMLCanvasElement | null) {
		this.canvas = canvas;
		if (canvas) this.redraw();
	}

	resize(w: number, h: number) {
		if (w === this.size.w && h === this.size.h) return;
		this.size = { w, h };
		this.redraw();
	}

	watchTime = (f: (t: number) => void) => {
		this.onTime.add(f);
		return () => {
			this.onTime.delete(f);
		};
	};

	watchState = (f: () => void) => {
		this.onState.add(f);
		return () => {
			this.onState.delete(f);
		};
	};

	isPlaying = () => this.playing;
	getTime = () => this.time;

	/** The edit changed: show it now and restart the sound from here. */
	changed(duration: number, sound: boolean) {
		this.duration = duration;
		if (this.time > duration) this.setTime(duration);
		if (this.playing && sound) this.startSound();
		this.redraw();
	}

	setVolume(v: number) {
		this.volume = v;
		if (this.gain) this.gain.gain.value = v;
	}

	seek(t: number) {
		this.setTime(Math.min(Math.max(t, 0), this.duration));
		if (this.playing) this.startSound();
		this.redraw();
	}

	toggle() {
		if (this.playing) this.pause();
		else this.play();
	}

	play() {
		if (!this.id || this.duration <= 0 || this.playing) return;
		if (this.time >= this.duration - 0.02) this.setTime(0);
		this.playing = true;
		this.startSound();
		this.tick();
		for (const f of this.onState) f();
	}

	pause() {
		if (!this.playing) return;
		this.playing = false;
		cancelAnimationFrame(this.raf);
		this.stopSound();
		this.redraw();
		for (const f of this.onState) f();
	}

	redraw() {
		this.wanted = true;
		void this.pump();
	}

	private setTime(t: number) {
		this.time = t;
		for (const f of this.onTime) f(t);
	}

	private now() {
		return this.audio ? this.anchor.t + (this.audio.currentTime - this.anchor.ctx) : this.time;
	}

	private tick = () => {
		if (!this.playing) return;
		const t = this.now();
		if (t >= this.duration) {
			this.setTime(this.duration);
			this.pause();
			return;
		}
		this.setTime(Math.max(t, 0));
		// Recordings have at most 60 pictures a second; fast displays would only waste power.
		if (performance.now() - this.asked > 14) {
			this.asked = performance.now();
			this.redraw();
		}
		this.raf = requestAnimationFrame(this.tick);
	};

	/** Shared memory for `SLOTS` pictures of the current size. */
	private async grow(bytes: number) {
		const got = new Promise<ArrayBuffer>((ok) => {
			webview.addEventListener("sharedbufferreceived", (e) => ok(e.getBuffer()), { once: true });
		});
		await ipc.previewBuffer(bytes);
		const old = this.shared;
		this.shared = await got;
		if (old) webview.releaseBuffer(old);
	}

	private async pump() {
		// Overlapping requests hide the wait for the graphics card. A still picture needs only one.
		const most = this.playing ? SLOTS : 1;
		if (this.flying.size >= most || !this.wanted || !this.canvas || !this.id || this.size.w < 16 || this.growing) return;
		const { w, h } = this.size;
		const len = w * h * 4;
		if (!this.shared || this.shared.byteLength < len * SLOTS) {
			// Slots move when the memory is replaced, so nothing may be drawing.
			if (this.flying.size) return;
			this.growing = true;
			try {
				await this.grow(len * SLOTS);
			} catch (e) {
				this.wanted = false;
				this.failed(e);
				return;
			} finally {
				this.growing = false;
			}
			return void this.pump();
		}
		this.wanted = false;
		const { id, shared } = this;
		const begun = performance.now();
		const slot = [0, 1, 2].find((s) => !this.flying.has(s)) ?? 0;
		this.flying.add(slot);
		const seq = ++this.seq;
		// While playing, ask for the moment the picture will actually appear.
		const t = this.playing ? Math.min(this.now() + this.stats.ms / 1000, this.duration) : this.time;
		try {
			const drawn = await ipc.frame(id, t, w, h, slot, seq);
			const c = this.canvas;
			if (drawn && c && seq > this.shown && id === this.id) {
				this.shown = seq;
				if (c.width !== w || c.height !== h) {
					c.width = w;
					c.height = h;
				}
				const px = new Uint8ClampedArray(shared, slot * len, len);
				c.getContext("2d", { alpha: false })?.putImageData(new ImageData(px, w, h), 0, 0);
				const ms = performance.now() - begun;
				this.stats = { frames: this.stats.frames + 1, ms: this.stats.ms * 0.8 + ms * 0.2 };
			}
		} catch (e) {
			if (id === this.id) {
				this.failed(e);
				this.pause();
			}
		} finally {
			this.flying.delete(slot);
		}
		if (this.wanted) void this.pump();
	}

	private startSound() {
		this.stopSound();
		this.audio ??= new AudioContext({ sampleRate: RATE, latencyHint: "interactive" });
		const c = this.audio;
		if (!this.gain) {
			this.gain = c.createGain();
			this.gain.connect(c.destination);
		}
		const gain = this.gain;
		gain.gain.value = this.volume;
		void c.resume();
		const run = ++this.run;
		this.anchor = { ctx: c.currentTime + 0.05, t: this.time };
		this.queued = Math.round(this.time * RATE);
		const fill = async () => {
			while (run === this.run && this.queued / RATE < Math.min(this.now() + AHEAD, this.duration)) {
				const from = this.queued;
				const n = CHUNK * RATE;
				this.queued += n;
				const pcm = new Float32Array(await ipc.audio(from, n));
				if (run !== this.run) return;
				const b = c.createBuffer(2, n, RATE);
				const l = b.getChannelData(0);
				const r = b.getChannelData(1);
				for (let i = 0; i < n; i++) {
					l[i] = pcm[i * 2];
					r[i] = pcm[i * 2 + 1];
				}
				const node = c.createBufferSource();
				node.buffer = b;
				node.connect(gain);
				const at = this.anchor.ctx + (from / RATE - this.anchor.t);
				if (at >= c.currentTime) node.start(at);
				else node.start(0, Math.min(c.currentTime - at, CHUNK));
				node.onended = () => this.nodes.delete(node);
				this.nodes.add(node);
			}
		};
		const loop = () => void fill().catch((e) => this.failed(e));
		loop();
		this.timer = window.setInterval(loop, 100);
	}

	private stopSound() {
		this.run++;
		clearInterval(this.timer);
		for (const n of this.nodes) {
			n.onended = null;
			n.stop();
		}
		this.nodes.clear();
	}
}

export const player = new Player();
