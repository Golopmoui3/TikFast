use std::path::PathBuf;
use std::sync::Arc;

use parking_lot::RwLock;
use tikfast_cache::PrefetchManager;
use tikfast_core::{models as core, FeedFilter, LocalStorage};
use tikfast_downloader::MediaDownloader;
use tikfast_provider::{build_http_client, FeedProvider, MockFixtureProvider, WebApiProvider};
use tokio::runtime::{Builder as RuntimeBuilder, Runtime};

uniffi::setup_scaffolding!();

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum MediaKind {
    Video,
    PhotoCarousel,
    Live,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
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

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct VideoAsset {
    pub play_url: String,
    pub fallback_url: Option<String>,
    pub cover_url: String,
    pub dynamic_cover_url: Option<String>,
    pub audio_url: Option<String>,
    pub width: u32,
    pub height: u32,
    pub duration_ms: u64,
    pub bitrate: u32,
    pub codec: String,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct CarouselItem {
    pub index: u32,
    pub image_url: String,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SoundInfo {
    pub id: String,
    pub title: String,
    pub author_name: String,
    pub cover_url: String,
    pub play_url: Option<String>,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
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
    pub is_ad: bool,
    pub is_sponsored: bool,
    pub is_shop: bool,
    pub is_live: bool,
    pub hashtags: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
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

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FeedPage {
    pub items: Vec<FeedItem>,
    pub next_cursor: Option<String>,
    pub has_more: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AuthorProfilePage {
    pub author: Author,
    pub videos: Vec<FeedItem>,
    pub next_cursor: Option<String>,
    pub has_more: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct CommentsPage {
    pub comments: Vec<Comment>,
    pub next_cursor: Option<String>,
    pub has_more: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum SearchTab {
    Videos,
    Authors,
    Sounds,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SearchResult {
    pub query: String,
    pub tab: SearchTab,
    pub videos: Vec<FeedItem>,
    pub authors: Vec<Author>,
    pub sounds: Vec<SoundInfo>,
    pub next_cursor: Option<String>,
    pub has_more: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct RegionConfig {
    pub region: String,
    pub language: String,
    pub timezone: String,
    pub proxy_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ModSettings {
    pub block_ads: bool,
    pub block_sponsored: bool,
    pub block_shop: bool,
    pub block_live: bool,
    pub blocked_keywords: Vec<String>,
    pub min_duration_sec: u32,
    pub max_duration_sec: u32,
    pub auto_scroll: bool,
    pub loop_video: bool,
    pub default_speed: f32,
    pub clean_screen_default: bool,
    pub force_full_scrubber: bool,
    pub cache_limit_mb: u32,
    pub prefetch_ahead: u8,
    pub use_mock_provider: bool,
    pub region_config: RegionConfig,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum DownloadTarget {
    VideoNoWatermark,
    PhotoCarouselAll,
    AudioOnly,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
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

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct CacheStats {
    pub used_bytes: u64,
    pub limit_bytes: u64,
    pub entry_count: u32,
    pub proxy_base_url: String,
}

#[derive(Debug, Clone, thiserror::Error, uniffi::Error)]
pub enum ProviderError {
    #[error("network error: {detail}")]
    Network { detail: String },
    #[error("invalid proxy configuration: {detail}")]
    InvalidProxy { detail: String },
    #[error("parse error: {detail}")]
    Parse { detail: String },
    #[error("rate limited (retry after {retry_after_sec}s)")]
    RateLimited { retry_after_sec: u32 },
    #[error("authentication or verification required in WebView")]
    AuthRequired,
    #[error("not found: {resource}")]
    NotFound { resource: String },
    #[error("storage error: {detail}")]
    Storage { detail: String },
    #[error("download cancelled")]
    Cancelled,
    #[error("internal error: {detail}")]
    Internal { detail: String },
}

#[uniffi::export(callback_interface)]
pub trait DownloadProgressListener: Send + Sync {
    fn on_progress(&self, progress: DownloadProgress);
}

#[derive(uniffi::Object)]
pub struct TikFastEngine {
    runtime: Runtime,
    storage: LocalStorage,
    settings: RwLock<core::ModSettings>,
    cookie_header: RwLock<Option<String>>,
    mock_provider: MockFixtureProvider,
    web_provider: RwLock<WebApiProvider>,
    prefetch: PrefetchManager,
    downloader: MediaDownloader,
}

#[uniffi::export]
impl TikFastEngine {
    #[uniffi::constructor]
    pub fn new(data_dir: String, cache_dir: String) -> Result<Arc<Self>, ProviderError> {
        init_android_logger();

        let runtime = RuntimeBuilder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .map_err(|e| ProviderError::Internal {
                detail: format!("failed to create tokio runtime: {e}"),
            })?;

        let db_path = PathBuf::from(&data_dir).join("tikfast.db");
        let storage = LocalStorage::open(&db_path).map_err(ProviderError::from)?;
        let settings = storage.load_settings().map_err(ProviderError::from)?;

        let web_provider = WebApiProvider::new(settings.region_config.clone(), None)
            .map_err(ProviderError::from)?;
        let http_client = web_provider.client();
        let cache_limit_bytes = u64::from(settings.cache_limit_mb.max(32)) * 1024 * 1024;
        let prefetch = runtime
            .block_on(PrefetchManager::new(
                PathBuf::from(cache_dir),
                cache_limit_bytes,
                http_client,
            ))
            .map_err(ProviderError::from)?;

        Ok(Arc::new(Self {
            runtime,
            storage,
            settings: RwLock::new(settings),
            cookie_header: RwLock::new(None),
            mock_provider: MockFixtureProvider::new(),
            web_provider: RwLock::new(web_provider),
            prefetch,
            downloader: MediaDownloader::new(),
        }))
    }

    pub fn get_settings(&self) -> ModSettings {
        self.settings.read().clone().into()
    }

    pub fn update_settings(&self, settings: ModSettings) -> Result<(), ProviderError> {
        let core_settings: core::ModSettings = settings.into();
        let cookies = self.cookie_header.read().clone();
        let new_web = WebApiProvider::new(core_settings.region_config.clone(), cookies)
            .map_err(ProviderError::from)?;
        let new_client = new_web.client();

        self.storage
            .save_settings(&core_settings)
            .map_err(ProviderError::from)?;
        self.prefetch
            .set_limit_bytes(u64::from(core_settings.cache_limit_mb.max(32)) * 1024 * 1024);
        self.prefetch.update_client(new_client);
        *self.web_provider.write() = new_web;
        *self.settings.write() = core_settings;
        Ok(())
    }

    pub fn set_session_cookies(&self, cookie_header: Option<String>) -> Result<(), ProviderError> {
        let region = self.settings.read().region_config.clone();
        let new_web =
            WebApiProvider::new(region, cookie_header.clone()).map_err(ProviderError::from)?;
        self.prefetch.update_client(new_web.client());
        *self.web_provider.write() = new_web;
        *self.cookie_header.write() = cookie_header;
        Ok(())
    }

    pub fn fetch_fyp(&self, cursor: Option<String>) -> Result<FeedPage, ProviderError> {
        let settings = self.settings.read().clone();
        let filter = FeedFilter::new(settings.clone());
        let raw_page = self.runtime.block_on(async {
            if settings.use_mock_provider {
                self.mock_provider.fetch_fyp(cursor.as_deref()).await
            } else {
                let provider = self.web_provider.read().clone();
                provider.fetch_fyp(cursor.as_deref()).await
            }
        })?;

        let mut filtered = filter.filter_items(raw_page.items);
        for item in &mut filtered {
            if let Ok(bookmarked) = self.storage.is_bookmarked(&item.id) {
                item.is_bookmarked = bookmarked;
            }
        }

        Ok(FeedPage {
            items: filtered.into_iter().map(Into::into).collect(),
            next_cursor: raw_page.next_cursor,
            has_more: raw_page.has_more,
        })
    }

    pub fn fetch_following(&self, cursor: Option<String>) -> Result<FeedPage, ProviderError> {
        let settings = self.settings.read().clone();
        let filter = FeedFilter::new(settings.clone());
        let raw_page = self.runtime.block_on(async {
            if settings.use_mock_provider {
                self.mock_provider.fetch_following(cursor.as_deref()).await
            } else {
                let provider = self.web_provider.read().clone();
                provider.fetch_following(cursor.as_deref()).await
            }
        })?;

        let filtered = filter.filter_items(raw_page.items);
        Ok(FeedPage {
            items: filtered.into_iter().map(Into::into).collect(),
            next_cursor: raw_page.next_cursor,
            has_more: raw_page.has_more,
        })
    }

    pub fn search(
        &self,
        query: String,
        tab: SearchTab,
        cursor: Option<String>,
    ) -> Result<SearchResult, ProviderError> {
        let _ = self.storage.add_search_history(&query);
        let settings = self.settings.read().clone();
        let core_tab: core::SearchTab = tab.into();
        let res = self.runtime.block_on(async {
            if settings.use_mock_provider {
                self.mock_provider
                    .search(&query, core_tab, cursor.as_deref())
                    .await
            } else {
                let provider = self.web_provider.read().clone();
                provider.search(&query, core_tab, cursor.as_deref()).await
            }
        })?;
        Ok(res.into())
    }

    pub fn fetch_profile(
        &self,
        unique_id: String,
        cursor: Option<String>,
    ) -> Result<AuthorProfilePage, ProviderError> {
        let settings = self.settings.read().clone();
        let res = self.runtime.block_on(async {
            if settings.use_mock_provider {
                self.mock_provider
                    .fetch_profile(&unique_id, cursor.as_deref())
                    .await
            } else {
                let provider = self.web_provider.read().clone();
                provider.fetch_profile(&unique_id, cursor.as_deref()).await
            }
        })?;
        Ok(res.into())
    }

    pub fn fetch_comments(
        &self,
        item_id: String,
        cursor: Option<String>,
    ) -> Result<CommentsPage, ProviderError> {
        let settings = self.settings.read().clone();
        let res = self.runtime.block_on(async {
            if settings.use_mock_provider {
                self.mock_provider
                    .fetch_comments(&item_id, cursor.as_deref())
                    .await
            } else {
                let provider = self.web_provider.read().clone();
                provider.fetch_comments(&item_id, cursor.as_deref()).await
            }
        })?;
        Ok(res.into())
    }

    pub fn toggle_bookmark(&self, item: FeedItem) -> Result<bool, ProviderError> {
        let core_item: core::FeedItem = item.into();
        self.storage
            .toggle_bookmark(&core_item)
            .map_err(ProviderError::from)
    }

    pub fn get_bookmarks(&self) -> Result<Vec<FeedItem>, ProviderError> {
        let items = self.storage.get_bookmarks().map_err(ProviderError::from)?;
        Ok(items.into_iter().map(Into::into).collect())
    }

    pub fn record_watch_history(
        &self,
        item_id: String,
        watched_ms: u64,
    ) -> Result<(), ProviderError> {
        self.storage
            .record_watch_history(&item_id, watched_ms)
            .map_err(ProviderError::from)
    }

    pub fn get_search_history(&self) -> Result<Vec<String>, ProviderError> {
        self.storage
            .get_search_history(20)
            .map_err(ProviderError::from)
    }

    pub fn clear_search_history(&self) -> Result<(), ProviderError> {
        self.storage
            .clear_search_history()
            .map_err(ProviderError::from)
    }

    pub fn prefetch_window(&self, items: Vec<FeedItem>, current_index: u32) {
        let ahead = usize::from(self.settings.read().prefetch_ahead);
        let core_items: Vec<core::FeedItem> = items.into_iter().map(Into::into).collect();
        let _guard = self.runtime.enter();
        self.prefetch
            .prefetch_window(&core_items, current_index as usize, ahead);
    }

    pub fn resolve_playback_url(&self, item_id: String, original_url: String) -> String {
        self.prefetch.resolve_playback_url(&item_id, &original_url)
    }

    pub fn get_cache_stats(&self) -> CacheStats {
        self.prefetch.stats().into()
    }

    pub fn clear_cache(&self) -> Result<(), ProviderError> {
        self.prefetch.clear().map_err(ProviderError::from)
    }

    pub fn start_download(
        &self,
        item: FeedItem,
        target: DownloadTarget,
        dest_dir: String,
        listener: Box<dyn DownloadProgressListener>,
    ) -> Result<String, ProviderError> {
        let core_item: core::FeedItem = item.into();
        let core_target: core::DownloadTarget = target.into();
        let region = self.settings.read().region_config.clone();
        let cookies = self.cookie_header.read().clone();
        let client = build_http_client(&region, cookies.as_deref()).map_err(ProviderError::from)?;
        let listener_arc: Arc<dyn DownloadProgressListener> = Arc::from(listener);

        let _guard = self.runtime.enter();
        self.downloader
            .start_download(
                core_item,
                core_target,
                PathBuf::from(dest_dir),
                client,
                Arc::new(move |progress| {
                    listener_arc.on_progress(progress.into());
                }),
            )
            .map_err(ProviderError::from)
    }

    pub fn cancel_download(&self, task_id: String) -> bool {
        self.downloader.cancel(&task_id)
    }
}

fn init_android_logger() {
    #[cfg(target_os = "android")]
    {
        android_logger::init_once(
            android_logger::Config::default()
                .with_max_level(log::LevelFilter::Info)
                .with_tag("TikFastRust"),
        );
    }
}

// --- Core <-> FFI conversions ---

impl From<core::MediaKind> for MediaKind {
    fn from(v: core::MediaKind) -> Self {
        match v {
            core::MediaKind::Video => Self::Video,
            core::MediaKind::PhotoCarousel => Self::PhotoCarousel,
            core::MediaKind::Live => Self::Live,
        }
    }
}

impl From<MediaKind> for core::MediaKind {
    fn from(v: MediaKind) -> Self {
        match v {
            MediaKind::Video => Self::Video,
            MediaKind::PhotoCarousel => Self::PhotoCarousel,
            MediaKind::Live => Self::Live,
        }
    }
}

impl From<core::Author> for Author {
    fn from(v: core::Author) -> Self {
        Self {
            id: v.id,
            unique_id: v.unique_id,
            nickname: v.nickname,
            avatar_url: v.avatar_url,
            bio: v.bio,
            verified: v.verified,
            follower_count: v.follower_count,
            following_count: v.following_count,
            likes_count: v.likes_count,
            video_count: v.video_count,
            is_following: v.is_following,
        }
    }
}

impl From<Author> for core::Author {
    fn from(v: Author) -> Self {
        Self {
            id: v.id,
            unique_id: v.unique_id,
            nickname: v.nickname,
            avatar_url: v.avatar_url,
            bio: v.bio,
            verified: v.verified,
            follower_count: v.follower_count,
            following_count: v.following_count,
            likes_count: v.likes_count,
            video_count: v.video_count,
            is_following: v.is_following,
        }
    }
}

impl From<core::VideoAsset> for VideoAsset {
    fn from(v: core::VideoAsset) -> Self {
        Self {
            play_url: v.play_url,
            fallback_url: v.fallback_url,
            cover_url: v.cover_url,
            dynamic_cover_url: v.dynamic_cover_url,
            audio_url: v.audio_url,
            width: v.width,
            height: v.height,
            duration_ms: v.duration_ms,
            bitrate: v.bitrate,
            codec: v.codec,
        }
    }
}

impl From<VideoAsset> for core::VideoAsset {
    fn from(v: VideoAsset) -> Self {
        Self {
            play_url: v.play_url,
            fallback_url: v.fallback_url,
            cover_url: v.cover_url,
            dynamic_cover_url: v.dynamic_cover_url,
            audio_url: v.audio_url,
            width: v.width,
            height: v.height,
            duration_ms: v.duration_ms,
            bitrate: v.bitrate,
            codec: v.codec,
        }
    }
}

impl From<core::CarouselItem> for CarouselItem {
    fn from(v: core::CarouselItem) -> Self {
        Self {
            index: v.index,
            image_url: v.image_url,
            width: v.width,
            height: v.height,
        }
    }
}

impl From<CarouselItem> for core::CarouselItem {
    fn from(v: CarouselItem) -> Self {
        Self {
            index: v.index,
            image_url: v.image_url,
            width: v.width,
            height: v.height,
        }
    }
}

impl From<core::SoundInfo> for SoundInfo {
    fn from(v: core::SoundInfo) -> Self {
        Self {
            id: v.id,
            title: v.title,
            author_name: v.author_name,
            cover_url: v.cover_url,
            play_url: v.play_url,
            duration_ms: v.duration_ms,
        }
    }
}

impl From<SoundInfo> for core::SoundInfo {
    fn from(v: SoundInfo) -> Self {
        Self {
            id: v.id,
            title: v.title,
            author_name: v.author_name,
            cover_url: v.cover_url,
            play_url: v.play_url,
            duration_ms: v.duration_ms,
        }
    }
}

impl From<core::FeedItem> for FeedItem {
    fn from(v: core::FeedItem) -> Self {
        Self {
            id: v.id,
            kind: v.kind.into(),
            description: v.description,
            created_at_epoch_sec: v.created_at_epoch_sec,
            author: v.author.into(),
            video: v.video.map(Into::into),
            carousel: v.carousel.into_iter().map(Into::into).collect(),
            sound: v.sound.map(Into::into),
            like_count: v.like_count,
            comment_count: v.comment_count,
            share_count: v.share_count,
            bookmark_count: v.bookmark_count,
            play_count: v.play_count,
            is_liked: v.is_liked,
            is_bookmarked: v.is_bookmarked,
            is_ad: v.is_ad,
            is_sponsored: v.is_sponsored,
            is_shop: v.is_shop,
            is_live: v.is_live,
            hashtags: v.hashtags,
        }
    }
}

impl From<FeedItem> for core::FeedItem {
    fn from(v: FeedItem) -> Self {
        Self {
            id: v.id,
            kind: v.kind.into(),
            description: v.description,
            created_at_epoch_sec: v.created_at_epoch_sec,
            author: v.author.into(),
            video: v.video.map(Into::into),
            carousel: v.carousel.into_iter().map(Into::into).collect(),
            sound: v.sound.map(Into::into),
            like_count: v.like_count,
            comment_count: v.comment_count,
            share_count: v.share_count,
            bookmark_count: v.bookmark_count,
            play_count: v.play_count,
            is_liked: v.is_liked,
            is_bookmarked: v.is_bookmarked,
            is_ad: v.is_ad,
            is_sponsored: v.is_sponsored,
            is_shop: v.is_shop,
            is_live: v.is_live,
            hashtags: v.hashtags,
        }
    }
}

impl From<core::Comment> for Comment {
    fn from(v: core::Comment) -> Self {
        Self {
            id: v.id,
            item_id: v.item_id,
            parent_id: v.parent_id,
            author_unique_id: v.author_unique_id,
            author_nickname: v.author_nickname,
            author_avatar_url: v.author_avatar_url,
            text: v.text,
            created_at_epoch_sec: v.created_at_epoch_sec,
            like_count: v.like_count,
            is_liked: v.is_liked,
            reply_count: v.reply_count,
            replies: v.replies.into_iter().map(Into::into).collect(),
        }
    }
}

impl From<core::AuthorProfilePage> for AuthorProfilePage {
    fn from(v: core::AuthorProfilePage) -> Self {
        Self {
            author: v.author.into(),
            videos: v.videos.into_iter().map(Into::into).collect(),
            next_cursor: v.next_cursor,
            has_more: v.has_more,
        }
    }
}

impl From<core::CommentsPage> for CommentsPage {
    fn from(v: core::CommentsPage) -> Self {
        Self {
            comments: v.comments.into_iter().map(Into::into).collect(),
            next_cursor: v.next_cursor,
            has_more: v.has_more,
        }
    }
}

impl From<core::SearchTab> for SearchTab {
    fn from(v: core::SearchTab) -> Self {
        match v {
            core::SearchTab::Videos => Self::Videos,
            core::SearchTab::Authors => Self::Authors,
            core::SearchTab::Sounds => Self::Sounds,
        }
    }
}

impl From<SearchTab> for core::SearchTab {
    fn from(v: SearchTab) -> Self {
        match v {
            SearchTab::Videos => Self::Videos,
            SearchTab::Authors => Self::Authors,
            SearchTab::Sounds => Self::Sounds,
        }
    }
}

impl From<core::SearchResult> for SearchResult {
    fn from(v: core::SearchResult) -> Self {
        Self {
            query: v.query,
            tab: v.tab.into(),
            videos: v.videos.into_iter().map(Into::into).collect(),
            authors: v.authors.into_iter().map(Into::into).collect(),
            sounds: v.sounds.into_iter().map(Into::into).collect(),
            next_cursor: v.next_cursor,
            has_more: v.has_more,
        }
    }
}

impl From<core::RegionConfig> for RegionConfig {
    fn from(v: core::RegionConfig) -> Self {
        Self {
            region: v.region,
            language: v.language,
            timezone: v.timezone,
            proxy_url: v.proxy_url,
        }
    }
}

impl From<RegionConfig> for core::RegionConfig {
    fn from(v: RegionConfig) -> Self {
        Self {
            region: v.region,
            language: v.language,
            timezone: v.timezone,
            proxy_url: v.proxy_url,
        }
    }
}

impl From<core::ModSettings> for ModSettings {
    fn from(v: core::ModSettings) -> Self {
        Self {
            block_ads: v.block_ads,
            block_sponsored: v.block_sponsored,
            block_shop: v.block_shop,
            block_live: v.block_live,
            blocked_keywords: v.blocked_keywords,
            min_duration_sec: v.min_duration_sec,
            max_duration_sec: v.max_duration_sec,
            auto_scroll: v.auto_scroll,
            loop_video: v.loop_video,
            default_speed: v.default_speed,
            clean_screen_default: v.clean_screen_default,
            force_full_scrubber: v.force_full_scrubber,
            cache_limit_mb: v.cache_limit_mb,
            prefetch_ahead: v.prefetch_ahead,
            use_mock_provider: v.use_mock_provider,
            region_config: v.region_config.into(),
        }
    }
}

impl From<ModSettings> for core::ModSettings {
    fn from(v: ModSettings) -> Self {
        Self {
            block_ads: v.block_ads,
            block_sponsored: v.block_sponsored,
            block_shop: v.block_shop,
            block_live: v.block_live,
            blocked_keywords: v.blocked_keywords,
            min_duration_sec: v.min_duration_sec,
            max_duration_sec: v.max_duration_sec,
            auto_scroll: v.auto_scroll,
            loop_video: v.loop_video,
            default_speed: v.default_speed,
            clean_screen_default: v.clean_screen_default,
            force_full_scrubber: v.force_full_scrubber,
            cache_limit_mb: v.cache_limit_mb,
            prefetch_ahead: v.prefetch_ahead,
            use_mock_provider: v.use_mock_provider,
            region_config: v.region_config.into(),
        }
    }
}

impl From<core::DownloadTarget> for DownloadTarget {
    fn from(v: core::DownloadTarget) -> Self {
        match v {
            core::DownloadTarget::VideoNoWatermark => Self::VideoNoWatermark,
            core::DownloadTarget::PhotoCarouselAll => Self::PhotoCarouselAll,
            core::DownloadTarget::AudioOnly => Self::AudioOnly,
        }
    }
}

impl From<DownloadTarget> for core::DownloadTarget {
    fn from(v: DownloadTarget) -> Self {
        match v {
            DownloadTarget::VideoNoWatermark => Self::VideoNoWatermark,
            DownloadTarget::PhotoCarouselAll => Self::PhotoCarouselAll,
            DownloadTarget::AudioOnly => Self::AudioOnly,
        }
    }
}

impl From<core::DownloadProgress> for DownloadProgress {
    fn from(v: core::DownloadProgress) -> Self {
        Self {
            task_id: v.task_id,
            item_id: v.item_id,
            target: v.target.into(),
            bytes_downloaded: v.bytes_downloaded,
            total_bytes: v.total_bytes,
            completed_files: v.completed_files,
            total_files: v.total_files,
            saved_paths: v.saved_paths,
            is_done: v.is_done,
            is_cancelled: v.is_cancelled,
            error: v.error,
        }
    }
}

impl From<core::CacheStats> for CacheStats {
    fn from(v: core::CacheStats) -> Self {
        Self {
            used_bytes: v.used_bytes,
            limit_bytes: v.limit_bytes,
            entry_count: v.entry_count,
            proxy_base_url: v.proxy_base_url,
        }
    }
}

impl From<core::ProviderError> for ProviderError {
    fn from(v: core::ProviderError) -> Self {
        match v {
            core::ProviderError::Network { message } => Self::Network { detail: message },
            core::ProviderError::InvalidProxy { message } => {
                Self::InvalidProxy { detail: message }
            }
            core::ProviderError::Parse { message } => Self::Parse { detail: message },
            core::ProviderError::RateLimited { retry_after_sec } => {
                Self::RateLimited { retry_after_sec }
            }
            core::ProviderError::AuthRequired => Self::AuthRequired,
            core::ProviderError::NotFound { resource } => Self::NotFound { resource },
            core::ProviderError::Storage { message } => Self::Storage { detail: message },
            core::ProviderError::Cancelled => Self::Cancelled,
            core::ProviderError::Internal { message } => Self::Internal { detail: message },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_smoke_test_mock_feed_and_bookmarks() {
        let base = std::env::temp_dir().join(format!("tikfast_ffi_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let data_dir = base.join("data");
        let cache_dir = base.join("cache");

        let engine = TikFastEngine::new(
            data_dir.to_string_lossy().into_owned(),
            cache_dir.to_string_lossy().into_owned(),
        )
        .unwrap();

        let page = engine.fetch_fyp(None).unwrap();
        assert!(!page.items.is_empty());
        assert!(page
            .items
            .iter()
            .all(|i| !i.is_ad && !i.is_shop && !i.is_live));

        let first = page.items[0].clone();
        assert!(engine.toggle_bookmark(first.clone()).unwrap());
        assert_eq!(engine.get_bookmarks().unwrap().len(), 1);

        let local_url =
            engine.resolve_playback_url(first.id.clone(), "https://example.com/v.mp4".to_string());
        assert!(local_url.starts_with("http://127.0.0.1:"));

        let _ = std::fs::remove_dir_all(&base);
    }
}
