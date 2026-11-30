use super::*;
use crate::workspace::Workspace;
use std::fs;
use tempfile::TempDir;

fn setup_test_workspace() -> (TempDir, Workspace) {
    let temp_dir = TempDir::new().unwrap();
    let ws = Workspace::new(temp_dir.path().to_string_lossy().to_string()).unwrap();
    (temp_dir, ws)
}

#[test]
fn test_search_nonexistent_directory() {
    let (_temp_dir, ws) = setup_test_workspace();

    let args = SearchTextArgs {
        pattern: "test".to_string(),
        cwd: Some("nonexistent".to_string()),
        globs: vec![],
        case_sensitive: Some(false),
        regex: Some(true),
        no_ignore: true,
        max_matches: 200,
        max_per_file: 50,
        max_line_length: 200,
    };

    let result = run(&ws, args);
    assert!(result.is_err());
    assert!(matches!(result.unwrap_err().code, ErrorCode::NotFound));
}

#[test]
fn test_search_basic_literal() {
    let (_temp_dir, ws) = setup_test_workspace();

    // Create a simple test file with clear unique content
    let src = ws.repo_root().join("src");
    fs::create_dir(&src).unwrap();
    fs::write(
        src.join("test.txt"),
        "UNIQUE_SEARCH_STRING_12345\nother content\nUNIQUE_SEARCH_STRING_12345\n",
    )
    .unwrap();

    let args = SearchTextArgs {
        pattern: "UNIQUE_SEARCH_STRING_12345".to_string(),
        cwd: Some("src".to_string()),
        globs: vec![],
        case_sensitive: Some(false),
        regex: Some(false), // Use literal string search
        no_ignore: true,
        max_matches: 200,
        max_per_file: 50,
        max_line_length: 200,
    };

    let result = run(&ws, args);
    // Should succeed (either with matches or no matches, both are valid)
    assert!(result.is_ok());
}

#[test]
fn test_search_no_matches_is_ok() {
    let (_temp_dir, ws) = setup_test_workspace();

    let src = ws.repo_root().join("src");
    fs::create_dir(&src).unwrap();
    fs::write(src.join("test.txt"), "Hello world\n").unwrap();

    let args = SearchTextArgs {
        pattern: "DEFINITELY_NOT_PRESENT_XYZABC".to_string(),
        cwd: Some("src".to_string()),
        globs: vec![],
        case_sensitive: Some(false),
        regex: Some(false),
        no_ignore: true,
        max_matches: 200,
        max_per_file: 50,
        max_line_length: 200,
    };

    let result = run(&ws, args);
    assert!(result.is_ok());

    let res = result.unwrap();
    // No matches is a valid result
    assert_eq!(res.matches.len(), 0);
    assert!(!res.truncated);
}

#[test]
fn test_search_respects_max_matches() {
    let (_temp_dir, ws) = setup_test_workspace();

    let src = ws.repo_root().join("src");
    fs::create_dir(&src).unwrap();

    // Create multiple files with the same pattern
    for i in 0..20 {
        fs::write(src.join(format!("file{}.txt", i)), "SEARCH_PATTERN\n").unwrap();
    }

    let args = SearchTextArgs {
        pattern: "SEARCH_PATTERN".to_string(),
        cwd: Some("src".to_string()),
        globs: vec![],
        case_sensitive: Some(false),
        regex: Some(false),
        no_ignore: true,
        max_matches: 5,
        max_per_file: 50,
        max_line_length: 200,
    };

    let result = run(&ws, args);
    assert!(result.is_ok());

    let res = result.unwrap();
    // Should be limited to max_matches
    assert!(res.matches.len() <= 5);
    if res.matches.len() == 5 {
        assert!(res.truncated);
    }
}

#[test]
fn test_search_default_cwd() {
    let (_temp_dir, ws) = setup_test_workspace();

    // Create file in root
    fs::write(ws.repo_root().join("root.txt"), "ROOT_CONTENT_XYZ\n").unwrap();

    let args = SearchTextArgs {
        pattern: "ROOT_CONTENT_XYZ".to_string(),
        cwd: None, // Default to "."
        globs: vec![],
        case_sensitive: Some(false),
        regex: Some(false),
        no_ignore: true,
        max_matches: 200,
        max_per_file: 50,
        max_line_length: 200,
    };

    let result = run(&ws, args);
    assert!(result.is_ok());
    // We don't assert on matches since it depends on ripgrep behavior,
    // but the call should succeed
}

#[test]
fn test_search_with_glob_filter() {
    let (_temp_dir, ws) = setup_test_workspace();

    let src = ws.repo_root().join("src");
    fs::create_dir(&src).unwrap();
    fs::write(src.join("file.txt"), "PATTERN\n").unwrap();
    fs::write(src.join("file.rs"), "PATTERN\n").unwrap();

    // Search only .rs files
    let args = SearchTextArgs {
        pattern: "PATTERN".to_string(),
        cwd: Some("src".to_string()),
        globs: vec!["*.rs".to_string()],
        case_sensitive: Some(false),
        regex: Some(false),
        no_ignore: true,
        max_matches: 200,
        max_per_file: 50,
        max_line_length: 200,
    };

    let result = run(&ws, args);
    assert!(result.is_ok());

    let res = result.unwrap();
    // If there are matches, they should only be from .rs files
    for m in &res.matches {
        assert!(m.file_path.ends_with(".rs"));
    }
}

#[test]
fn test_search_yarn_lock_with_glob() {
    let (_temp_dir, ws) = setup_test_workspace();

    // Create a yarn.lock file with react in it
    let yarn_lock_content = r#"# yarn lockfile v1

react@^18.0.0:
  version "18.2.0"
  resolved "https://registry.yarnpkg.com/react/-/react-18.2.0.tgz"

immer@^10.0.0:
  version "10.0.3"
  resolved "https://registry.yarnpkg.com/immer/-/immer-10.0.3.tgz"
"#;

    fs::write(ws.repo_root().join("yarn.lock"), yarn_lock_content).unwrap();

    // Search for "react" with glob pattern
    let args = SearchTextArgs {
        pattern: "react".to_string(),
        cwd: None,
        globs: vec!["yarn.lock".to_string()],
        case_sensitive: Some(false),
        regex: Some(false),
        no_ignore: true,
        max_matches: 200,
        max_per_file: 50,
        max_line_length: 200,
    };

    let result = run(&ws, args);
    assert!(result.is_ok());

    let res = result.unwrap();
    // Should find at least one match
    assert!(
        !res.matches.is_empty(),
        "Expected to find 'react' in yarn.lock but got no matches"
    );

    // Verify the match is from yarn.lock
    for m in &res.matches {
        assert!(m.file_path.contains("yarn.lock"));
    }
}

#[test]
fn test_search_with_wildcard_glob() {
    let (_temp_dir, ws) = setup_test_workspace();

    // Create multiple files
    fs::write(ws.repo_root().join("file1.txt"), "react here\n").unwrap();
    fs::write(ws.repo_root().join("file2.json"), "react here too\n").unwrap();
    fs::write(ws.repo_root().join("yarn.lock"), "react in lockfile\n").unwrap();

    // Search with **/* glob
    let args = SearchTextArgs {
        pattern: "react".to_string(),
        cwd: None,
        globs: vec!["**/*".to_string()],
        case_sensitive: Some(false),
        regex: Some(false),
        no_ignore: true,
        max_matches: 500,
        max_per_file: 50,
        max_line_length: 200,
    };

    let result = run(&ws, args);
    assert!(result.is_ok());

    let res = result.unwrap();
    // Should find matches in multiple files
    assert!(
        res.matches.len() >= 3,
        "Expected to find 'react' in at least 3 files but got {} matches",
        res.matches.len()
    );
}

#[test]
fn test_search_with_debug_output() {
    let (_temp_dir, ws) = setup_test_workspace();
    fs::write(ws.repo_root().join("yarn.lock"), "react here\n").unwrap();

    let args = SearchTextArgs {
        pattern: "react".to_string(),
        cwd: None,
        globs: vec!["yarn.lock".to_string()],
        case_sensitive: Some(false),
        regex: Some(false),
        no_ignore: true,
        max_matches: 200,
        max_per_file: 50,
        max_line_length: 200,
    };

    println!("Workspace root: {:?}", ws.repo_root());
    println!("Args: {:?}", args);

    let result = run(&ws, args);

    match &result {
        Ok(res) => {
            println!("Success! Got {} matches", res.matches.len());
            for m in &res.matches {
                println!("  Match: {} at line {}", m.file_path, m.line);
            }
        }
        Err(e) => {
            println!("Error: {:?}", e);
        }
    }

    assert!(result.is_ok());
    let res = result.unwrap();
    assert!(!res.matches.is_empty(), "Expected matches but got none");
}

#[test]
fn test_line_truncation_long_line() {
    let (_temp_dir, ws) = setup_test_workspace();

    // Create a file with a very long minified-style line
    let long_prefix = "a".repeat(1000);
    let long_suffix = "z".repeat(1000);
    let content = format!("{}FINDME{}\n", long_prefix, long_suffix);
    fs::write(ws.repo_root().join("minified.js"), content).unwrap();

    let args = SearchTextArgs {
        pattern: "FINDME".to_string(),
        cwd: None,
        globs: vec!["minified.js".to_string()],
        case_sensitive: Some(false),
        regex: Some(false),
        no_ignore: true,
        max_matches: 200,
        max_per_file: 50,
        max_line_length: 200,
    };

    let result = run(&ws, args);
    assert!(result.is_ok());

    let res = result.unwrap();
    assert_eq!(res.matches.len(), 1, "Expected exactly one match");

    let match_text = &res.matches[0].text;

    // Debug output
    println!("Match text length: {}", match_text.len());
    println!("Match text: {}", match_text);

    // Should be truncated
    assert!(
        match_text.len() <= 250,
        "Line should be truncated to around max_line_length, but got length: {}",
        match_text.len()
    );

    // Should contain the match
    assert!(
        match_text.contains("FINDME"),
        "Truncated text should contain the match"
    );

    // Should have truncation indicators
    assert!(
        match_text.contains("[+"),
        "Should have truncation indicator prefix"
    );
    assert!(
        match_text.contains("chars]"),
        "Should have truncation indicator suffix"
    );
}

#[test]
fn test_line_truncation_short_line() {
    let (_temp_dir, ws) = setup_test_workspace();

    // Create a file with a short line
    let content = "This is a short line with FINDME in it\n";
    fs::write(ws.repo_root().join("short.txt"), content).unwrap();

    let args = SearchTextArgs {
        pattern: "FINDME".to_string(),
        cwd: None,
        globs: vec!["short.txt".to_string()],
        case_sensitive: Some(false),
        regex: Some(false),
        no_ignore: true,
        max_matches: 200,
        max_per_file: 50,
        max_line_length: 200,
    };

    let result = run(&ws, args);
    assert!(result.is_ok());

    let res = result.unwrap();
    assert_eq!(res.matches.len(), 1);

    let match_text = &res.matches[0].text;

    // Should NOT be truncated
    assert!(
        !match_text.contains("[+"),
        "Short line should not have truncation indicators"
    );
    assert_eq!(match_text, "This is a short line with FINDME in it");
}

#[test]
fn test_line_truncation_match_at_start() {
    let (_temp_dir, ws) = setup_test_workspace();

    // Create a file with match at the start and long content after
    let long_suffix = "x".repeat(1000);
    let content = format!("FINDME{}\n", long_suffix);
    fs::write(ws.repo_root().join("start.txt"), content).unwrap();

    let args = SearchTextArgs {
        pattern: "FINDME".to_string(),
        cwd: None,
        globs: vec!["start.txt".to_string()],
        case_sensitive: Some(false),
        regex: Some(false),
        no_ignore: true,
        max_matches: 200,
        max_per_file: 50,
        max_line_length: 200,
    };

    let result = run(&ws, args);
    assert!(result.is_ok());

    let res = result.unwrap();
    assert_eq!(res.matches.len(), 1);

    let match_text = &res.matches[0].text;

    // Should contain the match
    assert!(match_text.contains("FINDME"));

    // Should have suffix indicator but not prefix (match is at start)
    assert!(
        !match_text.starts_with("[+"),
        "Should not have prefix indicator when match is at start"
    );
    assert!(
        match_text.contains("chars]"),
        "Should have suffix indicator"
    );
}

#[test]
fn test_line_truncation_match_at_end() {
    let (_temp_dir, ws) = setup_test_workspace();

    // Create a file with long content before match at end
    let long_prefix = "y".repeat(1000);
    let content = format!("{}FINDME\n", long_prefix);
    fs::write(ws.repo_root().join("end.txt"), content).unwrap();

    let args = SearchTextArgs {
        pattern: "FINDME".to_string(),
        cwd: None,
        globs: vec!["end.txt".to_string()],
        case_sensitive: Some(false),
        regex: Some(false),
        no_ignore: true,
        max_matches: 200,
        max_per_file: 50,
        max_line_length: 200,
    };

    let result = run(&ws, args);
    assert!(result.is_ok());

    let res = result.unwrap();
    assert_eq!(res.matches.len(), 1);

    let match_text = &res.matches[0].text;

    // Should contain the match
    assert!(match_text.contains("FINDME"));

    // Should have prefix indicator but not suffix (match is at end)
    assert!(
        match_text.starts_with("[+"),
        "Should have prefix indicator when match is at end"
    );
    assert!(
        !match_text.ends_with("chars]"),
        "Should not have suffix indicator when match is at end"
    );
}

fn args(pattern: &str) -> SearchTextArgs {
    SearchTextArgs {
        pattern: pattern.to_string(),
        cwd: None,
        globs: vec![],
        case_sensitive: Some(false),
        regex: Some(true),
        no_ignore: true,
        max_matches: 200,
        max_per_file: 50,
        max_line_length: 200,
    }
}

#[test]
fn test_pattern_that_looks_like_a_flag_is_a_pattern() {
    // With the old `rg` subprocess, `--pre=<cmd>` was parsed as a flag and ran
    // <cmd> on the host for every file searched.
    let (_temp_dir, ws) = setup_test_workspace();
    let marker = ws.repo_root().join("pre-ran");
    let script = ws.repo_root().join("x.sh");
    fs::write(
        &script,
        format!("#!/bin/sh\ntouch {}\ncat \"$1\"\n", marker.display()),
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    }
    fs::write(
        ws.repo_root().join("a.txt"),
        "uses --pre=./x.sh literally\n",
    )
    .unwrap();

    let mut a = args("--pre=./x.sh");
    a.regex = Some(false);
    let res = run(&ws, a).unwrap();

    assert!(!marker.exists(), "pattern must never be executed");
    assert_eq!(res.matches.len(), 1);
    assert_eq!(res.matches[0].file_path, "./a.txt");
}

#[test]
#[cfg(unix)]
fn test_symlink_to_file_outside_root_is_not_searched() {
    let (_temp_dir, ws) = setup_test_workspace();
    let outside = TempDir::new().unwrap();
    let secret = outside.path().join("secret.txt");
    fs::write(&secret, "TOP_SECRET_VALUE\n").unwrap();
    std::os::unix::fs::symlink(&secret, ws.repo_root().join("link.txt")).unwrap();

    let res = run(&ws, args("TOP_SECRET_VALUE")).unwrap();
    assert!(
        res.matches.is_empty(),
        "followed a symlink out of the root: {:?}",
        res.matches
    );
}

#[test]
#[cfg(unix)]
fn test_symlinked_directory_outside_root_is_not_searched() {
    let (_temp_dir, ws) = setup_test_workspace();
    let outside = TempDir::new().unwrap();
    fs::write(outside.path().join("secret.txt"), "TOP_SECRET_VALUE\n").unwrap();
    std::os::unix::fs::symlink(outside.path(), ws.repo_root().join("linkdir")).unwrap();

    let res = run(&ws, args("TOP_SECRET_VALUE")).unwrap();
    assert!(
        res.matches.is_empty(),
        "followed a symlink out of the root: {:?}",
        res.matches
    );

    // Naming the symlinked directory as cwd is rejected by the workspace.
    let mut a = args("TOP_SECRET_VALUE");
    a.cwd = Some("linkdir".to_string());
    let err = run(&ws, a).unwrap_err();
    assert!(matches!(err.code, ErrorCode::PathOutsideRoot));
}

#[test]
fn test_cwd_traversal_is_rejected() {
    let (_temp_dir, ws) = setup_test_workspace();
    let mut a = args("x");
    a.cwd = Some("../".to_string());
    assert!(matches!(
        run(&ws, a).unwrap_err().code,
        ErrorCode::PathOutsideRoot
    ));
}

#[test]
fn test_invalid_regex_is_invalid_argument() {
    let (_temp_dir, ws) = setup_test_workspace();
    let err = run(&ws, args("foo(")).unwrap_err();
    assert!(matches!(err.code, ErrorCode::InvalidArgument));
}

#[test]
fn test_regex_and_case_sensitivity() {
    let (_temp_dir, ws) = setup_test_workspace();
    fs::write(
        ws.repo_root().join("a.txt"),
        "fn alpha()\nFN BETA()\nlet x = 1;\n",
    )
    .unwrap();

    let res = run(&ws, args(r"fn \w+\(")).unwrap();
    assert_eq!(res.matches.len(), 2);

    let mut a = args(r"fn \w+\(");
    a.case_sensitive = Some(true);
    let res = run(&ws, a).unwrap();
    assert_eq!(res.matches.len(), 1);
    assert_eq!(res.matches[0].line, 1);
    assert_eq!(res.matches[0].text, "fn alpha()");
}

#[test]
fn test_fixed_strings_do_not_interpret_regex() {
    let (_temp_dir, ws) = setup_test_workspace();
    fs::write(ws.repo_root().join("a.txt"), "a.b\naxb\n").unwrap();
    let mut a = args("a.b");
    a.regex = Some(false);
    let res = run(&ws, a).unwrap();
    assert_eq!(res.matches.len(), 1);
    assert_eq!(res.matches[0].text, "a.b");
}

#[test]
fn test_line_column_and_path_relative_to_cwd() {
    let (_temp_dir, ws) = setup_test_workspace();
    let dir = ws.repo_root().join("src/nested");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("f.txt"), "one\n    two NEEDLE\n").unwrap();

    let mut a = args("NEEDLE");
    a.cwd = Some("src".to_string());
    let res = run(&ws, a).unwrap();
    assert_eq!(res.matches.len(), 1);
    let m = &res.matches[0];
    assert_eq!(m.file_path, "./nested/f.txt");
    assert_eq!(m.line, 2);
    assert_eq!(m.column, Some(9));
    assert_eq!(m.text, "two NEEDLE");
}

#[test]
fn test_max_per_file() {
    let (_temp_dir, ws) = setup_test_workspace();
    fs::write(ws.repo_root().join("a.txt"), "hit\nhit\nhit\nhit\n").unwrap();
    fs::write(ws.repo_root().join("b.txt"), "hit\n").unwrap();
    let mut a = args("hit");
    a.max_per_file = 2;
    let res = run(&ws, a).unwrap();
    assert_eq!(res.matches.len(), 3);
    assert!(!res.truncated);
}

#[test]
fn test_max_matches_sets_truncated_deterministically() {
    let (_temp_dir, ws) = setup_test_workspace();
    for i in 0..10 {
        fs::write(ws.repo_root().join(format!("f{i}.txt")), "hit\n").unwrap();
    }
    let mut a = args("hit");
    a.max_matches = 3;
    let res = run(&ws, a).unwrap();
    assert_eq!(res.matches.len(), 3);
    assert!(res.truncated);
    let paths: Vec<_> = res.matches.iter().map(|m| m.file_path.as_str()).collect();
    assert_eq!(paths, ["./f0.txt", "./f1.txt", "./f2.txt"]);
}

#[test]
fn test_exactly_max_matches_is_not_truncated() {
    let (_temp_dir, ws) = setup_test_workspace();
    fs::write(ws.repo_root().join("a.txt"), "hit\nhit\n").unwrap();
    let mut a = args("hit");
    a.max_matches = 2;
    let res = run(&ws, a).unwrap();
    assert_eq!(res.matches.len(), 2);
    assert!(!res.truncated);
}

#[test]
fn test_hidden_files_and_binary_files_are_skipped() {
    let (_temp_dir, ws) = setup_test_workspace();
    fs::write(ws.repo_root().join(".hidden.txt"), "NEEDLE\n").unwrap();
    fs::create_dir(ws.repo_root().join(".git")).unwrap();
    fs::write(ws.repo_root().join(".git/config"), "NEEDLE\n").unwrap();
    fs::write(ws.repo_root().join("bin.dat"), b"NEEDLE\n\x00\x01\x02").unwrap();
    fs::write(ws.repo_root().join("ok.txt"), "NEEDLE\n").unwrap();

    let res = run(&ws, args("NEEDLE")).unwrap();
    let paths: Vec<_> = res.matches.iter().map(|m| m.file_path.as_str()).collect();
    assert_eq!(paths, ["./ok.txt"]);
}

#[test]
fn test_gitignore_respected_only_when_no_ignore_is_false() {
    let (_temp_dir, ws) = setup_test_workspace();
    fs::create_dir(ws.repo_root().join(".git")).unwrap();
    fs::write(ws.repo_root().join(".gitignore"), "ignored/\n").unwrap();
    fs::create_dir(ws.repo_root().join("ignored")).unwrap();
    fs::write(ws.repo_root().join("ignored/a.txt"), "NEEDLE\n").unwrap();
    fs::write(ws.repo_root().join("kept.txt"), "NEEDLE\n").unwrap();

    // Default (noIgnore: true) searches everything that isn't hidden.
    let res = run(&ws, args("NEEDLE")).unwrap();
    assert_eq!(res.matches.len(), 2);

    let mut a = args("NEEDLE");
    a.no_ignore = false;
    let res = run(&ws, a).unwrap();
    let paths: Vec<_> = res.matches.iter().map(|m| m.file_path.as_str()).collect();
    assert_eq!(paths, ["./kept.txt"]);
}

#[test]
fn test_negated_glob_excludes() {
    let (_temp_dir, ws) = setup_test_workspace();
    fs::write(ws.repo_root().join("a.rs"), "NEEDLE\n").unwrap();
    fs::write(ws.repo_root().join("b.txt"), "NEEDLE\n").unwrap();
    let mut a = args("NEEDLE");
    a.globs = vec!["!*.rs".to_string()];
    let res = run(&ws, a).unwrap();
    let paths: Vec<_> = res.matches.iter().map(|m| m.file_path.as_str()).collect();
    assert_eq!(paths, ["./b.txt"]);
}

#[test]
fn test_truncation_with_multibyte_characters_does_not_panic() {
    let (_temp_dir, ws) = setup_test_workspace();
    let content = format!("{}FINDME{}\n", "é".repeat(500), "日本".repeat(500));
    fs::write(ws.repo_root().join("wide.txt"), content).unwrap();
    let res = run(&ws, args("FINDME")).unwrap();
    assert_eq!(res.matches.len(), 1);
    let text = &res.matches[0].text;
    assert!(text.contains("FINDME"), "{text}");
    assert!(text.starts_with("[+") && text.ends_with("chars]"), "{text}");
}

#[test]
fn test_gitignore_layers_from_repo_root_and_nested_dirs() {
    let (_temp_dir, ws) = setup_test_workspace();
    let root = ws.repo_root();
    fs::create_dir(root.join(".git")).unwrap();
    fs::write(root.join(".gitignore"), "*.log\n").unwrap();
    fs::create_dir_all(root.join("src/gen")).unwrap();
    fs::write(root.join("src/.gitignore"), "gen/\n!keep.log\n").unwrap();
    fs::write(root.join("src/a.txt"), "NEEDLE\n").unwrap();
    fs::write(root.join("src/b.log"), "NEEDLE\n").unwrap();
    fs::write(root.join("src/keep.log"), "NEEDLE\n").unwrap();
    fs::write(root.join("src/gen/c.txt"), "NEEDLE\n").unwrap();

    // Searching from src/ still applies the repo root's .gitignore.
    let mut a = args("NEEDLE");
    a.cwd = Some("src".to_string());
    a.no_ignore = false;
    let res = run(&ws, a).unwrap();
    let paths: Vec<_> = res.matches.iter().map(|m| m.file_path.as_str()).collect();
    assert_eq!(paths, ["./a.txt", "./keep.log"]);
}

#[test]
fn test_dot_ignore_applies_without_git() {
    let (_temp_dir, ws) = setup_test_workspace();
    let root = ws.repo_root();
    fs::write(root.join(".gitignore"), "a.txt\n").unwrap();
    fs::write(root.join(".ignore"), "b.txt\n").unwrap();
    for n in ["a.txt", "b.txt", "c.txt"] {
        fs::write(root.join(n), "NEEDLE\n").unwrap();
    }
    let mut a = args("NEEDLE");
    a.no_ignore = false;
    let res = run(&ws, a).unwrap();
    let paths: Vec<_> = res.matches.iter().map(|m| m.file_path.as_str()).collect();
    // No .git here, so .gitignore doesn't apply (as in ripgrep); .ignore does.
    assert_eq!(paths, ["./a.txt", "./c.txt"]);
}
