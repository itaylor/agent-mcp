use crate::protocol::{CreateDirectoryArgs, CreateDirectoryResult, EngineError, ErrorCode};
use crate::workspace::{create_dir_all, io_error, Workspace};
use serde_json::json;
use std::io;

pub fn run(
    ws: &Workspace,
    args: CreateDirectoryArgs,
) -> Result<CreateDirectoryResult, EngineError> {
    let rel = ws.rel_path(&args.dir_path)?;

    match ws.dir().metadata(&rel) {
        // If it exists and is a directory, consider this success
        Ok(m) if m.is_dir() => {
            return Ok(CreateDirectoryResult {
                dir_path: args.dir_path,
                created: false, // Already existed
            });
        }
        Ok(_) => {
            return Err(EngineError::new(
                ErrorCode::InvalidArgument,
                "Path exists but is not a directory",
            )
            .with_details(json!({ "path": args.dir_path })));
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(io_error(e, &args.dir_path, "Failed to read metadata")),
    }

    // Create the directory and all parent directories
    create_dir_all(ws, &rel, &args.dir_path, "Failed to create directory")?;

    Ok(CreateDirectoryResult {
        dir_path: args.dir_path,
        created: true,
    })
}

#[cfg(test)]
#[path = "create_directory_test.rs"]
mod create_directory_test;
