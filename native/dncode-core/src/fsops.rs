//! File operations confined to the application's own directories.

use crate::error::{Error, Result};
use serde_json::{json, Value};
use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};

const MAX_TEXT_FILE: u64 = 4 * 1024 * 1024;

/// Rejects relative paths, `..` and symlinks that leave `root`.
pub fn confine(root: &Path, path: &str) -> Result<PathBuf> {
    let denied = || Error::new("fs.outside", "path berada di luar area aplikasi");
    let path = PathBuf::from(path);
    if !path.is_absolute()
        || path.components().any(|c| matches!(c, Component::ParentDir))
        || !path.starts_with(root)
    {
        return Err(denied());
    }
    let mut probe = path.clone();
    while !probe.exists() {
        if !probe.pop() {
            return Err(denied());
        }
    }
    if !probe.canonicalize()?.starts_with(root.canonicalize()?) {
        return Err(denied());
    }
    Ok(path)
}

pub fn list(dir: &Path) -> Result<Value> {
    let mut entries: Vec<(bool, String, PathBuf)> = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let is_dir = entry.file_type()?.is_dir();
        entries.push((is_dir, entry.file_name().to_string_lossy().into_owned(), entry.path()));
    }
    entries.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.to_lowercase().cmp(&b.1.to_lowercase())));
    let items: Vec<Value> = entries
        .into_iter()
        .map(|(is_dir, name, path)| json!({"name": name, "path": path, "dir": is_dir}))
        .collect();
    Ok(Value::Array(items))
}

pub fn read_text(path: &Path) -> Result<String> {
    if fs::metadata(path)?.len() > MAX_TEXT_FILE {
        return Err(Error::new("fs.too_large", "file lebih besar dari 4 MB"));
    }
    String::from_utf8(fs::read(path)?).map_err(|_| Error::new("fs.binary", "bukan file teks UTF-8"))
}

/// Write through a temporary file so a crash never leaves a truncated source file.
pub fn write_atomic(path: &Path, content: &str) -> Result<()> {
    let name = path.file_name().ok_or_else(|| Error::new("fs.name", "nama file tidak valid"))?;
    let temp = path.with_file_name(format!(".{}.dncode-tmp", name.to_string_lossy()));
    {
        let mut file = fs::File::create(&temp)?;
        file.write_all(content.as_bytes())?;
        file.sync_all()?;
    }
    if let Err(e) = fs::rename(&temp, path) {
        let _ = fs::remove_file(&temp);
        return Err(e.into());
    }
    Ok(())
}

pub fn create_file(path: &Path) -> Result<()> {
    fs::OpenOptions::new().write(true).create_new(true).open(path)?;
    Ok(())
}

pub fn rename(from: &Path, to: &Path) -> Result<()> {
    if to.exists() {
        return Err(Error::new("fs.exists", "nama tujuan sudah dipakai"));
    }
    fs::rename(from, to)?;
    Ok(())
}

pub fn delete(path: &Path) -> Result<()> {
    if fs::symlink_metadata(path)?.is_dir() {
        fs::remove_dir_all(path)?;
    } else {
        fs::remove_file(path)?;
    }
    Ok(())
}

pub fn dir_size(path: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(path) else { return 0 };
    entries
        .flatten()
        .map(|entry| match entry.metadata() {
            Ok(m) if m.is_dir() => dir_size(&entry.path()),
            Ok(m) => m.len(),
            Err(_) => 0,
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn traversal_is_rejected() {
        let root = std::env::temp_dir();
        let bad = format!("{}/../etc/passwd", root.display());
        assert!(confine(&root, &bad).is_err());
        assert!(confine(&root, "relative.rs").is_err());
    }
}
