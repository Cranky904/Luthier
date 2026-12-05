//! Timestamped copies of files, kept under `.luthier/snapshots/<path>/`.

use crate::{IoContext, Result};
use jiff::{Timestamp, ZonedDateTime};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const DIR: &str = ".luthier/snapshots";

#[derive(Debug, Clone, Copy)]
pub struct Policy {
    /// Minimum time between two snapshots of the same file.
    pub interval: Duration,
    /// How many snapshots to keep per file.
    pub keep: usize,
}

impl Default for Policy {
    fn default() -> Self {
        Self {
            interval: Duration::from_secs(10 * 60),
            keep: 50,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub path: PathBuf,
    /// The local time this snapshot was taken, as `YYYY-MM-DD HH:MM:SS`.
    pub label: String,
}

fn dir_for(root: &Path, rel: &str) -> PathBuf {
    root.join(DIR).join(rel)
}

/// Lists the snapshots of `rel`, newest first.
pub fn list(root: &Path, rel: &str) -> Vec<Snapshot> {
    let Ok(entries) = fs::read_dir(dir_for(root, rel)) else {
        return Vec::new();
    };
    let mut snapshots: Vec<Snapshot> = entries
        .filter_map(|e| {
            let path = e.ok()?.path();
            let stem = path.file_stem()?.to_str()?.to_owned();
            let label = label_from_stem(&stem)?;
            Some(Snapshot { path, label })
        })
        .collect();
    // Stems are `YYYYMMDD-HHMMSS`, so lexical order is chronological.
    snapshots.sort_by(|a, b| b.path.file_name().cmp(&a.path.file_name()));
    snapshots
}

fn label_from_stem(stem: &str) -> Option<String> {
    let b = stem.as_bytes();
    if b.len() != 15 || b[8] != b'-' || !stem.chars().all(|c| c.is_ascii_digit() || c == '-') {
        return None;
    }
    Some(format!(
        "{}-{}-{} {}:{}:{}",
        &stem[0..4],
        &stem[4..6],
        &stem[6..8],
        &stem[9..11],
        &stem[11..13],
        &stem[13..15]
    ))
}

/// Takes a snapshot of `contents` if the newest snapshot is older than the
/// policy interval and differs from `contents`. Returns whether one was taken.
pub fn maybe_take(root: &Path, rel: &str, contents: &str, policy: Policy) -> Result<bool> {
    let existing = list(root, rel);

    if let Some(newest) = existing.first() {
        let age = fs::metadata(&newest.path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .unwrap_or(Duration::MAX);
        if age < policy.interval {
            return Ok(false);
        }
        if fs::read_to_string(&newest.path).is_ok_and(|old| old == contents) {
            return Ok(false);
        }
    }

    take(root, rel, contents)?;

    for old in list(root, rel).into_iter().skip(policy.keep) {
        let _ = fs::remove_file(old.path);
    }
    Ok(true)
}

/// Unconditionally snapshots `contents` (used before risky operations such as
/// a project-wide replace).
pub fn take(root: &Path, rel: &str, contents: &str) -> Result<PathBuf> {
    let dir = dir_for(root, rel);
    fs::create_dir_all(&dir).ctx(|| format!("creating {}", dir.display()))?;

    let now = ZonedDateTime::now();
    let ext = Path::new(rel)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("txt");
    let mut stem = now.strftime("%Y%m%d-%H%M%S").to_string();
    // Two snapshots in the same second: nudge forward so names stay unique.
    let mut ts: Timestamp = now.timestamp();
    while dir.join(format!("{stem}.{ext}")).exists() {
        ts = ts + jiff::SignedDuration::from_secs(1);
        stem = ts
            .to_zoned_datetime(now.time_zone().clone())
            .strftime("%Y%m%d-%H%M%S")
            .to_string();
    }
    let path = dir.join(format!("{stem}.{ext}"));
    crate::fsutil::write_atomic(&path, contents.as_bytes())?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn respects_interval_and_dedup() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let rel = "manuscript/One.md";

        assert!(maybe_take(root, rel, "a", Policy::default()).unwrap());
        // Too soon.
        assert!(!maybe_take(root, rel, "b", Policy::default()).unwrap());
        // Zero interval, but identical content.
        let eager = Policy { interval: Duration::ZERO, keep: 2 };
        assert!(!maybe_take(root, rel, "a", eager).unwrap());
        assert!(maybe_take(root, rel, "b", eager).unwrap());
        assert!(maybe_take(root, rel, "c", eager).unwrap());
        // Retention trimmed to 2.
        let snaps = list(root, rel);
        assert_eq!(snaps.len(), 2);
        assert_eq!(fs::read_to_string(&snaps[0].path).unwrap(), "c");
    }
}
