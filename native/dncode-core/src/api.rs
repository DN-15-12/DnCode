//! JSON request/response API consumed by the Android UI.

use crate::analyzer::Analyzer;
use crate::documents::Documents;
use crate::error::{Error, Result};
use crate::events::Events;
use crate::fsops;
use crate::paths::Paths;
use crate::process::Jobs;
use crate::project;
use crate::store::{Settings, Store};
use crate::text::{self, Pos};
use crate::toolchain::{self, Toolchain};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

pub struct Core {
    paths: Arc<Paths>,
    events: Arc<Events>,
    docs: Arc<Documents>,
    analyzer: Arc<Analyzer>,
    jobs: Arc<Jobs>,
    store: Store,
}

fn string<'a>(params: &'a Value, key: &str) -> Result<&'a str> {
    params[key].as_str().ok_or_else(|| Error::new("api.param", format!("parameter '{key}' wajib diisi")))
}

fn number(params: &Value, key: &str) -> Result<u64> {
    params[key].as_u64().ok_or_else(|| Error::new("api.param", format!("parameter '{key}' wajib angka")))
}

fn flag(params: &Value, key: &str) -> bool {
    params[key].as_bool().unwrap_or(false)
}

fn cursor(params: &Value) -> Result<Pos> {
    Ok(Pos { line: number(params, "line")? as u32, character: number(params, "character")? as u32 })
}

impl Core {
    pub fn new(config: &str) -> Result<Self> {
        let config: Value = serde_json::from_str(config)?;
        let paths = Arc::new(Paths {
            files: PathBuf::from(string(&config, "filesDir")?),
            cache: PathBuf::from(string(&config, "cacheDir")?),
            native_libs: PathBuf::from(string(&config, "nativeLibDir")?),
        });
        for dir in [paths.workspaces(), paths.toolchain(), paths.cargo_home(), paths.home(), paths.tmp()] {
            fs::create_dir_all(dir)?;
        }
        let events = Arc::new(Events::default());
        let docs = Arc::new(Documents::default());
        let analyzer = Analyzer::new(Arc::clone(&paths), Arc::clone(&events), Arc::clone(&docs));
        let jobs = Arc::new(Jobs::new(Arc::clone(&events)));
        let store = Store::load(paths.files.join("dncode-state.json"));
        Ok(Self { paths, events, docs, analyzer, jobs, store })
    }

    pub fn next_event(&self, timeout: Duration) -> Option<String> {
        self.events.pop(timeout).map(|e| e.to_string())
    }

    /// Request: `{"method": "...", "params": {...}}`.
    pub fn call(&self, request: &str) -> String {
        let outcome = serde_json::from_str::<Value>(request).map_err(Error::from).and_then(|request| {
            let method = string(&request, "method")?;
            self.dispatch(method, &request["params"])
        });
        let response = match outcome {
            Ok(data) => json!({"ok": true, "data": data}),
            Err(e) => json!({"ok": false, "error": {"code": e.code, "message": e.message}}),
        };
        response.to_string()
    }

    /// A path inside the workspaces directory (may be modified).
    fn owned(&self, params: &Value, key: &str) -> Result<PathBuf> {
        fsops::confine(&self.paths.workspaces(), string(params, key)?)
    }

    /// Workspaces, plus sources opened read-only by "go to definition".
    fn readable(&self, params: &Value, key: &str) -> Result<(PathBuf, bool)> {
        let raw = string(params, key)?;
        if let Ok(path) = fsops::confine(&self.paths.workspaces(), raw) {
            return Ok((path, false));
        }
        for root in [self.paths.toolchain(), self.paths.cargo_home()] {
            if let Ok(path) = fsops::confine(&root, raw) {
                return Ok((path, true));
            }
        }
        Err(Error::new("fs.outside", "path berada di luar area aplikasi"))
    }

    /// Records the editor's text before a request that depends on it.
    fn synced<'a>(&self, params: &'a Value) -> Result<(PathBuf, &'a str)> {
        let path = self.owned(params, "path")?;
        let content = string(params, "content")?;
        self.analyzer.change(&path, content, params["revision"].as_u64())?;
        Ok((path, content))
    }

    fn forget_documents(&self, root: &Path) {
        for path in self.docs.under(root) {
            self.docs.close(&path);
            self.analyzer.did_close(&path);
        }
    }

    fn dispatch(&self, method: &str, p: &Value) -> Result<Value> {
        match method {
            "app.status" => {
                let analyzer = self.paths.analyzer_binary();
                let version = analyzer.is_file().then(|| {
                    match Command::new(&analyzer).arg("--version").output() {
                        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).trim().to_owned(),
                        Ok(o) => format!("gagal: {}", o.status),
                        Err(e) => format!("tidak bisa dijalankan: {e}"),
                    }
                });
                Ok(json!({
                    "analyzer": {"installed": analyzer.is_file(), "path": analyzer, "version": version},
                    "toolchain": Toolchain::new(&self.paths).status(&self.paths),
                    "workspaces": self.paths.workspaces(),
                    "storage": {
                        "workspaces": fsops::dir_size(&self.paths.workspaces()),
                        "toolchain": fsops::dir_size(&self.paths.toolchain()),
                        "cargo": fsops::dir_size(&self.paths.cargo_home()),
                    },
                }))
            }
            "settings.get" => Ok(serde_json::to_value(self.store.settings())?),
            "settings.set" => {
                let settings: Settings = serde_json::from_value(p.clone())?;
                self.store.set_settings(settings)?;
                Ok(Value::Null)
            }

            "project.recent" => Ok(serde_json::to_value(self.store.recents())?),
            "project.create" => {
                let root = project::create(&self.paths.workspaces(), string(p, "name")?, flag(p, "library"))?;
                self.store.touch(&root)?;
                Ok(json!({"path": root}))
            }
            "project.open" => {
                let root = self.owned(p, "path")?;
                if !root.is_dir() {
                    return Err(Error::new("project.invalid", "folder proyek tidak ditemukan"));
                }
                self.store.touch(&root)?;
                // A broken manifest is reported but must not block editing it.
                let info = if root.join("Cargo.toml").is_file() {
                    match project::info(&root) {
                        Ok(info) => info,
                        Err(e) => json!({"error": e.message}),
                    }
                } else {
                    Value::Null
                };
                Ok(json!({"path": root, "cargo": info}))
            }
            "project.info" => project::info(&self.owned(p, "path")?),
            "project.delete" => {
                let root = self.owned(p, "path")?;
                if root == self.paths.workspaces() {
                    return Err(Error::new("fs.outside", "tidak boleh menghapus seluruh workspace"));
                }
                if self.analyzer.root().as_deref() == Some(root.as_path()) {
                    self.analyzer.stop();
                }
                self.forget_documents(&root);
                fsops::delete(&root)?;
                self.store.forget(&root)?;
                Ok(Value::Null)
            }

            "fs.list" => fsops::list(&self.readable(p, "path")?.0),
            "fs.createFile" => {
                fsops::create_file(&self.owned(p, "path")?)?;
                Ok(Value::Null)
            }
            "fs.createDir" => {
                fs::create_dir(self.owned(p, "path")?)?;
                Ok(Value::Null)
            }
            "fs.rename" => {
                let from = self.owned(p, "from")?;
                let to = self.owned(p, "to")?;
                fsops::rename(&from, &to)?;
                self.forget_documents(&from);
                Ok(Value::Null)
            }
            "fs.delete" => {
                let path = self.owned(p, "path")?;
                if path == self.paths.workspaces() {
                    return Err(Error::new("fs.outside", "tidak boleh menghapus seluruh workspace"));
                }
                self.forget_documents(&path);
                fsops::delete(&path)?;
                Ok(Value::Null)
            }

            "doc.open" => {
                let (path, read_only) = self.readable(p, "path")?;
                let (doc, new) = self.docs.open(&path, fsops::read_text(&path)?);
                if new {
                    self.analyzer.did_open(&path, doc.version, &doc.text);
                }
                Ok(json!({
                    "path": path,
                    "content": doc.text,
                    "readOnly": read_only,
                    "dirty": doc.text != doc.saved,
                }))
            }
            "doc.change" => {
                let (path, _) = self.synced(p)?;
                Ok(json!({"dirty": self.docs.is_dirty(&path)}))
            }
            "doc.save" => {
                let (path, content) = self.synced(p)?;
                fsops::write_atomic(&path, content)?;
                self.docs.mark_saved(&path, content);
                self.analyzer.did_save(&path);
                Ok(Value::Null)
            }
            "doc.saveAs" => {
                let path = self.owned(p, "path")?;
                if path.exists() {
                    return Err(Error::new("fs.exists", "file tujuan sudah ada"));
                }
                fsops::write_atomic(&path, string(p, "content")?)?;
                Ok(json!({"path": path}))
            }
            "doc.close" => {
                let (path, _) = self.readable(p, "path")?;
                if self.docs.close(&path) {
                    self.analyzer.did_close(&path);
                }
                Ok(Value::Null)
            }
            // Picks up changes made by cargo (fmt, fix) in documents without edits.
            "doc.refresh" => {
                let mut changed = Vec::new();
                for (path, doc) in self.docs.snapshot() {
                    if doc.text != doc.saved {
                        continue;
                    }
                    let Ok(disk) = fsops::read_text(&path) else { continue };
                    if disk != doc.text {
                        // Skip quietly if the user started typing in the meantime.
                        if self.analyzer.change(&path, &disk, Some(doc.revision)).is_err() {
                            continue;
                        }
                        self.docs.mark_saved(&path, &disk);
                        changed.push(json!({"path": path, "content": disk}));
                    }
                }
                Ok(Value::Array(changed))
            }

            "search.find" => {
                let re = text::matcher(string(p, "query")?, flag(p, "regex"), flag(p, "caseSensitive"))?;
                let matches: Vec<Value> = text::find_all(string(p, "content")?, &re, 2_000)
                    .into_iter()
                    .map(|(start, end)| json!({"start": start, "end": end}))
                    .collect();
                Ok(Value::Array(matches))
            }
            "search.replaceAll" => {
                let is_regex = flag(p, "regex");
                let re = text::matcher(string(p, "query")?, is_regex, flag(p, "caseSensitive"))?;
                let (content, count) =
                    text::replace_all(string(p, "content")?, &re, string(p, "replacement")?, is_regex);
                Ok(json!({"content": content, "count": count}))
            }

            "lsp.start" => self.analyzer.start(self.owned(p, "path")?, self.store.settings()),
            "lsp.stop" => {
                let other = p["path"].as_str().is_some_and(|path| self.analyzer.root() != Some(PathBuf::from(path)));
                if !other {
                    self.analyzer.stop();
                }
                Ok(Value::Null)
            }
            "lsp.diagnostics" => Ok(self.analyzer.diagnostics()),
            "lsp.completion" => {
                let (path, content) = self.synced(p)?;
                self.analyzer.completion(&path, content, cursor(p)?)
            }
            "lsp.applyCompletion" => {
                let (path, content) = self.synced(p)?;
                self.analyzer.apply_completion(&path, content, number(p, "index")? as usize)
            }
            "lsp.hover" => {
                let (path, _) = self.synced(p)?;
                self.analyzer.hover(&path, cursor(p)?)
            }
            "lsp.definition" => {
                let (path, _) = self.synced(p)?;
                self.analyzer.definition(&path, cursor(p)?)
            }
            "lsp.references" => {
                let (path, _) = self.synced(p)?;
                self.analyzer.references(&path, cursor(p)?)
            }
            "lsp.rename" => {
                let (path, _) = self.synced(p)?;
                self.analyzer.rename(&path, cursor(p)?, string(p, "newName")?)
            }
            "lsp.format" => {
                let (path, content) = self.synced(p)?;
                self.analyzer.format(&path, content)
            }

            "cargo.run" => {
                let root = self.owned(p, "path")?;
                let toolchain = Toolchain::new(&self.paths);
                if !toolchain.has("cargo") || !toolchain.has("rustc") {
                    return Err(Error::new(
                        "toolchain.missing",
                        "cargo/rustc belum terpasang. Pasang toolchain di Pengaturan.",
                    ));
                }
                if !root.join("Cargo.toml").is_file() {
                    return Err(Error::new("project.invalid", "folder ini tidak punya Cargo.toml"));
                }
                if self.jobs.busy() {
                    return Err(Error::new("process.busy", "masih ada perintah cargo yang berjalan"));
                }
                toolchain.ensure_linker_executable()?;
                let args: Vec<&str> =
                    p["args"].as_array().map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
                let mut command = Command::new(toolchain.bin("cargo"));
                command
                    .args(&args)
                    .current_dir(&root)
                    .envs(toolchain.env(&self.paths, self.store.settings().memory_saver));
                Ok(json!({"jobId": self.jobs.spawn(command)?}))
            }
            "cargo.kill" => {
                self.jobs.kill(number(p, "jobId")?);
                Ok(Value::Null)
            }

            "toolchain.status" => Ok(Toolchain::new(&self.paths).status(&self.paths)),
            "toolchain.parseManifest" => toolchain::parse_channel_manifest(string(p, "manifest")?),
            "toolchain.install" => {
                if self.jobs.busy() {
                    return Err(Error::new("process.busy", "hentikan cargo sebelum memasang komponen"));
                }
                // Only archives that the app itself placed in its cache are accepted.
                let archive = fsops::confine(&self.paths.cache, string(p, "archive")?)?;
                toolchain::install(
                    &self.paths,
                    &self.events,
                    &archive,
                    string(p, "layout")?,
                    string(p, "name")?,
                    p["version"].as_str().unwrap_or("tidak diketahui"),
                    p["sha256"].as_str(),
                )
            }
            "toolchain.remove" => {
                if self.jobs.busy() {
                    return Err(Error::new("process.busy", "hentikan cargo sebelum menghapus toolchain"));
                }
                self.analyzer.stop();
                Toolchain::new(&self.paths).remove()?;
                Ok(Value::Null)
            }

            _ => Err(Error::new("api.unknown", format!("metode tidak dikenal: {method}"))),
        }
    }
}
