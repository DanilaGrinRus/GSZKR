// SPDX-License-Identifier: Apache-2.0
//! Transport only. Always revalidate the four statements with the node verifier.
use super::*;
use gszkr_point_file::{self as file, Profile};

fn embedded(wcn: &[u8]) -> Result<&[u8]> {
    ensure!(wcn.starts_with(b"G51PM01\0"), "expected M5.1 point");
    let n = u32::from_be_bytes(wcn.get(8..12).context("missing M5 length")?.try_into()?) as usize;
    ensure!((8..=LIMIT).contains(&n), "embedded M5 length");
    let data = wcn.get(12..12 + n).context("truncated M5")?;
    ensure!(data.starts_with(b"GRINKPT1"), "expected M5 point");
    Ok(data)
}

fn has_ext(path: &Path, ext: &str) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(ext))
}

impl Points {
    pub(super) fn open(prefix: &Path, tools: &Path) -> Result<Arc<Self>> {
        if has_ext(prefix, "gszkr") {
            return Self::from_file(tools, prefix);
        }
        ensure!(
            !has_ext(prefix, "gszlab"),
            "pilot is not a Mainnet checkpoint"
        );
        let file = prefix.with_extension("gszkr");
        match file.symlink_metadata() {
            Ok(_) => Self::from_file(tools, &file),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Self::split(tools, prefix),
            Err(e) => Err(e.into()),
        }
    }
    fn split(tools: &Path, prefix: &Path) -> Result<Arc<Self>> {
        Self::validate(
            tools,
            read(&prefix.with_extension("gsz"), LIMIT)?,
            read(&prefix.with_extension("gskpoint"), LIMIT)?,
            read(&prefix.with_extension("gsrpoint"), LIMIT)?,
            read(&prefix.with_extension("gsk51"), LIMIT)?,
        )
    }
    fn from_file(tools: &Path, path: &Path) -> Result<Arc<Self>> {
        let [headers, wcn, ranges] = file::open(Profile::Point, path)?;
        let kernels = embedded(&wcn)?.to_vec();
        Self::validate(tools, headers, kernels, ranges, wcn)
    }
    pub(super) fn write_file(&self, path: &Path) -> Result<usize> {
        ensure!(embedded(&self.wcn)? == self.kernels, "embedded M5 mismatch");
        file::write_new(
            path,
            Profile::Point,
            [&self.headers, &self.wcn, &self.ranges],
        )
    }
}

pub(super) fn pack(tools: &Path, prefix: &Path, out: &Path) -> Result<()> {
    ensure!(has_ext(out, "gszkr"), "expected .gszkr output");
    let p = Points::split(tools, prefix)?;
    let bytes = p.write_file(out)?;
    event(
        "packed",
        json!({"file":out,"bytes":bytes,"height":p.state.height()}),
    );
    Ok(())
}
pub(super) fn unpack(tools: &Path, path: &Path, out: &Path) -> Result<()> {
    let p = Points::from_file(tools, path)?;
    file::directory(out, |dir| {
        for (ext, data) in [
            ("gsz", &p.headers),
            ("gskpoint", &p.kernels),
            ("gsk51", &p.wcn),
            ("gsrpoint", &p.ranges),
        ] {
            save(&dir.join("base").with_extension(ext), data)?;
        }
        Ok(())
    })?;
    event("unpacked", json!({"folder":out,"height":p.state.height()}));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn archive_roundtrip_preserves_all_four_but_never_promotes_old_proofs() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/node");
        let read = |ext: &str| fs::read(root.join("base").with_extension(ext)).unwrap();
        let (h, k, w, r) = (
            read("gsz"),
            read("gskpoint"),
            read("gsk51"),
            read("gsrpoint"),
        );
        let data = file::encode(Profile::Point, [&h, &w, &r]).unwrap();
        let [a, b, c] = file::decode(Profile::Point, &data).unwrap();
        println!(
            "archival roundtrip: {} -> {} bytes (embedded M5 {})",
            h.len() + k.len() + w.len() + r.len(),
            data.len(),
            k.len()
        );
        assert_eq!(a, h);
        assert_eq!(b, w);
        assert_eq!(embedded(&b).unwrap(), k);
        assert_eq!(c, r);
        assert!(Points::validate(&root, a, k, c, b).is_err());
    }
    #[test]
    fn invalid_embedded_lengths() {
        for n in [0u32, 7, 9, u32::MAX] {
            let mut w = b"G51PM01\0".to_vec();
            w.extend(n.to_be_bytes());
            w.extend(b"GRINKPT1");
            assert!(embedded(&w).is_err());
        }
    }
}
