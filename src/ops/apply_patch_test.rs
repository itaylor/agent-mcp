use super::*;
use crate::cache::RopeCache;
use crate::protocol::{ApplyPatchArgs, PatchAnchor, PatchEdit};
use crate::workspace::Workspace;
use std::fs;
use tempfile::TempDir;

fn setup_test_workspace() -> (TempDir, Workspace) {
    let temp_dir = TempDir::new().unwrap();
    let ws = Workspace::new(temp_dir.path().to_string_lossy().to_string()).unwrap();
    (temp_dir, ws)
}

#[test]
fn test_apply_patch_with_utf8_characters() {
    let (_temp_dir, ws) = setup_test_workspace();
    let mut cache = RopeCache::new();

    // Create a test file with UTF-8 characters (emoji and accents)
    let test_content = "// Start of file\n\
                   fn hello() {\n\
                       println!(\"Hello 世界 🌍\");\n\
                   }\n\
                   // End of file\n";

    let test_file = ws.repo_root().join("test.rs");
    fs::write(&test_file, test_content).unwrap();

    // Try to insert text after the UTF-8 content
    let args = ApplyPatchArgs {
        file_path: "test.rs".to_string(),
        mode: Some("strict".to_string()),
        dry_run: false,
        edits: vec![PatchEdit::Insert {
            where_: "after".to_string(),
            anchor: PatchAnchor {
                needle: "println!(\"Hello 世界 🌍\");".to_string(),
                require_unique: Some(true),
            },
            text: "\n    println!(\"Goodbye!\");".to_string(),
        }],
    };

    // This should work but will fail due to byte/char conversion bug
    let result = run(&ws, &mut cache, args);
    assert!(
        result.is_ok(),
        "Failed to apply patch with UTF-8: {:?}",
        result
    );

    // Verify the result
    let modified_content = fs::read_to_string(&test_file).unwrap();
    assert!(
        modified_content.contains("println!(\"Goodbye!\")"),
        "Patch was not applied correctly"
    );
}

#[test]
fn test_apply_patch_simple_insert() {
    let (_temp_dir, ws) = setup_test_workspace();
    let mut cache = RopeCache::new();

    // Create a simple test file
    let test_content = "line 1\nline 2\nline 3\n";
    let test_file = ws.repo_root().join("simple.txt");
    fs::write(&test_file, test_content).unwrap();

    let args = ApplyPatchArgs {
        file_path: "simple.txt".to_string(),
        mode: Some("strict".to_string()),
        dry_run: false,
        edits: vec![PatchEdit::Insert {
            where_: "after".to_string(),
            anchor: PatchAnchor {
                needle: "line 2".to_string(),
                require_unique: Some(true),
            },
            text: "\ninserted line".to_string(),
        }],
    };

    let result = run(&ws, &mut cache, args);
    assert!(result.is_ok(), "Failed to apply simple patch: {:?}", result);

    let modified_content = fs::read_to_string(&test_file).unwrap();
    assert!(modified_content.contains("inserted line"));
}

fn replace_args(path: &str, from: &str, to: &str) -> ApplyPatchArgs {
    ApplyPatchArgs {
        file_path: path.to_string(),
        mode: None,
        dry_run: false,
        edits: vec![PatchEdit::Replace {
            target: crate::protocol::PatchRegion {
                start: PatchAnchor {
                    needle: from.to_string(),
                    require_unique: None,
                },
                end: None,
                include_end_needle: None,
            },
            replacement: to.to_string(),
        }],
    }
}

#[test]
fn test_apply_patch_does_not_clobber_sibling_tmp_file() {
    // The temp file used to be `<name>.tmp`, overwriting a real `foo.tmp`.
    let (_temp_dir, ws) = setup_test_workspace();
    let mut cache = RopeCache::new();
    fs::write(ws.repo_root().join("foo.ts"), "let a = 1;\n").unwrap();
    fs::write(ws.repo_root().join("foo.tmp"), "keep me\n").unwrap();

    run(&ws, &mut cache, replace_args("foo.ts", "1", "2")).unwrap();

    assert_eq!(
        fs::read_to_string(ws.repo_root().join("foo.ts")).unwrap(),
        "let a = 2;\n"
    );
    assert_eq!(
        fs::read_to_string(ws.repo_root().join("foo.tmp")).unwrap(),
        "keep me\n"
    );
    let names: Vec<_> = fs::read_dir(ws.repo_root())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
        .collect();
    assert_eq!(names.len(), 2, "temp file left behind: {names:?}");
}

#[test]
#[cfg(unix)]
fn test_apply_patch_preserves_permissions() {
    use std::os::unix::fs::PermissionsExt;
    let (_temp_dir, ws) = setup_test_workspace();
    let mut cache = RopeCache::new();
    let script = ws.repo_root().join("run.sh");
    fs::write(&script, "#!/bin/sh\necho one\n").unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();

    run(&ws, &mut cache, replace_args("run.sh", "one", "two")).unwrap();

    assert_eq!(
        fs::read_to_string(&script).unwrap(),
        "#!/bin/sh\necho two\n"
    );
    assert_eq!(
        fs::metadata(&script).unwrap().permissions().mode() & 0o777,
        0o755
    );
}
