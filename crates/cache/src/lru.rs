use std::collections::HashMap;
use std::fmt::Write as _;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use parking_lot::Mutex;
use sha2::{Digest, Sha256};
use tikfast_core::models::{CacheStats, ProviderError};

/// Default disk cache cap: 256 MiB.
pub const DEFAULT_CACHE_LIMIT_BYTES: u64 = 256 * 1024 * 1024;

#[derive(Debug, Clone)]
struct CacheEntry {
    path: PathBuf,
    size_bytes: u64,
    last_access_seq: u64,
}

#[derive(Debug)]
struct LruIndex {
    entries: HashMap<String, CacheEntry>,
    total_bytes: u64,
    access_counter: u64,
    limit_bytes: u64,
}

impl LruIndex {
    fn next_seq(&mut self) -> u64 {
        self.access_counter = self.access_counter.saturating_add(1);
        self.access_counter
    }

    fn evict_if_needed(&mut self) {
        while self.total_bytes > self.limit_bytes {
            let victim_key = self
                .entries
                .iter()
                .min_by_key(|(_, entry)| entry.last_access_seq)
                .map(|(k, _)| k.clone());

            let Some(key) = victim_key else {
                self.total_bytes = 0;
                break;
            };

            if let Some(entry) = self.entries.remove(&key) {
                self.total_bytes = self.total_bytes.saturating_sub(entry.size_bytes);
                if let Err(err) = fs::remove_file(&entry.path) {
                    if err.kind() != std::io::ErrorKind::NotFound {
                        log::warn!(
                            "failed to remove evicted cache file {}: {err}",
                            entry.path.display()
                        );
                    }
                }
            }
        }
    }
}

/// Thread-safe disk-backed LRU cache with an in-memory recency index.
#[derive(Debug)]
pub struct DiskLruCache {
    cache_dir: PathBuf,
    index: Mutex<LruIndex>,
}

impl DiskLruCache {
    pub fn new(cache_dir: PathBuf, limit_bytes: u64) -> Result<Self, ProviderError> {
        fs::create_dir_all(&cache_dir).map_err(|err| ProviderError::Storage {
            message: format!("failed to create cache dir {}: {err}", cache_dir.display()),
        })?;

        let mut existing: Vec<(String, PathBuf, u64, SystemTime)> = Vec::new();
        let read_dir = fs::read_dir(&cache_dir).map_err(|err| ProviderError::Storage {
            message: format!("failed to read cache dir {}: {err}", cache_dir.display()),
        })?;

        for entry_res in read_dir {
            let Ok(entry) = entry_res else {
                continue;
            };
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let Some(file_name) = path.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            if file_name.ends_with(".tmp") {
                let _ = fs::remove_file(&path);
                continue;
            }
            let Some(stem) = file_name.strip_suffix(".bin") else {
                continue;
            };
            let Ok(metadata) = entry.metadata() else {
                continue;
            };
            let modified = metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            existing.push((stem.to_string(), path, metadata.len(), modified));
        }

        existing.sort_by_key(|(_, _, _, modified)| *modified);

        let mut index = LruIndex {
            entries: HashMap::with_capacity(existing.len()),
            total_bytes: 0,
            access_counter: 0,
            limit_bytes,
        };

        for (hash_key, path, size_bytes, _) in existing {
            let seq = index.next_seq();
            index.total_bytes = index.total_bytes.saturating_add(size_bytes);
            index.entries.insert(
                hash_key,
                CacheEntry {
                    path,
                    size_bytes,
                    last_access_seq: seq,
                },
            );
        }

        index.evict_if_needed();

        Ok(Self {
            cache_dir,
            index: Mutex::new(index),
        })
    }

    pub fn cache_dir(&self) -> &Path {
        &self.cache_dir
    }

    pub fn set_limit_bytes(&self, limit_bytes: u64) {
        let mut index = self.index.lock();
        index.limit_bytes = limit_bytes;
        index.evict_if_needed();
    }

    pub fn contains(&self, key: &str) -> bool {
        let hashed = hash_key(key);
        let mut index = self.index.lock();
        if let Some(entry) = index.entries.get(&hashed) {
            if entry.path.exists() {
                return true;
            }
            if let Some(removed) = index.entries.remove(&hashed) {
                index.total_bytes = index.total_bytes.saturating_sub(removed.size_bytes);
            }
        }
        false
    }

    pub fn get_file(&self, key: &str) -> Option<PathBuf> {
        let hashed = hash_key(key);
        let mut index = self.index.lock();
        let path = index.entries.get(&hashed)?.path.clone();
        if !path.exists() {
            if let Some(removed) = index.entries.remove(&hashed) {
                index.total_bytes = index.total_bytes.saturating_sub(removed.size_bytes);
            }
            return None;
        }
        let seq = index.next_seq();
        if let Some(entry) = index.entries.get_mut(&hashed) {
            entry.last_access_seq = seq;
        }
        Some(path)
    }

    pub fn put_bytes(&self, key: &str, data: &[u8]) -> Result<PathBuf, ProviderError> {
        let hashed = hash_key(key);
        let final_path = self.cache_dir.join(format!("{hashed}.bin"));
        let tmp_path = self
            .cache_dir
            .join(format!("{hashed}.{}.tmp", std::process::id()));

        let write_result = (|| -> std::io::Result<()> {
            fs::create_dir_all(&self.cache_dir)?;
            let mut file = fs::File::create(&tmp_path)?;
            file.write_all(data)?;
            file.sync_all()?;
            fs::rename(&tmp_path, &final_path)?;
            Ok(())
        })();

        if let Err(err) = write_result {
            let _ = fs::remove_file(&tmp_path);
            return Err(ProviderError::Storage {
                message: format!(
                    "failed to write cache entry {}: {err}",
                    final_path.display()
                ),
            });
        }

        let size_bytes = data.len() as u64;
        let mut index = self.index.lock();
        if let Some(prev) = index.entries.remove(&hashed) {
            index.total_bytes = index.total_bytes.saturating_sub(prev.size_bytes);
        }
        let seq = index.next_seq();
        index.total_bytes = index.total_bytes.saturating_add(size_bytes);
        index.entries.insert(
            hashed,
            CacheEntry {
                path: final_path.clone(),
                size_bytes,
                last_access_seq: seq,
            },
        );
        index.evict_if_needed();

        Ok(final_path)
    }

    pub fn stats(&self, proxy_base_url: String) -> CacheStats {
        let index = self.index.lock();
        CacheStats {
            used_bytes: index.total_bytes,
            limit_bytes: index.limit_bytes,
            entry_count: u32::try_from(index.entries.len()).unwrap_or(u32::MAX),
            proxy_base_url,
        }
    }

    pub fn clear(&self) -> Result<(), ProviderError> {
        let mut index = self.index.lock();
        index.entries.clear();
        index.total_bytes = 0;

        if self.cache_dir.exists() {
            let entries = fs::read_dir(&self.cache_dir).map_err(|err| ProviderError::Storage {
                message: format!(
                    "failed to list cache dir {}: {err}",
                    self.cache_dir.display()
                ),
            })?;
            for entry_res in entries {
                let Ok(entry) = entry_res else {
                    continue;
                };
                let path = entry.path();
                if path.is_file() {
                    if let Err(err) = fs::remove_file(&path) {
                        if err.kind() != std::io::ErrorKind::NotFound {
                            return Err(ProviderError::Storage {
                                message: format!(
                                    "failed to remove cache file {}: {err}",
                                    path.display()
                                ),
                            });
                        }
                    }
                }
            }
        }
        Ok(())
    }
}

fn hash_key(key: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(key.as_bytes());
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}
