use crate::{IoContext, Result};
use std::fs;
use std::io::Write;
use std::path::Path;

/// Writes `contents` to `path` atomically: a temp file in the same folder is
/// written, flushed and then renamed over the target, so a crash or power cut
/// never leaves a half-written chapter behind.
pub fn write_atomic(path: &Path, contents: &[u8]) -> Result<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let tmp = dir.join(format!(".{name}.luthier-tmp"));

    {
        let mut file =
            fs::File::create(&tmp).ctx(|| format!("creating {}", tmp.display()))?;
        file.write_all(contents)
            .ctx(|| format!("writing {}", tmp.display()))?;
        file.sync_data()
            .ctx(|| format!("syncing {}", tmp.display()))?;
    }

    fs::rename(&tmp, path).ctx(|| format!("replacing {}", path.display()))
}

/// Returns a name that does not exist yet in `dir`, appending ` 2`, ` 3`, …
/// before the extension when needed.
pub fn unique_name(dir: &Path, stem: &str, ext: Option<&str>) -> String {
    let make = |n: usize| {
        let base = if n == 1 {
            stem.to_owned()
        } else {
            format!("{stem} {n}")
        };
        match ext {
            Some(ext) => format!("{base}.{ext}"),
            None => base,
        }
    };
    (1..)
        .map(make)
        .find(|name| !dir.join(name).exists())
        .expect("infinite iterator")
}

/// Rejects names that would escape the folder or be invisible in the tree.
pub fn validate_name(name: &str) -> std::result::Result<(), String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("Name cannot be empty".into());
    }
    if trimmed.contains('/') || trimmed.contains('\0') {
        return Err("Name cannot contain '/'".into());
    }
    if trimmed == "." || trimmed == ".." || trimmed.starts_with('.') {
        return Err("Name cannot start with '.'".into());
    }
    Ok(())
}
