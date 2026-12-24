// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! End-to-end proof of the risky part: capture without a pointer, a separate pointer log and
//! synced sound. Records only a generated window and generated or own-process sound.
//!
//! cargo run --example proof -- [seconds] [--loopback]
use lumotake_lib::core::{align::RATE, clock::RecClock, events::Log, wav::{Pcm, WavReader}};
use lumotake_lib::platform::{audio, capture, gpu, input, media, qpc, sources, synthetic, traits::AudioInput};
use parking_lot::Mutex;
use std::sync::{Arc, atomic::{AtomicBool, Ordering}};
use std::time::Duration;

type R<T> = Result<T, Box<dyn std::error::Error>>;

/// Plays the beep pattern quietly to the default device so loopback has something real to hear.
fn play(epoch: i64, stop: Arc<AtomicBool>) -> R<()> {
    use wasapi::*;
    initialize_mta().ok()?;
    let mut c = DeviceEnumerator::new()?.get_default_device(Direction::Render)?.get_iaudioclient()?;
    let f = WaveFormat::new(32, 32, SampleType::Float, 48_000, 2, None);
    c.initialize_client(&f, Direction::Render, StreamMode::EventsShared { autoconvert: true, buffer_duration_hns: 400_000 }, None)?;
    let ev = c.set_get_eventhandle()?;
    let out = c.get_audiorenderclient()?;
    let clock = c.get_audioclock()?;
    c.start_stream()?;
    let mut written = 0u64;
    while !stop.load(Ordering::Relaxed) {
        let n = c.get_available_space_in_frames()? as u64;
        // Work out when this block will be heard from the device clock.
        let (pos, at) = clock.get_position()?;
        let heard = at as i64 + ((written as f64 / 48_000.0 - pos as f64 / clock.get_frequency()? as f64) * 1e7) as i64;
        let mut b = Vec::new();
        for i in 0..n {
            let t = (heard - epoch) as f64 / 1e7 + i as f64 / 48_000.0;
            let v = if t > 0.0 && t.fract() < 0.1 { ((t * 1000.0 * std::f64::consts::TAU).sin() * 0.004) as f32 } else { 0.0 };
            b.extend_from_slice(&v.to_le_bytes());
            b.extend_from_slice(&v.to_le_bytes());
        }
        if n > 0 {
            out.write_to_device(&b, None)?;
            written += n;
        }
        ev.wait_for_event(200)?;
    }
    Ok(())
}

pub fn main() -> R<()> {
    tracing_subscriber::fmt().with_env_filter("info").init();
    // The real app declares this in its manifest.
    unsafe {
        use windows::Win32::UI::HiDpi::*;
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)?;
    }
    let args: Vec<String> = std::env::args().collect();
    let secs: f64 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(8.0);
    let loopback = args.iter().any(|a| a == "--loopback");
    let dir = std::path::Path::new("../.fixtures/proof");
    std::fs::create_dir_all(dir)?;
    let (screen, wav, log) = (dir.join("screen.mp4"), dir.join("system.wav"), dir.join("events.jsonl"));

    let epoch = qpc() + 5_000_000;
    let stage = synthetic::Stage::open(epoch, true);
    let pick = sources::Pick::Window { id: stage.hwnd().to_string() };
    let r = sources::resolve(&pick)?;
    println!("stage {:?}, scale {}", r.size, r.scale);

    let clock: input::SharedClock = Arc::new(Mutex::new(None));
    let stop = Arc::new(AtomicBool::new(false));
    let cap = capture::ScreenCapture::start(r.target, r.size, &screen, 60, clock.clone())?;
    let sound: Box<dyn AudioInput> = if loopback {
        Box::new(audio::Wasapi(audio::Source::Process(std::process::id())))
    } else {
        Box::new(synthetic::Beeps { epoch, ppm: 120.0 })
    };
    if loopback {
        let s = stop.clone();
        std::thread::spawn(move || if let Err(e) = play(epoch, s) { eprintln!("play: {e}") });
    }
    let track = audio::Track::start(sound, Some(wav.clone()), clock.clone())?;
    let actor = {
        let (c, s, k) = (clock.clone(), stop.clone(), input::EventSink::create(&log)?);
        std::thread::spawn(move || synthetic::act(epoch, c, k, s))
    };
    std::thread::sleep(Duration::from_millis(700));
    let start = qpc();
    *clock.lock() = Some(RecClock::new(start));
    // Pause in the middle, as a user would.
    std::thread::sleep(Duration::from_secs_f64(secs * 0.4));
    clock.lock().as_mut().unwrap().pause(qpc());
    std::thread::sleep(Duration::from_millis(1300));
    let resumed = qpc();
    clock.lock().as_mut().unwrap().resume(resumed);
    std::thread::sleep(Duration::from_secs_f64(secs * 0.6));
    let end = clock.lock().as_ref().unwrap().elapsed(qpc());
    stop.store(true, Ordering::Relaxed);
    println!("encoder {} | {} pictures in {end:.2} s | faults {:?} {:?}", cap.encoder(), cap.frames(), cap.fault(), track.fault());
    cap.finish(end)?;
    track.finish(end)?;
    actor.join().ok();
    drop(stage);

    let raw = std::fs::read(&screen)?;
    let boxes = raw.windows(4).filter(|w| w == b"moof").count();
    println!("{} KB, {boxes} fragments", raw.len() / 1024);

    // Simulate a crash: cut the file short, then recover it.
    std::fs::write(dir.join("cut.mp4"), &raw[..raw.len() * 7 / 10])?;
    println!("recovered {:.2} s from a file cut at 70%", media::remux(&dir.join("cut.mp4"), &dir.join("cut-fixed.mp4"))?);
    let fixed = dir.join("final.mp4");
    println!("remuxed {:.2} s", media::remux(&screen, &fixed)?);

    // Compare the flash in the picture with the beep in the sound.
    let g = gpu::Gpu::new()?;
    let mut v = media::VideoReader::open(&g, &fixed)?;
    let mut flashes = Vec::new();
    let mut on = true;
    let step = 1.0 / 240.0;
    let mut last_pts = -1.0;
    for i in 0..(end / step) as u64 {
        let pts = v.show(&g, i as f64 * step)?;
        if pts == last_pts {
            continue;
        }
        last_pts = pts;
        let lit = luma(&g, &v.pic, 40, 620)? > 128;
        if lit && !on {
            flashes.push(pts);
        }
        on = lit;
    }
    let mut a = WavReader::open(&wav)?;
    let mut pcm = vec![0f32; a.frames() as usize * 2];
    a.read(0, &mut pcm);
    let floor = pcm.iter().fold(0f32, |m, s| m.max(s.abs())) * 0.2;
    let mut beeps = Vec::new();
    let mut quiet = 0;
    for (i, s) in pcm.iter().step_by(2).enumerate() {
        if s.abs() > floor {
            if quiet > 4800 {
                beeps.push(i as f64 / RATE as f64);
            }
            quiet = 0;
        } else {
            quiet += 1;
        }
    }
    println!("picture {:.2} s, sound {:.2} s", v.duration, a.frames() as f64 / RATE as f64);
    let mut worst = 0f64;
    let mut sum = 0f64;
    let mut n = 0;
    for f in &flashes {
        if let Some(b) = beeps.iter().min_by(|x, y| (*x - f).abs().total_cmp(&(*y - f).abs())).filter(|b| (*b - f).abs() < 0.3) {
            println!("  flash {f:7.3}  beep {b:7.3}  picture late by {:5.1} ms", (f - b) * 1000.0);
            worst = worst.max((f - b).abs());
            sum += f - b;
            n += 1;
        }
    }
    println!("{n} pairs, mean {:.1} ms, worst {:.1} ms", sum / n.max(1) as f64 * 1000.0, worst * 1000.0);
    let l = Log::parse(&std::fs::read_to_string(&log)?);
    println!("log: {} moves, {} clicks, {} keys, {} typing spans", l.moves.len(), l.clicks.len(), l.keys.len(), l.typing.len());
    assert!(n >= 3 && worst < 0.045, "sync is off");
    assert!(l.clicks.iter().all(|c| c.t <= end));

    // Random access speed, which decides how scrubbing feels.
    let t0 = std::time::Instant::now();
    for i in 0..40 {
        v.show(&g, (i * 37 % 40) as f64 / 40.0 * (end - 0.1))?;
    }
    println!("40 random seeks, {:.1} ms each", t0.elapsed().as_secs_f64() * 25.0);
    Ok(())
}

fn luma(g: &gpu::Gpu, p: &gpu::Nv12, x: u32, y: u32) -> R<u8> {
    use windows::Win32::Graphics::Direct3D11::*;
    let mut d = D3D11_TEXTURE2D_DESC::default();
    unsafe {
        p.tex.GetDesc(&mut d);
        d.Usage = D3D11_USAGE_STAGING;
        d.BindFlags = 0;
        d.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
        let mut t = None;
        g.device.CreateTexture2D(&d, None, Some(&mut t))?;
        let t = t.unwrap();
        g.ctx.CopyResource(&t, &p.tex);
        let mut m = D3D11_MAPPED_SUBRESOURCE::default();
        g.ctx.Map(&t, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
        let v = *m.pData.cast::<u8>().add((y * m.RowPitch + x) as usize);
        g.ctx.Unmap(&t, 0);
        Ok(v)
    }
}
