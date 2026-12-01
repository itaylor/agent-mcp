//! The repo root as a capability.
//!
//! All file operations go through [`Workspace::dir`], a `cap_std::fs::Dir`
//! opened once on the repo root. cap-std resolves every path relative to that
//! handle and refuses any path that would leave it — absolute paths, `..`
//! past the root, and symlinks (at any position in the path) that point
//! outside. On Linux this uses `openat2` with `RESOLVE_BENEATH` where
//! available, so the kernel enforces it and there is no window between
//! checking a path and opening it.
//!
//! [`Workspace::rel_path`] additionally rejects absolute paths and `..`
//! lexically, so those get a clear error before any I/O happens.

use crate::protocol::{EngineError, ErrorCode};
use cap_std::ambient_authority;
use cap_std::fs::Dir;
use serde_json::json;
use std::io;
use std::path::{Component, Path, PathBuf};

pub struct Workspace {
    repo_root: PathBuf,
    root: Dir,
}

impl Workspace {
    pub fn new(repo_root: String) -> anyhow::Result<Self> {
        let repo_root = std::fs::canonicalize(&repo_root)?;
        let root = Dir::open_ambient_dir(&repo_root, ambient_authority())?;
        Ok(Self { repo_root, root })
    }

    /// The repo root's host path. Only for things that are not file access
    /// through this process (the docker bind mount, ignore-rule matching, tests).
    pub fn repo_root(&self) -> &Path {
        &self.repo_root
    }

    /// The repo root capability. Every file operation must go through it.
    pub fn dir(&self) -> &Dir {
        &self.root
    }

    /// Validate a user-supplied path and return it relative to the repo root
    /// (`.` for the root itself). Rejects absolute paths and any `..`.
    pub fn rel_path(&self, user_path: &str) -> Result<PathBuf, EngineError> {
        let p = Path::new(user_path);
        let mut rel = PathBuf::new();
        for c in p.components() {
            match c {
                Component::Normal(part) => rel.push(part),
                Component::CurDir => {}
                Component::ParentDir => {
                    return Err(EngineError::new(
                        ErrorCode::PathOutsideRoot,
                        "Path traversal is not allowed",
                    )
                    .with_details(json!({ "path": user_path })));
                }
                Component::RootDir | Component::Prefix(_) => {
                    return Err(EngineError::new(
                        ErrorCode::PathOutsideRoot,
                        "Absolute paths are not allowed",
                    )
                    .with_details(json!({ "path": user_path })));
                }
            }
        }
        if rel.as_os_str().is_empty() {
            rel.push(".");
        }
        Ok(rel)
    }
}

/// Open a regular file for reading through the root capability, returning the
/// handle and its metadata (taken from the handle, so they can't disagree).
/// A directory is `INVALID_ARGUMENT` on every platform: Unix opens it and we
/// see it in the metadata, but Windows refuses to open a directory as a file
/// at all (ERROR_ACCESS_DENIED), so on an open failure we check what's there.
pub fn open_file(
    ws: &Workspace,
    rel: &Path,
    user_path: &str,
) -> Result<(cap_std::fs::File, cap_std::fs::Metadata), EngineError> {
    let not_a_file = || {
        EngineError::new(
            ErrorCode::InvalidArgument,
            "Path is a directory, not a file",
        )
        .with_details(json!({ "path": user_path }))
    };
    let file = ws
        .dir()
        .open(rel)
        .map_err(|e| match ws.dir().metadata(rel) {
            Ok(m) if m.is_dir() => not_a_file(),
            _ => io_error(e, user_path, "Failed to open file"),
        })?;
    let metadata = file
        .metadata()
        .map_err(|e| io_error(e, user_path, "Failed to read file metadata"))?;
    if metadata.is_dir() {
        return Err(not_a_file());
    }
    Ok((file, metadata))
}

/// `create_dir_all` through the root capability. When a path component is a
/// symlink leading outside the root, cap-std refuses to follow it and the
/// `mkdir` then fails with "File exists"; report that as `PATH_OUTSIDE_ROOT`.
pub fn create_dir_all(
    ws: &Workspace,
    rel: &Path,
    user_path: &str,
    message: &str,
) -> Result<(), EngineError> {
    ws.dir()
        .create_dir_all(rel)
        .map_err(|e| match ws.dir().metadata(rel) {
            Err(m) if is_escape_attempt(&m) => io_error(m, user_path, message),
            _ => io_error(e, user_path, message),
        })
}

/// True for cap-std's "a path led outside of the filesystem" error: an
/// attempt to escape the root (e.g. through a symlink). Real permission errors
/// carry an OS error code; this one doesn't.
pub fn is_escape_attempt(e: &io::Error) -> bool {
    e.kind() == io::ErrorKind::PermissionDenied && e.raw_os_error().is_none()
}

/// Map an I/O error on `user_path` to an engine error: escape attempts become
/// `PATH_OUTSIDE_ROOT`, missing files `NOT_FOUND`, anything else `IO_ERROR`
/// with `message`.
pub fn io_error(e: io::Error, user_path: &str, message: &str) -> EngineError {
    if is_escape_attempt(&e) {
        EngineError::new(
            ErrorCode::PathOutsideRoot,
            "Path resolves outside the repo root",
        )
        .with_details(json!({ "path": user_path }))
    } else if e.kind() == io::ErrorKind::NotFound {
        EngineError::new(ErrorCode::NotFound, "File or directory not found")
            .with_details(json!({ "path": user_path, "io": e.to_string() }))
    } else {
        EngineError::new(ErrorCode::IoError, message)
            .with_details(json!({ "path": user_path, "io": e.to_string() }))
    }
}

#[cfg(test)]
#[path = "workspace_test.rs"]
mod workspace_test;
