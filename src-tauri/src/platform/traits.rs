// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! What a platform has to provide. Windows is the only implementation today.
use crate::error::Result;
use std::sync::atomic::AtomicBool;

/// A sound source that delivers 48 kHz interleaved stereo.
pub trait AudioInput: Send {
    /// Blocks until `stop` is set. `push` gets the capture time of the first frame in 100 ns
    /// counter units together with the samples.
    fn run(self: Box<Self>, push: &mut dyn FnMut(i64, &[f32]), stop: &AtomicBool) -> Result<()>;
}

/// One NV12 camera picture.
pub struct CamFrame<'a> {
    pub at: i64,
    pub w: u32,
    pub h: u32,
    pub nv12: &'a [u8],
}

pub trait CameraInput: Send {
    fn run(self: Box<Self>, push: &mut dyn FnMut(CamFrame<'_>), stop: &AtomicBool) -> Result<()>;
}
