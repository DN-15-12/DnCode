//! Builds an inline `rust-project.json` so rust-analyzer can analyse a project
//! when no cargo/rustc is installed. Format: crates/project-model/src/project_json.rs
//! in the vendored rust-analyzer. crates.io dependencies are not resolved.

use crate::error::Result;
use crate::project::{self, Manifest};
use serde_json::{json, Map, Value};
use std::fs;
use std::path::{Path, PathBuf};
use toml::Table;

/// What `rustc --print cfg` would report for aarch64-linux-android.
const TARGET_CFG: &[&str] = &[
    "unix",
    "debug_assertions",
    "panic=\"unwind\"",
    "target_os=\"android\"",
    "target_family=\"unix\"",
    "target_arch=\"aarch64\"",
    "target_env=\"\"",
    "target_vendor=\"unknown\"",
    "target_endian=\"little\"",
    "target_pointer_width=\"64\"",
    "target_feature=\"neon\"",
    "target_thread_local",
    "target_has_atomic",
    "target_has_atomic=\"8\"",
    "target_has_atomic=\"16\"",
    "target_has_atomic=\"32\"",
    "target_has_atomic=\"64\"",
    "target_has_atomic=\"128\"",
    "target_has_atomic=\"ptr\"",
    "target_has_atomic_load_store=\"8\"",
    "target_has_atomic_load_store=\"32\"",
    "target_has_atomic_load_store=\"64\"",
    "target_has_atomic_load_store=\"ptr\"",
];

/// Mirrors the "stitched" sysroot lists in project-model/src/sysroot.rs.
const SYSROOT: &[(&str, &str, &[&str])] = &[
    ("core", "core", &[]),
    ("alloc", "alloc", &["core"]),
    ("std", "std", &["alloc", "panic_unwind", "panic_abort", "core", "profiler_builtins", "unwind", "std_detect", "test"]),
    ("proc_macro", "proc_macro", &["std", "core"]),
    ("test", "test", &[]),
    ("panic_unwind", "panic_unwind", &[]),
    ("panic_abort", "panic_abort", &[]),
    ("unwind", "unwind", &[]),
    ("std_detect", "stdarch/crates/std_detect", &[]),
    ("profiler_builtins", "profiler_builtins", &[]),
];

pub struct Generated {
    pub project: Value,
    pub notes: String,
}

struct Krate {
    name: String,
    root: PathBuf,
    dir: PathBuf,
    edition: String,
    version: String,
    package: String,
    is_lib: bool,
    features: Vec<String>,
}

fn rs_files(dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = fs::read_dir(dir)
        .map(|entries| {
            entries.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "rs")).collect()
        })
        .unwrap_or_default();
    out.sort();
    out
}

fn crate_name(name: &str) -> String {
    name.replace('-', "_")
}

/// Reads `package.<key>`, following `key.workspace = true`.
fn package_field(member: &Manifest, root: &Table, key: &str) -> Option<String> {
    let value = member.table.get("package")?.get(key)?;
    if let Some(text) = value.as_str() {
        return Some(text.to_owned());
    }
    root.get("workspace")?.get("package")?.get(key)?.as_str().map(str::to_owned)
}

fn targets(member: &Manifest, root: &Table, out: &mut Vec<Krate>) {
    let package = project::package_name(member);
    let edition = match package_field(member, root, "edition").as_deref() {
        Some("2018") => "2018",
        Some("2021") => "2021",
        Some("2024") => "2024",
        _ => "2015",
    };
    let version = package_field(member, root, "version").unwrap_or_else(|| "0.0.0".to_owned());
    let features: Vec<String> = member
        .table
        .get("features")
        .and_then(|f| f.get("default"))
        .and_then(|d| d.as_array())
        .map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect())
        .unwrap_or_default();
    let mut push = |name: String, root_file: PathBuf, is_lib: bool| {
        if root_file.is_file() && !out.iter().any(|k| k.root == root_file) {
            out.push(Krate {
                name: crate_name(&name),
                root: root_file,
                dir: member.dir.clone(),
                edition: edition.to_owned(),
                version: version.clone(),
                package: package.clone(),
                is_lib,
                features: features.clone(),
            });
        }
    };
    let lib = member.table.get("lib");
    let lib_path = lib.and_then(|l| l.get("path")).and_then(|p| p.as_str()).unwrap_or("src/lib.rs");
    let lib_name = lib.and_then(|l| l.get("name")).and_then(|p| p.as_str()).unwrap_or(&package);
    push(lib_name.to_owned(), member.dir.join(lib_path), true);
    if let Some(bins) = member.table.get("bin").and_then(|b| b.as_array()) {
        for bin in bins {
            if let Some(path) = bin.get("path").and_then(|p| p.as_str()) {
                let name = bin.get("name").and_then(|n| n.as_str()).unwrap_or(&package);
                push(name.to_owned(), member.dir.join(path), false);
            }
        }
    }
    push(package.clone(), member.dir.join("src/main.rs"), false);
    for folder in ["src/bin", "tests", "examples"] {
        for file in rs_files(&member.dir.join(folder)) {
            let name = file.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            push(name, file, false);
        }
    }
}

/// Path dependencies of a member as (extern name, directory); returns the names
/// that could not be resolved offline.
fn path_dependencies(member: &Manifest, root_dir: &Path, root: &Table) -> (Vec<(String, PathBuf)>, Vec<String>) {
    let mut found = Vec::new();
    let mut missing = Vec::new();
    for key in ["dependencies", "dev-dependencies", "build-dependencies"] {
        let Some(deps) = member.table.get(key).and_then(|d| d.as_table()) else { continue };
        for (name, spec) in deps {
            let direct = spec.get("path").and_then(|p| p.as_str()).map(|p| member.dir.join(p));
            let inherited = if spec.get("workspace").and_then(|w| w.as_bool()) == Some(true) {
                root.get("workspace")
                    .and_then(|w| w.get("dependencies"))
                    .and_then(|d| d.get(name.as_str()))
                    .and_then(|d| d.get("path"))
                    .and_then(|p| p.as_str())
                    .map(|p| root_dir.join(p))
            } else {
                None
            };
            match direct.or(inherited) {
                Some(dir) => found.push((crate_name(name), dir)),
                None => missing.push(name.clone()),
            }
        }
    }
    (found, missing)
}

fn sysroot_project(library: &Path) -> Option<Value> {
    let present: Vec<(&str, PathBuf, &[&str])> = SYSROOT
        .iter()
        .map(|(name, dir, deps)| (*name, library.join(dir).join("src/lib.rs"), *deps))
        .filter(|(_, root, _)| root.is_file())
        .collect();
    if present.is_empty() {
        return None;
    }
    let crates: Vec<Value> = present
        .iter()
        .map(|(name, root, deps)| {
            let deps: Vec<Value> = deps
                .iter()
                .filter_map(|dep| {
                    let index = present.iter().position(|(n, _, _)| n == dep)?;
                    Some(json!({"crate": index, "name": dep}))
                })
                .collect();
            json!({
                "display_name": name,
                "root_module": root,
                "edition": "2024",
                "deps": deps,
                "cfg": TARGET_CFG,
                "is_workspace_member": false,
            })
        })
        .collect();
    Some(json!({ "crates": crates }))
}

pub fn generate(root_dir: &Path, library_src: Option<&Path>) -> Result<Generated> {
    let mut crates: Vec<Krate> = Vec::new();
    let mut links: Vec<(PathBuf, Vec<(String, PathBuf)>)> = Vec::new();
    let mut missing: Vec<String> = Vec::new();

    if root_dir.join("Cargo.toml").is_file() {
        let root = project::load_manifest(root_dir)?.table;
        for member in project::members(root_dir)? {
            targets(&member, &root, &mut crates);
            let (found, unresolved) = path_dependencies(&member, root_dir, &root);
            links.push((member.dir.clone(), found));
            missing.extend(unresolved);
        }
    } else {
        // A loose folder or single file: treat every top-level .rs file as a crate.
        for file in rs_files(root_dir) {
            let name = file.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            crates.push(Krate {
                name: crate_name(&name),
                root: file,
                dir: root_dir.to_path_buf(),
                edition: "2024".to_owned(),
                version: "0.0.0".to_owned(),
                package: name,
                is_lib: false,
                features: Vec::new(),
            });
        }
    }

    let lib_of = |dir: &Path| -> Option<usize> {
        let wanted = dir.canonicalize().ok()?;
        crates.iter().position(|k| k.is_lib && k.dir.canonicalize().ok().as_ref() == Some(&wanted))
    };
    let list: Vec<Value> = crates
        .iter()
        .enumerate()
        .map(|(index, krate)| {
            let mut deps = Vec::new();
            if !krate.is_lib {
                if let Some(own) = lib_of(&krate.dir) {
                    deps.push(json!({"crate": own, "name": crates[own].name}));
                }
            }
            for (dir, found) in &links {
                if *dir != krate.dir {
                    continue;
                }
                for (name, target) in found {
                    if let Some(to) = lib_of(target).filter(|&to| to != index) {
                        deps.push(json!({"crate": to, "name": name}));
                    }
                }
            }
            let mut cfg: Vec<String> = TARGET_CFG.iter().map(|s| (*s).to_owned()).collect();
            cfg.extend(krate.features.iter().map(|f| format!("feature=\"{f}\"")));
            let env: Map<String, Value> = [
                ("CARGO_PKG_NAME", krate.package.clone()),
                ("CARGO_PKG_VERSION", krate.version.clone()),
                ("CARGO_CRATE_NAME", krate.name.clone()),
                ("CARGO_MANIFEST_DIR", krate.dir.display().to_string()),
            ]
            .into_iter()
            .map(|(k, v)| (k.to_owned(), Value::String(v)))
            .collect();
            json!({
                "display_name": krate.name,
                "root_module": krate.root,
                "edition": krate.edition,
                "deps": deps,
                "cfg": cfg,
                "env": env,
                "is_workspace_member": true,
            })
        })
        .collect();

    let mut project = json!({ "crates": list });
    let mut notes = vec!["Mode offline: tanpa cargo/rustc.".to_owned()];
    match library_src.and_then(|src| sysroot_project(src).map(|p| (src, p))) {
        Some((src, sysroot)) => {
            project["sysroot_src"] = json!(src);
            project["sysroot_project"] = sysroot;
        }
        None => notes.push("rust-src belum terpasang, jadi std tidak dianalisis.".to_owned()),
    }
    missing.sort();
    missing.dedup();
    if !missing.is_empty() {
        notes.push(format!("Dependensi eksternal tidak dianalisis: {}.", missing.join(", ")));
    }
    Ok(Generated { project, notes: notes.join(" ") })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn binary_depends_on_its_library() {
        let base = std::env::temp_dir().join(format!("dncode-rp-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();
        let root = project::create(&base, "demo-app", true).unwrap();
        fs::write(root.join("src/main.rs"), "fn main() {}").unwrap();
        let generated = generate(&root, None).unwrap();
        assert_eq!(generated.project["crates"][1]["deps"][0]["name"], "demo_app");
        fs::remove_dir_all(&base).unwrap();
    }
}
