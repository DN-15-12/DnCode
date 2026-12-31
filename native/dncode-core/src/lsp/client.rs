//! JSON-RPC client over a child process' stdio.

use super::framing;
use crate::error::{Error, Result};
use crate::events::lock;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

type Pending = Arc<Mutex<HashMap<i64, Sender<Result<Value>>>>>;
type Writer = Arc<Mutex<Option<ChildStdin>>>;

pub trait ClientHandler: Send + Sync + 'static {
    fn notification(&self, method: &str, params: Value);
    fn request(&self, method: &str, params: Value) -> std::result::Result<Value, (i64, String)>;
    fn log(&self, line: String);
    fn exited(&self, detail: String);
}

pub struct LspClient {
    writer: Writer,
    pending: Pending,
    next_id: AtomicI64,
    child: Arc<Mutex<Child>>,
    alive: Arc<AtomicBool>,
}

fn send(writer: &Writer, message: &Value) -> Result<()> {
    let body = serde_json::to_vec(message)?;
    let mut guard = lock(writer);
    let stdin = guard.as_mut().ok_or_else(|| Error::new("lsp.exited", "input server sudah ditutup"))?;
    framing::write_message(stdin, &body)?;
    Ok(())
}

fn wait_for_exit(child: &Mutex<Child>, limit: Duration) -> String {
    let deadline = Instant::now() + limit;
    loop {
        let state = lock(child).try_wait();
        match state {
            Ok(Some(status)) => return status.to_string(),
            Ok(None) => {}
            Err(e) => return e.to_string(),
        }
        if Instant::now() >= deadline {
            let mut child = lock(child);
            let _ = child.kill();
            let _ = child.wait();
            return "dihentikan paksa".to_owned();
        }
        thread::sleep(Duration::from_millis(50));
    }
}

impl LspClient {
    pub fn spawn(mut command: Command, handler: Arc<dyn ClientHandler>) -> Result<Arc<Self>> {
        command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = command.spawn().map_err(|e| Error::new("lsp.spawn", e.to_string()))?;
        let stdin = child.stdin.take();
        let stdout = child.stdout.take().ok_or_else(|| Error::new("lsp.spawn", "tanpa stdout"))?;
        let stderr = child.stderr.take().ok_or_else(|| Error::new("lsp.spawn", "tanpa stderr"))?;
        let client = Arc::new(Self {
            writer: Arc::new(Mutex::new(stdin)),
            pending: Arc::default(),
            next_id: AtomicI64::new(1),
            child: Arc::new(Mutex::new(child)),
            alive: Arc::new(AtomicBool::new(true)),
        });

        // stderr must be drained or the server can block on a full pipe.
        let log_handler = Arc::clone(&handler);
        thread::spawn(move || {
            for line in BufReader::new(stderr).lines() {
                match line {
                    Ok(line) => log_handler.log(line),
                    Err(_) => break,
                }
            }
        });

        let writer = Arc::clone(&client.writer);
        let pending = Arc::clone(&client.pending);
        let child = Arc::clone(&client.child);
        let alive = Arc::clone(&client.alive);
        thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            while let Ok(Some(body)) = framing::read_message(&mut reader) {
                let Ok(mut msg) = serde_json::from_slice::<Value>(&body) else { continue };
                let id = msg.get("id").cloned();
                let method = msg.get("method").and_then(Value::as_str).map(str::to_owned);
                match (method, id) {
                    (Some(method), Some(id)) => {
                        let reply = match handler.request(&method, msg["params"].take()) {
                            Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
                            Err((code, message)) => {
                                json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
                            }
                        };
                        let _ = send(&writer, &reply);
                    }
                    (Some(method), None) => handler.notification(&method, msg["params"].take()),
                    (None, Some(id)) => {
                        let Some(id) = id.as_i64() else { continue };
                        let Some(sender) = lock(&pending).remove(&id) else { continue };
                        let error = msg
                            .get("error")
                            .map(|e| e["message"].as_str().unwrap_or("permintaan gagal").to_owned());
                        let outcome = match error {
                            Some(message) => Err(Error::new("lsp.error", message)),
                            None => Ok(msg["result"].take()),
                        };
                        let _ = sender.send(outcome);
                    }
                    (None, None) => {}
                }
            }
            alive.store(false, Ordering::SeqCst);
            lock(&writer).take();
            let waiting: Vec<_> = lock(&pending).drain().collect();
            for (_, sender) in waiting {
                let _ = sender.send(Err(Error::new("lsp.exited", "rust-analyzer berhenti")));
            }
            let detail = wait_for_exit(&child, Duration::from_secs(5));
            handler.exited(detail);
        });
        Ok(client)
    }

    pub fn is_alive(&self) -> bool {
        self.alive.load(Ordering::SeqCst)
    }

    pub fn notify(&self, method: &str, params: Value) -> Result<()> {
        let mut msg = json!({"jsonrpc": "2.0", "method": method});
        if !params.is_null() {
            msg["params"] = params;
        }
        send(&self.writer, &msg)
    }

    pub fn request(&self, method: &str, params: Value, timeout: Duration) -> Result<Value> {
        self.request_tracked(method, params, timeout, None)
    }

    /// With a `slot`, the previous request stored in it is cancelled first.
    pub fn request_tracked(
        &self,
        method: &str,
        params: Value,
        timeout: Duration,
        slot: Option<&Mutex<Option<i64>>>,
    ) -> Result<Value> {
        if !self.is_alive() {
            return Err(Error::new("lsp.exited", "rust-analyzer tidak berjalan"));
        }
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        if let Some(slot) = slot {
            let previous = lock(slot).replace(id);
            if let Some(previous) = previous {
                let _ = self.notify("$/cancelRequest", json!({"id": previous}));
            }
        }
        let (sender, receiver) = mpsc::channel();
        lock(&self.pending).insert(id, sender);
        let mut msg = json!({"jsonrpc": "2.0", "id": id, "method": method});
        if !params.is_null() {
            msg["params"] = params;
        }
        if let Err(e) = send(&self.writer, &msg) {
            lock(&self.pending).remove(&id);
            return Err(e);
        }
        match receiver.recv_timeout(timeout) {
            Ok(outcome) => outcome,
            Err(_) => {
                lock(&self.pending).remove(&id);
                let _ = self.notify("$/cancelRequest", json!({"id": id}));
                Err(Error::new("lsp.timeout", format!("{method} melewati batas waktu")))
            }
        }
    }

    /// `shutdown` request, `exit` notification, then kill if still running.
    pub fn shutdown(&self) {
        if self.is_alive() {
            let _ = self.request("shutdown", Value::Null, Duration::from_secs(3));
            let _ = self.notify("exit", Value::Null);
        }
        lock(&self.writer).take();
        wait_for_exit(&self.child, Duration::from_secs(2));
    }
}
