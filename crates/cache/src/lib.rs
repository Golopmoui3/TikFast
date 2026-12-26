pub mod lru;
pub mod proxy;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use parking_lot::{Mutex, RwLock};
use reqwest::Client;
use tikfast_core::models::{CacheStats, FeedItem, ProviderError};
use tokio::sync::Semaphore;
use tokio::task::JoinHandle;

pub use lru::{DiskLruCache, DEFAULT_CACHE_LIMIT_BYTES};
pub use proxy::StreamingProxy;

const MAX_CONCURRENT_PREFETCHES: usize = 3;

/// Sliding-window video prefetcher + bounded LRU disk cache + local HTTP Range streaming proxy.
pub struct PrefetchManager {
    cache: Arc<DiskLruCache>,
    client: Arc<RwLock<Client>>,
    proxy: StreamingProxy,
    semaphore: Arc<Semaphore>,
    in_flight: Arc<Mutex<HashMap<String, JoinHandle<()>>>>,
}

impl PrefetchManager {
    pub async fn new(
        cache_dir: PathBuf,
        limit_bytes: u64,
        client: Client,
    ) -> Result<Self, ProviderError> {
        let cache = Arc::new(DiskLruCache::new(cache_dir, limit_bytes)?);
        let client_lock = Arc::new(RwLock::new(client));
        let proxy = StreamingProxy::start(Arc::clone(&cache), Arc::clone(&client_lock)).await?;

        Ok(Self {
            cache,
            client: client_lock,
            proxy,
            semaphore: Arc::new(Semaphore::new(MAX_CONCURRENT_PREFETCHES)),
            in_flight: Arc::new(Mutex::new(HashMap::new())),
        })
    }

    pub fn update_client(&self, client: Client) {
        *self.client.write() = client;
    }

    pub fn set_limit_bytes(&self, limit_bytes: u64) {
        self.cache.set_limit_bytes(limit_bytes);
    }

    pub fn resolve_playback_url(&self, item_id: &str, original_url: &str) -> String {
        self.proxy.stream_url(item_id, original_url)
    }

    pub fn stats(&self) -> CacheStats {
        self.cache.stats(self.proxy.base_url())
    }

    pub fn clear(&self) -> Result<(), ProviderError> {
        let mut tasks = self.in_flight.lock();
        for (_, handle) in tasks.drain() {
            handle.abort();
        }
        self.cache.clear()
    }

    /// Prefetches the current item plus the next `ahead` items, aborting tasks outside the window.
    pub fn prefetch_window(&self, items: &[FeedItem], current_index: usize, ahead: usize) {
        if items.is_empty() || current_index >= items.len() {
            return;
        }
        let end = (current_index.saturating_add(ahead).saturating_add(1)).min(items.len());
        let window = &items[current_index..end];
        let keep_ids: HashSet<String> = window.iter().map(|i| i.id.clone()).collect();

        let mut tasks = self.in_flight.lock();
        tasks.retain(|id, handle| {
            if !keep_ids.contains(id) {
                handle.abort();
                false
            } else {
                !handle.is_finished()
            }
        });

        for item in window {
            let Some(video) = &item.video else {
                continue;
            };
            if video.play_url.is_empty()
                || self.cache.contains(&item.id)
                || tasks.contains_key(&item.id)
            {
                continue;
            }

            let item_id = item.id.clone();
            let play_url = video.play_url.clone();
            let cache = Arc::clone(&self.cache);
            let client = self.client.read().clone();
            let sem = Arc::clone(&self.semaphore);
            let in_flight = Arc::clone(&self.in_flight);

            let handle = tokio::spawn(async move {
                let Ok(_permit) = sem.acquire_owned().await else {
                    return;
                };
                if cache.contains(&item_id) {
                    in_flight.lock().remove(&item_id);
                    return;
                }
                match client.get(&play_url).send().await {
                    Ok(resp) if resp.status().is_success() => {
                        if let Ok(bytes) = resp.bytes().await {
                            let _ = cache.put_bytes(&item_id, &bytes);
                        }
                    }
                    Ok(resp) => {
                        log::debug!("prefetch {} got HTTP {}", item_id, resp.status());
                    }
                    Err(err) => {
                        log::debug!("prefetch {} failed: {err}", item_id);
                    }
                }
                in_flight.lock().remove(&item_id);
            });

            tasks.insert(item.id.clone(), handle);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use tikfast_core::models::{Author, MediaKind, VideoAsset};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    async fn spawn_mock_video_server(payload: Vec<u8>) -> (String, JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    break;
                };
                let body = payload.clone();
                tokio::spawn(async move {
                    let mut req_buf = [0u8; 1024];
                    let _ = socket.read(&mut req_buf).await;
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: video/mp4\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = socket.write_all(resp.as_bytes()).await;
                    let _ = socket.write_all(&body).await;
                    let _ = socket.flush().await;
                });
            }
        });
        (format!("http://127.0.0.1:{}", addr.port()), handle)
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("tikfast_cache_test_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn make_item(id: &str, url: String) -> FeedItem {
        FeedItem {
            id: id.to_string(),
            kind: MediaKind::Video,
            description: String::new(),
            created_at_epoch_sec: 0,
            author: Author {
                id: "a".to_string(),
                unique_id: "u".to_string(),
                nickname: "U".to_string(),
                avatar_url: String::new(),
                bio: String::new(),
                verified: false,
                follower_count: 0,
                following_count: 0,
                likes_count: 0,
                video_count: 0,
                is_following: false,
            },
            video: Some(VideoAsset {
                play_url: url,
                fallback_url: None,
                cover_url: String::new(),
                dynamic_cover_url: None,
                audio_url: None,
                width: 1080,
                height: 1920,
                duration_ms: 10_000,
                bitrate: 1000,
                codec: "h264".to_string(),
            }),
            carousel: Vec::new(),
            sound: None,
            like_count: 0,
            comment_count: 0,
            share_count: 0,
            bookmark_count: 0,
            play_count: 0,
            is_liked: false,
            is_bookmarked: false,
            is_ad: false,
            is_sponsored: false,
            is_shop: false,
            is_live: false,
            hashtags: Vec::new(),
        }
    }

    #[test]
    fn disk_lru_evicts_oldest_entries() {
        let dir = temp_dir("lru");
        let cache = DiskLruCache::new(dir.clone(), 10).unwrap();
        cache.put_bytes("k1", b"12345").unwrap();
        cache.put_bytes("k2", b"67890").unwrap();
        // Touch k1 so k2 becomes LRU
        assert!(cache.get_file("k1").is_some());
        cache.put_bytes("k3", b"abcde").unwrap();

        assert!(cache.contains("k1"));
        assert!(!cache.contains("k2"));
        assert!(cache.contains("k3"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn proxy_serves_206_range_and_prefetch_populates_cache() {
        let payload = b"0123456789abcdefghijklmnopqrstuvwxyz".to_vec();
        let (base_url, server_handle) = spawn_mock_video_server(payload.clone()).await;
        let dir = temp_dir("proxy");

        let client = Client::new();
        let mgr = PrefetchManager::new(dir.clone(), 1024 * 1024, client.clone())
            .await
            .unwrap();

        let item1 = make_item("v1", format!("{base_url}/v1.mp4"));
        let item2 = make_item("v2", format!("{base_url}/v2.mp4"));
        mgr.prefetch_window(&[item1.clone(), item2.clone()], 0, 1);

        tokio::time::sleep(Duration::from_millis(200)).await;
        let stats = mgr.stats();
        assert_eq!(stats.entry_count, 2);

        let local_url = mgr.resolve_playback_url("v1", &format!("{base_url}/v1.mp4"));
        let resp = client
            .get(&local_url)
            .header("Range", "bytes=10-19")
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), reqwest::StatusCode::PARTIAL_CONTENT);
        assert_eq!(
            resp.headers().get("content-range").unwrap(),
            "bytes 10-19/36"
        );
        let body = resp.bytes().await.unwrap();
        assert_eq!(&body[..], b"abcdefghij");

        server_handle.abort();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
