//! Open documents: the single source of truth for versions and unsaved state.

use crate::error::{Error, Result};
use crate::events::lock;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[derive(Debug, Clone)]
pub struct Document {
    pub version: i32,
    pub text: String,
    pub saved: String,
    /// Highest editor revision accepted; older requests must not overwrite newer text.
    pub revision: u64,
}

#[derive(Default)]
pub struct Documents {
    map: Mutex<BTreeMap<PathBuf, Document>>,
}

impl Documents {
    /// Returns the document and whether it was opened by this call.
    pub fn open(&self, path: &Path, text: String) -> (Document, bool) {
        let mut map = lock(&self.map);
        if let Some(doc) = map.get_mut(path) {
            // A new editor instance counts its revisions from zero again.
            doc.revision = 0;
            return (doc.clone(), false);
        }
        let doc = Document { version: 1, saved: text.clone(), text, revision: 0 };
        map.insert(path.to_path_buf(), doc.clone());
        (doc, true)
    }

    /// Editor update. Returns the new version, or `None` when the text did not change.
    pub fn update(&self, path: &Path, text: &str, revision: Option<u64>) -> Result<Option<i32>> {
        let mut map = lock(&self.map);
        let doc = map.get_mut(path).ok_or_else(|| Error::new("doc.not_open", "dokumen belum dibuka"))?;
        if let Some(revision) = revision {
            if revision < doc.revision {
                return Err(Error::new("doc.stale", "permintaan sudah usang"));
            }
            doc.revision = revision;
        }
        if doc.text == text {
            return Ok(None);
        }
        doc.text = text.to_owned();
        doc.version += 1;
        Ok(Some(doc.version))
    }

    /// Core-initiated edit (format, rename): applied only if nobody edited meanwhile.
    pub fn replace(&self, path: &Path, expected: &str, next: &str) -> Result<Option<i32>> {
        let mut map = lock(&self.map);
        let doc = map.get_mut(path).ok_or_else(|| Error::new("doc.not_open", "dokumen belum dibuka"))?;
        if doc.text != expected {
            return Err(Error::new("doc.stale", "teks sudah berubah, coba lagi"));
        }
        if doc.text == next {
            return Ok(None);
        }
        doc.text = next.to_owned();
        doc.version += 1;
        Ok(Some(doc.version))
    }

    pub fn mark_saved(&self, path: &Path, text: &str) {
        if let Some(doc) = lock(&self.map).get_mut(path) {
            doc.saved = text.to_owned();
        }
    }

    pub fn close(&self, path: &Path) -> bool {
        lock(&self.map).remove(path).is_some()
    }

    pub fn get(&self, path: &Path) -> Option<Document> {
        lock(&self.map).get(path).cloned()
    }

    pub fn is_dirty(&self, path: &Path) -> bool {
        lock(&self.map).get(path).is_some_and(|d| d.text != d.saved)
    }

    pub fn snapshot(&self) -> Vec<(PathBuf, Document)> {
        lock(&self.map).iter().map(|(p, d)| (p.clone(), d.clone())).collect()
    }

    /// Paths of open documents at or below `root`.
    pub fn under(&self, root: &Path) -> Vec<PathBuf> {
        lock(&self.map).keys().filter(|p| p.starts_with(root)).cloned().collect()
    }
}
