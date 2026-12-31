use std::path::PathBuf;

/// Directories supplied by Android at start-up.
#[derive(Debug, Clone)]
pub struct Paths {
    pub files: PathBuf,
    pub cache: PathBuf,
    pub native_libs: PathBuf,
}

impl Paths {
    pub fn workspaces(&self) -> PathBuf {
        self.files.join("workspaces")
    }
    pub fn toolchain(&self) -> PathBuf {
        self.files.join("toolchain")
    }
    pub fn cargo_home(&self) -> PathBuf {
        self.files.join("cargo")
    }
    pub fn home(&self) -> PathBuf {
        self.files.join("home")
    }
    pub fn tmp(&self) -> PathBuf {
        self.cache.join("tmp")
    }
    /// Packaged as a "native library" so Android extracts it to a directory
    /// from which execution is allowed. See ANDROID.md.
    pub fn analyzer_binary(&self) -> PathBuf {
        self.native_libs.join("librust_analyzer.so")
    }
}
