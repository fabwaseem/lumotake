// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Reads text from pictures with the recogniser that is part of Windows. Nothing leaves the PC.
use crate::core::private::{Area, Line, Word};
use crate::error::{AppError, Result};
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;

pub struct Reader(OcrEngine);

impl Reader {
    pub fn new() -> Result<Reader> {
        OcrEngine::TryCreateFromUserProfileLanguages().map(Reader).map_err(|_| {
            AppError::invalid("Windows has no text recognition for your languages. Add one in Windows Settings, Time and language, Language, then check again. You can still draw covers yourself.")
        })
    }

    pub fn largest() -> u32 {
        OcrEngine::MaxImageDimension().unwrap_or(2600)
    }

    /// Words by line, with places as fractions of the picture. `gray` has one byte per pixel.
    pub fn read(&self, gray: &[u8], w: u32, h: u32) -> Result<Vec<Line>> {
        let out = DataWriter::new()?;
        out.WriteBytes(gray)?;
        let bmp = SoftwareBitmap::CreateCopyFromBuffer(&out.DetachBuffer()?, BitmapPixelFormat::Gray8, w as i32, h as i32)?;
        let found = self.0.RecognizeAsync(&bmp)?.join()?;
        let (w, h) = (w as f64, h as f64);
        let mut lines = Vec::new();
        for l in found.Lines()? {
            let mut line = Vec::new();
            for word in l.Words()? {
                let r = word.BoundingRect()?;
                let area = Area { x: r.X as f64 / w, y: r.Y as f64 / h, w: r.Width as f64 / w, h: r.Height as f64 / h };
                line.push(Word { text: word.Text()?.to_string(), area });
            }
            lines.push(line);
        }
        Ok(lines)
    }
}
