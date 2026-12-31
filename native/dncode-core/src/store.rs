//! Persisted core settings and recent projects.

use crate::error::Result;
use crate::events::lock;
use crate::fsops;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub check_on_save: bool,
    pub check_command: String,
    pub memory_saver: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self { check_on_save: true, check_command: "check".into(), memory_saver: true }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Recent {
    pub path: PathBuf,
    pub name: String,
    pub opened: u64,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Data {
    settings: Settings,
    recents: Vec<Recent>,
}

pub struct Store {
    file: PathBuf,
    data: Mutex<Data>,
}

impl Store {
    pub fn load(file: PathBuf) -> Self {
        // A missing or damaged state file must not stop the app from starting.
        let data = fsops::read_text(&file)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        Self { file, data: Mutex::new(data) }
    }

    pub fn settings(&self) -> Settings {
        lock(&self.data).settings.clone()
    }

    pub fn set_settings(&self, mut settings: Settings) -> Result<()> {
        if settings.check_command != "clippy" {
            settings.check_command = "check".into();
        }
        let mut data = lock(&self.data);
        data.settings = settings;
        self.save(&data)
    }

    pub fn recents(&self) -> Vec<Recent> {
        lock(&self.data).recents.iter().filter(|r| r.path.is_dir()).cloned().collect()
    }

    pub fn touch(&self, path: &Path) -> Result<()> {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let opened = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let mut data = lock(&self.data);
        data.recents.retain(|r| r.path != path);
        data.recents.insert(0, Recent { path: path.to_path_buf(), name, opened });
        data.recents.truncate(20);
        self.save(&data)
    }

    pub fn forget(&self, path: &Path) -> Result<()> {
        let mut data = lock(&self.data);
        data.recents.retain(|r| r.path != path);
        self.save(&data)
    }

    fn save(&self, data: &Data) -> Result<()> {
        fsops::write_atomic(&self.file, &serde_json::to_string(data)?)
    }
}
