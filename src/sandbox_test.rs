//! Every file tool against a repo containing symlinks that point outside it.
//!
//! Layout: the repo has `out -> <outside dir>` and `secret.txt -> <outside>/secret.txt`.
//! The outside dir holds `secret.txt` and `code.ts`. No tool may read, list,
//! search, write, create or delete anything outside the repo through them.
#![cfg(unix)]

use crate::cache::RopeCache;
use crate::ops;
use crate::protocol::*;
use crate::workspace::Workspace;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;
use tempfile::TempDir;

const SECRET: &str = "TOP_SECRET_VALUE";

struct Fixture {
    _repo: TempDir,
    outside: TempDir,
    ws: Workspace,
}

fn fixture() -> Fixture {
    let repo = TempDir::new().unwrap();
    let outside = TempDir::new().unwrap();
    fs::write(outside.path().join("secret.txt"), format!("{SECRET}\n")).unwrap();
    fs::write(
        outside.path().join("code.ts"),
        format!("export function {SECRET}() {{}}\n"),
    )
    .unwrap();
    symlink(outside.path(), repo.path().join("out")).unwrap();
    symlink(
        outside.path().join("secret.txt"),
        repo.path().join("secret.txt"),
    )
    .unwrap();
    fs::write(repo.path().join("inside.txt"), "hello\n").unwrap();
    let ws = Workspace::new(repo.path().to_string_lossy().to_string()).unwrap();
    Fixture {
        _repo: repo,
        outside,
        ws,
    }
}

fn assert_outside(err: EngineError, what: &str) {
    assert!(
        matches!(err.code, ErrorCode::PathOutsideRoot),
        "{what}: expected PATH_OUTSIDE_ROOT, got {:?}: {} {:?}",
        err.code,
        err.message,
        err.details
    );
}

/// The outside directory must be exactly as the fixture created it.
fn assert_outside_untouched(f: &Fixture) {
    let mut names: Vec<_> = fs::read_dir(f.outside.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
        .collect();
    names.sort();
    assert_eq!(names, ["code.ts", "secret.txt"]);
    assert_eq!(
        fs::read_to_string(f.outside.path().join("secret.txt")).unwrap(),
        format!("{SECRET}\n")
    );
}

#[test]
fn read_file_cannot_escape() {
    let f = fixture();
    for p in ["secret.txt", "out/secret.txt"] {
        let r = ops::read_file::run(
            &f.ws,
            ReadFileArgs {
                file_path: p.into(),
                max_bytes: 100_000,
            },
        );
        assert_outside(r.unwrap_err(), p);
    }
}

#[test]
fn read_excerpt_and_explore_code_cannot_escape() {
    let f = fixture();
    let mut cache = RopeCache::new();
    for p in ["secret.txt", "out/secret.txt"] {
        let r = ops::read_excerpt::run(
            &f.ws,
            &mut cache,
            ReadExcerptArgs {
                file_path: p.into(),
                start_line: 1,
                end_line: 1,
                max_bytes: 1000,
            },
        );
        assert_outside(r.unwrap_err(), p);
    }
    let r = ops::explore_code::run(
        &f.ws,
        &mut cache,
        ExploreCodeArgs {
            file_path: "out/code.ts".into(),
            exported: false,
            max_symbols: 100,
        },
    );
    assert_outside(r.unwrap_err(), "out/code.ts");
}

#[test]
fn read_file_info_cannot_escape() {
    let f = fixture();
    for p in ["secret.txt", "out/secret.txt", "out"] {
        let r = ops::read_file_info::run(
            &f.ws,
            ReadFileInfoArgs {
                file_path: p.into(),
            },
        );
        assert_outside(r.unwrap_err(), p);
    }
}

#[test]
fn list_dir_cannot_escape() {
    let f = fixture();
    let r = ops::list_dir::run(
        &f.ws,
        ListDirArgs {
            dir_path: "out".into(),
            depth: 3,
            include_hidden: true,
            max_entries: 100,
        },
    );
    assert_outside(r.unwrap_err(), "out");

    // Listing the root shows the symlinks but never descends into them.
    let res = ops::list_dir::run(
        &f.ws,
        ListDirArgs {
            dir_path: ".".into(),
            depth: 5,
            include_hidden: true,
            max_entries: 100,
        },
    )
    .unwrap();
    let paths: Vec<_> = res.entries.iter().map(|e| e.path.as_str()).collect();
    assert_eq!(paths, ["inside.txt", "out", "secret.txt"]);
}

#[test]
fn search_text_cannot_escape() {
    let f = fixture();
    let args = |cwd: Option<&str>| SearchTextArgs {
        pattern: SECRET.into(),
        cwd: cwd.map(String::from),
        globs: vec![],
        case_sensitive: None,
        regex: Some(false),
        no_ignore: true,
        max_matches: 100,
        max_per_file: 100,
        max_line_length: 200,
    };
    let res = ops::search_text::run(&f.ws, args(None)).unwrap();
    assert!(res.matches.is_empty(), "{:?}", res.matches);
    assert_outside(
        ops::search_text::run(&f.ws, args(Some("out"))).unwrap_err(),
        "cwd out",
    );
}

#[test]
fn create_file_cannot_escape() {
    let f = fixture();
    for p in ["out/new.txt", "out/sub/new.txt", "secret.txt"] {
        let r = ops::create_file::run(
            &f.ws,
            CreateFileArgs {
                file_path: p.into(),
                contents: "pwned".into(),
                encoding: "utf8".into(),
            },
        );
        assert_outside(r.unwrap_err(), p);
    }
    assert_outside_untouched(&f);
}

#[test]
fn create_directory_cannot_escape() {
    let f = fixture();
    for p in ["out/newdir", "out/a/b/c"] {
        let r = ops::create_directory::run(&f.ws, CreateDirectoryArgs { dir_path: p.into() });
        assert_outside(r.unwrap_err(), p);
    }
    assert_outside_untouched(&f);
}

#[test]
fn apply_patch_cannot_escape() {
    let f = fixture();
    let mut cache = RopeCache::new();
    for p in ["secret.txt", "out/secret.txt"] {
        let r = ops::apply_patch::run(
            &f.ws,
            &mut cache,
            ApplyPatchArgs {
                file_path: p.into(),
                mode: None,
                dry_run: false,
                edits: vec![PatchEdit::Replace {
                    target: PatchRegion {
                        start: PatchAnchor {
                            needle: SECRET.into(),
                            require_unique: None,
                        },
                        end: None,
                        include_end_needle: None,
                    },
                    replacement: "pwned".into(),
                }],
            },
        );
        assert_outside(r.unwrap_err(), p);
    }
    assert_outside_untouched(&f);
}

#[test]
fn delete_file_removes_links_not_targets() {
    let f = fixture();
    // Deleting through a symlinked directory is refused.
    let r = ops::delete_file::run(
        &f.ws,
        DeleteFileArgs {
            file_path: "out/secret.txt".into(),
        },
    );
    assert_outside(r.unwrap_err(), "out/secret.txt");

    // Deleting the symlinks themselves removes only the links.
    for p in ["out", "secret.txt"] {
        ops::delete_file::run(
            &f.ws,
            DeleteFileArgs {
                file_path: p.into(),
            },
        )
        .unwrap();
        assert!(!f.ws.repo_root().join(p).exists());
    }
    assert_outside_untouched(&f);
}

#[test]
fn delete_file_refuses_repo_root() {
    let f = fixture();
    for p in ["", ".", "./"] {
        let r = ops::delete_file::run(
            &f.ws,
            DeleteFileArgs {
                file_path: p.into(),
            },
        );
        assert!(
            matches!(r.unwrap_err().code, ErrorCode::InvalidArgument),
            "{p:?}"
        );
    }
    assert!(Path::new(&f.ws.repo_root().join("inside.txt")).exists());
}

#[test]
fn symlinks_within_the_repo_still_work() {
    let f = fixture();
    let root = f.ws.repo_root();
    fs::create_dir(root.join("real")).unwrap();
    fs::write(root.join("real/f.txt"), "inside-content\n").unwrap();
    symlink("real", root.join("alias")).unwrap();

    let r = ops::read_file::run(
        &f.ws,
        ReadFileArgs {
            file_path: "alias/f.txt".into(),
            max_bytes: 1000,
        },
    )
    .unwrap();
    assert_eq!(r.contents, "inside-content\n");

    ops::create_file::run(
        &f.ws,
        CreateFileArgs {
            file_path: "alias/g.txt".into(),
            contents: "x".into(),
            encoding: "utf8".into(),
        },
    )
    .unwrap();
    assert!(root.join("real/g.txt").exists());
}

#[test]
fn delete_file_on_inside_symlink_keeps_target() {
    let f = fixture();
    let root = f.ws.repo_root();
    fs::create_dir(root.join("real")).unwrap();
    fs::write(root.join("real/f.txt"), "x").unwrap();
    symlink("real", root.join("alias")).unwrap();
    symlink("real/f.txt", root.join("flink")).unwrap();

    for p in ["alias", "flink"] {
        ops::delete_file::run(
            &f.ws,
            DeleteFileArgs {
                file_path: p.into(),
            },
        )
        .unwrap();
        assert!(
            fs::symlink_metadata(root.join(p)).is_err(),
            "{p} still exists"
        );
    }
    assert_eq!(fs::read_to_string(root.join("real/f.txt")).unwrap(), "x");
}
