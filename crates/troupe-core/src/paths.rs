//! Where troupe keeps its state.
//!
//! `TROUPE_HOME` overrides the platform default, so a test or a second
//! installation can point at its own directory without editing anything.

use std::path::{Path, PathBuf};

use crate::error::{Result, TroupeError};

#[derive(Debug, Clone)]
pub struct Paths {
    pub root: PathBuf,
}

impl Paths {
    /// Resolve the data directory, creating it if needed.
    pub fn discover() -> Result<Self> {
        let root = match std::env::var_os("TROUPE_HOME") {
            Some(v) if !v.is_empty() => PathBuf::from(v),
            _ => default_root()?,
        };
        let paths = Self { root };
        paths.ensure()?;
        Ok(paths)
    }

    /// A rooted layout, for tests.
    pub fn rooted(dir: impl Into<PathBuf>) -> Self {
        Self { root: dir.into() }
    }

    pub fn ensure(&self) -> Result<()> {
        std::fs::create_dir_all(&self.root)
            .map_err(|e| TroupeError::internal(format!("cannot create {}: {e}", self.root.display())))?;
        std::fs::create_dir_all(self.outputs())?;
        Ok(())
    }

    /// The SQLite state store.
    pub fn db(&self) -> PathBuf {
        self.root.join("state.db")
    }

    /// Generated media, downloaded results and rendered clips.
    pub fn outputs(&self) -> PathBuf {
        self.root.join("outputs")
    }

    /// The settings file.
    pub fn settings_file(&self) -> PathBuf {
        self.root.join("settings.toml")
    }

    /// Environment files for external MCP servers (name -> value), never in the database.
    pub fn mcp_env(&self, id: &str) -> PathBuf {
        self.root.join("mcp").join(format!("{id}.env.json"))
    }

    /// Reports, bundles and other user-facing artifacts.
    pub fn artifacts(&self) -> PathBuf {
        self.root.join("artifacts")
    }

    pub fn is_inside(&self, path: &Path) -> bool {
        path.starts_with(&self.root)
    }
}

fn default_root() -> Result<PathBuf> {
    if let Some(dir) = dirs::data_local_dir() {
        return Ok(dir.join("troupe"));
    }
    if let Some(home) = dirs::home_dir() {
        return Ok(home.join(".troupe"));
    }
    Err(TroupeError::internal("cannot determine a data directory for troupe"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rooted_layout_has_a_db_and_outputs_dir() {
        let p = Paths::rooted("C:/tmp/troupe-test");
        assert!(p.db().ends_with("state.db"));
        assert!(p.outputs().ends_with("outputs"));
        assert!(p.mcp_env("server-1").ends_with("mcp/server-1.env.json"));
    }

    #[test]
    fn containment_checks_are_lexical() {
        let p = Paths::rooted("C:/tmp/troupe");
        assert!(p.is_inside(Path::new("C:/tmp/troupe/outputs/a.png")));
        assert!(!p.is_inside(Path::new("C:/tmp/other/a.png")));
    }
}
