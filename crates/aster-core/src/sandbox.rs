//! Workspace sandbox: canonical path containment, symlink-escape protection,
//! optional strict allowlist, and write-target validation.

use std::path::{Component, Path, PathBuf};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SandboxConfig {
    pub root: PathBuf,
    /// When non-empty, only these workspace-relative paths are accessible.
    pub allowlist: Vec<String>,
    pub max_file_bytes: usize,
    pub require_write_approval: bool,
}

impl SandboxConfig {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            allowlist: Vec::new(),
            max_file_bytes: 2 * 1024 * 1024,
            require_write_approval: true,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Sandbox {
    root: PathBuf,
    allowlist: Vec<PathBuf>,
    max_file_bytes: usize,
    require_write_approval: bool,
}

fn normalize_lexically(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                if matches!(out.components().next_back(), Some(Component::Normal(_))) {
                    out.pop();
                } else if !path.is_absolute() {
                    out.push("..");
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

impl Sandbox {
    pub fn new(config: &SandboxConfig) -> Result<Self> {
        let root = std::fs::canonicalize(&config.root)
            .with_context(|| format!("canonicalizing workspace root {}", config.root.display()))?;
        if !root.is_dir() {
            bail!("workspace root is not a directory: {}", root.display());
        }
        let mut sb = Self {
            root,
            allowlist: Vec::new(),
            max_file_bytes: config.max_file_bytes.max(1),
            require_write_approval: config.require_write_approval,
        };
        for entry in &config.allowlist {
            let resolved = sb.resolve(entry)?;
            sb.allowlist.push(resolved);
        }
        Ok(sb)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn max_file_bytes(&self) -> usize {
        self.max_file_bytes
    }

    pub fn require_write_approval(&self) -> bool {
        self.require_write_approval
    }

    /// Resolve a workspace-relative (or absolute-within-workspace) path.
    ///
    /// Rejects null bytes, lexical `..` escapes, and symlinks pointing outside
    /// the workspace (including for paths that do not yet exist).
    pub fn resolve(&self, input: &str) -> Result<PathBuf> {
        if input.contains('\0') {
            bail!("invalid path: null byte");
        }
        let trimmed = input.trim();
        if trimmed.is_empty() {
            return Ok(self.root.clone());
        }
        let candidate = if Path::new(trimmed).is_absolute() {
            PathBuf::from(trimmed)
        } else {
            self.root.join(trimmed)
        };
        let normalized = normalize_lexically(&candidate);
        if !normalized.starts_with(&self.root) {
            bail!("path escapes workspace root: {trimmed}");
        }

        // Canonicalize the nearest existing ancestor, then re-append the
        // remaining components. This defeats symlink escapes even for files
        // that have not been created yet.
        let mut existing = normalized.as_path();
        let mut suffix: Vec<std::ffi::OsString> = Vec::new();
        while !existing.exists() {
            match existing.parent() {
                Some(parent) => {
                    if let Some(name) = existing.file_name() {
                        suffix.push(name.to_os_string());
                    }
                    existing = parent;
                }
                None => bail!("cannot resolve path: {trimmed}"),
            }
        }
        let canonical = std::fs::canonicalize(existing)
            .with_context(|| format!("canonicalizing {}", existing.display()))?;
        let mut resolved = canonical;
        for part in suffix.into_iter().rev() {
            resolved.push(part);
        }
        if !resolved.starts_with(&self.root) {
            bail!("path escapes workspace via symlink: {trimmed}");
        }
        if !self.allowlist.is_empty()
            && !self
                .allowlist
                .iter()
                .any(|allowed| resolved.starts_with(allowed))
        {
            bail!("path is outside the strict allowlist: {trimmed}");
        }
        Ok(resolved)
    }

    /// Validate a write target: never overwrite the root itself or `.git/`.
    pub fn validate_write_target(&self, path: &Path) -> Result<()> {
        if path == self.root {
            bail!("refusing to write to workspace root");
        }
        for comp in path.components() {
            if comp.as_os_str() == ".git" {
                bail!("refusing to modify .git internals");
            }
        }
        let parent = path.parent().unwrap_or(&self.root);
        if !parent.exists() {
            self.resolve(&self.display_path(parent))?;
        }
        Ok(())
    }

    /// Workspace-relative display path using forward slashes.
    pub fn display_path(&self, path: &Path) -> String {
        match path.strip_prefix(&self.root) {
            Ok(rel) => rel.to_string_lossy().replace('\\', "/"),
            Err(_) => path.display().to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_traversal_and_symlink_escape() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("workspace");
        std::fs::create_dir_all(root.join("src")).unwrap();
        let outside = dir.path().join("secret.txt");
        std::fs::write(&outside, "classified").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&outside, root.join("link.txt")).unwrap();
        #[cfg(windows)]
        std::os::windows::fs::symlink_file(&outside, root.join("link.txt")).ok();

        let canonical_root = std::fs::canonicalize(&root).unwrap();
        let sb = Sandbox::new(&SandboxConfig::new(&root)).unwrap();
        assert!(sb
            .resolve("src/main.rs")
            .unwrap()
            .starts_with(&canonical_root));
        assert!(sb.resolve("../secret.txt").is_err());
        assert!(sb.resolve(&outside.to_string_lossy()).is_err());
        #[cfg(unix)]
        assert!(sb.resolve("link.txt").is_err());
        assert!(sb.validate_write_target(&canonical_root).is_err());
    }

    #[test]
    fn allowlist_restricts_access() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("ws");
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::create_dir_all(root.join("notes")).unwrap();
        let mut cfg = SandboxConfig::new(&root);
        cfg.allowlist = vec!["src".into()];
        let sb = Sandbox::new(&cfg).unwrap();
        assert!(sb.resolve("src/lib.rs").is_ok());
        assert!(sb.resolve("notes/todo.md").is_err());
    }
}
