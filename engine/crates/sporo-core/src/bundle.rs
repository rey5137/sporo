//! Bundle format 1: one canonical JSON header line, then the fossil and its blobs (D-81, R-SEC-08).
//!
//! The caller reads the header first and gets the size of the whole file, so no declared size is
//! allocated before the limits have been checked. No name in a bundle is ever used as a path.
use crate::{
    fossil::{Error, FORMAT, FOSSIL_LIMIT, Role},
    hash::Sha256,
    store::reference,
    wire::{canonical, decode, json},
};

/// The most bytes of the first line, with its line feed.
pub const HEADER_LIMIT: usize = 64 * 1024;
/// The most bytes of the whole file.
pub const TOTAL_LIMIT: u64 = 256 * 1024 * 1024;

const KIND: &str = "sporo-bundle";

/// Only a bundle can start with this byte, so a file needs no particular name.
pub fn detect(bytes: &[u8]) -> bool {
    bytes.first() == Some(&b'{')
}

fn names() -> impl Iterator<Item = &'static str> {
    std::iter::once("fossil").chain(Role::ALL.iter().map(|r| r.name()))
}

fn frame<T>(reason: impl Into<String>) -> Result<T, Error> {
    Err(Error::Frame(reason.into()))
}

#[derive(Debug, PartialEq, Eq)]
pub struct Header {
    line: usize,
    files: Vec<(u64, Sha256)>,
    total: u64,
}

fn header(files: &[(u64, Sha256)]) -> Vec<u8> {
    let files: Vec<_> = names()
        .zip(files)
        .map(|(name, (size, hash))| json!([name, size, hash.to_string()]))
        .collect();
    let mut bytes = canonical(&json!({"files":files,"format":FORMAT,"kind":KIND}))
        .expect("bounded sizes and fixed names");
    bytes.push(b'\n');
    bytes
}

fn total(line: usize, sizes: impl Iterator<Item = u64>) -> Result<u64, Error> {
    let sum = sizes.fold(line as u64, u64::saturating_add);
    if sum > TOTAL_LIMIT {
        return frame(format!("{sum} bytes in total, at most {TOTAL_LIMIT}"));
    }
    Ok(sum)
}

impl Header {
    /// Pass the start of the file, at least `HEADER_LIMIT` bytes of it unless it is shorter.
    pub fn read(start: &[u8]) -> Result<Self, Error> {
        let start = &start[..start.len().min(HEADER_LIMIT)];
        let Some(end) = start.iter().position(|&b| b == b'\n') else {
            return frame(if start.len() == HEADER_LIMIT {
                format!("the header is over {HEADER_LIMIT} bytes")
            } else {
                "the header line has no end".into()
            });
        };
        let line = &start[..=end];
        let value = decode(&line[..end]).map_err(|e| Error::Frame(format!("header: {e}")))?;
        if value["kind"] != KIND {
            return frame("the first line is no bundle header");
        }
        if value["format"] != FORMAT {
            return Err(Error::Format(format!("bundle: format {}", value["format"])));
        }
        let entries = value["files"].as_array().map_or(&[][..], Vec::as_slice);
        let mut files = vec![];
        for (i, name) in names().enumerate() {
            let entry = entries.get(i).unwrap_or(&serde_json::Value::Null);
            if entry[0] != name {
                return frame(format!("expected {name} as file {}", i + 1));
            }
            let hash = entry[2].as_str().and_then(|s| reference(s).ok());
            let (Some(size), Some(hash)) = (entry[1].as_u64(), hash) else {
                return frame(format!("{name} has no valid size and hash"));
            };
            files.push((size, hash));
        }
        if entries.len() != files.len() {
            return frame(format!("more than {} files", files.len()));
        }
        if files[0].0 > FOSSIL_LIMIT as u64 {
            return frame(format!("the fossil is over {FOSSIL_LIMIT} bytes"));
        }
        let total = total(line.len(), files.iter().map(|f| f.0))?;
        if header(&files) != line {
            return frame("the header is not in the canonical form");
        }
        Ok(Self {
            line: line.len(),
            files,
            total,
        })
    }

    /// The size of the whole file.
    pub fn total(&self) -> u64 {
        self.total
    }

    /// The fossil and the blobs in role order. `file` may hold one byte more than the total, which
    /// is enough to see that something follows.
    pub fn split<'a>(&self, file: &'a [u8]) -> Result<Vec<&'a [u8]>, Error> {
        let mut rest = file.get(self.line..).unwrap_or_default();
        let mut parts = vec![];
        for (name, &(size, hash)) in names().zip(&self.files) {
            let Some((part, tail)) = rest.split_at_checked(size as usize) else {
                return frame(format!("{name} ends after {} of {size} bytes", rest.len()));
            };
            if Sha256::digest(part) != hash {
                return frame(format!("{name} does not have the hash {hash}"));
            }
            parts.push(part);
            rest = tail;
        }
        if !rest.is_empty() {
            return frame("bytes follow the last file");
        }
        Ok(parts)
    }
}

/// The same fossil and blobs give the same bytes.
pub fn write(fossil: &[u8], blobs: &[Vec<u8>; Role::ALL.len()]) -> Result<Vec<u8>, Error> {
    let parts: Vec<_> = std::iter::once(fossil)
        .chain(blobs.iter().map(Vec::as_slice))
        .collect();
    let files: Vec<_> = parts
        .iter()
        .map(|part| (part.len() as u64, Sha256::digest(part)))
        .collect();
    // Before the header, whose sizes must stay exact integers.
    total(0, files.iter().map(|f| f.0))?;
    let mut out = header(&files);
    total(out.len(), files.iter().map(|f| f.0))?;
    for part in parts {
        out.extend(part);
    }
    Ok(out)
}
