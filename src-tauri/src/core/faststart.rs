// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Moves the index of an MP4 to the front, so a video starts playing before it is fully
//! downloaded. Media Foundation offers this too, but wrote wrong offsets in testing.
use std::fs::File;
use std::io::{self, BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::Path;

struct Atom {
    kind: [u8; 4],
    at: u64,
    len: u64,
}

fn top(f: &mut (impl Read + Seek)) -> io::Result<Vec<Atom>> {
    let end = f.seek(SeekFrom::End(0))?;
    let (mut at, mut out) = (0, Vec::new());
    while at + 8 <= end {
        f.seek(SeekFrom::Start(at))?;
        let mut h = [0u8; 16];
        f.read_exact(&mut h[..8])?;
        let mut len = u32::from_be_bytes([h[0], h[1], h[2], h[3]]) as u64;
        if len == 1 {
            f.read_exact(&mut h[8..])?;
            len = u64::from_be_bytes([h[8], h[9], h[10], h[11], h[12], h[13], h[14], h[15]]);
        } else if len == 0 {
            len = end - at;
        }
        if len < 8 || at + len > end {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "the video index is damaged"));
        }
        out.push(Atom { kind: [h[4], h[5], h[6], h[7]], at, len });
        at += len;
    }
    Ok(out)
}

/// Add `by` to every chunk offset inside `moov`. False when a 32-bit offset would overflow.
fn shift(b: &mut [u8], by: u64) -> bool {
    let mut at = 0;
    while at + 8 <= b.len() {
        let len = u32::from_be_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]) as usize;
        if len < 8 || at + len > b.len() {
            return false;
        }
        let kind = [b[at + 4], b[at + 5], b[at + 6], b[at + 7]];
        let body = &mut b[at + 8..at + len];
        let ok = match &kind {
            b"moov" | b"trak" | b"mdia" | b"minf" | b"stbl" => shift(body, by),
            b"stco" => body.get_mut(8..).unwrap_or_default().as_chunks_mut::<4>().0.iter_mut().all(|c| {
                let v = u32::from_be_bytes(*c) as u64 + by;
                u32::try_from(v).map(|v| *c = v.to_be_bytes()).is_ok()
            }),
            b"co64" => {
                for c in body.get_mut(8..).unwrap_or_default().as_chunks_mut::<8>().0 {
                    *c = (u64::from_be_bytes(*c) + by).to_be_bytes();
                }
                true
            }
            _ => true,
        };
        if !ok {
            return false;
        }
        at += len;
    }
    true
}

/// Write `from` to `to` with the index first. False when the file is better left as it is.
pub fn index_first(from: &Path, to: &Path) -> io::Result<bool> {
    let mut f = BufReader::with_capacity(1 << 20, File::open(from)?);
    let atoms = top(&mut f)?;
    let find = |k: &[u8; 4]| atoms.iter().position(|a| a.kind == *k);
    let (Some(moov), Some(mdat)) = (find(b"moov"), find(b"mdat")) else { return Ok(false) };
    if moov < mdat || atoms[moov].len > 1 << 30 {
        return Ok(false);
    }
    let mut index = vec![0u8; atoms[moov].len as usize];
    f.seek(SeekFrom::Start(atoms[moov].at))?;
    f.read_exact(&mut index)?;
    if !shift(&mut index, atoms[moov].len) {
        return Ok(false);
    }
    let mut out = BufWriter::with_capacity(1 << 20, File::create(to)?);
    for (i, a) in atoms.iter().enumerate() {
        if i == mdat {
            out.write_all(&index)?;
        }
        if i != moov {
            f.seek(SeekFrom::Start(a.at))?;
            io::copy(&mut (&mut f).take(a.len), &mut out)?;
        }
    }
    out.flush()?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn atom(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
        [&(body.len() as u32 + 8).to_be_bytes()[..], kind, body].concat()
    }

    #[test]
    fn offsets_still_point_at_the_same_bytes() {
        let ftyp = atom(b"ftyp", b"isom");
        let mdat = atom(b"mdat", b"....HELLO..WORLD");
        let base = ftyp.len() as u32 + 8;
        let stco = atom(b"stco", &[&[0, 0, 0, 0, 0, 0, 0, 2][..], &(base + 4).to_be_bytes(), &(base + 11).to_be_bytes()].concat());
        let moov = atom(b"moov", &atom(b"trak", &atom(b"mdia", &atom(b"minf", &atom(b"stbl", &stco)))));
        let dir = std::env::temp_dir().join(format!("lumotake-front-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (a, b) = (dir.join("a.mp4"), dir.join("b.mp4"));
        std::fs::write(&a, [ftyp.clone(), mdat, moov.clone()].concat()).unwrap();
        assert!(index_first(&a, &b).unwrap());
        let out = std::fs::read(&b).unwrap();
        assert_eq!(&out[ftyp.len() + 4..ftyp.len() + 8], b"moov");
        let at = |n: usize| {
            let p = ftyp.len() + moov.len() - 8 + n * 4;
            u32::from_be_bytes(out[p..p + 4].try_into().unwrap()) as usize
        };
        assert_eq!((&out[at(0)..at(0) + 5], &out[at(1)..at(1) + 5]), (&b"HELLO"[..], &b"WORLD"[..]));
        // Already in order: nothing to do.
        assert!(!index_first(&b, &a).unwrap());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
