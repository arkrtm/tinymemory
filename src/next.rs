//! The next step: one line of "continue with this", left by `tinymemory next`
//! and shown at the top of the next session in the same worktree.
//!
//! A summary says where things stand; this says what to do now. It is working
//! state, not a memory: `/clear` consumes it, a newer session summary replaces
//! it, and it expires after a day.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{bail, Context, Result};

use crate::{project, store};

const TTL: Duration = Duration::from_secs(24 * 3600);
/// The step is injected whole, so it has to leave room for the memories.
const MAX_CHARS: usize = 2000;
/// Tolerated clock skew for a file from the future.
const FUTURE_SKEW: Duration = Duration::from_secs(300);

/// Keyed by worktree, not project: parallel worktrees of one repository must
/// not pick up each other's next step.
fn file(cwd: &Path) -> Option<PathBuf> {
    let root = project::worktree(cwd);
    let dir = store::home().ok()?.join("state").join("next");
    Some(dir.join(format!("{}.md", project::path_hash(&root))))
}

pub fn set(cwd: &Path, text: &str) -> Result<()> {
    let text = text.trim();
    let len = text.chars().count();
    if len > MAX_CHARS {
        bail!("the next step is {len} characters (max {MAX_CHARS}) — put the details in `tinymemory save` first, then a short step");
    }
    let path = file(cwd).context("HOME is not set")?;
    let dir = path.parent().context("state file has a parent dir")?;
    fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
    // Worktrees come and go; drop what no session will ever pick up.
    for old in fs::read_dir(dir).into_iter().flatten().flatten() {
        if old.metadata().is_ok_and(|m| m.is_file() && !fresh(&m)) {
            let _ = fs::remove_file(old.path());
        }
    }
    // Replace, never write through a planted symlink.
    let _ = fs::remove_file(&path);
    fs::write(&path, text).with_context(|| format!("cannot write {}", path.display()))
}

/// Drop the step; true if there was one.
pub fn clear(cwd: &Path) -> bool {
    file(cwd).is_some_and(|path| fs::remove_file(path).is_ok())
}

fn fresh(meta: &fs::Metadata) -> bool {
    meta.modified().is_ok_and(|m| match m.elapsed() {
        Ok(age) => age <= TTL,
        Err(ahead) => ahead.duration() <= FUTURE_SKEW,
    })
}

/// The pending next step, if it is still fresh. `consume` removes it.
pub fn take(cwd: &Path, consume: bool) -> Option<String> {
    let path = file(cwd)?;
    let meta = fs::symlink_metadata(&path).ok()?;
    if !meta.is_file() {
        return None;
    }
    let fresh = fresh(&meta);
    let text = fs::read_to_string(&path).ok();
    if consume || !fresh {
        let _ = fs::remove_file(&path);
    }
    text.filter(|t| fresh && !t.trim().is_empty())
}
