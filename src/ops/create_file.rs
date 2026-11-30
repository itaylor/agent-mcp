use crate::protocol::{CreateFileArgs, CreateFileResult, EngineError, ErrorCode};
use crate::workspace::{create_dir_all, io_error, Workspace};
use serde_json::json;
use std::io;

pub fn run(ws: &Workspace, args: CreateFileArgs) -> Result<CreateFileResult, EngineError> {
    let rel = ws.rel_path(&args.file_path)?;

    // Only support utf8 encoding for now
    if args.encoding.to_lowercase() != "utf8" && args.encoding.to_lowercase() != "utf-8" {
        return Err(EngineError::new(
            ErrorCode::InvalidArgument,
            "Only UTF-8 encoding is currently supported",
        )
        .with_details(json!({ "encoding": args.encoding })));
    }

    // Create parent directories if they don't exist
    if let Some(parent) = rel.parent().filter(|p| !p.as_os_str().is_empty()) {
        create_dir_all(
            ws,
            parent,
            &args.file_path,
            "Failed to create parent directories",
        )?;
    }

    let already_exists = match ws.dir().metadata(&rel) {
        Ok(m) if m.is_dir() => {
            return Err(EngineError::new(
                ErrorCode::InvalidArgument,
                "Path exists and is a directory",
            )
            .with_details(json!({ "path": args.file_path })));
        }
        Ok(_) => true,
        Err(e) if e.kind() == io::ErrorKind::NotFound => false,
        Err(e) => return Err(io_error(e, &args.file_path, "Failed to read file metadata")),
    };

    // Write the file
    let bytes_written = args.contents.len();
    ws.dir()
        .write(&rel, &args.contents)
        .map_err(|e| io_error(e, &args.file_path, "Failed to write file"))?;

    Ok(CreateFileResult {
        file_path: args.file_path,
        created: !already_exists,
        bytes_written,
    })
}

#[cfg(test)]
#[path = "create_file_test.rs"]
mod create_file_test;
