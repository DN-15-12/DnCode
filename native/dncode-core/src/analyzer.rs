//! rust-analyzer lifecycle, document synchronisation and language features.

use crate::documents::Documents;
use crate::error::{Error, Result};
use crate::events::{lock, Events};
use crate::fsops;
use crate::lsp::client::{ClientHandler, LspClient};
use crate::lsp::uri;
use crate::paths::Paths;
use crate::rust_project;
use crate::store::Settings;
use crate::text::{self, Edit, Pos};
use crate::toolchain::Toolchain;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, Weak};
use std::thread;
use std::time::{Duration, Instant};

const QUICK: Duration = Duration::from_secs(15);
const MAX_COMPLETIONS: usize = 60;

#[derive(Default)]
struct State {
    client: Option<Arc<LspClient>>,
    root: Option<PathBuf>,
    settings: Settings,
    generation: u64,
    restarts: Vec<Instant>,
}

#[derive(Default)]
struct Completions {
    path: PathBuf,
    text: String,
    cursor: Pos,
    items: Vec<Value>,
}

pub struct Analyzer {
    paths: Arc<Paths>,
    events: Arc<Events>,
    docs: Arc<Documents>,
    lifecycle: Mutex<()>,
    sync: Mutex<()>,
    state: Mutex<State>,
    completion_slot: Mutex<Option<i64>>,
    completions: Mutex<Completions>,
    diagnostics: Mutex<BTreeMap<PathBuf, Value>>,
}

/// Server-to-client half of the protocol for one server instance.
struct Bridge {
    analyzer: Weak<Analyzer>,
    events: Arc<Events>,
    config: Value,
    generation: u64,
}

impl ClientHandler for Bridge {
    fn notification(&self, method: &str, params: Value) {
        match method {
            "textDocument/publishDiagnostics" => {
                if let Some(analyzer) = self.analyzer.upgrade() {
                    analyzer.publish(params);
                }
            }
            "experimental/serverStatus" => self.events.push(json!({
                "type": "lsp.health",
                "health": params["health"],
                "quiescent": params["quiescent"],
                "message": params["message"],
            })),
            "$/progress" => {
                let value = &params["value"];
                let parts: Vec<&str> =
                    ["title", "message"].iter().filter_map(|k| value[*k].as_str()).collect();
                self.events.push(json!({
                    "type": "lsp.progress",
                    "done": value["kind"] == "end",
                    "message": parts.join(": "),
                }));
            }
            "window/showMessage" => {
                self.events.push(json!({"type": "lsp.message", "message": params["message"]}))
            }
            _ => {}
        }
    }

    fn request(&self, method: &str, params: Value) -> std::result::Result<Value, (i64, String)> {
        match method {
            "workspace/configuration" => {
                let count = params["items"].as_array().map_or(0, Vec::len);
                Ok(Value::Array(vec![self.config.clone(); count]))
            }
            "client/registerCapability"
            | "client/unregisterCapability"
            | "window/workDoneProgress/create"
            | "window/showMessageRequest"
            | "workspace/diagnostic/refresh"
            | "workspace/semanticTokens/refresh"
            | "workspace/inlayHint/refresh"
            | "workspace/codeLens/refresh" => Ok(Value::Null),
            "workspace/applyEdit" => Ok(json!({"applied": false, "failureReason": "tidak didukung"})),
            _ => Err((-32601, format!("metode tidak didukung: {method}"))),
        }
    }

    fn log(&self, line: String) {
        self.events.push(json!({"type": "lsp.log", "message": line}));
    }

    fn exited(&self, detail: String) {
        if let Some(analyzer) = self.analyzer.upgrade() {
            analyzer.handle_exit(self.generation, detail);
        }
    }
}

fn is_rust(path: &Path) -> bool {
    path.extension().is_some_and(|e| e == "rs")
}

fn document_params(path: &Path) -> Value {
    json!({"textDocument": {"uri": uri::from_path(path)}})
}

fn position_params(path: &Path, pos: Pos) -> Value {
    json!({"textDocument": {"uri": uri::from_path(path)}, "position": pos})
}

fn parse_edit(value: &Value) -> Result<Edit> {
    let range = value
        .get("range")
        .or_else(|| value.get("replace"))
        .ok_or_else(|| Error::new("lsp.protocol", "edit tanpa range"))?;
    Ok(Edit {
        start: serde_json::from_value(range["start"].clone())?,
        end: serde_json::from_value(range["end"].clone())?,
        text: value["newText"].as_str().unwrap_or_default().to_owned(),
    })
}

fn parse_edits(value: &Value) -> Result<Vec<Edit>> {
    value.as_array().map_or_else(|| Ok(Vec::new()), |a| a.iter().map(parse_edit).collect())
}

fn markup(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Array(a) => a.iter().map(markup).collect::<Vec<_>>().join("\n\n"),
        Value::Object(o) => o.get("value").and_then(Value::as_str).unwrap_or_default().to_owned(),
        _ => String::new(),
    }
}

/// Case-insensitive subsequence match, as editors do for completion filtering.
fn matches_prefix(candidate: &str, prefix: &str) -> bool {
    let mut chars = candidate.chars().map(|c| c.to_ascii_lowercase());
    prefix.chars().all(|p| chars.any(|c| c == p.to_ascii_lowercase()))
}

/// rust-analyzer expects the client to filter and sort completion results.
fn rank(items: Vec<Value>, prefix: &str) -> Vec<Value> {
    let lower = prefix.to_lowercase();
    let mut keyed: Vec<((bool, String), Value)> = items
        .into_iter()
        .filter_map(|item| {
            let label = item["label"].as_str()?;
            let filter = item["filterText"].as_str().unwrap_or(label);
            if !matches_prefix(filter, prefix) {
                return None;
            }
            let sort = item["sortText"].as_str().unwrap_or(label).to_owned();
            let key = (!filter.to_lowercase().starts_with(&lower), sort);
            Some((key, item))
        })
        .collect();
    keyed.sort_by(|a, b| a.0.cmp(&b.0));
    keyed.into_iter().take(MAX_COMPLETIONS).map(|(_, item)| item).collect()
}

fn identifier_start(text: &str, offset: usize) -> usize {
    text[..offset]
        .char_indices()
        .rev()
        .take_while(|(_, c)| c.is_alphanumeric() || *c == '_')
        .last()
        .map_or(offset, |(i, _)| i)
}

impl Analyzer {
    pub fn new(paths: Arc<Paths>, events: Arc<Events>, docs: Arc<Documents>) -> Arc<Self> {
        Arc::new(Self {
            paths,
            events,
            docs,
            lifecycle: Mutex::new(()),
            sync: Mutex::new(()),
            state: Mutex::default(),
            completion_slot: Mutex::new(None),
            completions: Mutex::default(),
            diagnostics: Mutex::default(),
        })
    }

    fn status(&self, state: &str, message: &str, mode: &str) {
        self.events.push(json!({"type": "lsp.status", "state": state, "message": message, "mode": mode}));
    }

    fn current(&self) -> Option<Arc<LspClient>> {
        lock(&self.state).client.clone()
    }

    fn client(&self) -> Result<Arc<LspClient>> {
        self.current().ok_or_else(|| Error::new("lsp.stopped", "rust-analyzer belum berjalan"))
    }

    /// Workspace of the running (or last requested) server.
    pub fn root(&self) -> Option<PathBuf> {
        lock(&self.state).root.clone()
    }

    pub fn start(self: &Arc<Self>, root: PathBuf, settings: Settings) -> Result<Value> {
        lock(&self.state).restarts.clear();
        self.launch(root, settings)
    }

    fn launch(self: &Arc<Self>, root: PathBuf, settings: Settings) -> Result<Value> {
        let _serial = lock(&self.lifecycle);
        self.stop_locked();
        let generation = {
            let mut state = lock(&self.state);
            state.generation += 1;
            state.root = Some(root.clone());
            state.settings = settings.clone();
            state.generation
        };
        lock(&self.diagnostics).clear();
        self.status("starting", "Memulai rust-analyzer", "");
        match self.connect(&root, &settings, generation) {
            Ok((client, mode, notes)) => {
                {
                    // Publish and replay documents atomically with respect to edits.
                    let _sync = lock(&self.sync);
                    lock(&self.state).client = Some(Arc::clone(&client));
                    for (path, doc) in self.docs.snapshot() {
                        send_open(&client, &path, doc.version, &doc.text);
                    }
                }
                self.status("running", &notes, mode);
                Ok(json!({"mode": mode, "notes": notes}))
            }
            Err(e) => {
                self.status("failed", &e.message, "");
                Err(e)
            }
        }
    }

    fn connect(
        self: &Arc<Self>,
        root: &Path,
        settings: &Settings,
        generation: u64,
    ) -> Result<(Arc<LspClient>, &'static str, String)> {
        let binary = self.paths.analyzer_binary();
        if !binary.is_file() {
            return Err(Error::new(
                "analyzer.missing",
                "librust_analyzer.so tidak ada di APK ini. Bangun APK lewat workflow build-apk.",
            ));
        }
        let toolchain = Toolchain::new(&self.paths);
        let use_cargo = toolchain.has("cargo") && toolchain.has("rustc") && root.join("Cargo.toml").is_file();
        let (linked, notes, mode) = if use_cargo {
            (json!(root.join("Cargo.toml")), "Memakai cargo dan rustc terpasang".to_owned(), "cargo")
        } else {
            let generated = rust_project::generate(root, toolchain.library_src().as_deref())?;
            (generated.project, generated.notes, "offline")
        };
        let proc_macros = use_cargo && toolchain.root().join("libexec/rust-analyzer-proc-macro-srv").is_file();
        let config = json!({
            "linkedProjects": [linked],
            "checkOnSave": use_cargo && settings.check_on_save,
            "check": {"command": settings.check_command},
            "cargo": {
                "buildScripts": {"enable": use_cargo},
                "sysroot": if use_cargo { json!(toolchain.root()) } else { Value::Null },
                "sysrootSrc": toolchain.library_src(),
            },
            "procMacro": {"enable": proc_macros},
            "files": {"watcher": "server"},
            "cachePriming": {"enable": !settings.memory_saver},
            "numThreads": if settings.memory_saver { json!(2) } else { Value::Null },
            "lru": {"capacity": if settings.memory_saver { json!(64) } else { Value::Null }},
        });
        let root_uri = uri::from_path(root);
        let name = root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let params = json!({
            "processId": std::process::id(),
            "clientInfo": {"name": "DnCode", "version": env!("CARGO_PKG_VERSION")},
            "rootUri": root_uri,
            "workspaceFolders": [{"uri": root_uri, "name": name}],
            "initializationOptions": config,
            "capabilities": {
                "general": {"positionEncodings": ["utf-16"]},
                "window": {"workDoneProgress": true},
                "workspace": {"configuration": true, "workspaceEdit": {"documentChanges": true}},
                "textDocument": {
                    "synchronization": {"didSave": true},
                    "completion": {"completionItem": {
                        "snippetSupport": false,
                        "resolveSupport": {"properties": ["additionalTextEdits"]},
                    }},
                    "hover": {"contentFormat": ["plaintext"]},
                    "definition": {},
                    "references": {},
                    "rename": {},
                    "formatting": {},
                    "publishDiagnostics": {},
                },
                "experimental": {"serverStatusNotification": true},
            },
        });
        let mut command = Command::new(&binary);
        command.current_dir(root).envs(toolchain.env(&self.paths, settings.memory_saver));
        let bridge = Arc::new(Bridge {
            analyzer: Arc::downgrade(self),
            events: Arc::clone(&self.events),
            config,
            generation,
        });
        let client = LspClient::spawn(command, bridge)?;
        let handshake = client
            .request("initialize", params, Duration::from_secs(120))
            .and_then(|_| client.notify("initialized", json!({})));
        if let Err(e) = handshake {
            client.shutdown();
            return Err(e);
        }
        Ok((client, mode, notes))
    }

    /// Restarts a crashed server, at most three times in two minutes.
    fn handle_exit(self: &Arc<Self>, generation: u64, detail: String) {
        let plan: Option<(PathBuf, Settings)> = {
            let mut state = lock(&self.state);
            if state.generation != generation || state.client.is_none() {
                return;
            }
            state.client = None;
            let now = Instant::now();
            state.restarts.retain(|t| now.duration_since(*t) < Duration::from_secs(120));
            let allowed = state.restarts.len() < 3;
            if allowed {
                state.restarts.push(now);
            }
            let settings = state.settings.clone();
            let root = state.root.clone().filter(|_| allowed);
            root.map(|root| (root, settings))
        };
        let Some((root, settings)) = plan else {
            self.status("failed", "rust-analyzer berhenti berulang kali. Mungkin memori tidak cukup.", "");
            return;
        };
        self.status("restarting", &format!("rust-analyzer berhenti ({detail}), memulai ulang"), "");
        let analyzer = Arc::clone(self);
        thread::spawn(move || {
            thread::sleep(Duration::from_secs(2));
            // Bind first: the guard must be released before `launch` locks again.
            let current = lock(&analyzer.state).generation;
            if current == generation {
                let _ = analyzer.launch(root, settings);
            }
        });
    }

    fn stop_locked(&self) {
        let client = {
            let mut state = lock(&self.state);
            state.generation += 1;
            state.client.take()
        };
        if let Some(client) = client {
            client.shutdown();
        }
    }

    pub fn stop(&self) {
        let _serial = lock(&self.lifecycle);
        self.stop_locked();
        self.status("stopped", "rust-analyzer dihentikan", "");
    }

    fn publish(&self, params: Value) {
        let Some(path) = params["uri"].as_str().and_then(uri::to_path) else { return };
        let items: Vec<Value> = params["diagnostics"]
            .as_array()
            .map(|list| {
                list.iter()
                    .map(|d| {
                        json!({
                            "startLine": d["range"]["start"]["line"],
                            "startCol": d["range"]["start"]["character"],
                            "endLine": d["range"]["end"]["line"],
                            "endCol": d["range"]["end"]["character"],
                            "severity": d["severity"].as_u64().unwrap_or(1),
                            "message": d["message"],
                            "source": d["source"],
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        let items = Value::Array(items);
        lock(&self.diagnostics).insert(path.clone(), items.clone());
        self.events.push(json!({"type": "lsp.diagnostics", "path": path, "items": items}));
    }

    pub fn diagnostics(&self) -> Value {
        let map = lock(&self.diagnostics);
        Value::Array(map.iter().map(|(p, items)| json!({"path": p, "items": items})).collect())
    }

    // ----- document synchronisation -----

    pub fn did_open(&self, path: &Path, version: i32, text: &str) {
        let _sync = lock(&self.sync);
        if let Some(client) = self.current() {
            send_open(&client, path, version, text);
        }
    }

    /// Records an editor change and forwards it with a full-document `didChange`.
    pub fn change(&self, path: &Path, text: &str, revision: Option<u64>) -> Result<()> {
        let _sync = lock(&self.sync);
        if let Some(version) = self.docs.update(path, text, revision)? {
            self.send_change(path, version, text);
        }
        Ok(())
    }

    fn replace(&self, path: &Path, expected: &str, next: &str) -> Result<()> {
        let _sync = lock(&self.sync);
        if let Some(version) = self.docs.replace(path, expected, next)? {
            self.send_change(path, version, next);
        }
        Ok(())
    }

    fn send_change(&self, path: &Path, version: i32, text: &str) {
        if let Some(client) = self.current().filter(|_| is_rust(path)) {
            let params = json!({
                "textDocument": {"uri": uri::from_path(path), "version": version},
                "contentChanges": [{"text": text}],
            });
            let _ = client.notify("textDocument/didChange", params);
        }
    }

    pub fn did_save(&self, path: &Path) {
        if let Some(client) = self.current().filter(|_| is_rust(path)) {
            let _ = client.notify("textDocument/didSave", document_params(path));
        }
    }

    pub fn did_close(&self, path: &Path) {
        if let Some(client) = self.current().filter(|_| is_rust(path)) {
            let _ = client.notify("textDocument/didClose", document_params(path));
        }
    }

    // ----- language features -----

    pub fn completion(&self, path: &Path, content: &str, pos: Pos) -> Result<Value> {
        let response = self.client()?.request_tracked(
            "textDocument/completion",
            position_params(path, pos),
            Duration::from_secs(10),
            Some(&self.completion_slot),
        )?;
        let list = match response {
            Value::Object(mut object) => object.remove("items").unwrap_or(Value::Null),
            other => other,
        };
        let items = match list {
            Value::Array(items) => items,
            _ => Vec::new(),
        };
        let offset = text::offset_of(content, pos);
        let ranked = rank(items, &content[identifier_start(content, offset)..offset]);
        let shown: Vec<Value> = ranked
            .iter()
            .enumerate()
            .map(|(i, item)| json!({"index": i, "label": item["label"], "detail": item["detail"]}))
            .collect();
        *lock(&self.completions) = Completions {
            path: path.to_path_buf(),
            text: content.to_owned(),
            cursor: pos,
            items: ranked,
        };
        Ok(Value::Array(shown))
    }

    pub fn apply_completion(&self, path: &Path, content: &str, index: usize) -> Result<Value> {
        let stale = || Error::new("completion.stale", "teks sudah berubah, minta saran lagi");
        let (item, cursor) = {
            let cache = lock(&self.completions);
            if cache.path != path || cache.text != content {
                return Err(stale());
            }
            let item = cache.items.get(index).cloned().ok_or_else(stale)?;
            let cursor = cache.cursor;
            (item, cursor)
        };
        // Resolving adds auto-import edits; fall back to the unresolved item.
        let item = match self.client()?.request("completionItem/resolve", item.clone(), QUICK) {
            Ok(resolved) if resolved.is_object() => resolved,
            _ => item,
        };
        let main = match item.get("textEdit") {
            Some(edit) => parse_edit(edit)?,
            None => {
                let offset = text::offset_of(content, cursor);
                Edit {
                    start: text::position_of(content, identifier_start(content, offset)),
                    end: cursor,
                    text: item["insertText"].as_str().or(item["label"].as_str()).unwrap_or_default().to_owned(),
                }
            }
        };
        let extra = parse_edits(&item["additionalTextEdits"])?;
        let main_start = text::offset_of(content, main.start);
        let mut shift: isize = 0;
        for edit in &extra {
            let (start, end) = (text::offset_of(content, edit.start), text::offset_of(content, edit.end));
            if end <= main_start {
                shift += edit.text.len() as isize - (end - start) as isize;
            }
        }
        let caret = (main_start as isize + shift) as usize + main.text.len();
        let mut edits = extra;
        edits.push(main);
        let updated = text::apply_edits(content, &edits)?;
        let position = text::position_of(&updated, caret);
        self.replace(path, content, &updated)?;
        Ok(json!({"content": updated, "cursor": position}))
    }

    pub fn hover(&self, path: &Path, pos: Pos) -> Result<Value> {
        let response = self.client()?.request("textDocument/hover", position_params(path, pos), QUICK)?;
        Ok(json!({"text": markup(&response["contents"])}))
    }

    fn locations(&self, response: Value) -> Value {
        let list = match response {
            Value::Array(a) => a,
            Value::Object(o) => vec![Value::Object(o)],
            _ => Vec::new(),
        };
        let found: Vec<Value> = list
            .iter()
            .filter_map(|location| {
                let target = location["uri"].as_str().or(location["targetUri"].as_str())?;
                let path = uri::to_path(target)?;
                let range = location.get("range").or_else(|| location.get("targetSelectionRange"))?;
                let line = range["start"]["line"].as_u64()? as usize;
                let source = self
                    .docs
                    .get(&path)
                    .map(|d| d.text)
                    .or_else(|| fsops::read_text(&path).ok())
                    .unwrap_or_default();
                let preview = source.lines().nth(line).unwrap_or_default().trim().to_owned();
                Some(json!({
                    "path": path,
                    "line": line,
                    "character": range["start"]["character"],
                    "preview": preview,
                }))
            })
            .collect();
        Value::Array(found)
    }

    pub fn definition(&self, path: &Path, pos: Pos) -> Result<Value> {
        let response = self.client()?.request("textDocument/definition", position_params(path, pos), QUICK)?;
        Ok(self.locations(response))
    }

    pub fn references(&self, path: &Path, pos: Pos) -> Result<Value> {
        let mut params = position_params(path, pos);
        params["context"] = json!({"includeDeclaration": true});
        let response = self.client()?.request("textDocument/references", params, QUICK)?;
        Ok(self.locations(response))
    }

    /// Computes every new file before writing any, so a bad edit changes nothing.
    pub fn rename(&self, path: &Path, pos: Pos, new_name: &str) -> Result<Value> {
        let mut params = position_params(path, pos);
        params["newName"] = json!(new_name);
        let response = self.client()?.request("textDocument/rename", params, QUICK)?;
        if response.is_null() {
            return Err(Error::new("rename.none", "tidak ada yang bisa diganti di posisi ini"));
        }
        let mut per_file: BTreeMap<PathBuf, Vec<Edit>> = BTreeMap::new();
        if let Some(changes) = response["changes"].as_object() {
            for (target, edits) in changes {
                if let Some(file) = uri::to_path(target) {
                    per_file.entry(file).or_default().extend(parse_edits(edits)?);
                }
            }
        }
        if let Some(changes) = response["documentChanges"].as_array() {
            for change in changes {
                if change.get("kind").is_some() {
                    return Err(Error::new("rename.files", "rename yang memindahkan file belum didukung"));
                }
                if let Some(file) = change["textDocument"]["uri"].as_str().and_then(uri::to_path) {
                    per_file.entry(file).or_default().extend(parse_edits(&change["edits"])?);
                }
            }
        }
        let workspaces = self.paths.workspaces();
        let mut planned = Vec::new();
        for (file, edits) in per_file {
            if !file.starts_with(&workspaces) {
                return Err(Error::new("rename.outside", "rename menyentuh file di luar proyek"));
            }
            let open = self.docs.get(&file);
            let current = match &open {
                Some(doc) => doc.text.clone(),
                None => fsops::read_text(&file)?,
            };
            let updated = text::apply_edits(&current, &edits)?;
            planned.push((file, current, updated, open.is_some()));
        }
        let mut changed = Vec::new();
        for (file, current, updated, open) in planned {
            if open {
                self.replace(&file, &current, &updated)?;
            } else {
                fsops::write_atomic(&file, &updated)?;
            }
            changed.push(json!({"path": file, "content": updated, "open": open}));
        }
        Ok(Value::Array(changed))
    }

    pub fn format(&self, path: &Path, content: &str) -> Result<Value> {
        let mut params = document_params(path);
        params["options"] = json!({"tabSize": 4, "insertSpaces": true});
        let response = self.client()?.request("textDocument/formatting", params, Duration::from_secs(30))?;
        let updated = text::apply_edits(content, &parse_edits(&response)?)?;
        self.replace(path, content, &updated)?;
        Ok(json!({"content": updated}))
    }
}

fn send_open(client: &LspClient, path: &Path, version: i32, text: &str) {
    if is_rust(path) {
        let params = json!({"textDocument": {
            "uri": uri::from_path(path),
            "languageId": "rust",
            "version": version,
            "text": text,
        }});
        let _ = client.notify("textDocument/didOpen", params);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn completion_ranking_filters_and_prefers_prefix() {
        let items = vec![json!({"label": "a_push"}), json!({"label": "push"}), json!({"label": "len"})];
        let labels: Vec<_> = rank(items, "pu").into_iter().map(|i| i["label"].clone()).collect();
        assert_eq!(labels, vec![json!("push"), json!("a_push")]);
    }
}
