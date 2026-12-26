# TikFast Architecture & FFI Contract

## 1. High-Level Overview

TikFast is an ultra-lightweight Android client with a **Rust core** (`libttfast.so` via UniFFI + `cargo-ndk`) and a **thin native Kotlin / Jetpack Compose + Media3 ExoPlayer UI**.

- **Cold start target:** ~0.5 s (zero heavy SDKs, lazy engine init, no work in `Application.onCreate()`).
- **RAM target:** <100 MB (3-instance `ExoPlayer` pool on `SurfaceView`, bounded LRU media cache).
- **APK size target:** <20 MB (R8 + `isShrinkResources = true`, `opt-level = "z"`, `lto = true`, `strip = true`).

```text
+-----------------------------------------------------------------------+
| Android App (Kotlin + Jetpack Compose + Media3 ExoPlayer)             |
|  - VerticalPager (FYP / Following) + PlayerPool (3x SurfaceView)      |
|  - CommentsBottomSheet, ProfileScreen, SearchScreen, ModSettingsSheet |
|  - Optional WebView Login -> EncryptedSharedPreferences cookies       |
|  - MediaStore Saver (Movies/TikFast, Music/TikFast)                   |
+-----------------------------------+-----------------------------------+
                                    | UniFFI (proc-macro, libttfast.so)
+-----------------------------------v-----------------------------------+
| crates/ffi (TikFastEngine + single Tokio runtime + android_logger)    |
+-------+-------------------+-----------------------+-------------------+
        |                   |                       |
+-------v--------+ +--------v--------+ +------------v-----------+
| crates/core    | | crates/provider | | crates/cache           |
| - models.rs    | | - FeedProvider  | | - PrefetchManager      |
| - filter.rs    | | - MockProvider  | | - Bounded LRU (256 MB) |
| - storage.rs   | | - WebApiProvider| | - 127.0.0.1 HTTP Range |
|   (SQLite)     | |   (reqwest+h2+  | |   streaming proxy      |
+----------------+ |   socks5/http)  | +------------+-----------+
                   +-----------------+              |
                                       +------------v-----------+
                                       | crates/downloader      |
                                       | - MediaDownloader      |
                                       | - Video/Carousel/Audio |
                                       | - Progress + Cancel    |
                                       +------------------------+
```

## 2. Canonical Shared Contract (`crates/core/src/models.rs` & UniFFI)

All UniFFI types are exported from `crates/ffi` using **UniFFI 0.28 proc-macros** (`uniffi::setup_scaffolding!()`) in package `com.tikfast.ffi` (configured in `crates/ffi/uniffi.toml`).

### Core Types
- `MediaKind`: `Video`, `PhotoCarousel`, `Live`
- `Author`: `id`, `unique_id`, `nickname`, `avatar_url`, `bio`, `verified`, `follower_count`, `following_count`, `likes_count`, `video_count`, `is_following`
- `VideoAsset`: `play_url`, `fallback_url`, `cover_url`, `dynamic_cover_url`, `audio_url`, `width`, `height`, `duration_ms`, `bitrate`, `codec`
- `CarouselItem`: `index`, `image_url`, `width`, `height`
- `SoundInfo`: `id`, `title`, `author_name`, `cover_url`, `play_url`, `duration_ms`
- `FeedItem`: `id`, `kind`, `description`, `created_at_epoch_sec`, `author`, `video`, `carousel`, `sound`, `like_count`, `comment_count`, `share_count`, `bookmark_count`, `play_count`, `is_liked`, `is_bookmarked`, `is_ad`, `is_sponsored`, `is_shop`, `is_live`, `hashtags`
- `Comment`: `id`, `item_id`, `parent_id`, `author_unique_id`, `author_nickname`, `author_avatar_url`, `text`, `created_at_epoch_sec`, `like_count`, `is_liked`, `reply_count`, `replies`
- `FeedPage`: `items: Vec<FeedItem>`, `next_cursor: Option<String>`, `has_more: bool`
- `SearchTab`: `Videos`, `Authors`, `Sounds`
- `SearchResult`: `query`, `tab`, `videos`, `authors`, `sounds`, `next_cursor`, `has_more`
- `RegionConfig`: `region`, `language`, `timezone`, `proxy_url: Option<String>`
- `ModSettings`: `block_ads`, `block_sponsored`, `block_shop`, `block_live`, `blocked_keywords`, `min_duration_sec`, `max_duration_sec`, `auto_scroll`, `loop_video`, `default_speed`, `clean_screen_default`, `force_full_scrubber`, `cache_limit_mb`, `prefetch_ahead`, `use_mock_provider`, `region_config`
- `DownloadTarget`: `VideoNoWatermark`, `PhotoCarouselAll`, `AudioOnly`
- `DownloadProgress`: `task_id`, `item_id`, `target`, `bytes_downloaded`, `total_bytes`, `completed_files`, `total_files`, `saved_paths`, `is_done`, `is_cancelled`, `error`
- `CacheStats`: `used_bytes`, `limit_bytes`, `entry_count`, `proxy_base_url`
- `ProviderError`: `Network`, `InvalidProxy`, `Parse`, `RateLimited`, `AuthRequired`, `NotFound`, `Storage`, `Cancelled`, `Internal`

### UniFFI Callback Interface
```kotlin
interface DownloadProgressListener {
    fun onProgress(progress: DownloadProgress)
}
```

### `TikFastEngine` UniFFI Object Methods
- `TikFastEngine.new(dataDir: String, cacheDir: String): TikFastEngine` (throws `ProviderError`)
- `getSettings(): ModSettings`
- `updateSettings(settings: ModSettings)` (throws `ProviderError`)
- `setSessionCookies(cookieHeader: String?)` (throws `ProviderError`)
- `fetchFyp(cursor: String?): FeedPage` (throws `ProviderError`)
- `fetchFollowing(cursor: String?): FeedPage` (throws `ProviderError`)
- `search(query: String, tab: SearchTab, cursor: String?): SearchResult` (throws `ProviderError`)
- `fetchProfile(uniqueId: String, cursor: String?): AuthorProfilePage` (throws `ProviderError`)
- `fetchComments(itemId: String, cursor: String?): CommentsPage` (throws `ProviderError`)
- `toggleBookmark(item: FeedItem): Boolean` (throws `ProviderError`)
- `getBookmarks(): List<FeedItem>` (throws `ProviderError`)
- `recordWatchHistory(itemId: String, watchedMs: Long)` (throws `ProviderError`)
- `getSearchHistory(): List<String>` (throws `ProviderError`)
- `clearSearchHistory()` (throws `ProviderError`)
- `prefetchWindow(items: List<FeedItem>, currentIndex: UInt)`
- `resolvePlaybackUrl(itemId: String, originalUrl: String): String`
- `getCacheStats(): CacheStats`
- `clearCache()` (throws `ProviderError`)
- `startDownload(item: FeedItem, target: DownloadTarget, destDir: String, listener: DownloadProgressListener): String` (returns `task_id`, throws `ProviderError`)
- `cancelDownload(taskId: String): Boolean`

Additional helper UniFFI records:
- `AuthorProfilePage`: `author: Author`, `videos: Vec<FeedItem>`, `next_cursor: Option<String>`, `has_more: bool`
- `CommentsPage`: `comments: Vec<Comment>`, `next_cursor: Option<String>`, `has_more: bool`

## 3. Subagent Ownership Boundaries
1. **Subagent 1:** `tiktok/crates/core/`, `tiktok/crates/provider/`
2. **Subagent 2:** `tiktok/crates/cache/`, `tiktok/crates/downloader/`, `tiktok/crates/ffi/`
3. **Subagent 3:** `tiktok/android/`
4. **Subagent 4:** `tiktok/.github/workflows/`, `tiktok/scripts/`, `tiktok/README.md`
