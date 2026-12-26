use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use futures_util::StreamExt;
use parking_lot::Mutex;
use reqwest::Client;
use tikfast_core::models::{DownloadProgress, DownloadTarget, FeedItem, ProviderError};
use tokio::io::AsyncWriteExt;
use uuid::Uuid;

const MAX_RETRIES: usize = 3;

/// Concurrent media downloader with no-watermark preference, carousel batching,
/// audio extraction, progress callbacks, retries, and real mid-stream cancellation.
#[derive(Default)]
pub struct MediaDownloader {
    cancel_flags: Arc<Mutex<HashMap<String, Arc<AtomicBool>>>>,
}

impl MediaDownloader {
    pub fn new() -> Self {
        Self::default()
    }

    /// Starts an asynchronous download task on the current Tokio runtime and returns its `task_id`.
    pub fn start_download(
        &self,
        item: FeedItem,
        target: DownloadTarget,
        dest_dir: PathBuf,
        client: Client,
        on_progress: Arc<dyn Fn(DownloadProgress) + Send + Sync>,
    ) -> Result<String, ProviderError> {
        let jobs = build_download_jobs(&item, target, &dest_dir)?;
        let task_id = Uuid::new_v4().to_string();
        let cancel_flag = Arc::new(AtomicBool::new(false));
        self.cancel_flags
            .lock()
            .insert(task_id.clone(), Arc::clone(&cancel_flag));

        let flags_map = Arc::clone(&self.cancel_flags);
        let task_id_bg = task_id.clone();
        let item_id = item.id.clone();

        tokio::spawn(async move {
            let total_files = u32::try_from(jobs.len()).unwrap_or(1);
            let mut completed_files: u32 = 0;
            let mut total_downloaded: u64 = 0;
            let mut saved_paths: Vec<String> = Vec::with_capacity(jobs.len());

            if let Err(err) = tokio::fs::create_dir_all(&dest_dir).await {
                on_progress(DownloadProgress {
                    task_id: task_id_bg.clone(),
                    item_id: item_id.clone(),
                    target,
                    bytes_downloaded: 0,
                    total_bytes: None,
                    completed_files: 0,
                    total_files,
                    saved_paths,
                    is_done: true,
                    is_cancelled: false,
                    error: Some(format!("failed to create dest dir: {err}")),
                });
                flags_map.lock().remove(&task_id_bg);
                return;
            }

            for job in jobs {
                if cancel_flag.load(Ordering::Relaxed) {
                    on_progress(DownloadProgress {
                        task_id: task_id_bg.clone(),
                        item_id: item_id.clone(),
                        target,
                        bytes_downloaded: total_downloaded,
                        total_bytes: None,
                        completed_files,
                        total_files,
                        saved_paths,
                        is_done: true,
                        is_cancelled: true,
                        error: None,
                    });
                    flags_map.lock().remove(&task_id_bg);
                    return;
                }

                let res = download_with_retries(
                    &client,
                    &job.urls,
                    &job.dest_path,
                    &cancel_flag,
                    |chunk_bytes, file_total| {
                        total_downloaded = total_downloaded.saturating_add(chunk_bytes);
                        on_progress(DownloadProgress {
                            task_id: task_id_bg.clone(),
                            item_id: item_id.clone(),
                            target,
                            bytes_downloaded: total_downloaded,
                            total_bytes: file_total,
                            completed_files,
                            total_files,
                            saved_paths: saved_paths.clone(),
                            is_done: false,
                            is_cancelled: false,
                            error: None,
                        });
                    },
                )
                .await;

                match res {
                    Ok(()) => {
                        completed_files = completed_files.saturating_add(1);
                        saved_paths.push(job.dest_path.to_string_lossy().into_owned());
                    }
                    Err(ProviderError::Cancelled) => {
                        let _ = tokio::fs::remove_file(&job.dest_path).await;
                        on_progress(DownloadProgress {
                            task_id: task_id_bg.clone(),
                            item_id: item_id.clone(),
                            target,
                            bytes_downloaded: total_downloaded,
                            total_bytes: None,
                            completed_files,
                            total_files,
                            saved_paths,
                            is_done: true,
                            is_cancelled: true,
                            error: None,
                        });
                        flags_map.lock().remove(&task_id_bg);
                        return;
                    }
                    Err(err) => {
                        let _ = tokio::fs::remove_file(&job.dest_path).await;
                        on_progress(DownloadProgress {
                            task_id: task_id_bg.clone(),
                            item_id: item_id.clone(),
                            target,
                            bytes_downloaded: total_downloaded,
                            total_bytes: None,
                            completed_files,
                            total_files,
                            saved_paths,
                            is_done: true,
                            is_cancelled: false,
                            error: Some(err.to_string()),
                        });
                        flags_map.lock().remove(&task_id_bg);
                        return;
                    }
                }
            }

            on_progress(DownloadProgress {
                task_id: task_id_bg.clone(),
                item_id,
                target,
                bytes_downloaded: total_downloaded,
                total_bytes: Some(total_downloaded),
                completed_files,
                total_files,
                saved_paths,
                is_done: true,
                is_cancelled: false,
                error: None,
            });
            flags_map.lock().remove(&task_id_bg);
        });

        Ok(task_id)
    }

    pub fn cancel(&self, task_id: &str) -> bool {
        if let Some(flag) = self.cancel_flags.lock().get(task_id) {
            flag.store(true, Ordering::Relaxed);
            true
        } else {
            false
        }
    }
}

struct DownloadJob {
    urls: Vec<String>,
    dest_path: PathBuf,
}

fn build_download_jobs(
    item: &FeedItem,
    target: DownloadTarget,
    dest_dir: &PathBuf,
) -> Result<Vec<DownloadJob>, ProviderError> {
    let safe_id: String = item
        .id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();

    match target {
        DownloadTarget::VideoNoWatermark => {
            let video = item.video.as_ref().ok_or_else(|| ProviderError::NotFound {
                resource: format!("video stream for item {}", item.id),
            })?;
            let mut urls = Vec::new();
            if !video.play_url.is_empty() {
                urls.push(video.play_url.clone());
            }
            if let Some(fb) = &video.fallback_url {
                if !fb.is_empty() {
                    urls.push(fb.clone());
                }
            }
            if urls.is_empty() {
                return Err(ProviderError::NotFound {
                    resource: format!("video URL for item {}", item.id),
                });
            }
            Ok(vec![DownloadJob {
                urls,
                dest_path: dest_dir.join(format!("tikfast_{safe_id}.mp4")),
            }])
        }
        DownloadTarget::PhotoCarouselAll => {
            if item.carousel.is_empty() {
                return Err(ProviderError::NotFound {
                    resource: format!("carousel slides for item {}", item.id),
                });
            }
            Ok(item
                .carousel
                .iter()
                .map(|slide| DownloadJob {
                    urls: vec![slide.image_url.clone()],
                    dest_path: dest_dir.join(format!("tikfast_{safe_id}_{:02}.jpg", slide.index)),
                })
                .collect())
        }
        DownloadTarget::AudioOnly => {
            let mut urls = Vec::new();
            if let Some(v_audio) = item.video.as_ref().and_then(|v| v.audio_url.clone()) {
                if !v_audio.is_empty() {
                    urls.push(v_audio);
                }
            }
            if let Some(s_audio) = item.sound.as_ref().and_then(|s| s.play_url.clone()) {
                if !s_audio.is_empty() && !urls.contains(&s_audio) {
                    urls.push(s_audio);
                }
            }
            if urls.is_empty() {
                return Err(ProviderError::NotFound {
                    resource: format!("audio stream for item {}", item.id),
                });
            }
            Ok(vec![DownloadJob {
                urls,
                dest_path: dest_dir.join(format!("tikfast_{safe_id}.mp3")),
            }])
        }
    }
}

async fn download_with_retries<F>(
    client: &Client,
    urls: &[String],
    dest_path: &PathBuf,
    cancel_flag: &AtomicBool,
    mut on_chunk: F,
) -> Result<(), ProviderError>
where
    F: FnMut(u64, Option<u64>),
{
    let mut last_err = ProviderError::Network {
        message: "no download URLs provided".to_string(),
    };

    for url in urls {
        for attempt in 0..MAX_RETRIES {
            if cancel_flag.load(Ordering::Relaxed) {
                return Err(ProviderError::Cancelled);
            }
            match stream_to_file(client, url, dest_path, cancel_flag, &mut on_chunk).await {
                Ok(()) => return Ok(()),
                Err(ProviderError::Cancelled) => return Err(ProviderError::Cancelled),
                Err(err) => {
                    last_err = err;
                    if attempt + 1 < MAX_RETRIES {
                        tokio::time::sleep(Duration::from_millis(200 * (1u64 << attempt))).await;
                    }
                }
            }
        }
    }

    Err(last_err)
}

async fn stream_to_file<F>(
    client: &Client,
    url: &str,
    dest_path: &PathBuf,
    cancel_flag: &AtomicBool,
    on_chunk: &mut F,
) -> Result<(), ProviderError>
where
    F: FnMut(u64, Option<u64>),
{
    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| ProviderError::Network {
            message: e.to_string(),
        })?;

    if !resp.status().is_success() {
        return Err(ProviderError::Network {
            message: format!("HTTP {} for {url}", resp.status()),
        });
    }

    let total_bytes = resp.content_length();
    let mut file =
        tokio::fs::File::create(dest_path)
            .await
            .map_err(|e| ProviderError::Storage {
                message: format!("failed to create {}: {e}", dest_path.display()),
            })?;

    let mut stream = resp.bytes_stream();
    while let Some(chunk_res) = stream.next().await {
        if cancel_flag.load(Ordering::Relaxed) {
            return Err(ProviderError::Cancelled);
        }
        let chunk = chunk_res.map_err(|e| ProviderError::Network {
            message: e.to_string(),
        })?;
        file.write_all(&chunk)
            .await
            .map_err(|e| ProviderError::Storage {
                message: e.to_string(),
            })?;
        on_chunk(chunk.len() as u64, total_bytes);
    }

    file.flush().await.map_err(|e| ProviderError::Storage {
        message: e.to_string(),
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tikfast_core::models::{Author, MediaKind, VideoAsset};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    #[tokio::test]
    async fn downloads_video_and_reports_progress() {
        let payload = vec![b'A'; 4096];
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let payload_srv = payload.clone();
        let srv = tokio::spawn(async move {
            if let Ok((mut s, _)) = listener.accept().await {
                let mut buf = [0u8; 512];
                let _ = s.read(&mut buf).await;
                let hdr = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    payload_srv.len()
                );
                let _ = s.write_all(hdr.as_bytes()).await;
                let _ = s.write_all(&payload_srv).await;
                let _ = s.flush().await;
            }
        });

        let item = FeedItem {
            id: "dl-1".to_string(),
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
                play_url: format!("http://127.0.0.1:{}/video.mp4", addr.port()),
                fallback_url: None,
                cover_url: String::new(),
                dynamic_cover_url: None,
                audio_url: None,
                width: 1080,
                height: 1920,
                duration_ms: 5000,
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
        };

        let dest = std::env::temp_dir().join(format!("tikfast_dl_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dest);

        let done = Arc::new(Mutex::new(None::<DownloadProgress>));
        let done_cb = Arc::clone(&done);
        let dl = MediaDownloader::new();
        let _task_id = dl
            .start_download(
                item,
                DownloadTarget::VideoNoWatermark,
                dest.clone(),
                Client::new(),
                Arc::new(move |p| {
                    if p.is_done {
                        *done_cb.lock() = Some(p);
                    }
                }),
            )
            .unwrap();

        for _ in 0..40 {
            if done.lock().is_some() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }

        let final_prog = done.lock().clone().expect("download should finish");
        assert!(final_prog.error.is_none());
        assert_eq!(final_prog.completed_files, 1);
        assert_eq!(final_prog.saved_paths.len(), 1);
        assert_eq!(std::fs::read(&final_prog.saved_paths[0]).unwrap(), payload);

        srv.abort();
        let _ = std::fs::remove_dir_all(&dest);
    }
}
