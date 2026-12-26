use std::time::Duration;

use async_trait::async_trait;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue, ACCEPT_LANGUAGE, COOKIE, USER_AGENT};
use reqwest::{Client, Proxy, StatusCode};
use serde_json::Value;
use tikfast_core::models::{
    Author, AuthorProfilePage, CarouselItem, Comment, CommentsPage, FeedItem, FeedPage, MediaKind,
    ProviderError, RegionConfig, SearchResult, SearchTab, SoundInfo, VideoAsset,
};
use url::Url;

use crate::FeedProvider;

const DEFAULT_BASE_URL: &str = "https://www.tiktok.com";
const DEFAULT_USER_AGENT: &str =
    "Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Mobile Safari/537.36";

/// Builds a configured HTTP/2 `rustls` client honoring `RegionConfig` (including SOCKS5/HTTP proxy)
/// and optional user-provided WebView session cookies.
pub fn build_http_client(
    region: &RegionConfig,
    cookie_header: Option<&str>,
) -> Result<Client, ProviderError> {
    let mut headers = HeaderMap::new();
    headers.insert(USER_AGENT, HeaderValue::from_static(DEFAULT_USER_AGENT));

    if let Ok(lang) = HeaderValue::from_str(&region.language) {
        headers.insert(ACCEPT_LANGUAGE, lang);
    }
    if let Ok(reg) = HeaderValue::from_str(&region.region) {
        headers.insert(HeaderName::from_static("x-region"), reg);
    }
    if let Ok(tz) = HeaderValue::from_str(&region.timezone) {
        headers.insert(HeaderName::from_static("x-timezone"), tz);
    }
    if let Some(cookies) = cookie_header.map(str::trim).filter(|c| !c.is_empty()) {
        let val = HeaderValue::from_str(cookies).map_err(|e| ProviderError::Internal {
            message: format!("invalid cookie header: {e}"),
        })?;
        headers.insert(COOKIE, val);
    }

    let mut builder = Client::builder()
        .default_headers(headers)
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(20))
        .pool_idle_timeout(Duration::from_secs(30));

    if let Some(proxy_raw) = region
        .proxy_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        validate_proxy_url(proxy_raw)?;
        let proxy = Proxy::all(proxy_raw).map_err(|e| ProviderError::InvalidProxy {
            message: format!("failed to configure proxy '{proxy_raw}': {e}"),
        })?;
        builder = builder.proxy(proxy);
    }

    builder.build().map_err(|e| ProviderError::Network {
        message: format!("failed to build HTTP client: {e}"),
    })
}

fn validate_proxy_url(raw: &str) -> Result<(), ProviderError> {
    let parsed = Url::parse(raw).map_err(|e| ProviderError::InvalidProxy {
        message: format!("malformed proxy URL '{raw}': {e}"),
    })?;
    match parsed.scheme() {
        "http" | "https" | "socks5" | "socks5h" => {
            if parsed.host_str().is_none() || parsed.port().is_none() {
                return Err(ProviderError::InvalidProxy {
                    message: format!("proxy URL must include host and port: '{raw}'"),
                });
            }
            Ok(())
        }
        other => Err(ProviderError::InvalidProxy {
            message: format!(
                "unsupported proxy scheme '{other}' (expected http/https/socks5/socks5h)"
            ),
        }),
    }
}

/// HTTP/2 web provider with region/locale, SOCKS5/HTTP proxy, and user-owned WebView cookies.
/// Never attempts background captcha/antibot bypasses; surfaces `ProviderError::AuthRequired`
/// whenever verification or login is requested by the remote server.
#[derive(Debug, Clone)]
pub struct WebApiProvider {
    client: Client,
    base_url: String,
    region: RegionConfig,
}

impl WebApiProvider {
    pub fn new(region: RegionConfig, cookie_header: Option<String>) -> Result<Self, ProviderError> {
        Self::with_base_url(DEFAULT_BASE_URL.to_string(), region, cookie_header)
    }

    pub fn with_base_url(
        base_url: String,
        region: RegionConfig,
        cookie_header: Option<String>,
    ) -> Result<Self, ProviderError> {
        let client = build_http_client(&region, cookie_header.as_deref())?;
        Ok(Self {
            client,
            base_url: base_url.trim_end_matches('/').to_string(),
            region,
        })
    }

    pub fn client(&self) -> Client {
        self.client.clone()
    }

    async fn get_text(&self, url: &str) -> Result<String, ProviderError> {
        let resp = self
            .client
            .get(url)
            .send()
            .await
            .map_err(|e| ProviderError::Network {
                message: e.to_string(),
            })?;

        let status = resp.status();
        if status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN {
            return Err(ProviderError::AuthRequired);
        }
        if status == StatusCode::TOO_MANY_REQUESTS {
            let retry_after = resp
                .headers()
                .get("retry-after")
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.parse::<u32>().ok())
                .unwrap_or(60);
            return Err(ProviderError::RateLimited {
                retry_after_sec: retry_after,
            });
        }
        if status == StatusCode::NOT_FOUND {
            return Err(ProviderError::NotFound {
                resource: url.to_string(),
            });
        }
        if !status.is_success() {
            return Err(ProviderError::Network {
                message: format!("HTTP {status} for {url}"),
            });
        }

        let body = resp.text().await.map_err(|e| ProviderError::Network {
            message: format!("failed to read response body: {e}"),
        })?;

        if looks_like_verification_challenge(&body) {
            return Err(ProviderError::AuthRequired);
        }

        Ok(body)
    }
}

#[async_trait]
impl FeedProvider for WebApiProvider {
    async fn fetch_fyp(&self, cursor: Option<&str>) -> Result<FeedPage, ProviderError> {
        let mut url =
            Url::parse(&format!("{}/api/recommend/item_list/", self.base_url)).map_err(|e| {
                ProviderError::Internal {
                    message: e.to_string(),
                }
            })?;
        url.query_pairs_mut()
            .append_pair("count", "12")
            .append_pair("region", &self.region.region)
            .append_pair("app_language", &self.region.language);
        if let Some(c) = cursor {
            url.query_pairs_mut().append_pair("cursor", c);
        }
        let body = self.get_text(url.as_str()).await?;
        parse_feed_json(&body)
    }

    async fn fetch_following(&self, cursor: Option<&str>) -> Result<FeedPage, ProviderError> {
        let mut url =
            Url::parse(&format!("{}/api/follow/item_list/", self.base_url)).map_err(|e| {
                ProviderError::Internal {
                    message: e.to_string(),
                }
            })?;
        url.query_pairs_mut()
            .append_pair("count", "12")
            .append_pair("region", &self.region.region)
            .append_pair("app_language", &self.region.language);
        if let Some(c) = cursor {
            url.query_pairs_mut().append_pair("cursor", c);
        }
        let body = self.get_text(url.as_str()).await?;
        parse_feed_json(&body)
    }

    async fn search(
        &self,
        query: &str,
        tab: SearchTab,
        cursor: Option<&str>,
    ) -> Result<SearchResult, ProviderError> {
        let mut url =
            Url::parse(&format!("{}/api/search/general/full/", self.base_url)).map_err(|e| {
                ProviderError::Internal {
                    message: e.to_string(),
                }
            })?;
        url.query_pairs_mut()
            .append_pair("keyword", query)
            .append_pair("region", &self.region.region);
        if let Some(c) = cursor {
            url.query_pairs_mut().append_pair("offset", c);
        }
        let body = self.get_text(url.as_str()).await?;
        let page = parse_feed_json(&body)?;

        let mut authors = Vec::new();
        let mut sounds = Vec::new();
        for item in &page.items {
            if !authors.iter().any(|a: &Author| a.id == item.author.id) {
                authors.push(item.author.clone());
            }
            if let Some(s) = &item.sound {
                if !sounds.iter().any(|x: &SoundInfo| x.id == s.id) {
                    sounds.push(s.clone());
                }
            }
        }

        Ok(SearchResult {
            query: query.to_string(),
            tab,
            videos: if tab == SearchTab::Videos {
                page.items
            } else {
                Vec::new()
            },
            authors: if tab == SearchTab::Authors {
                authors
            } else {
                Vec::new()
            },
            sounds: if tab == SearchTab::Sounds {
                sounds
            } else {
                Vec::new()
            },
            next_cursor: page.next_cursor,
            has_more: page.has_more,
        })
    }

    async fn fetch_profile(
        &self,
        unique_id: &str,
        cursor: Option<&str>,
    ) -> Result<AuthorProfilePage, ProviderError> {
        let handle = unique_id.trim_start_matches('@');
        let mut url =
            Url::parse(&format!("{}/api/post/item_list/", self.base_url)).map_err(|e| {
                ProviderError::Internal {
                    message: e.to_string(),
                }
            })?;
        url.query_pairs_mut()
            .append_pair("uniqueId", handle)
            .append_pair("count", "18");
        if let Some(c) = cursor {
            url.query_pairs_mut().append_pair("cursor", c);
        }
        let body = self.get_text(url.as_str()).await?;
        let page = parse_feed_json(&body)?;
        let author = page
            .items
            .first()
            .map(|i| i.author.clone())
            .ok_or_else(|| ProviderError::NotFound {
                resource: format!("@{handle}"),
            })?;

        Ok(AuthorProfilePage {
            author,
            videos: page.items,
            next_cursor: page.next_cursor,
            has_more: page.has_more,
        })
    }

    async fn fetch_comments(
        &self,
        item_id: &str,
        cursor: Option<&str>,
    ) -> Result<CommentsPage, ProviderError> {
        let mut url = Url::parse(&format!("{}/api/comment/list/", self.base_url)).map_err(|e| {
            ProviderError::Internal {
                message: e.to_string(),
            }
        })?;
        url.query_pairs_mut()
            .append_pair("aweme_id", item_id)
            .append_pair("count", "20");
        if let Some(c) = cursor {
            url.query_pairs_mut().append_pair("cursor", c);
        }
        let body = self.get_text(url.as_str()).await?;
        parse_comments_json(item_id, &body)
    }
}

fn looks_like_verification_challenge(body: &str) -> bool {
    let lower = body.to_lowercase();
    lower.contains("verify_bar")
        || lower.contains("captcha_verify")
        || lower.contains("ttwid_verify")
        || (lower.contains("<html") && lower.contains("captcha"))
}

/// Parses a feed JSON payload (`itemList` or `data` array) with graceful field fallbacks.
pub fn parse_feed_json(raw: &str) -> Result<FeedPage, ProviderError> {
    let root: Value = serde_json::from_str(raw).map_err(|e| ProviderError::Parse {
        message: format!("invalid feed JSON: {e}"),
    })?;

    let list = root
        .get("itemList")
        .or_else(|| root.get("items"))
        .or_else(|| root.get("data"))
        .and_then(Value::as_array)
        .ok_or_else(|| ProviderError::Parse {
            message: "feed JSON missing itemList/items/data array".to_string(),
        })?;

    let mut items = Vec::with_capacity(list.len());
    for entry in list {
        let item_val = entry.get("item").unwrap_or(entry);
        if let Some(parsed) = parse_feed_item(item_val) {
            items.push(parsed);
        }
    }

    let next_cursor = root
        .get("cursor")
        .and_then(|v| {
            v.as_str()
                .map(str::to_string)
                .or_else(|| v.as_i64().map(|n| n.to_string()))
        })
        .filter(|s| !s.is_empty() && s != "0");

    let has_more = root
        .get("hasMore")
        .or_else(|| root.get("has_more"))
        .and_then(|v| v.as_bool().or_else(|| v.as_i64().map(|n| n != 0)))
        .unwrap_or(next_cursor.is_some());

    Ok(FeedPage {
        items,
        next_cursor,
        has_more,
    })
}

fn parse_feed_item(v: &Value) -> Option<FeedItem> {
    let id = v.get("id").and_then(Value::as_str)?.to_string();
    let description = v
        .get("desc")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();

    let author_v = v.get("author");
    let author_stats = v.get("authorStats");
    let author = Author {
        id: str_field(author_v, "id").unwrap_or_else(|| format!("author-{id}")),
        unique_id: str_field(author_v, "uniqueId").unwrap_or_else(|| "unknown".to_string()),
        nickname: str_field(author_v, "nickname").unwrap_or_else(|| "Unknown".to_string()),
        avatar_url: str_field(author_v, "avatarMedium")
            .or_else(|| str_field(author_v, "avatarThumb"))
            .unwrap_or_default(),
        bio: str_field(author_v, "signature").unwrap_or_default(),
        verified: author_v
            .and_then(|a| a.get("verified"))
            .and_then(Value::as_bool)
            .unwrap_or(false),
        follower_count: u64_field(author_stats, "followerCount"),
        following_count: u64_field(author_stats, "followingCount"),
        likes_count: u64_field(author_stats, "heartCount"),
        video_count: u64_field(author_stats, "videoCount"),
        is_following: false,
    };

    let mut carousel = Vec::new();
    if let Some(images) = v
        .get("imagePost")
        .and_then(|p| p.get("images"))
        .and_then(Value::as_array)
    {
        for (idx, img) in images.iter().enumerate() {
            let url = img
                .get("imageURL")
                .and_then(|u| u.get("urlList"))
                .and_then(Value::as_array)
                .and_then(|arr| arr.first())
                .and_then(Value::as_str)
                .unwrap_or_default();
            if !url.is_empty() {
                carousel.push(CarouselItem {
                    index: u32::try_from(idx).unwrap_or(0),
                    image_url: url.to_string(),
                    width: u32::try_from(u64_field(Some(img), "imageWidth")).unwrap_or(1080),
                    height: u32::try_from(u64_field(Some(img), "imageHeight")).unwrap_or(1920),
                });
            }
        }
    }

    let video_v = v.get("video");
    let play_url = str_field(video_v, "playAddr").unwrap_or_default();
    let video = if !play_url.is_empty() {
        Some(VideoAsset {
            play_url,
            fallback_url: str_field(video_v, "downloadAddr"),
            cover_url: str_field(video_v, "cover").unwrap_or_default(),
            dynamic_cover_url: str_field(video_v, "dynamicCover"),
            audio_url: str_field(v.get("music"), "playUrl"),
            width: u32::try_from(u64_field(video_v, "width")).unwrap_or(1080),
            height: u32::try_from(u64_field(video_v, "height")).unwrap_or(1920),
            duration_ms: u64_field(video_v, "duration").saturating_mul(1000),
            bitrate: u32::try_from(u64_field(video_v, "bitrate")).unwrap_or(0),
            codec: str_field(video_v, "codecType").unwrap_or_else(|| "h264".to_string()),
        })
    } else {
        None
    };

    let sound = v.get("music").map(|m| SoundInfo {
        id: str_field(Some(m), "id").unwrap_or_default(),
        title: str_field(Some(m), "title").unwrap_or_else(|| "Original Sound".to_string()),
        author_name: str_field(Some(m), "authorName").unwrap_or_else(|| author.nickname.clone()),
        cover_url: str_field(Some(m), "coverMedium").unwrap_or_default(),
        play_url: str_field(Some(m), "playUrl"),
        duration_ms: u64_field(Some(m), "duration").saturating_mul(1000),
    });

    let is_live =
        v.get("liveRoom").is_some() || v.get("isLive").and_then(Value::as_bool).unwrap_or(false);
    let kind = if is_live {
        MediaKind::Live
    } else if !carousel.is_empty() {
        MediaKind::PhotoCarousel
    } else {
        MediaKind::Video
    };

    let stats = v.get("stats");
    let hashtags = v
        .get("challenges")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|c| c.get("title").and_then(Value::as_str).map(str::to_string))
                .collect()
        })
        .unwrap_or_default();

    Some(FeedItem {
        id,
        kind,
        description,
        created_at_epoch_sec: v
            .get("createTime")
            .and_then(Value::as_i64)
            .unwrap_or_default(),
        author,
        video,
        carousel,
        sound,
        like_count: u64_field(stats, "diggCount"),
        comment_count: u64_field(stats, "commentCount"),
        share_count: u64_field(stats, "shareCount"),
        bookmark_count: u64_field(stats, "collectCount"),
        play_count: u64_field(stats, "playCount"),
        is_liked: false,
        is_bookmarked: false,
        is_ad: v.get("isAd").and_then(Value::as_bool).unwrap_or(false),
        is_sponsored: v
            .get("adLabelVersion")
            .and_then(Value::as_i64)
            .is_some_and(|n| n > 0),
        is_shop: v.get("anchors").and_then(Value::as_array).is_some_and(|a| {
            a.iter()
                .any(|x| x.get("type").and_then(Value::as_i64) == Some(35))
        }),
        is_live,
        hashtags,
    })
}

/// Parses a Schema.org `VideoObject` JSON-LD snippet into a `FeedItem` (graceful fallback).
pub fn parse_json_ld_video(raw: &str) -> Result<FeedItem, ProviderError> {
    let v: Value = serde_json::from_str(raw).map_err(|e| ProviderError::Parse {
        message: format!("invalid JSON-LD: {e}"),
    })?;

    let id = v
        .get("identifier")
        .or_else(|| v.get("url"))
        .and_then(Value::as_str)
        .unwrap_or("jsonld-video")
        .to_string();
    let description = v
        .get("description")
        .or_else(|| v.get("name"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let content_url = v
        .get("contentUrl")
        .and_then(Value::as_str)
        .ok_or_else(|| ProviderError::Parse {
            message: "JSON-LD VideoObject missing contentUrl".to_string(),
        })?
        .to_string();
    let cover_url = v
        .get("thumbnailUrl")
        .and_then(|t| {
            t.as_str().map(str::to_string).or_else(|| {
                t.as_array()
                    .and_then(|a| a.first())
                    .and_then(Value::as_str)
                    .map(str::to_string)
            })
        })
        .unwrap_or_default();

    let author_name = v
        .get("creator")
        .and_then(|c| c.get("name"))
        .and_then(Value::as_str)
        .unwrap_or("Creator")
        .to_string();
    let author_handle = v
        .get("creator")
        .and_then(|c| c.get("alternateName"))
        .and_then(Value::as_str)
        .unwrap_or("creator")
        .trim_start_matches('@')
        .to_string();

    let duration_ms = v
        .get("duration")
        .and_then(Value::as_str)
        .map(parse_iso8601_duration_ms)
        .unwrap_or(0);

    Ok(FeedItem {
        id,
        kind: MediaKind::Video,
        description,
        created_at_epoch_sec: 0,
        author: Author {
            id: author_handle.clone(),
            unique_id: author_handle,
            nickname: author_name,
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
            play_url: content_url,
            fallback_url: None,
            cover_url,
            dynamic_cover_url: None,
            audio_url: None,
            width: 1080,
            height: 1920,
            duration_ms,
            bitrate: 0,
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
    })
}

fn parse_comments_json(item_id: &str, raw: &str) -> Result<CommentsPage, ProviderError> {
    let root: Value = serde_json::from_str(raw).map_err(|e| ProviderError::Parse {
        message: format!("invalid comments JSON: {e}"),
    })?;
    let list = root
        .get("comments")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    let comments = list
        .iter()
        .filter_map(|c| {
            let cid = c.get("cid").and_then(Value::as_str)?.to_string();
            let user = c.get("user");
            Some(Comment {
                id: cid,
                item_id: item_id.to_string(),
                parent_id: None,
                author_unique_id: str_field(user, "unique_id")
                    .unwrap_or_else(|| "user".to_string()),
                author_nickname: str_field(user, "nickname").unwrap_or_else(|| "User".to_string()),
                author_avatar_url: str_field(user, "avatar_thumb").unwrap_or_default(),
                text: c
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                created_at_epoch_sec: c.get("create_time").and_then(Value::as_i64).unwrap_or(0),
                like_count: u64_field(Some(c), "digg_count"),
                is_liked: false,
                reply_count: u32::try_from(u64_field(Some(c), "reply_comment_total")).unwrap_or(0),
                replies: Vec::new(),
            })
        })
        .collect();

    let next_cursor = root
        .get("cursor")
        .and_then(Value::as_i64)
        .map(|n| n.to_string());
    let has_more = root
        .get("has_more")
        .and_then(Value::as_i64)
        .is_some_and(|n| n != 0);

    Ok(CommentsPage {
        comments,
        next_cursor,
        has_more,
    })
}

fn parse_iso8601_duration_ms(input: &str) -> u64 {
    let s = input.trim().strip_prefix("PT").unwrap_or(input);
    let mut total_sec: u64 = 0;
    let mut num_buf = String::new();
    for ch in s.chars() {
        if ch.is_ascii_digit() {
            num_buf.push(ch);
        } else {
            let val = num_buf.parse::<u64>().unwrap_or(0);
            num_buf.clear();
            match ch {
                'H' | 'h' => total_sec = total_sec.saturating_add(val.saturating_mul(3600)),
                'M' | 'm' => total_sec = total_sec.saturating_add(val.saturating_mul(60)),
                'S' | 's' => total_sec = total_sec.saturating_add(val),
                _ => {}
            }
        }
    }
    total_sec.saturating_mul(1000)
}

fn str_field(obj: Option<&Value>, key: &str) -> Option<String> {
    obj?.get(key)?.as_str().map(str::to_string)
}

fn u64_field(obj: Option<&Value>, key: &str) -> u64 {
    obj.and_then(|o| o.get(key))
        .and_then(|v| {
            v.as_u64()
                .or_else(|| v.as_str().and_then(|s| s.parse::<u64>().ok()))
        })
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_socks5_and_http_proxies() {
        let ok_socks = RegionConfig {
            proxy_url: Some("socks5h://127.0.0.1:1080".to_string()),
            ..RegionConfig::default()
        };
        assert!(build_http_client(&ok_socks, Some("sessionid=abc")).is_ok());

        let ok_http = RegionConfig {
            proxy_url: Some("http://127.0.0.1:8080".to_string()),
            ..RegionConfig::default()
        };
        assert!(build_http_client(&ok_http, None).is_ok());

        let bad_scheme = RegionConfig {
            proxy_url: Some("ftp://127.0.0.1:21".to_string()),
            ..RegionConfig::default()
        };
        assert!(matches!(
            build_http_client(&bad_scheme, None),
            Err(ProviderError::InvalidProxy { .. })
        ));
    }

    #[test]
    fn parses_feed_json_and_json_ld() {
        let feed_raw = r#"{
            "cursor": "20",
            "hasMore": true,
            "itemList": [
                {
                    "id": "7410001",
                    "desc": "Test clip #rust",
                    "createTime": 1760000000,
                    "isAd": false,
                    "author": { "id": "u1", "uniqueId": "dev", "nickname": "Dev", "verified": true },
                    "authorStats": { "followerCount": 500, "followingCount": 10, "heartCount": 2000, "videoCount": 3 },
                    "video": { "playAddr": "https://cdn.example/v.mp4", "cover": "https://cdn.example/c.jpg", "duration": 14, "width": 1080, "height": 1920 },
                    "stats": { "diggCount": 99, "commentCount": 5, "shareCount": 2, "collectCount": 7, "playCount": 1200 },
                    "challenges": [ { "title": "rust" } ]
                }
            ]
        }"#;
        let page = parse_feed_json(feed_raw).unwrap();
        assert_eq!(page.items.len(), 1);
        assert!(page.has_more);
        assert_eq!(page.next_cursor.as_deref(), Some("20"));
        assert_eq!(page.items[0].video.as_ref().unwrap().duration_ms, 14_000);

        let ld_raw = r#"{
            "@type": "VideoObject",
            "identifier": "ld-1",
            "description": "Fallback clip",
            "contentUrl": "https://cdn.example/fallback.mp4",
            "thumbnailUrl": ["https://cdn.example/t.jpg"],
            "duration": "PT1M5S",
            "creator": { "name": "Alice", "alternateName": "@alice" }
        }"#;
        let ld_item = parse_json_ld_video(ld_raw).unwrap();
        assert_eq!(ld_item.id, "ld-1");
        assert_eq!(ld_item.author.unique_id, "alice");
        assert_eq!(ld_item.video.as_ref().unwrap().duration_ms, 65_000);
    }
}
