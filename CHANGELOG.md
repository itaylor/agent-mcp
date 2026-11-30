# Changelog

All notable changes to the Agent MCP Server project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.2.0]

### Security

- **`search_text` could run arbitrary commands on the host.** The pattern was passed to the `rg`
  subprocess as a bare argument, so a pattern such as `--pre=./x.sh` was parsed as ripgrep's
  `--pre` flag and ran `./x.sh` on the host (outside the `docker_shell` container) for every file
  searched. An agent with `docker_shell` could create and `chmod +x` that script in the mounted
  repo. Search no longer spawns a process at all (see below).

- **All file tools are confined to the repo root by a capability** (`cap-std`), replacing the
  previous check-then-open path validation (canonicalize, compare prefix, then open by path). That
  left a window where an agent with `docker_shell` could swap a path component for a symlink
  pointing outside the repo after the check and before the open. Now every open, read, write,
  create, rename, delete and directory walk is resolved relative to a `Dir` handle on the repo
  root; on Linux the kernel enforces it (`openat2` + `RESOLVE_BENEATH`). Applies to `read_file`,
  `read_excerpt`, `explore_code`, `apply_patch`, `create_file`, `create_directory`, `delete_file`,
  `read_file_info`, `list_dir` and `search_text`.
- **`delete_file` could delete the whole repo.** An empty path (or `.`) resolved to the repo root and
  was removed recursively. It is now refused with `INVALID_ARGUMENT`.
- `delete_file` on a symlink removes the link itself. Previously the path was canonicalized first, so
  deleting a symlink deleted its target (a file or a whole directory elsewhere in the repo) and left
  the link.

### Changed

- `docker_shell` runs its container with `--userns=host`. On a Docker daemon with `userns-remap`,
  the container's `--user <uid>:<gid>` was shifted to an unmapped host UID, so the mounted repo was
  read-only inside the container (`npm install`, builds and git all failed). The container keeps
  its own mount, PID and network namespaces; the flag is a no-op on daemons without remapping.
- The `docker_shell` container user gets its own home directory (`HOME=/home/agent-mcp`, a tmpfs
  it owns). The invoking UID usually owns no home in the image (and under `userns-remap` the image's
  home directories show up with shifted owners), so `npm install` failed with `EACCES` on `~/.npm`,
  and likewise any tool that caches under `$HOME`.
- The `docker_shell` container is removed with `docker rm -f` instead of `docker stop`. Its PID 1
  (`sleep infinity`) ignores SIGTERM, so `docker stop` always waited out the 10s grace period,
  which delayed agent-mcp's exit by 10s on every shutdown.
- `list_dir` no longer descends into hidden directories when `includeHidden` is false (it used to
  hide `.git` but still list `.git/config` etc.), and lists entries in name order.
- `apply_patch` writes its temp file under a unique hidden name (it used `<name>.tmp`, overwriting
  any real `foo.tmp` next to `foo.ts`) and keeps the original file's permissions (a patched script
  used to lose its executable bit).
- `read_file` takes the size and the contents from the same open handle and never reads more than
  the limit, even if the file grows in between.
- Errors for paths that resolve outside the root are `PATH_OUTSIDE_ROOT`; a missing file is
  `NOT_FOUND` in every tool.
- **`search_text` runs in-process** using ripgrep's library crates (`ignore`, `grep-regex`,
  `grep-searcher`) instead of spawning `rg`. ripgrep no longer needs to be installed. Behavior is
  the same as before (regex or fixed strings, case-insensitive unless `caseSensitive`, `globs`
  with `!` negation, `noIgnore`, hidden files and binary files skipped, `./`-prefixed paths
  relative to `cwd`), with these differences:
  - results are in sorted path order, so `maxMatches` truncation is deterministic;
  - symlinks are never followed or searched;
  - the directory walk uses the repo-root capability; `.gitignore`/`.ignore` files are read from the
    repo root down (never above it), and the user's global git excludes file is not read;
  - an invalid pattern or glob returns `INVALID_ARGUMENT` (the `SEARCH_FAILED` code is gone);
  - long-line truncation no longer panics on multibyte UTF-8, and the match column is relative
    to the reported (trimmed) text when centering the window.
- Minimum Rust version is now 1.90 (required by rmcp 3).

- **rmcp 3.12** (was 0.15). The server now speaks the current MCP protocol, including the stateless
  `server/discover` probe that newer clients (e.g. `@ai-sdk/mcp` 2.x) send before `initialize`.
  rmcp 0.15 treated that probe as a fatal protocol error and exited, so those clients could not
  connect at all.
- The server now identifies itself as `agent-mcp` with the crate version in `serverInfo` (it
  previously reported rmcp's build info).
- Tool errors are built with `CallToolResult::error`; the result shape seen by clients is unchanged
  apart from the `resultType: "complete"` field added by the newer protocol.
- All dependencies upgraded to their latest stable versions: tree-sitter 0.27 with grammars
  `tree-sitter-typescript` 0.23, `tree-sitter-rust` 0.24, `tree-sitter-java` 0.23 (now loaded via
  their `LANGUAGE` constants), `lru` 0.19, `rand` 0.10, `walkdir` 2.5, `tempfile` 3.27.
  `ropey` stays on 1.x and `libc` on 0.2 because their newer releases are pre-releases.
- Removed the unused `thiserror` dependency.

## [Unreleased]

### Fixed

- **Critical bug in `apply_patch` byte-to-char conversion**: Fixed panic when patching files containing multibyte UTF-8 characters (emoji, CJK characters, etc.). The `byte_to_char_idx` function was incorrectly slicing strings at byte boundaries instead of properly tracking character boundaries, causing crashes on files with non-ASCII content.
  - Added comprehensive tests for UTF-8 character handling in patches
  - All 30 Rust tests now pass including UTF-8 edge cases

### Added

- **Five new MCP operations** for complete file management:
  - `create_directory`: Create directories with automatic parent creation (like `mkdir -p`)
  - `create_file`: Create or overwrite files with UTF-8 content and automatic parent directory creation
  - `read_file_info`: Get file metadata (size, mtime, type, existence) without reading contents
  - `delete_file`: Delete files or directories (recursive for directories)
  - `read_file`: Read entire file contents with hard 100KB limit to prevent memory issues

- **Comprehensive test coverage**:
  - 30 unit tests covering all operations including edge cases
  - Test suite validates UTF-8 handling, path sandboxing, and error conditions
  - Integration test script (`test-mcp.sh`) now tests all 11 operations

- **Node MCP server integration**:
  - All 5 new operations exposed via MCP protocol
  - Proper JSON schema definitions for each tool
  - Consistent error handling and response formatting

### Documentation

- Added TODO comments for deferred improvements:
  - Cache unbounded growth issue (needs LRU eviction in future)
  - `explore_code` exported detection incorrectly marks all class members as exported (affects TypeScript, Rust, and Java)

### Technical Details

#### Bug Fix: UTF-8 Character Boundaries

**Before** (broken):
```rust
for (i, _ch) in chunk.chars().enumerate() {
    if chunk[..i].len() >= offset {  // WRONG: byte slicing with char index
        return char_idx;
    }
}
```

**After** (fixed):
```rust
let mut byte_pos = 0;
for ch in chunk.chars() {
    if byte_pos >= offset {
        return char_idx;
    }
    byte_pos += ch.len_utf8();  // Properly track byte positions
    char_idx += 1;
}
```

#### New Operations Architecture

All new operations follow the established patterns:
- Path sandboxing via `Workspace::resolve_path()`
- Structured error responses with stable error codes
- Comprehensive validation and edge case handling
- Atomic operations where applicable (file writes use temp+rename)

**Operation Sizes**:
- `create_directory`: 126 lines with tests
- `create_file`: 187 lines with tests (includes encoding validation)
- `read_file_info`: 183 lines with tests (includes mtime tracking)
- `delete_file`: 151 lines with tests (handles recursive deletion)
- `read_file`: 233 lines with tests (enforces 100KB hard limit)

### Testing

**Unit Test Results**:
```
test result: ok. 30 passed; 0 failed; 0 ignored; 0 measured
```

**Integration Test Results**:
- All 11 operations tested end-to-end via NDJSON protocol
- Validates filesystem state changes
- Tests error conditions (path traversal, missing files, etc.)
- UTF-8 content handling verified

### Known Limitations

1. **Cache Growth**: The Ropey cache grows unbounded. In long-running sessions with hundreds of files, memory usage will increase without limit. LRU eviction needed.

2. **Exported Detection**: The `explore_code` operation incorrectly marks all members of exported classes/structs as `exported: true`. Only top-level exports should be marked as exported.

3. **No Batching**: Each operation requires a separate request/response round-trip. No support for batch operations.

4. **File Creation Only**: New files can only be created with UTF-8 encoding. No support for binary files or other encodings.

### Performance

- All operations maintain O(1) or O(n) complexity
- File operations are atomic where applicable
- Cache invalidation is efficient (mtime/size comparison only)
- Test suite completes in <2 seconds

## [0.1.0] - Initial Release

### Added

- Initial implementation of Agent MCP Server
- Two-process architecture (Node MCP server + Rust code engine)
- NDJSON protocol over stdin/stdout
- Core operations:
  - `list_dir`: Directory traversal with depth control
  - `search_text`: Regex search via ripgrep
  - `read_excerpt`: Line-range file reading
  - `explore_code`: Tree-sitter symbol extraction
  - `apply_patch`: Anchor-based code editing
- Ropey-based cache with automatic invalidation
- Path sandboxing and security controls
- Support for TypeScript, JavaScript, Rust, and Java code analysis