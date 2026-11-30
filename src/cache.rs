use crate::protocol::{EngineError, ErrorCode};
use crate::workspace::{io_error, Workspace};
use lru::LruCache;
use ropey::Rope;
use serde_json::json;
use std::io::Read;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileMeta {
    pub size: u64,
    pub mtime_ns: i128,
}

#[derive(Debug)]
pub struct CacheEntry {
    pub meta: FileMeta,
    pub rope: Rope,
}

pub struct RopeCache {
    entries: LruCache<PathBuf, CacheEntry>,
    max_bytes: usize,
    current_bytes: usize,
}

impl Default for RopeCache {
    fn default() -> Self {
        Self::new()
    }
}

impl RopeCache {
    pub fn new() -> Self {
        Self {
            entries: LruCache::unbounded(),
            max_bytes: cache_max_bytes(),
            current_bytes: 0,
        }
    }

    /// Get a "fresh" rope for a file:
    /// - open it through the repo-root capability (no escaping the root)
    /// - stat the opened handle and compare (mtime, size)
    /// - if changed or not cached -> read from that same handle, replace cache entry
    ///
    /// Returns the path relative to the repo root (the cache key) and the rope.
    pub fn get_fresh_rope(
        &mut self,
        ws: &Workspace,
        user_path: &str,
    ) -> Result<(PathBuf, &Rope), EngineError> {
        let rel = ws.rel_path(user_path)?;

        let mut file = ws
            .dir()
            .open(&rel)
            .map_err(|e| io_error(e, user_path, "Failed to open file"))?;
        let meta = file
            .metadata()
            .map_err(|e| io_error(e, user_path, "Failed to read file metadata"))?;
        if meta.is_dir() {
            return Err(EngineError::new(
                ErrorCode::InvalidArgument,
                "Path is a directory, not a file",
            )
            .with_details(json!({ "path": user_path })));
        }
        let fresh_meta = file_meta(&meta).map_err(|e| {
            EngineError::new(ErrorCode::IoError, "Failed to read file metadata")
                .with_details(json!({ "path": user_path, "io": e.to_string() }))
        })?;

        // Use peek so we don't promote a stale entry that's about to be replaced.
        let needs_reload = match self.entries.peek(&rel) {
            None => true,
            Some(entry) => entry.meta != fresh_meta,
        };

        if needs_reload {
            let mut text = String::new();
            file.read_to_string(&mut text).map_err(|e| {
                EngineError::new(ErrorCode::IoError, "Failed to read file as UTF-8 text")
                    .with_details(json!({ "path": user_path, "io": e.to_string() }))
            })?;

            let rope = Rope::from_str(&text);
            self.insert(
                rel.clone(),
                CacheEntry {
                    meta: fresh_meta,
                    rope,
                },
            );
        }

        let entry = self.entries.get(&rel).unwrap();
        Ok((rel, &entry.rope))
    }

    /// After `apply_patch` writes the file, call this to update the cache
    /// with the new rope and refreshed metadata.
    pub fn put_rope(
        &mut self,
        ws: &Workspace,
        user_path: &str,
        rope: Rope,
    ) -> Result<(), EngineError> {
        let rel = ws.rel_path(user_path)?;

        let meta = ws
            .dir()
            .metadata(&rel)
            .map_err(|e| io_error(e, user_path, "Failed to stat file after write"))?;
        let fresh_meta = file_meta(&meta).map_err(|e| {
            EngineError::new(
                ErrorCode::IoError,
                "Failed to read file metadata after write",
            )
            .with_details(json!({ "path": user_path, "io": e.to_string() }))
        })?;

        self.insert(
            rel,
            CacheEntry {
                meta: fresh_meta,
                rope,
            },
        );
        Ok(())
    }

    fn insert(&mut self, path: PathBuf, entry: CacheEntry) {
        let new_bytes = entry.rope.len_bytes();

        // If replacing an existing entry, subtract its contribution first.
        if let Some(old) = self.entries.put(path, entry) {
            self.current_bytes = self.current_bytes.saturating_sub(old.rope.len_bytes());
        }
        self.current_bytes += new_bytes;

        // Evict LRU entries until we're within the limit. Always keep at least
        // one entry (the one we just inserted) even if it alone exceeds the limit,
        // since evicting it would leave us with nothing useful.
        while self.current_bytes > self.max_bytes && self.entries.len() > 1 {
            if let Some((_, evicted)) = self.entries.pop_lru() {
                self.current_bytes = self.current_bytes.saturating_sub(evicted.rope.len_bytes());
            } else {
                break;
            }
        }
    }
}

fn cache_max_bytes() -> usize {
    const DEFAULT_MB: usize = 128;
    std::env::var("AGENT_MCP_CACHE_MB")
        .ok()
        .and_then(|s| s.parse::<usize>().ok())
        .map(|mb| mb.saturating_mul(1024 * 1024))
        .unwrap_or(DEFAULT_MB * 1024 * 1024)
}

fn file_meta(meta: &cap_std::fs::Metadata) -> std::io::Result<FileMeta> {
    let size = meta.len();
    let modified: SystemTime = meta.modified()?.into_std();
    let ns: i128 = match modified.duration_since(UNIX_EPOCH) {
        Ok(d) => (d.as_secs() as i128) * 1_000_000_000i128 + (d.subsec_nanos() as i128),
        Err(_) => 0,
    };
    Ok(FileMeta { size, mtime_ns: ns })
}
