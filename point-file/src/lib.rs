// SPDX-License-Identifier: Apache-2.0
//! File framing only. A checksum never establishes validity of a receipt.
//! The caller must select the expected profile before decoding, then check
//! every section against its own trust anchors before publishing or importing.
use anyhow::{ensure, Result};
use flate2::{write::ZlibEncoder, Compression, Decompress, FlushDecompress, Status};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{Read, Write},
    path::Path,
};

const MAGIC: &[u8; 8] = b"GSZKR001";
const MAINNET: u8 = 1;
const SUITE_320: u8 = 1;
const ZLIB: u8 = 1;
const HEADER: usize = 24;
const CHECKSUM: usize = 32;
pub const PART: usize = 3 * 1024 * 1024;
pub const MAX_FILE: usize = PART * 3 + 128 * 1024;

#[repr(u8)]
#[derive(Clone, Copy)]
pub enum Profile {
    Point = 1,
    Pilot = 2,
    Unified = 3,
}

/// Dispatch only. open() still checks all fields and the bounded stream.
pub fn is_unified(path: &Path) -> Result<bool> {
    let mut head = [0; 9];
    File::open(path)?
        .read_exact(&mut head)
        .map_err(|_| anyhow::anyhow!("file length"))?;
    Ok(&head[..8] == MAGIC && head[8] == Profile::Unified as u8)
}

pub fn encode(profile: Profile, parts: [&[u8]; 3]) -> Result<Vec<u8>> {
    let mut out = MAGIC.to_vec();
    out.extend([profile as u8, MAINNET, SUITE_320, ZLIB]);
    for part in parts {
        ensure!((1..=PART).contains(&part.len()), "invalid section length");
        out.extend((part.len() as u32).to_be_bytes());
    }
    let mut zip = ZlibEncoder::new(out, Compression::default());
    for part in parts {
        zip.write_all(part)?
    }
    let mut out = zip.finish()?;
    out.extend(Sha256::digest(&out));
    ensure!(out.len() <= MAX_FILE, "oversized point file");
    Ok(out)
}

pub fn decode(profile: Profile, file: &[u8]) -> Result<[Vec<u8>; 3]> {
    ensure!(
        (HEADER + CHECKSUM + 1..=MAX_FILE).contains(&file.len()),
        "file length"
    );
    let (data, sum) = file.split_at(file.len() - CHECKSUM);
    ensure!(&data[..8] == MAGIC, "wrong file version");
    ensure!(
        data[8..12] == [profile as u8, MAINNET, SUITE_320, ZLIB],
        "unexpected profile, network, receipt suite or compression"
    );
    ensure!(
        Sha256::digest(data).as_slice() == sum,
        "file checksum mismatch"
    );
    let mut sizes = [0usize; 3];
    for (n, bytes) in sizes.iter_mut().zip(data[12..HEADER].chunks_exact(4)) {
        *n = u32::from_be_bytes(bytes.try_into()?) as usize;
        ensure!((1..=PART).contains(n), "section length");
    }
    let total = sizes.iter().sum::<usize>();
    let mut output = vec![0u8; total + 1];
    let mut d = Decompress::new(true);
    let compressed = &data[HEADER..];
    let status = d.decompress(compressed, &mut output, FlushDecompress::Finish)?;
    ensure!(
        status == Status::StreamEnd
            && d.total_in() == compressed.len() as u64
            && d.total_out() == total as u64,
        "truncated, oversized or trailing stream"
    );
    output.pop();
    let third = output.split_off(sizes[0] + sizes[1]);
    let second = output.split_off(sizes[0]);
    Ok([output, second, third])
}

pub fn open(profile: Profile, path: &Path) -> Result<[Vec<u8>; 3]> {
    let mut buf = Vec::new();
    File::open(path)?
        .take(MAX_FILE as u64 + 1)
        .read_to_end(&mut buf)?;
    decode(profile, &buf)
}

fn parent(path: &Path) -> &Path {
    path.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}

/// Write in the destination directory, read back, compare the exact bytes
/// and leave any pre-existing destination alone.
pub fn write_new(path: &Path, profile: Profile, parts: [&[u8]; 3]) -> Result<usize> {
    let file = encode(profile, parts)?;
    let dir = parent(path);
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    tmp.write_all(&file)?;
    tmp.as_file().sync_all()?;
    let recovered = open(profile, tmp.path())?;
    for (actual, expected) in recovered.iter().zip(parts) {
        ensure!(actual == expected, "readback mismatch");
    }
    tmp.persist_noclobber(path)?;
    #[cfg(unix)]
    File::open(dir)?.sync_all()?;
    Ok(file.len())
}

/// All exports are assembled under a fresh sibling directory. An interrupted
/// job cannot turn a partially written set into an active generation.
pub fn directory(path: &Path, build: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
    ensure!(!path.try_exists()?, "destination exists");
    let dir = parent(path);
    let tmp = tempfile::Builder::new().prefix(".gszkr-").tempdir_in(dir)?;
    build(tmp.path())?;
    #[cfg(unix)]
    File::open(tmp.path())?.sync_all()?;
    ensure!(!path.try_exists()?, "destination exists");
    std::fs::rename(tmp.path(), path)?;
    // After rename, never try to clean a reused temporary path.
    let _ = tmp.keep();
    #[cfg(unix)]
    File::open(dir)?.sync_all()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    const P: Profile = Profile::Point;
    fn example() -> Vec<u8> {
        encode(P, [b"one", b"two", b"three"]).unwrap()
    }
    fn sum(bytes: &mut [u8]) {
        let n = bytes.len() - 32;
        let h = Sha256::digest(&bytes[..n]);
        bytes[n..].copy_from_slice(&h)
    }
    #[test]
    fn domains_and_metadata_are_not_interchangeable() {
        assert!(decode(Profile::Pilot, &example()).is_err());
        assert!(decode(Profile::Unified, &example()).is_err());
        let u = encode(Profile::Unified, [b"proof", b"context", b"continuation"]).unwrap();
        assert!(decode(Profile::Pilot, &u).is_err() && decode(P, &u).is_err());
        assert_eq!(decode(Profile::Unified, &u).unwrap()[0], b"proof");
        for at in 0..12 {
            let mut f = example();
            f[at] ^= 1;
            sum(&mut f);
            assert!(decode(P, &f).is_err());
        }
        let mut f = example();
        f[HEADER + 1] ^= 1;
        assert!(decode(P, &f).is_err());
    }
    #[test]
    fn malformed_and_trailing_streams_even_with_new_checksums() {
        let raw = example();
        for n in 0..raw.len() {
            assert!(decode(P, &raw[..n]).is_err())
        }
        for n in [0, 1, 4, u32::MAX] {
            let mut f = example();
            f[12..16].copy_from_slice(&n.to_be_bytes());
            sum(&mut f);
            assert!(decode(P, &f).is_err());
        }
        let mut f = example();
        f.remove(f.len() - 33);
        sum(&mut f);
        assert!(decode(P, &f).is_err());
        let mut f = example();
        f.insert(f.len() - 32, 0);
        sum(&mut f);
        assert!(decode(P, &f).is_err());
        assert!(encode(P, [b"", b"x", b"y"]).is_err());
        let mut f = encode(P, [&vec![0; PART], b"x", b"y"]).unwrap();
        f[12..16].copy_from_slice(&1u32.to_be_bytes());
        sum(&mut f);
        assert!(decode(P, &f).is_err());
    }
    #[test]
    fn readback_and_no_overwrite() {
        let root = tempfile::tempdir().unwrap();
        let p = root.path().join("a.gszkr");
        write_new(&p, P, [b"one", b"two", b"three"]).unwrap();
        assert!(write_new(&p, P, [b"changed", b"two", b"x"]).is_err());
        assert_eq!(open(P, &p).unwrap()[0], b"one");
        let dst = root.path().join("partial");
        assert!(directory(&dst, |d| {
            std::fs::write(d.join("test"), b"x")?;
            anyhow::bail!("simulated interruption")
        })
        .is_err());
        assert!(!dst.exists());
        directory(&dst, |d| {
            write_new(&d.join("base.gszkr"), P, [b"a", b"b", b"c"])?;
            Ok(())
        })
        .unwrap();
        assert!(directory(&dst, |_| Ok(())).is_err());
        assert_eq!(open(P, &dst.join("base.gszkr")).unwrap()[1], b"b");
    }
}
