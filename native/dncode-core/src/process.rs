//! Background processes with streamed output (cargo).

use crate::error::{Error, Result};
use crate::events::{lock, Events};
use serde_json::json;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read};
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

pub struct Jobs {
    events: Arc<Events>,
    next: AtomicU64,
    running: Mutex<HashMap<u64, i32>>,
}

impl Jobs {
    pub fn new(events: Arc<Events>) -> Self {
        Self { events, next: AtomicU64::new(1), running: Mutex::default() }
    }

    pub fn busy(&self) -> bool {
        !lock(&self.running).is_empty()
    }

    fn stream<R: Read + Send + 'static>(&self, source: R, id: u64, name: &'static str) -> JoinHandle<()> {
        let events = Arc::clone(&self.events);
        thread::spawn(move || {
            let mut reader = BufReader::new(source);
            let mut buffer = Vec::new();
            loop {
                buffer.clear();
                match reader.read_until(b'\n', &mut buffer) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {
                        let line = String::from_utf8_lossy(&buffer);
                        events.push(json!({
                            "type": "process.output",
                            "jobId": id,
                            "stream": name,
                            "line": line.trim_end(),
                        }));
                    }
                }
            }
        })
    }

    pub fn spawn(self: &Arc<Self>, mut command: Command) -> Result<u64> {
        // Own process group, so cancelling also stops rustc and build scripts.
        command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).process_group(0);
        let mut child = command.spawn().map_err(|e| Error::new("process.spawn", e.to_string()))?;
        let id = self.next.fetch_add(1, Ordering::SeqCst);
        lock(&self.running).insert(id, child.id() as i32);
        let out = child.stdout.take().map(|s| self.stream(s, id, "stdout"));
        let err = child.stderr.take().map(|s| self.stream(s, id, "stderr"));
        let jobs = Arc::clone(self);
        thread::spawn(move || {
            let status = child.wait();
            for handle in [out, err].into_iter().flatten() {
                let _ = handle.join();
            }
            lock(&jobs.running).remove(&id);
            let code = status.ok().and_then(|s| s.code());
            jobs.events.push(json!({"type": "process.exit", "jobId": id, "code": code}));
        });
        Ok(id)
    }

    pub fn kill(&self, id: u64) {
        let pid = lock(&self.running).get(&id).copied();
        if let Some(pid) = pid {
            // SAFETY: kill has no memory-safety preconditions; a negative pid
            // addresses the process group created in `spawn`.
            unsafe {
                libc::kill(-pid, libc::SIGKILL);
            }
        }
    }
}
