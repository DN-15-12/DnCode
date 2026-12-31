//! Cargo project creation and manifest inspection (no cargo binary required).

use crate::error::{Error, Result};
use crate::fsops;
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use toml::Table;

pub struct Manifest {
    pub dir: PathBuf,
    pub table: Table,
}

pub fn validate_name(name: &str) -> Result<()> {
    const RESERVED: [&str; 8] = ["alloc", "core", "std", "proc_macro", "test", "self", "super", "crate"];
    let ok = name.len() <= 64
        && name.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        && !RESERVED.contains(&name);
    if ok {
        Ok(())
    } else {
        Err(Error::new("project.name", "nama harus diawali huruf; hanya huruf, angka, - dan _"))
    }
}

pub fn create(workspaces: &Path, name: &str, library: bool) -> Result<PathBuf> {
    validate_name(name)?;
    let root = workspaces.join(name);
    if root.exists() {
        return Err(Error::new("fs.exists", "proyek dengan nama ini sudah ada"));
    }
    fs::create_dir_all(root.join("src"))?;
    let manifest = format!(
        "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\n"
    );
    fsops::write_atomic(&root.join("Cargo.toml"), &manifest)?;
    fsops::write_atomic(&root.join(".gitignore"), "/target\n")?;
    let (file, body) = if library {
        ("src/lib.rs", "pub fn add(left: u64, right: u64) -> u64 {\n    left + right\n}\n")
    } else {
        ("src/main.rs", "fn main() {\n    println!(\"Hello, world!\");\n}\n")
    };
    fsops::write_atomic(&root.join(file), body)?;
    Ok(root)
}

pub fn load_manifest(dir: &Path) -> Result<Manifest> {
    let text = fsops::read_text(&dir.join("Cargo.toml"))?;
    let table = toml::from_str::<Table>(&text).map_err(|e| Error::new("project.manifest", e.to_string()))?;
    Ok(Manifest { dir: dir.to_path_buf(), table })
}

/// The root package (if any) followed by workspace members. Supports literal
/// paths and a trailing `/*`.
pub fn members(root: &Path) -> Result<Vec<Manifest>> {
    let top = load_manifest(root)?;
    let workspace = top.table.get("workspace").and_then(|w| w.as_table()).cloned();
    let mut found = Vec::new();
    if top.table.contains_key("package") {
        found.push(top);
    }
    let Some(workspace) = workspace else { return Ok(found) };
    let strings = |key: &str| -> Vec<String> {
        workspace
            .get(key)
            .and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect())
            .unwrap_or_default()
    };
    let excluded: Vec<PathBuf> = strings("exclude").iter().map(|p| root.join(p)).collect();
    let mut dirs: Vec<PathBuf> = Vec::new();
    for pattern in strings("members") {
        if let Some(prefix) = pattern.strip_suffix("/*") {
            if let Ok(entries) = fs::read_dir(root.join(prefix)) {
                let mut children: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
                children.sort();
                dirs.extend(children);
            }
        } else {
            dirs.push(root.join(pattern));
        }
    }
    for dir in dirs {
        let seen = found.iter().any(|m| m.dir == dir);
        if !seen && dir != root && !excluded.contains(&dir) && dir.join("Cargo.toml").is_file() {
            found.push(load_manifest(&dir)?);
        }
    }
    Ok(found)
}

pub fn package_name(manifest: &Manifest) -> String {
    manifest
        .table
        .get("package")
        .and_then(|p| p.get("name"))
        .and_then(|n| n.as_str())
        .unwrap_or("unnamed")
        .to_owned()
}

fn collect_dependencies(table: &Table, member: &str, out: &mut Vec<Value>) {
    for (kind, key) in [("normal", "dependencies"), ("dev", "dev-dependencies"), ("build", "build-dependencies")] {
        if let Some(deps) = table.get(key).and_then(|d| d.as_table()) {
            for (name, spec) in deps {
                let shown = spec.as_str().map(str::to_owned).unwrap_or_else(|| spec.to_string());
                out.push(json!({"name": name, "spec": shown, "kind": kind, "member": member}));
            }
        }
    }
}

pub fn info(root: &Path) -> Result<Value> {
    let top = load_manifest(root)?;
    let members = members(root)?;
    let mut dependencies = Vec::new();
    for member in &members {
        let name = package_name(member);
        collect_dependencies(&member.table, &name, &mut dependencies);
        if let Some(targets) = member.table.get("target").and_then(|t| t.as_table()) {
            for target in targets.values().filter_map(|t| t.as_table()) {
                collect_dependencies(target, &name, &mut dependencies);
            }
        }
    }
    let locked: Vec<Value> = fsops::read_text(&root.join("Cargo.lock"))
        .ok()
        .and_then(|t| toml::from_str::<Table>(&t).ok())
        .and_then(|t| t.get("package").and_then(|p| p.as_array()).cloned())
        .unwrap_or_default()
        .iter()
        .map(|p| {
            json!({
                "name": p.get("name").and_then(|v| v.as_str()),
                "version": p.get("version").and_then(|v| v.as_str()),
            })
        })
        .collect();
    let member_list: Vec<Value> =
        members.iter().map(|m| json!({"name": package_name(m), "path": m.dir})).collect();
    Ok(json!({
        "isWorkspace": top.table.contains_key("workspace"),
        "members": member_list,
        "dependencies": dependencies,
        "locked": locked,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_then_inspect() {
        let base = std::env::temp_dir().join(format!("dncode-project-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();
        let root = create(&base, "demo", false).unwrap();
        assert_eq!(info(&root).unwrap()["members"][0]["name"], "demo");
        assert!(create(&base, "std", false).is_err());
        fs::remove_dir_all(&base).unwrap();
    }
}
