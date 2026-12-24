// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Media Foundation encoding and decoding.
use super::gpu::{Gpu, Nv12, got};
use crate::core::align::RATE;
use crate::core::scene::Rect;
use crate::error::{AppError, Result};
use std::path::Path;
use std::sync::OnceLock;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoTaskMemFree};
use windows::Win32::System::Variant::VT_I8;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::core::{GUID, HSTRING, Interface, PWSTR};

/// Start Media Foundation once and join this thread to the shared COM apartment.
pub fn init() -> Result<()> {
    static ONCE: OnceLock<std::result::Result<(), String>> = OnceLock::new();
    // SAFETY: both calls are safe on any thread. A different apartment is reported, not fatal.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        ONCE.get_or_init(|| MFStartup(MF_VERSION, MFSTARTUP_FULL).map_err(|e| e.message()))
            .clone()
            .map_err(|e| AppError::Media(format!("{e}. On Windows N editions, install the Media Feature Pack")))
    }
}

pub fn hns(t: f64) -> i64 {
    (t * 1e7).round() as i64
}

fn attrs(n: u32) -> Result<IMFAttributes> {
    let mut a = None;
    // SAFETY: valid out pointer.
    unsafe { MFCreateAttributes(&mut a, n)? };
    got(a)
}

fn pair(a: u32, b: u32) -> u64 {
    (a as u64) << 32 | b as u64
}

/// Lets several Media Foundation objects share the drawing device.
fn manager(gpu: &Gpu) -> Result<IMFDXGIDeviceManager> {
    let (mut token, mut m) = (0, None);
    // SAFETY: valid out pointers, and the device outlives the reset call.
    unsafe {
        MFCreateDXGIDeviceManager(&mut token, &mut m)?;
        let m = got(m)?;
        m.ResetDevice(&gpu.device, token)?;
        Ok(m)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct VideoConfig {
    pub w: u32,
    pub h: u32,
    pub fps: u32,
    pub bitrate: u32,
    /// Fragmented files stay readable when the app dies mid-write.
    pub fragmented: bool,
    pub audio: bool,
    pub hardware: bool,
}

/// Bits per second that keep interface text clean at this size.
pub fn bitrate(w: u32, h: u32, fps: u32, quality: f64) -> u32 {
    let base = w as f64 * h as f64 * (fps as f64).powf(0.75) * 0.32 * quality;
    base.clamp(1_500_000.0, 160_000_000.0) as u32
}

pub struct VideoWriter {
    writer: IMFSinkWriter,
    alloc: Option<IMFVideoSampleAllocatorEx>,
    video: u32,
    audio: Option<u32>,
    fps: u32,
    /// The newest picture waits here until its real length is known. Screens update unevenly
    /// and fragmented files store lengths, not start times.
    waiting: Option<(IMFSample, f64)>,
    pub encoder: String,
}

// SAFETY: the sink writer and the sample allocator are free-threaded, and `&mut self` keeps calls in order.
unsafe impl Send for VideoWriter {}

impl VideoWriter {
    /// Try the graphics card first, then the Windows software encoder.
    pub fn create(gpu: &Gpu, path: &Path, c: VideoConfig) -> Result<VideoWriter> {
        if c.hardware {
            match Self::open(gpu, path, c) {
                Ok(w) => return Ok(w),
                Err(e) => tracing::warn!("hardware encoder refused {c:?}: {e}"),
            }
        }
        Self::open(gpu, path, VideoConfig { hardware: false, ..c })
    }

    fn open(gpu: &Gpu, path: &Path, c: VideoConfig) -> Result<VideoWriter> {
        init()?;
        // SAFETY: COM calls on live objects; every attribute matches its documented type.
        unsafe {
            let a = attrs(6)?;
            a.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, u32::from(c.hardware))?;
            a.SetUnknown(&MF_SINK_WRITER_D3D_MANAGER, &manager(gpu)?)?;
            a.SetGUID(
                &MF_TRANSCODE_CONTAINERTYPE,
                if c.fragmented { &MFTranscodeContainerType_FMPEG4 } else { &MFTranscodeContainerType_MPEG4 },
            )?;
            let writer = MFCreateSinkWriterFromURL(&HSTRING::from(path), None, &a)?;

            let out = MFCreateMediaType()?;
            out.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            out.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264)?;
            out.SetUINT32(&MF_MT_AVG_BITRATE, c.bitrate)?;
            out.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_High.0 as u32)?;
            video_type(&out, c.w, c.h, c.fps)?;
            let video = writer.AddStream(&out)?;

            let input = MFCreateMediaType()?;
            input.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            input.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12)?;
            video_type(&input, c.w, c.h, c.fps)?;
            let enc = attrs(4)?;
            enc.SetUINT32(&CODECAPI_AVEncCommonRateControlMode, eAVEncCommonRateControlMode_PeakConstrainedVBR.0 as u32)?;
            enc.SetUINT32(&CODECAPI_AVEncCommonMeanBitRate, c.bitrate)?;
            enc.SetUINT32(&CODECAPI_AVEncCommonMaxBitRate, c.bitrate.saturating_mul(2))?;
            // Short groups keep scrubbing quick.
            enc.SetUINT32(&CODECAPI_AVEncMPVGOPSize, if c.fragmented { c.fps / 2 } else { c.fps * 2 })?;
            if c.fragmented {
                enc.SetUINT32(&CODECAPI_AVEncMPVDefaultBPictureCount, 0)?;
            }
            writer.SetInputMediaType(video, &input, &enc)?;

            let audio = if c.audio {
                let t = MFCreateMediaType()?;
                t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
                t.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_AAC)?;
                t.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
                t.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, RATE)?;
                t.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2)?;
                t.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, 24_000)?;
                let s = writer.AddStream(&t)?;
                let i = MFCreateMediaType()?;
                i.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
                i.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM)?;
                i.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
                i.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, RATE)?;
                i.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2)?;
                i.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, 4)?;
                i.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, RATE * 4)?;
                writer.SetInputMediaType(s, &i, None)?;
                Some(s)
            } else {
                None
            };
            writer.BeginWriting()?;

            let mut raw = std::ptr::null_mut();
            MFCreateVideoSampleAllocatorEx(&IMFVideoSampleAllocatorEx::IID, &mut raw)?;
            let alloc = IMFVideoSampleAllocatorEx::from_raw(raw);
            alloc.SetDirectXManager(&manager(gpu)?)?;
            let aa = attrs(2)?;
            aa.SetUINT32(&MF_SA_D3D11_BINDFLAGS, (D3D11_BIND_RENDER_TARGET | D3D11_BIND_SHADER_RESOURCE).0 as u32)?;
            alloc.InitializeSampleAllocatorEx(4, 24, &aa, &input)?;

            let encoder = encoder_name(&writer, video).unwrap_or_else(|| {
                if c.hardware { "Hardware H.264".into() } else { "Windows software H.264".into() }
            });
            Ok(VideoWriter { writer, alloc: Some(alloc), video, audio, fps: c.fps, waiting: None, encoder })
        }
    }

    /// Encode part of an RGB picture at `t` seconds.
    pub fn frame(&mut self, gpu: &Gpu, pic: &ID3D11ShaderResourceView, src: Rect, t: f64) -> Result<()> {
        let alloc = self.alloc.as_ref().ok_or_else(|| AppError::Media("the video is already closed".into()))?;
        // The allocator refuses while the encoder still holds every picture, so wait briefly.
        let mut sample = None;
        for _ in 0..2000 {
            // SAFETY: the allocator was initialised in `open`.
            match unsafe { alloc.AllocateSample() } {
                Ok(s) => {
                    sample = Some(s);
                    break;
                }
                Err(e) if e.code() == MF_E_SAMPLEALLOCATOR_EMPTY => std::thread::sleep(std::time::Duration::from_millis(1)),
                Err(e) => return Err(e.into()),
            }
        }
        let sample = sample.ok_or_else(|| AppError::Media("the video encoder stopped responding".into()))?;
        // SAFETY: samples from this allocator always hold one Direct3D texture.
        unsafe {
            let buf = sample.GetBufferByIndex(0)?;
            let dx: IMFDXGIBuffer = buf.cast()?;
            let mut raw = std::ptr::null_mut();
            dx.GetResource(&ID3D11Texture2D::IID, &mut raw)?;
            let tex = ID3D11Texture2D::from_raw(raw);
            gpu.to_nv12(pic, src, &tex, dx.GetSubresourceIndex()?)?;
            if let Ok(b) = buf.cast::<IMF2DBuffer>() {
                buf.SetCurrentLength(b.GetContiguousLength()?)?;
            }
        }
        self.sample(sample, t)
    }

    fn release(&mut self, until: Option<f64>) -> Result<()> {
        let Some((s, t)) = self.waiting.take() else { return Ok(()) };
        let end = until.unwrap_or(t + 1.0 / self.fps as f64).max(t + 1e-4);
        // SAFETY: the sample is complete and used by nobody else.
        unsafe {
            s.SetSampleTime(hns(t))?;
            s.SetSampleDuration(hns(end) - hns(t))?;
            self.writer.WriteSample(self.video, &s)?;
        }
        Ok(())
    }

    /// Encode a picture that already is NV12, such as a camera frame.
    pub fn sample(&mut self, s: IMFSample, t: f64) -> Result<()> {
        self.release(Some(t))?;
        self.waiting = Some((s, t));
        Ok(())
    }

    /// Append interleaved stereo that starts at audio frame `start`.
    pub fn audio(&mut self, pcm: &[f32], start: u64) -> Result<()> {
        let Some(stream) = self.audio else { return Ok(()) };
        let data: Vec<i16> = pcm.iter().map(|s| (s.clamp(-1.0, 1.0) * 32767.0) as i16).collect();
        let s = memory_sample(bytemuck::cast_slice(&data))?;
        let at = |f: u64| (f as i128 * 10_000_000 / RATE as i128) as i64;
        let end = start + pcm.len() as u64 / 2;
        // SAFETY: the sample holds 16-bit stereo as declared in `open`.
        unsafe {
            s.SetSampleTime(at(start))?;
            s.SetSampleDuration(at(end) - at(start))?;
            self.writer.WriteSample(stream, &s)?;
        }
        Ok(())
    }

    /// `end` is where the last picture stops being shown.
    pub fn finish(mut self, end: Option<f64>) -> Result<()> {
        self.release(end)?;
        self.alloc = None;
        // SAFETY: no samples are written after this.
        unsafe { self.writer.Finalize()? };
        Ok(())
    }
}

pub fn memory_sample(data: &[u8]) -> Result<IMFSample> {
    // SAFETY: the buffer is allocated with exactly `data.len()` bytes and unlocked after the copy.
    unsafe {
        let buf = MFCreateMemoryBuffer(data.len() as u32)?;
        let mut p = std::ptr::null_mut();
        buf.Lock(&mut p, None, None)?;
        std::ptr::copy_nonoverlapping(data.as_ptr(), p, data.len());
        buf.Unlock()?;
        buf.SetCurrentLength(data.len() as u32)?;
        let s = MFCreateSample()?;
        s.AddBuffer(&buf)?;
        Ok(s)
    }
}

/// Size, rate and colour description shared by both ends of the encoder.
unsafe fn video_type(t: &IMFMediaType, w: u32, h: u32, fps: u32) -> Result<()> {
    // SAFETY: attribute types follow the Media Foundation documentation.
    unsafe {
        t.SetUINT64(&MF_MT_FRAME_SIZE, pair(w, h))?;
        t.SetUINT64(&MF_MT_FRAME_RATE, pair(fps, 1))?;
        t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pair(1, 1))?;
        t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
        t.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32)?;
        t.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32)?;
        t.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)?;
        t.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)?;
    }
    Ok(())
}

fn encoder_name(w: &IMFSinkWriter, stream: u32) -> Option<String> {
    let ex: IMFSinkWriterEx = w.cast().ok()?;
    for i in 0..4 {
        let mut kind = GUID::zeroed();
        let mut t = None;
        // SAFETY: valid out pointers; the call fails past the last transform.
        unsafe { ex.GetTransformForStream(stream, i, Some(&mut kind), &mut t).ok()? };
        if kind == MFT_CATEGORY_VIDEO_ENCODER {
            // SAFETY: reading attributes from a live transform.
            let a = unsafe { t?.GetAttributes().ok()? };
            return string(&a, &MFT_FRIENDLY_NAME_Attribute);
        }
    }
    None
}

pub fn string(a: &IMFAttributes, key: &GUID) -> Option<String> {
    let mut p = PWSTR::null();
    let mut n = 0;
    // SAFETY: Windows allocates the string and this frees it.
    unsafe {
        a.GetAllocatedString(key, &mut p, &mut n).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0.cast()));
        s
    }
}

const VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
const ALL: u32 = MF_SOURCE_READER_ALL_STREAMS.0 as u32;
/// Beyond this distance a jump to a key frame beats decoding forward.
const FAR: f64 = 1.2;

/// Reads the picture that is on screen at any moment of a file.
pub struct VideoReader {
    reader: IMFSourceReader,
    pub duration: f64,
    held: Option<f64>,
    next: Option<(f64, IMFSample)>,
    ended: bool,
    pub pic: Nv12,
    /// Pictures decoded so far, for tests and diagnostics.
    pub decoded: u64,
}

// SAFETY: the source reader is free-threaded and only used through `&mut self`.
unsafe impl Send for VideoReader {}

impl VideoReader {
    pub fn open(gpu: &Gpu, path: &Path) -> Result<VideoReader> {
        init()?;
        // SAFETY: COM calls on live objects with documented attribute types.
        unsafe {
            let a = attrs(4)?;
            a.SetUnknown(&MF_SOURCE_READER_D3D_MANAGER, &manager(gpu)?)?;
            a.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1)?;
            a.SetUINT32(&MF_LOW_LATENCY, 1)?;
            let reader = MFCreateSourceReaderFromURL(&HSTRING::from(path), &a)?;
            reader.SetStreamSelection(ALL, false)?;
            reader.SetStreamSelection(VIDEO, true)?;
            let native = reader.GetNativeMediaType(VIDEO, 0)?;
            let size = native.GetUINT64(&MF_MT_FRAME_SIZE)?;
            let (w, h) = ((size >> 32) as u32, size as u32);
            let t = MFCreateMediaType()?;
            t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            t.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12)?;
            reader.SetCurrentMediaType(VIDEO, None, &t)?;
            let d = reader.GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION);
            let duration = d.ok().and_then(|v| u64::try_from(&v).ok()).unwrap_or(0) as f64 / 1e7;
            Ok(VideoReader { reader, duration, held: None, next: None, ended: false, pic: Nv12::new(gpu, w, h)?, decoded: 0 })
        }
    }

    fn read(&mut self) -> Result<Option<(f64, IMFSample)>> {
        loop {
            let (mut flags, mut ts, mut s) = (0u32, 0i64, None);
            // SAFETY: valid out pointers, synchronous mode.
            unsafe { self.reader.ReadSample(VIDEO, 0, None, Some(&mut flags), Some(&mut ts), Some(&mut s))? };
            if flags & MF_SOURCE_READERF_ERROR.0 as u32 != 0 {
                return Err(AppError::Media("the recording could not be decoded".into()));
            }
            if let Some(s) = s {
                self.decoded += 1;
                return Ok(Some((ts as f64 / 1e7, s)));
            }
            if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                self.ended = true;
                return Ok(None);
            }
        }
    }

    fn jump(&mut self, t: f64) -> Result<()> {
        let mut v = PROPVARIANT::default();
        // SAFETY: a VT_I8 variant holds a plain integer and needs no clean-up.
        unsafe {
            let inner = &mut *v.Anonymous.Anonymous;
            inner.vt = VT_I8;
            inner.Anonymous.hVal = hns(t.max(0.0));
            self.reader.SetCurrentPosition(&GUID::zeroed(), &v)?;
        }
        self.held = None;
        self.next = None;
        self.ended = false;
        Ok(())
    }

    /// Like `show`, but settles for the key frame before `t`, which needs one decode instead of many.
    pub fn show_near(&mut self, gpu: &Gpu, t: f64) -> Result<()> {
        self.jump(t)?;
        if let Some((at, s)) = self.read()? {
            self.copy(gpu, &s)?;
            self.held = Some(at);
        }
        Ok(())
    }

    /// Put the picture shown at `t` into `self.pic`. Returns its own timestamp.
    pub fn show(&mut self, gpu: &Gpu, t: f64) -> Result<f64> {
        // Timestamps are rounded to 100 ns in the file.
        let t = t.max(0.0) + 2e-6;
        if self.held.is_none_or(|h| t < h || t > h + FAR) && !(self.ended && self.held.is_some_and(|h| t >= h)) {
            self.jump(t)?;
        }
        let mut best: Option<(f64, IMFSample)> = None;
        loop {
            if self.next.is_none() && !self.ended {
                self.next = self.read()?;
            }
            match self.next.take() {
                // The very first picture also covers any moment before it.
                Some(n) if n.0 <= t || (self.held.is_none() && best.is_none()) => best = Some(n),
                other => {
                    self.next = other;
                    break;
                }
            }
        }
        if let Some((at, s)) = best {
            self.copy(gpu, &s)?;
            self.held = Some(at);
        }
        self.held.ok_or_else(|| AppError::Media("the recording has no pictures".into()))
    }

    fn copy(&self, gpu: &Gpu, s: &IMFSample) -> Result<()> {
        // SAFETY: decoded samples hold either a texture on this device or NV12 memory.
        unsafe {
            let buf = s.GetBufferByIndex(0)?;
            let bx = D3D11_BOX { left: 0, top: 0, front: 0, right: self.pic.w & !1, bottom: self.pic.h & !1, back: 1 };
            if let Ok(dx) = buf.cast::<IMFDXGIBuffer>() {
                let mut raw = std::ptr::null_mut();
                dx.GetResource(&ID3D11Texture2D::IID, &mut raw)?;
                let tex = ID3D11Texture2D::from_raw(raw);
                gpu.ctx.CopySubresourceRegion(&self.pic.tex, 0, 0, 0, 0, &tex, dx.GetSubresourceIndex()?, Some(&bx));
            } else {
                let b: IMF2DBuffer = buf.cast()?;
                let (mut p, mut pitch) = (std::ptr::null_mut(), 0i32);
                b.Lock2D(&mut p, &mut pitch)?;
                gpu.ctx.UpdateSubresource(&self.pic.tex, 0, None, p.cast(), pitch.unsigned_abs(), 0);
                b.Unlock2D()?;
            }
        }
        Ok(())
    }
}

/// Copy a crash-safe recording into a normal MP4 without touching the pictures.
/// Returns the duration in seconds.
pub fn remux(from: &Path, to: &Path) -> Result<f64> {
    init()?;
    // SAFETY: COM calls on live objects with matching media types.
    unsafe {
        let reader = MFCreateSourceReaderFromURL(&HSTRING::from(from), None)?;
        reader.SetStreamSelection(ALL, false)?;
        reader.SetStreamSelection(VIDEO, true)?;
        let kind = reader.GetNativeMediaType(VIDEO, 0)?;
        reader.SetCurrentMediaType(VIDEO, None, &kind)?;
        let a = attrs(2)?;
        a.SetGUID(&MF_TRANSCODE_CONTAINERTYPE, &MFTranscodeContainerType_MPEG4)?;
        a.SetUINT32(&MF_SINK_WRITER_DISABLE_THROTTLING, 1)?;
        let w = MFCreateSinkWriterFromURL(&HSTRING::from(to), None, &a)?;
        let s = w.AddStream(&kind)?;
        w.SetInputMediaType(s, &kind, None)?;
        w.BeginWriting()?;
        let mut end = 0i64;
        loop {
            let (mut flags, mut ts, mut sample) = (0u32, 0i64, None);
            let r = reader.ReadSample(VIDEO, 0, None, Some(&mut flags), Some(&mut ts), Some(&mut sample));
            // A file cut off by a crash can end in half a fragment. Keep everything before it.
            if let Err(e) = r {
                tracing::warn!("recording ends early: {e}");
                break;
            }
            if let Some(x) = sample {
                end = end.max(ts + x.GetSampleDuration().unwrap_or(0));
                w.WriteSample(s, &x)?;
            }
            if flags & (MF_SOURCE_READERF_ENDOFSTREAM.0 | MF_SOURCE_READERF_ERROR.0) as u32 != 0 {
                break;
            }
        }
        if end == 0 {
            return Err(AppError::Media("the recording holds no complete pictures".into()));
        }
        w.Finalize()?;
        Ok(end as f64 / 1e7)
    }
}

pub fn duration(path: &Path) -> Result<f64> {
    init()?;
    // SAFETY: read-only queries on a new reader.
    unsafe {
        let r = MFCreateSourceReaderFromURL(&HSTRING::from(path), None)?;
        let v = r.GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION)?;
        Ok(u64::try_from(&v).unwrap_or(0) as f64 / 1e7)
    }
}

pub fn size(path: &Path) -> Result<(u32, u32)> {
    init()?;
    // SAFETY: read-only queries on a new reader.
    unsafe {
        let r = MFCreateSourceReaderFromURL(&HSTRING::from(path), None)?;
        let s = r.GetNativeMediaType(VIDEO, 0)?.GetUINT64(&MF_MT_FRAME_SIZE)?;
        Ok(((s >> 32) as u32, s as u32))
    }
}
