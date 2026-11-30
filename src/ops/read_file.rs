use crate::protocol::{EngineError, ErrorCode, ReadFileArgs, ReadFileResult};
use crate::workspace::{io_error, Workspace};
use serde_json::json;
use std::io::Read;

const MAX_FILE_BYTES: usize = 102_400; // 100KB hard limit

pub fn run(ws: &Workspace, args: ReadFileArgs) -> Result<ReadFileResult, EngineError> {
    // Enforce hard limit - cap user's max_bytes to our maximum
    let max_bytes = args.max_bytes.min(MAX_FILE_BYTES);

    let rel = ws.rel_path(&args.file_path)?;

    // Open once through the root capability; size and contents both come from
    // this handle, so the file can't be swapped between the check and the read.
    let file = ws
        .dir()
        .open(&rel)
        .map_err(|e| io_error(e, &args.file_path, "Failed to open file"))?;
    let metadata = file
        .metadata()
        .map_err(|e| io_error(e, &args.file_path, "Failed to read file metadata"))?;

    if metadata.is_dir() {
        return Err(EngineError::new(
            ErrorCode::InvalidArgument,
            "Path is a directory, not a file",
        )
        .with_details(json!({ "path": args.file_path })));
    }

    let file_size = metadata.len();
    let too_large = |size: u64| {
        EngineError::new(
            ErrorCode::InvalidArgument,
            format!(
                "File size ({} bytes) exceeds maximum allowed ({} bytes, hard limit 100KB). Use read_excerpt to read parts of large files.",
                size, max_bytes
            ),
        )
        .with_details(json!({
            "path": args.file_path,
            "size": size,
            "maxBytes": max_bytes,
            "hardLimit": MAX_FILE_BYTES
        }))
    };

    // Check size limit (hard limit of 100KB)
    if file_size > max_bytes as u64 {
        return Err(too_large(file_size));
    }

    // Read at most one byte past the limit, in case the file grew since the stat.
    let mut bytes = Vec::with_capacity(file_size as usize);
    file.take(max_bytes as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| io_error(e, &args.file_path, "Failed to read file"))?;
    if bytes.len() > max_bytes {
        return Err(too_large(bytes.len() as u64));
    }

    let contents = String::from_utf8(bytes).map_err(|e| {
        EngineError::new(ErrorCode::IoError, "Failed to read file as UTF-8").with_details(json!({
            "path": args.file_path,
            "io": e.to_string()
        }))
    })?;

    Ok(ReadFileResult {
        file_path: args.file_path,
        size: contents.len() as u64,
        contents,
        truncated: false, // We error on oversized files, so never truncated
    })
}

#[cfg(test)]
#[path = "read_file_test.rs"]
mod read_file_test;
