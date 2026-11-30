use crate::protocol::{EngineError, ReadFileInfoArgs, ReadFileInfoResult};
use crate::workspace::{io_error, Workspace};
use std::io;
use std::time::UNIX_EPOCH;

pub fn run(ws: &Workspace, args: ReadFileInfoArgs) -> Result<ReadFileInfoResult, EngineError> {
    let rel = ws.rel_path(&args.file_path)?;

    // Follows symlinks, but only within the repo root.
    let metadata = match ws.dir().metadata(&rel) {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return Ok(ReadFileInfoResult {
                file_path: args.file_path,
                exists: false,
                entry_type: "unknown".to_string(),
                size: None,
                mtime_ns: None,
            });
        }
        Err(e) => return Err(io_error(e, &args.file_path, "Failed to read file metadata")),
    };

    // Determine entry type
    let entry_type = if metadata.is_file() {
        "file"
    } else if metadata.is_dir() {
        "dir"
    } else {
        "other"
    };

    // Get size
    let size = if metadata.is_file() {
        Some(metadata.len())
    } else {
        None
    };

    // Get mtime
    let mtime_ns = metadata.modified().ok().and_then(|modified| {
        modified
            .into_std()
            .duration_since(UNIX_EPOCH)
            .ok()
            .map(|d| (d.as_secs() as i128) * 1_000_000_000i128 + (d.subsec_nanos() as i128))
    });

    Ok(ReadFileInfoResult {
        file_path: args.file_path,
        exists: true,
        entry_type: entry_type.to_string(),
        size,
        mtime_ns,
    })
}

#[cfg(test)]
#[path = "read_file_info_test.rs"]
mod read_file_info_test;
