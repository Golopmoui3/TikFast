use serde::{Deserialize, Serialize};

/// Content type of a feed item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MediaKind {
    Video,
    PhotoCarousel,
    Live,
}

/// Author profile metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Author {
    pub id: String,
    pub unique_id: String,
    pub nickname: String,
    pub avatar_url: String,
    pub bio: String,
    pub verified: bool,
    pub follower_count: u64,
    pub following_count: u64,
    pub likes_count: u64,
    pub video_count: u64,
    pub is_following: bool,
}

/// Video stream asset with optional watermark-free and audio URLs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VideoAsset {
    /// Clean / no-watermark playback & download URL (preferred).
    pub play_url: String,
    /// Fallback URL if primary fails or carries a watermark.
    pub fallback_url: Option<String>,
    /// Static cover frame URL.
    pub cover_url: String,
    /// Dynamic animated cover URL (optional).
    pub dynamic_cover_url: Option<String>,
    /// Standalone audio track URL (if available).
    pub audio_url: Option<String>,
    pub width: u32,
    pub height: u32,
    pub duration_ms: u64,
    pub bitrate: u32,
    pub codec: String,
}

/// Single slide inside a photo carousel post.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CarouselItem {
    pub index: u32,
    pub image_url: String,
    pub width: u32,
    pub height: u32,
}

/// Audio / music track metadata attached to a post.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SoundInfo {
    pub id: String,
    pub title: String,
    pub author_name: String,
    pub cover_url: String,
    pub play_url: Option<String>,
    pub duration_ms: u64,
}

/// Unified feed item rendered in VerticalPager, grids, and search results.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FeedItem {
    pub id: String,
    pub kind: MediaKind,
    pub description: String,
    pub created_at_epoch_sec: i64,
    pub author: Author,
    pub video: Option<VideoAsset>,
    pub carousel: Vec<CarouselItem>,
    pub sound: Option<SoundInfo>,
    pub like_count: u64,
    pub comment_count: u64,
    pub share_count: u64,
    pub bookmark_count: u64,
    pub play_count: u64,
    pub is_liked: bool,
    pub is_bookmarked: bool,
    /// Filter classification flags.
    pub is_ad: bool,
    pub is_sponsored: bool,
    pub is_shop: bool,
    pub is_live: bool,
    pub hashtags: Vec<String>,
}

/// Comment (with optional nested replies).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Comment {
    pub id: String,
    pub item_id: String,
    pub parent_id: Option<String>,
    pub author_unique_id: String,
    pub author_nickname: String,
    pub author_avatar_url: String,
    pub text: String,
    pub created_at_epoch_sec: i64,
    pub like_count: u64,
    pub is_liked: bool,
    pub reply_count: u32,
    pub replies: Vec<Comment>,
}

/// Paginated feed response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FeedPage {
    pub items: Vec<FeedItem>,
    pub next_cursor: Option<String>,
    pub has_more: bool,
}

/// Paginated author profile response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthorProfilePage {
    pub author: Author,
    pub videos: Vec<FeedItem>,
    pub next_cursor: Option<String>,
    pub has_more: bool,
}

/// Paginated comments response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommentsPage {
    pub comments: Vec<Comment>,
    pub next_cursor: Option<String>,
    pub has_more: bool,
}

/// Search tab scope.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SearchTab {
    Videos,
    Authors,
    Sounds,
}

/// Search response covering videos, authors, and sounds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchResult {
    pub query: String,
    pub tab: SearchTab,
    pub videos: Vec<FeedItem>,
    pub authors: Vec<Author>,
    pub sounds: Vec<SoundInfo>,
    pub next_cursor: Option<String>,
    pub has_more: bool,
}

/// Region, locale, and proxy configuration for the Rust HTTP client.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegionConfig {
    /// ISO 3166-1 alpha-2 country code (e.g. "US", "KZ", "DE", "JP").
    pub region: String,
    /// BCP-47 language tag (e.g. "en-US", "ru-RU", "kk-KZ").
    pub language: String,
    /// IANA timezone (e.g. "UTC", "Asia/Almaty", "America/New_York").
    pub timezone: String,
    /// Optional proxy URL: "socks5h://host:port", "socks5://user:pass@host:port", or "http://host:port".
    pub proxy_url: Option<String>,
}

impl Default for RegionConfig {
    fn default() -> Self {
        Self {
            region: "US".to_string(),
            language: "en-US".to_string(),
            timezone: "UTC".to_string(),
            proxy_url: None,
        }
    }
}

/// Persistent mod feature toggles & player preferences.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModSettings {
    pub block_ads: bool,
    pub block_sponsored: bool,
    pub block_shop: bool,
    pub block_live: bool,
    pub blocked_keywords: Vec<String>,
    /// Minimum video duration in seconds (0 = disabled).
    pub min_duration_sec: u32,
    /// Maximum video duration in seconds (0 = disabled).
    pub max_duration_sec: u32,
    /// Automatically scroll to next video on playback completion.
    pub auto_scroll: bool,
    /// Loop current video when auto_scroll is disabled.
    pub loop_video: bool,
    /// Default playback speed (0.5, 1.0, 1.25, 1.5, 2.0, 3.0).
    pub default_speed: f32,
    /// Start in clean-screen (minimal chrome) mode.
    pub clean_screen_default: bool,
    /// Enable full scrubber bar on all videos including <10s clips.
    pub force_full_scrubber: bool,
    /// Maximum disk+RAM cache budget in megabytes (default 256 MB).
    pub cache_limit_mb: u32,
    /// Number of upcoming videos to prefetch ahead (default 2).
    pub prefetch_ahead: u8,
    /// Use offline mock fixture provider for instant local testing.
    pub use_mock_provider: bool,
    pub region_config: RegionConfig,
}

impl Default for ModSettings {
    fn default() -> Self {
        Self {
            block_ads: true,
            block_sponsored: true,
            block_shop: true,
            block_live: true,
            blocked_keywords: Vec::new(),
            min_duration_sec: 0,
            max_duration_sec: 0,
            auto_scroll: false,
            loop_video: true,
            default_speed: 1.0,
            clean_screen_default: false,
            force_full_scrubber: true,
            cache_limit_mb: 256,
            prefetch_ahead: 2,
            use_mock_provider: true,
            region_config: RegionConfig::default(),
        }
    }
}

/// What media asset to download for a FeedItem.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DownloadTarget {
    VideoNoWatermark,
    PhotoCarouselAll,
    AudioOnly,
}

/// Progress snapshot reported during media downloads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DownloadProgress {
    pub task_id: String,
    pub item_id: String,
    pub target: DownloadTarget,
    pub bytes_downloaded: u64,
    pub total_bytes: Option<u64>,
    pub completed_files: u32,
    pub total_files: u32,
    pub saved_paths: Vec<String>,
    pub is_done: bool,
    pub is_cancelled: bool,
    pub error: Option<String>,
}

/// Cache telemetry snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CacheStats {
    pub used_bytes: u64,
    pub limit_bytes: u64,
    pub entry_count: u32,
    pub proxy_base_url: String,
}

/// Structured error type shared across core, provider, cache, downloader, and FFI.
#[derive(Debug, Clone, thiserror::Error, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProviderError {
    #[error("network error: {message}")]
    Network { message: String },
    #[error("invalid proxy configuration: {message}")]
    InvalidProxy { message: String },
    #[error("parse error: {message}")]
    Parse { message: String },
    #[error("rate limited (retry after {retry_after_sec}s)")]
    RateLimited { retry_after_sec: u32 },
    #[error("authentication or verification required in WebView")]
    AuthRequired,
    #[error("not found: {resource}")]
    NotFound { resource: String },
    #[error("storage error: {message}")]
    Storage { message: String },
    #[error("download cancelled")]
    Cancelled,
    #[error("internal error: {message}")]
    Internal { message: String },
}
