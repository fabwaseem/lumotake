// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Microphone and system sound through WASAPI, written to files locked to the recording clock.
use super::input::SharedClock;
use super::traits::AudioInput;
use crate::core::align::{Aligner, RATE, stretch};
use crate::core::wav::WavWriter;
use crate::error::{AppError, Result};
use serde::Serialize;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;
use wasapi::{AudioClient, DeviceEnumerator, Direction, SampleType, StreamMode, WaveFormat};

fn wasapi_err(e: wasapi::WasapiError) -> AppError {
    AppError::Audio(e.to_string().trim_end_matches('.').to_owned())
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AudioDevice {
    pub id: String,
    pub name: String,
    pub default: bool,
}

pub fn microphones() -> Result<Vec<AudioDevice>> {
    let _ = wasapi::initialize_mta();
    let en = DeviceEnumerator::new().map_err(wasapi_err)?;
    let default = en.get_default_device(Direction::Capture).and_then(|d| d.get_id()).unwrap_or_default();
    let list = en.get_device_collection(Direction::Capture).map_err(wasapi_err)?;
    let mut out = Vec::new();
    for i in 0..list.get_nbr_devices().map_err(wasapi_err)? {
        let Ok(d) = list.get_device_at_index(i) else { continue };
        if let (Ok(id), Ok(name)) = (d.get_id(), d.get_friendlyname()) {
            out.push(AudioDevice { default: id == default, id, name });
        }
    }
    out.sort_by_key(|d| !d.default);
    Ok(out)
}

#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    /// `None` is the Windows default microphone.
    Mic(Option<String>),
    /// Everything the PC plays.
    System,
    /// Only what one program and its children play.
    Process(u32),
}

pub struct Wasapi(pub Source);

impl Wasapi {
    fn session(&self, push: &mut dyn FnMut(i64, &[f32]), stop: &AtomicBool) -> std::result::Result<(), wasapi::WasapiError> {
        let format = WaveFormat::new(32, 32, SampleType::Float, RATE as usize, 2, None);
        let mut client = match &self.0 {
            Source::Process(pid) => AudioClient::new_application_loopback_client(*pid, true)?,
            Source::System => DeviceEnumerator::new()?.get_default_device(Direction::Render)?.get_iaudioclient()?,
            Source::Mic(None) => DeviceEnumerator::new()?.get_default_device(Direction::Capture)?.get_iaudioclient()?,
            Source::Mic(Some(id)) => DeviceEnumerator::new()?.get_device(id)?.get_iaudioclient()?,
        };
        let mode = StreamMode::EventsShared { autoconvert: true, buffer_duration_hns: 1_000_000 };
        client.initialize_client(&format, Direction::Capture, mode, None)?;
        let event = client.set_get_eventhandle()?;
        let cap = client.get_audiocaptureclient()?;
        client.start_stream()?;
        let mut q: VecDeque<u8> = VecDeque::new();
        let mut buf: Vec<f32> = Vec::new();
        while !stop.load(Ordering::Relaxed) {
            // Loopback sends no events while nothing plays, so a timeout is normal.
            let _ = event.wait_for_event(100);
            while cap.get_next_packet_size()?.is_some_and(|n| n > 0) {
                let info = cap.read_from_device_to_deque(&mut q)?;
                let bytes = q.make_contiguous();
                buf.clear();
                buf.extend(bytes.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)));
                q.clear();
                if info.flags.silent {
                    buf.fill(0.0);
                }
                push(info.timestamp as i64, &buf);
            }
        }
        client.stop_stream()
    }
}

impl AudioInput for Wasapi {
    fn run(self: Box<Self>, push: &mut dyn FnMut(i64, &[f32]), stop: &AtomicBool) -> Result<()> {
        let _ = wasapi::initialize_mta();
        let mut heard = false;
        loop {
            let r = self.session(&mut |t, b| { heard = true; push(t, b) }, stop);
            match r {
                Ok(()) => return Ok(()),
                Err(e) if !heard => return Err(wasapi_err(e)),
                // A headset was unplugged or the default changed. The gap becomes silence.
                Err(e) => tracing::warn!("audio device changed, reconnecting: {e}"),
            }
            if stop.load(Ordering::Relaxed) {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(400));
        }
    }
}

/// A running audio track. Without a file it only measures the level.
pub struct Track {
    level: Arc<AtomicU32>,
    stop: Arc<AtomicBool>,
    fault: Arc<parking_lot::Mutex<Option<String>>>,
    thread: Option<JoinHandle<Option<(WavWriter, u64)>>>,
}

impl Track {
    pub fn start(input: Box<dyn AudioInput>, file: Option<PathBuf>, clock: SharedClock) -> Result<Track> {
        let mut wav = file.map(|f| WavWriter::create(&f)).transpose()?;
        let level = Arc::new(AtomicU32::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let fault = Arc::new(parking_lot::Mutex::new(None));
        let (l, s, f) = (level.clone(), stop.clone(), fault.clone());
        let thread = std::thread::Builder::new().name("audio".into()).spawn(move || {
            let mut al = Aligner::default();
            let mut buf = Vec::new();
            let mut push = |at: i64, pcm: &[f32]| {
                let peak = pcm.iter().fold(0f32, |m, v| m.max(v.abs()));
                let old = f32::from_bits(l.load(Ordering::Relaxed));
                l.store(peak.max(old * 0.85).to_bits(), Ordering::Relaxed);
                let t = clock.lock().as_ref().and_then(|c| c.at(at));
                let (Some(w), Some(t)) = (wav.as_mut(), t) else { return };
                let fix = al.place(t, pcm.len() / 2);
                buf.clear();
                stretch(&pcm[fix.skip * 2..], fix.len, &mut buf);
                let r = w.silence(fix.silence as u64).and_then(|_| w.write(&buf));
                if let Err(e) = r {
                    f.lock().get_or_insert(AppError::Io(e).to_string());
                }
            };
            if let Err(e) = input.run(&mut push, &s) {
                f.lock().get_or_insert(e.to_string());
            }
            wav.map(|w| (w, al.written()))
        })?;
        Ok(Track { level, stop, fault, thread: Some(thread) })
    }

    pub fn level(&self) -> f32 {
        f32::from_bits(self.level.load(Ordering::Relaxed)).min(1.0)
    }

    pub fn fault(&self) -> Option<String> {
        self.fault.lock().clone()
    }

    /// Stop and make the file exactly `duration` long, or longer by at most a packet.
    pub fn finish(mut self, duration: f64) -> Result<bool> {
        self.stop.store(true, Ordering::Relaxed);
        let Some(Ok(Some((mut wav, written)))) = self.thread.take().map(JoinHandle::join) else { return Ok(false) };
        let want = (duration * RATE as f64) as u64;
        wav.silence(want.saturating_sub(written))?;
        wav.finish()?;
        Ok(written > 0)
    }
}

impl Drop for Track {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}
