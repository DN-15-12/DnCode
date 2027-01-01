//! Separately installed Rust components under `files/toolchain`.

use crate::error::{Error, Result};
use crate::events::Events;
use crate::fsops;
use crate::paths::Paths;
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{BufReader, Read};
use std::os::unix::fs::PermissionsExt;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use toml::Table;

pub const TARGET: &str = "aarch64-linux-android";

pub struct Toolchain {
    root: PathBuf,
}

impl Toolchain {
    pub fn new(paths: &Paths) -> Self {
        Self { root: paths.toolchain() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn bin(&self, name: &str) -> PathBuf {
        self.root.join("bin").join(name)
    }

    pub fn has(&self, name: &str) -> bool {
        self.bin(name).is_file()
    }

    pub fn library_src(&self) -> Option<PathBuf> {
        let dir = self.root.join("lib/rustlib/src/rust/library");
        dir.join("core/src/lib.rs").is_file().then_some(dir)
    }

    pub fn has_std(&self) -> bool {
        fs::read_dir(self.root.join("lib/rustlib").join(TARGET).join("lib"))
            .map(|d| d.flatten().any(|e| e.path().extension().is_some_and(|x| x == "rlib")))
            .unwrap_or(false)
    }

    pub fn linker(&self) -> Option<PathBuf> {
        ["aarch64-linux-android-clang", "clang", "cc"].iter().map(|n| self.bin(n)).find(|p| p.is_file())
    }

    pub fn ensure_linker_executable(&self) -> Result<()> {
        if let Some(linker) = self.linker() {
            let mut permissions = fs::metadata(&linker)?.permissions();
            if permissions.mode() & 0o111 == 0 {
                permissions.set_mode(permissions.mode() | 0o111);
                fs::set_permissions(linker, permissions)?;
            }
        }
        Ok(())
    }

    pub fn env(&self, paths: &Paths, memory_saver: bool) -> Vec<(String, String)> {
        let text = |p: PathBuf| p.display().to_string();
        let mut env = vec![
            ("HOME".to_owned(), text(paths.home())),
            ("CARGO_HOME".to_owned(), text(paths.cargo_home())),
            ("TMPDIR".to_owned(), text(paths.tmp())),
            ("PATH".to_owned(), format!("{}:/system/bin", self.root.join("bin").display())),
            ("LD_LIBRARY_PATH".to_owned(), text(self.root.join("lib"))),
            ("CARGO_TERM_COLOR".to_owned(), "never".to_owned()),
        ];
        if memory_saver {
            env.push(("CARGO_BUILD_JOBS".to_owned(), "2".to_owned()));
        }
        for (var, tool) in [("RUSTC", "rustc"), ("CARGO", "cargo"), ("RUSTFMT", "rustfmt")] {
            if self.has(tool) {
                env.push((var.to_owned(), text(self.bin(tool))));
            }
        }
        if let Some(linker) = self.linker() {
            env.push(("CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER".to_owned(), text(linker)));
        }
        let certificates = self.root.join("etc/tls/cert.pem");
        if certificates.is_file() {
            env.push(("SSL_CERT_FILE".to_owned(), text(certificates.clone())));
            env.push(("CARGO_HTTP_CAINFO".to_owned(), text(certificates)));
        }
        env
    }

    fn version_of(&self, paths: &Paths, tool: &str) -> Option<String> {
        if !self.has(tool) {
            return None;
        }
        let output = Command::new(self.bin(tool)).arg("--version").envs(self.env(paths, false)).output();
        Some(match output {
            Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).trim().to_owned(),
            Ok(o) => format!("tidak bisa dijalankan: {}", String::from_utf8_lossy(&o.stderr).trim()),
            Err(e) => format!("tidak bisa dijalankan: {e}"),
        })
    }

    pub fn status(&self, paths: &Paths) -> Value {
        let components: Value = fsops::read_text(&self.root.join("dncode-components.json"))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_else(|| json!({}));
        json!({
            "location": self.root,
            "rustc": self.version_of(paths, "rustc"),
            "cargo": self.version_of(paths, "cargo"),
            "rustfmt": self.version_of(paths, "rustfmt"),
            "rustSrc": self.library_src().is_some(),
            "std": self.has_std(),
            "linker": self.linker(),
            "components": components,
        })
    }

    pub fn remove(&self) -> Result<()> {
        if self.root.exists() {
            fs::remove_dir_all(&self.root)?;
        }
        fs::create_dir_all(&self.root)?;
        Ok(())
    }
}

/// Reads the official `channel-rust-stable.toml` and returns the components that
/// work on Android: rust-src and the aarch64-linux-android std library.
pub fn parse_channel_manifest(text: &str) -> Result<Value> {
    let table = toml::from_str::<Table>(text).map_err(|e| Error::new("toolchain.manifest", e.to_string()))?;
    let pkg = table.get("pkg").ok_or_else(|| Error::new("toolchain.manifest", "manifest tanpa [pkg]"))?;
    let component = |name: &str, target: &str| -> Option<Value> {
        let entry = pkg.get(name)?;
        let build = entry.get("target")?.get(target)?;
        Some(json!({
            "name": name,
            "version": entry.get("version").and_then(|v| v.as_str()),
            "url": build.get("url")?.as_str()?,
            "sha256": build.get("hash")?.as_str()?,
        }))
    };
    let host_rustc = pkg
        .get("rustc")
        .and_then(|r| r.get("target"))
        .and_then(|t| t.get(TARGET))
        .and_then(|t| t.get("available"))
        .and_then(|a| a.as_bool())
        .unwrap_or(false);
    let components: Vec<Value> =
        [component("rust-src", "*"), component("rust-std", TARGET)].into_iter().flatten().collect();
    Ok(json!({ "components": components, "officialHostCompiler": host_rustc }))
}

fn sha256_of(path: &Path) -> Result<String> {
    let mut reader = BufReader::new(fs::File::open(path)?);
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 64 * 1024];
    loop {
        let n = reader.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
    }
    Ok(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Drops `strip` leading components and refuses anything that could escape.
fn relative(path: &Path, strip: usize) -> Result<Option<PathBuf>> {
    let mut parts = Vec::new();
    for component in path.components() {
        match component {
            Component::Normal(p) => parts.push(p),
            Component::CurDir => {}
            _ => return Err(Error::new("toolchain.archive", "path berbahaya di dalam arsip")),
        }
    }
    if parts.len() <= strip {
        return Ok(None);
    }
    Ok(Some(parts.into_iter().skip(strip).collect()))
}

fn link_stays_inside(entry: &Path, target: &Path) -> bool {
    let mut depth = entry.components().count().saturating_sub(1) as i64;
    for component in target.components() {
        match component {
            Component::Normal(_) => depth += 1,
            Component::CurDir => {}
            Component::ParentDir => depth -= 1,
            _ => return false,
        }
        if depth < 0 {
            return false;
        }
    }
    true
}

fn extract(archive: &Path, dest: &Path, strip: usize) -> Result<u64> {
    let unsafe_archive = || Error::new("toolchain.archive", "arsip mencoba menulis di luar toolchain");
    let decoder = flate2::read::GzDecoder::new(BufReader::new(fs::File::open(archive)?));
    let mut tar = tar::Archive::new(decoder);
    let root = dest.canonicalize()?;
    let mut count = 0;
    for entry in tar.entries()? {
        let mut entry = entry?;
        let raw = entry.path()?.into_owned();
        let Some(rel) = relative(&raw, strip)? else { continue };
        if rel == Path::new("manifest.in") {
            continue;
        }
        let target = dest.join(&rel);
        let kind = entry.header().entry_type();
        if kind.is_dir() {
            fs::create_dir_all(&target)?;
            continue;
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
            if !parent.canonicalize()?.starts_with(&root) {
                return Err(unsafe_archive());
            }
        }
        if fs::symlink_metadata(&target).is_ok() {
            fs::remove_file(&target)?;
        }
        if kind.is_symlink() {
            let link = entry.link_name()?.ok_or_else(unsafe_archive)?.into_owned();
            if !link_stays_inside(&rel, &link) {
                return Err(unsafe_archive());
            }
            std::os::unix::fs::symlink(&link, &target)?;
        } else if kind.is_hard_link() {
            let link = entry.link_name()?.ok_or_else(unsafe_archive)?.into_owned();
            let source = relative(&link, strip)?.ok_or_else(unsafe_archive)?;
            fs::copy(dest.join(source), &target)?;
        } else if kind.is_file() {
            entry.unpack(&target)?;
            if rel.components().any(|c| c.as_os_str() == "bin" || c.as_os_str() == "libexec") {
                fs::set_permissions(&target, fs::Permissions::from_mode(0o755))?;
            }
        }
        count += 1;
    }
    Ok(count)
}

fn merge(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let source = entry.path();
        let target = to.join(entry.file_name());
        let existing = fs::symlink_metadata(&target).ok();
        if entry.file_type()?.is_dir() {
            if existing.is_some_and(|m| !m.is_dir()) {
                fs::remove_file(&target)?;
            }
            merge(&source, &target)?;
        } else {
            match existing {
                Some(m) if m.is_dir() => fs::remove_dir_all(&target)?,
                Some(_) => fs::remove_file(&target)?,
                None => {}
            }
            fs::rename(&source, &target)?;
        }
    }
    Ok(())
}

/// `layout` is "rust-dist" (official tarball) or "dncode" (bin/, lib/ at the top).
pub fn install(
    paths: &Paths,
    events: &Events,
    archive: &Path,
    layout: &str,
    name: &str,
    version: &str,
    expected_sha256: Option<&str>,
) -> Result<Value> {
    let progress = |message: &str| events.push(json!({"type": "toolchain.progress", "message": message}));
    progress("Memeriksa integritas arsip");
    let actual = sha256_of(archive)?;
    if let Some(expected) = expected_sha256 {
        if !actual.eq_ignore_ascii_case(expected.trim()) {
            return Err(Error::new("toolchain.checksum", "SHA-256 tidak cocok; arsip tidak dipasang"));
        }
    }
    let strip = match layout {
        "rust-dist" => 2,
        "dncode" => 0,
        _ => return Err(Error::new("toolchain.layout", "jenis arsip tidak dikenal")),
    };
    let staging = paths.files.join("toolchain-staging");
    let _ = fs::remove_dir_all(&staging);
    fs::create_dir_all(&staging)?;
    progress("Mengekstrak");
    let outcome = extract(archive, &staging, strip).and_then(|count| {
        if count == 0 {
            return Err(Error::new("toolchain.archive", "arsip tidak berisi file yang dikenali"));
        }
        merge(&staging, &paths.toolchain())?;
        Ok(count)
    });
    let _ = fs::remove_dir_all(&staging);
    let count = outcome?;

    let record = paths.toolchain().join("dncode-components.json");
    let mut components: Map<String, Value> = fsops::read_text(&record)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    components.insert(name.to_owned(), json!({"version": version, "sha256": actual}));
    fsops::write_atomic(&record, &serde_json::to_string(&components)?)?;
    progress("Selesai");
    Ok(json!({"files": count, "sha256": actual}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archive_paths_cannot_escape() {
        assert!(relative(Path::new("../x"), 0).is_err());
        assert_eq!(relative(Path::new("a/b/c"), 2).unwrap(), Some(PathBuf::from("c")));
        assert!(link_stays_inside(Path::new("bin/cc"), Path::new("clang")));
        assert!(!link_stays_inside(Path::new("bin/cc"), Path::new("../../x")));
    }

    #[test]
    fn linker_without_execute_bits_is_repaired() {
        let root = std::env::temp_dir().join(format!(
            "dncode-toolchain-{}-{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        let bin = root.join("bin");
        let lib = root.join("lib");
        fs::create_dir_all(&bin).unwrap();
        fs::create_dir_all(&lib).unwrap();
        let linker = bin.join("aarch64-linux-android-clang");
        let target = lib.join("clang");
        fs::write(&target, b"linker").unwrap();
        fs::set_permissions(&target, fs::Permissions::from_mode(0o600)).unwrap();
        std::os::unix::fs::symlink("../lib/clang", &linker).unwrap();

        Toolchain { root }.ensure_linker_executable().unwrap();

        assert_eq!(fs::metadata(target).unwrap().permissions().mode() & 0o111, 0o111);
        fs::remove_dir_all(linker.parent().unwrap().parent().unwrap()).unwrap();
    }
}
