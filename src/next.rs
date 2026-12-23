//! The next step: one line of "continue with this", left by `tinymemory next`
//! and shown at the top of the next session in the same worktree.
//!
//! A summary says where things stand; this says what to do now. It is working
//! state, not a memory: `/clear` consumes it, a newer session summary replaces
//! it, and it expires after a day.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result};

use crate::{memory::truncate_chars, project, store};

const TTL: Duration = Duration::from_secs(24 * 3600);
const MAX_CHARS: usize = 2000;

/// Keyed by worktree, not project: parallel worktrees of one repository must
/// not pick up each other's next step.
fn file(cwd: &Path) -> Option<PathBuf> {
    let root = project::worktree(cwd);
    let dir = store::home().ok()?.join("state").join("next");
    Some(dir.join(format!("{}.md", project::path_hash(&root))))
}

pub fn set(cwd: &Path, text: &str) -> Result<()> {
    let path = file(cwd).context("HOME is not set")?;
    let dir = path.parent().context("state file has a parent dir")?;
    fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
    // Replace, never write through a planted symlink.
    let _ = fs::remove_file(&path);
    fs::write(&path, truncate_chars(text.trim(), MAX_CHARS))
        .with_context(|| format!("cannot write {}", path.display()))
}

pub fn clear(cwd: &Path) {
    if let Some(path) = file(cwd) {
        let _ = fs::remove_file(path);
    }
}

/// The pending next step, if it is still fresh. `consume` removes it.
pub fn take(cwd: &Path, consume: bool) -> Option<String> {
    let path = file(cwd)?;
    let meta = fs::symlink_metadata(&path).ok()?;
    if !meta.is_file() {
        return None;
    }
    let fresh = meta
        .modified()
        .ok()
        .is_some_and(|m| m.elapsed().map_or(true, |age| age <= TTL));
    let text = fs::read_to_string(&path).ok();
    if consume || !fresh {
        let _ = fs::remove_file(&path);
    }
    text.filter(|t| fresh && !t.trim().is_empty())
}
