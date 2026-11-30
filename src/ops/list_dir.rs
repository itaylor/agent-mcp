use crate::protocol::{EngineError, ErrorCode, ListDirArgs, ListDirEntry, ListDirResult};
use crate::workspace::{io_error, Workspace};
use cap_std::fs::Dir;
use serde_json::json;

pub fn run(ws: &Workspace, args: ListDirArgs) -> Result<ListDirResult, EngineError> {
    let rel = ws.rel_path(&args.dir_path)?;

    let metadata = ws
        .dir()
        .metadata(&rel)
        .map_err(|e| io_error(e, &args.dir_path, "Failed to read directory metadata"))?;
    if !metadata.is_dir() {
        return Err(
            EngineError::new(ErrorCode::InvalidArgument, "Path is not a directory")
                .with_details(json!({ "path": args.dir_path })),
        );
    }

    let dir = ws
        .dir()
        .open_dir(&rel)
        .map_err(|e| io_error(e, &args.dir_path, "Failed to open directory"))?;

    let mut out = Listing {
        args: &args,
        entries: Vec::new(),
        truncated: false,
    };
    out.walk(&dir, "", 1);

    Ok(ListDirResult {
        entries: out.entries,
        truncated: out.truncated,
    })
}

struct Listing<'a> {
    args: &'a ListDirArgs,
    entries: Vec<ListDirEntry>,
    truncated: bool,
}

impl Listing<'_> {
    /// List `dir` (at `prefix`, relative to the listed directory), depth-first
    /// in name order. Subdirectories are opened through their parent's handle,
    /// so the walk can't leave the repo root. Symlinks are listed but not
    /// followed. Unreadable entries are skipped.
    fn walk(&mut self, dir: &Dir, prefix: &str, depth: usize) {
        let Ok(read_dir) = dir.entries() else { return };
        let mut children: Vec<_> = read_dir.filter_map(Result::ok).collect();
        children.sort_by_key(|e| e.file_name());

        for entry in children {
            if self.truncated {
                return;
            }
            let name = entry.file_name().to_string_lossy().to_string();

            // Hidden entries (and everything under hidden directories) are skipped.
            if !self.args.include_hidden && name.starts_with('.') {
                continue;
            }
            let Ok(file_type) = entry.file_type() else {
                continue;
            };

            if self.entries.len() >= self.args.max_entries {
                self.truncated = true;
                return;
            }

            let path = if prefix.is_empty() {
                name.clone()
            } else {
                format!("{prefix}/{name}")
            };
            let is_dir = file_type.is_dir();
            let size = if file_type.is_file() {
                entry.metadata().ok().map(|m| m.len())
            } else {
                None
            };
            self.entries.push(ListDirEntry {
                path: path.clone(),
                entry_type: if is_dir { "dir" } else { "file" }.to_string(),
                size,
            });

            if is_dir && depth < self.args.depth {
                if let Ok(sub) = dir.open_dir(&name) {
                    self.walk(&sub, &path, depth + 1);
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "list_dir_test.rs"]
mod list_dir_test;
