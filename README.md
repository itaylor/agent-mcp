# Agent MCP Server

A high-performance MCP (Model Context Protocol) server for code operations, designed for LLM agentic workflows. Provides file system navigation, text search, code analysis, intelligent patch application, and isolated Docker shell execution — all in a single Rust binary.

## Why does this exist?

It's my belief that the best Agentic Coding UI may not be the terminal or the IDE, but something else that we haven't seen yet.  Whatever that other UI paradigm may be, the agents operating within it will need a set of tools to be able to do the basic functions of searching, exploring, reading and writing code.  This MCP server seeks to provide those basic, low-level tools.

## Architecture

A single Rust binary that speaks the MCP stdio protocol directly via [`rmcp`](https://github.com/modelcontextprotocol/rust-sdk).

- **MCP transport**: stdio (JSON-RPC over stdin/stdout)
- **File cache**: Ropey-based rope cache with (mtime, size) invalidation
- **Search**: in-process, using ripgrep's library crates (`ignore`, `grep-regex`, `grep-searcher`); no `rg` binary needed
- **Code parsing**: tree-sitter (TypeScript/JavaScript, Rust, Java)
- **Docker isolation**: persistent container managed internally
- **Filesystem confinement**: every file tool (including search, `list_dir` and `explore_code`) goes
  through a [`cap-std`](https://github.com/bytecodealliance/cap-std) `Dir` capability opened on
  `REPO_ROOT`. Paths that would leave it — absolute paths, `..`, or symlinks pointing outside, at
  any position in the path — are refused with `PATH_OUTSIDE_ROOT`. On Linux this is enforced by the
  kernel (`openat2` with `RESOLVE_BENEATH`), so a symlink swapped in between a check and an open
  can't escape either. Symlinks that stay inside the repo work normally; `delete_file` on a symlink
  removes the link, not its target. Only `docker_shell` runs commands, and it does so in the
  container.

## Tools

| Tool | Description |
|------|-------------|
| `list_dir` | Directory tree listing with depth control and hidden file filtering |
| `search_text` | Fast regex/literal text search (ripgrep's engine, in-process) |
| `read_excerpt` | Read specific line ranges from files (hard limit: 100KB) |
| `read_file` | Read entire file contents (hard limit: 100KB) |
| `explore_code` | Extract code symbols using tree-sitter |
| `apply_patch` | Anchor-based code editing with drift detection |
| `create_directory` | Create directories with automatic parent creation |
| `create_file` | Create or overwrite files with UTF-8 content |
| `read_file_info` | Get file metadata without reading contents |
| `delete_file` | Delete files or directories recursively |
| `docker_shell` | Execute commands in a persistent isolated Docker container |

## Prerequisites

- **Rust**: 1.90+ with Cargo (required by rmcp 3)
- **Docker**: Required for `docker_shell` tool only

## Build

```bash
cargo build --release
```

The binary will be at `target/release/agent-mcp`.

### Cross-compilation

The `.cargo/config.toml` sets up linkers for common cross targets. Install the appropriate toolchain first:

```bash
# Linux x86_64 musl (static)
rustup target add x86_64-unknown-linux-musl
sudo apt install musl-tools
cargo build --release --target x86_64-unknown-linux-musl

# Linux aarch64 GNU
rustup target add aarch64-unknown-linux-gnu
sudo apt install gcc-aarch64-linux-gnu
cargo build --release --target aarch64-unknown-linux-gnu

# Linux aarch64 musl — use cross
cargo install cross
cross build --release --target aarch64-unknown-linux-musl
```

## Usage

```bash
# Point at a repo root (default: current directory)
REPO_ROOT=/path/to/repo ./agent-mcp

# Or pass it as an argument
./agent-mcp /path/to/repo
```

### Environment Variables

| Variable | Default | Description |
|----------|---------|-------------|
| `REPO_ROOT` | `.` | Root directory for all file operations |
| `AGENT_MCP_DOCKER_IMAGE` | `ubuntu:24.04` | Docker image for `docker_shell` |
| `AGENT_MCP_CACHE_MB` | `128` | Maximum memory (in MB) for the rope file cache. When the limit is reached, least-recently-used files are evicted. A single file larger than the limit is always kept. |

### MCP Client Configuration

```json
{
  "mcpServers": {
    "agent-mcp": {
      "command": "/path/to/agent-mcp",
      "args": ["/path/to/target/repository"],
      "env": {
        "REPO_ROOT": "/path/to/target/repository"
      }
    }
  }
}
```

## Development

```bash
# Run all tests
cargo test

# Lint
cargo clippy -- -D warnings

# Format
cargo fmt
```

The `docker_shell` tests detect Docker availability at runtime and self-skip when it's absent, so `cargo test` works without Docker.

## Install from Releases

Pre-built binaries are available on the [GitHub Releases page](https://github.com/itaylor/agent-mcp/releases).

**Linux / macOS** — download, extract, and place the binary in your `PATH`:

```bash
# Example for Linux x86_64 musl (static, no libc dependency)
curl -L https://github.com/itaylor/agent-mcp/releases/latest/download/agent-mcp-<VERSION>-x86_64-unknown-linux-musl.tar.gz \
  | tar xz
chmod +x agent-mcp
sudo mv agent-mcp /usr/local/bin/
```

Replace `<VERSION>` with the release tag (e.g. `v0.1.0`) and the target triple with one from the table below.

**Windows** — download the `.zip` for your architecture, extract `agent-mcp.exe`, and add it to a directory on your `PATH`.

### Available targets

| Target | Archive | Description |
|--------|---------|-------------|
| `x86_64-unknown-linux-gnu` | `.tar.gz` | Linux x86_64 (glibc) |
| `x86_64-unknown-linux-musl` | `.tar.gz` | Linux x86_64 (static musl) |
| `aarch64-unknown-linux-gnu` | `.tar.gz` | Linux ARM64 (glibc) |
| `aarch64-unknown-linux-musl` | `.tar.gz` | Linux ARM64 (static musl) |
| `x86_64-pc-windows-msvc` | `.zip` | Windows x86_64 |
| `aarch64-pc-windows-msvc` | `.zip` | Windows ARM64 |

## Error Codes

| Code | Meaning |
|------|---------|
| `INVALID_ARGUMENT` | Bad input parameters |
| `NOT_FOUND` | File or directory not found |
| `PATH_OUTSIDE_ROOT` | Path is absolute, uses `..`, or resolves outside `REPO_ROOT` (e.g. via a symlink) |
| `DRIFT_DETECTED` | Anchor not found or file changed unexpectedly |
| `PARSE_FAILED` | tree-sitter parsing failed |
| `IO_ERROR` | Filesystem operation failed |
| `INTERNAL` | Unexpected error |

## License

[MIT](LICENSE.md)
