use super::*;
use tempfile::TempDir;

fn ws() -> (TempDir, Workspace) {
    let t = TempDir::new().unwrap();
    let ws = Workspace::new(t.path().to_string_lossy().to_string()).unwrap();
    (t, ws)
}

#[test]
fn rel_path_normalizes() {
    let (_t, ws) = ws();
    assert_eq!(ws.rel_path("").unwrap(), PathBuf::from("."));
    assert_eq!(ws.rel_path(".").unwrap(), PathBuf::from("."));
    assert_eq!(ws.rel_path("./a/./b").unwrap(), PathBuf::from("a/b"));
}

#[test]
fn rel_path_rejects_absolute_and_traversal() {
    let (_t, ws) = ws();
    for p in ["/etc/passwd", "../x", "a/../../x", "a/.."] {
        let err = ws.rel_path(p).unwrap_err();
        assert!(matches!(err.code, ErrorCode::PathOutsideRoot), "{p}");
    }
}

#[test]
#[cfg(unix)]
fn symlink_escape_is_refused_by_the_capability() {
    let (t, ws) = ws();
    let outside = TempDir::new().unwrap();
    std::fs::write(outside.path().join("secret"), "s").unwrap();
    std::os::unix::fs::symlink(outside.path(), t.path().join("out")).unwrap();
    std::os::unix::fs::symlink(outside.path().join("secret"), t.path().join("s")).unwrap();

    for p in ["out/secret", "s"] {
        let e = ws.dir().read_to_string(p).unwrap_err();
        assert!(is_escape_attempt(&e), "{p}: {e:?}");
        let err = io_error(e, p, "x");
        assert!(matches!(err.code, ErrorCode::PathOutsideRoot), "{p}");
    }
}

#[test]
#[cfg(unix)]
fn symlink_inside_root_is_allowed() {
    let (t, ws) = ws();
    std::fs::create_dir(t.path().join("real")).unwrap();
    std::fs::write(t.path().join("real/f.txt"), "ok").unwrap();
    std::os::unix::fs::symlink("real", t.path().join("alias")).unwrap();
    assert_eq!(ws.dir().read_to_string("alias/f.txt").unwrap(), "ok");
}

#[test]
fn missing_file_maps_to_not_found() {
    let (_t, ws) = ws();
    let e = ws.dir().read_to_string("nope").unwrap_err();
    assert!(matches!(io_error(e, "nope", "x").code, ErrorCode::NotFound));
}
