use crate::protocol::{DeleteFileArgs, DeleteFileResult, EngineError, ErrorCode};
use crate::workspace::{io_error, Workspace};
use serde_json::json;
use std::path::Path;

pub fn run(ws: &Workspace, args: DeleteFileArgs) -> Result<DeleteFileResult, EngineError> {
    let rel = ws.rel_path(&args.file_path)?;

    if rel == Path::new(".") {
        return Err(EngineError::new(
            ErrorCode::InvalidArgument,
            "Refusing to delete the repo root",
        )
        .with_details(json!({ "path": args.file_path })));
    }

    // Don't follow a symlink at the final component: deleting a symlink
    // removes the link, never what it points to.
    let metadata = ws
        .dir()
        .symlink_metadata(&rel)
        .map_err(|e| io_error(e, &args.file_path, "Failed to read file metadata"))?;

    if metadata.is_dir() {
        ws.dir()
            .remove_dir_all(&rel)
            .map_err(|e| io_error(e, &args.file_path, "Failed to delete directory"))?;
    } else {
        ws.dir()
            .remove_file(&rel)
            .map_err(|e| io_error(e, &args.file_path, "Failed to delete file"))?;
    }

    Ok(DeleteFileResult {
        file_path: args.file_path,
        deleted: true,
    })
}

#[cfg(test)]
#[path = "delete_file_test.rs"]
mod delete_file_test;
