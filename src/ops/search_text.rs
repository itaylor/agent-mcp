//! In-process text search built on ripgrep's library crates (`grep-regex` +
//! `grep-searcher` for matching, `ignore` for `.gitignore`/`.ignore` rules and
//! glob overrides).
//!
//! Confinement: the directory walk goes through `cap_std::fs::Dir` handles
//! derived from the repo-root capability, so neither listing nor reading can
//! leave the repo root, and nothing is spawned (user input is never parsed as
//! command-line flags). Symlinks are not followed or searched.
//!
//! Ignore rules follow ripgrep's defaults with one deliberate difference: the
//! user's global git excludes file (outside the repo) is not read. Ignore files
//! are read from the repo root down to the search directory, never above the
//! repo root.

use crate::protocol::{EngineError, ErrorCode, SearchMatch, SearchTextArgs, SearchTextResult};
use crate::workspace::{io_error, Workspace};
use cap_std::fs::Dir;
use grep_matcher::Matcher;
use grep_regex::{RegexMatcher, RegexMatcherBuilder};
use grep_searcher::{BinaryDetection, Searcher, SearcherBuilder, Sink, SinkMatch};
use ignore::gitignore::{Gitignore, GitignoreBuilder};
use ignore::overrides::{Override, OverrideBuilder};
use ignore::Match;
use serde_json::json;
use std::io;
use std::path::{Path, PathBuf};

pub fn run(ws: &Workspace, args: SearchTextArgs) -> Result<SearchTextResult, EngineError> {
    let cwd = args.cwd.as_deref().unwrap_or(".");
    let rel = ws.rel_path(cwd)?;

    let search_dir = ws.dir().open_dir(&rel).map_err(|e| {
        if e.kind() == io::ErrorKind::NotFound {
            EngineError::new(ErrorCode::NotFound, "Search directory not found")
                .with_details(json!({ "cwd": cwd }))
        } else {
            io_error(e, cwd, "Failed to open search directory")
        }
    })?;

    let matcher = RegexMatcherBuilder::new()
        .case_insensitive(args.case_sensitive != Some(true))
        .fixed_strings(args.regex == Some(false))
        .line_terminator(Some(b'\n'))
        .build(&args.pattern)
        .map_err(|e| {
            EngineError::new(ErrorCode::InvalidArgument, "Invalid search pattern")
                .with_details(json!({ "pattern": args.pattern, "error": e.to_string() }))
        })?;

    // Ignore/glob matchers work on paths only (no I/O); they are given the
    // host path of each entry so the matchers' roots line up.
    let search_vpath = ws.repo_root().join(&rel);
    let mut overrides = OverrideBuilder::new(&search_vpath);
    for glob in &args.globs {
        overrides.add(glob).map_err(|e| {
            EngineError::new(ErrorCode::InvalidArgument, "Invalid glob")
                .with_details(json!({ "glob": glob, "error": e.to_string() }))
        })?;
    }
    let overrides = overrides.build().map_err(|e| {
        EngineError::new(ErrorCode::InvalidArgument, "Invalid glob")
            .with_details(json!({ "globs": args.globs, "error": e.to_string() }))
    })?;

    let mut walk = Walk {
        respect_ignores: !args.no_ignore,
        overrides,
        layers: Vec::new(),
        in_git: false,
        matcher: &matcher,
        searcher: SearcherBuilder::new()
            .line_number(true)
            .binary_detection(BinaryDetection::quit(0))
            .build(),
        args: &args,
        matches: Vec::new(),
        truncated: false,
    };

    // Load ignore files from the repo root down to the search directory.
    if walk.respect_ignores {
        let mut dir = ws
            .dir()
            .try_clone()
            .map_err(|e| io_error(e, cwd, "Failed to open repo root"))?;
        let mut vpath = ws.repo_root().to_path_buf();
        walk.push_layer(&dir, &vpath);
        for part in rel.components().filter(|c| c.as_os_str() != ".") {
            dir = dir
                .open_dir(part)
                .map_err(|e| io_error(e, cwd, "Failed to open search directory"))?;
            vpath.push(part);
            walk.push_layer(&dir, &vpath);
        }
    }

    walk.walk_dir(&search_dir, &search_vpath, Path::new("."));

    Ok(SearchTextResult {
        matches: walk.matches,
        truncated: walk.truncated,
    })
}

/// Ignore rules contributed by one directory.
struct Layer {
    ignore: Gitignore,
    gitignore: Gitignore,
    git_exclude: Gitignore,
}

struct Walk<'a> {
    respect_ignores: bool,
    overrides: Override,
    layers: Vec<Layer>,
    in_git: bool,
    matcher: &'a RegexMatcher,
    searcher: Searcher,
    args: &'a SearchTextArgs,
    matches: Vec<SearchMatch>,
    truncated: bool,
}

impl Walk<'_> {
    /// Read `dir`'s ignore files (through its handle) and push them.
    fn push_layer(&mut self, dir: &Dir, vpath: &Path) {
        if !self.respect_ignores {
            return;
        }
        let has_git = dir.symlink_metadata(".git").is_ok();
        self.in_git |= has_git;
        let layer = Layer {
            ignore: load_ignore(dir, ".ignore", vpath),
            // .gitignore only applies inside a git repository, as in ripgrep.
            gitignore: if self.in_git {
                load_ignore(dir, ".gitignore", vpath)
            } else {
                Gitignore::empty()
            },
            git_exclude: if has_git {
                load_ignore(dir, ".git/info/exclude", vpath)
            } else {
                Gitignore::empty()
            },
        };
        self.layers.push(layer);
    }

    /// Whether the walk should include an entry. Precedence as in ripgrep:
    /// glob overrides, then `.ignore`, then `.gitignore`, then git excludes
    /// (deepest directory first within each), then the hidden-file rule.
    fn included(&self, vpath: &Path, name: &str, is_dir: bool) -> bool {
        match self.overrides.matched(vpath, is_dir) {
            Match::Ignore(_) => return false,
            Match::Whitelist(_) => return true,
            Match::None => {}
        }

        let mut whitelisted = false;
        if self.respect_ignores {
            let pick = |f: fn(&Layer) -> &Gitignore| {
                self.layers
                    .iter()
                    .rev()
                    .map(|l| f(l).matched(vpath, is_dir))
                    .find(|m| !m.is_none())
            };
            let decision = pick(|l| &l.ignore)
                .or_else(|| pick(|l| &l.gitignore))
                .or_else(|| pick(|l| &l.git_exclude));
            match decision {
                Some(m) if m.is_ignore() => return false,
                Some(m) if m.is_whitelist() => whitelisted = true,
                _ => {}
            }
        }

        whitelisted || !name.starts_with('.')
    }

    /// Search the contents of `dir` (host path `vpath`, displayed as `display`),
    /// depth-first in name order. Subdirectories and files are opened through
    /// `dir`'s handle. Unreadable entries are skipped, like `rg --no-messages`.
    fn walk_dir(&mut self, dir: &Dir, vpath: &Path, display: &Path) {
        let Ok(read_dir) = dir.entries() else { return };
        let mut children: Vec<_> = read_dir.filter_map(Result::ok).collect();
        children.sort_by_key(|e| e.file_name());

        for entry in children {
            if self.truncated {
                return;
            }
            let name_os = entry.file_name();
            let name = name_os.to_string_lossy();
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if file_type.is_symlink() {
                continue;
            }
            let child_vpath = vpath.join(&name_os);
            let is_dir = file_type.is_dir();
            if !self.included(&child_vpath, &name, is_dir) {
                continue;
            }
            let child_display = display.join(&name_os);

            if is_dir {
                let Ok(sub) = dir.open_dir(&name_os) else {
                    continue;
                };
                let pushed = self.respect_ignores;
                let was_in_git = self.in_git;
                self.push_layer(&sub, &child_vpath);
                self.walk_dir(&sub, &child_vpath, &child_display);
                if pushed {
                    self.layers.pop();
                    self.in_git = was_in_git;
                }
            } else if file_type.is_file() {
                let Ok(file) = dir.open(&name_os) else {
                    continue;
                };
                self.search_file(file.into_std(), &child_display);
            }
        }
    }

    fn search_file(&mut self, file: std::fs::File, display: &Path) {
        let display_path = display.to_string_lossy().replace('\\', "/");
        let mut sink = MatchSink {
            matcher: self.matcher,
            file_path: &display_path,
            max_line_length: self.args.max_line_length,
            max_per_file: self.args.max_per_file,
            max_total: self.args.max_matches,
            matches: &mut self.matches,
            per_file: 0,
            truncated: false,
        };
        // A read error mid-file just ends that file's results.
        let _ = self.searcher.search_file(self.matcher, &file, &mut sink);
        if sink.truncated {
            self.truncated = true;
        }
    }
}

/// Parse an ignore file read through `dir`; missing or invalid files yield no rules.
fn load_ignore(dir: &Dir, name: &str, vpath: &Path) -> Gitignore {
    let Ok(contents) = dir.read_to_string(name) else {
        return Gitignore::empty();
    };
    let mut builder = GitignoreBuilder::new(vpath);
    let from: Option<PathBuf> = Some(vpath.join(name));
    for line in contents.lines() {
        // Invalid lines are skipped, as git does.
        let _ = builder.add_line(from.clone(), line);
    }
    builder.build().unwrap_or_else(|_| Gitignore::empty())
}

struct MatchSink<'a> {
    matcher: &'a RegexMatcher,
    file_path: &'a str,
    max_line_length: usize,
    max_per_file: usize,
    max_total: usize,
    matches: &'a mut Vec<SearchMatch>,
    per_file: usize,
    truncated: bool,
}

impl Sink for MatchSink<'_> {
    type Error = io::Error;

    fn matched(&mut self, _searcher: &Searcher, mat: &SinkMatch<'_>) -> Result<bool, io::Error> {
        if self.matches.len() >= self.max_total {
            self.truncated = true;
            return Ok(false);
        }

        let raw = String::from_utf8_lossy(mat.bytes());
        let line = raw.trim_end_matches(['\n', '\r']);
        let first = self
            .matcher
            .find(line.as_bytes())
            .ok()
            .flatten()
            .map(|m| m.start());

        // Report the line without surrounding whitespace, keeping the match
        // offset relative to the trimmed text for truncation.
        let leading = line.len() - line.trim_start().len();
        let text = line.trim();
        let match_in_text = first.map(|s| s.saturating_sub(leading)).unwrap_or(0);
        let text = if text.len() > self.max_line_length {
            truncate_around_match(text, match_in_text, self.max_line_length)
        } else {
            text.to_string()
        };

        self.matches.push(SearchMatch {
            file_path: self.file_path.to_string(),
            line: mat.line_number().unwrap_or(0) as u32,
            column: first.map(|s| s as u32 + 1),
            text,
        });

        self.per_file += 1;
        Ok(self.per_file < self.max_per_file)
    }
}

/// Largest char boundary in `s` that is <= `i`.
fn floor_char_boundary(s: &str, i: usize) -> usize {
    let mut i = i.min(s.len());
    while !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

/// Truncates a long line around the match (byte offset `match_start`), with
/// indicators showing how many bytes were cut on each side.
fn truncate_around_match(line: &str, match_start: usize, max_len: usize) -> String {
    // Reserve space for indicators like " [+1234 chars]" on each side.
    let indicator_space = 20;
    let content_space = max_len.saturating_sub(indicator_space * 2);

    if content_space < 20 {
        let end = floor_char_boundary(line, max_len);
        return format!("{}...", &line[..end]);
    }

    // Center the window on the match, shifting it left if it runs off the end.
    let half_content = content_space / 2;
    let mut start = match_start.saturating_sub(half_content);
    let mut end = (start + content_space).min(line.len());
    if end == line.len() {
        start = end.saturating_sub(content_space);
    }
    start = floor_char_boundary(line, start);
    end = floor_char_boundary(line, end);

    let prefix = if start > 0 {
        format!("[+{} chars] ", start)
    } else {
        String::new()
    };
    let suffix = if end < line.len() {
        format!(" [+{} chars]", line.len() - end)
    } else {
        String::new()
    };

    format!("{}{}{}", prefix, &line[start..end], suffix)
}

#[cfg(test)]
#[path = "search_text_test.rs"]
mod search_text_test;
