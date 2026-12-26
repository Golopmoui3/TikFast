package com.tikfast.model

enum class MediaKind {
    VIDEO,
    PHOTO_CAROUSEL,
    LIVE
}

data class Author(
    val id: String,
    val uniqueId: String,
    val nickname: String,
    val avatarUrl: String,
    val bio: String = "",
    val verified: Boolean = false,
    val followerCount: Long = 0L,
    val followingCount: Long = 0L,
    val likesCount: Long = 0L,
    val videoCount: Long = 0L,
    val isFollowing: Boolean = false
)

data class VideoAsset(
    val playUrl: String,
    val fallbackUrl: String? = null,
    val coverUrl: String,
    val dynamicCoverUrl: String? = null,
    val audioUrl: String? = null,
    val width: Int = 1080,
    val height: Int = 1920,
    val durationMs: Long = 0L,
    val bitrate: Int = 0,
    val codec: String = "h264"
)

data class CarouselItem(
    val index: Int,
    val imageUrl: String,
    val width: Int = 1080,
    val height: Int = 1920
)

data class SoundInfo(
    val id: String,
    val title: String,
    val authorName: String,
    val coverUrl: String,
    val playUrl: String? = null,
    val durationMs: Long = 0L
)

data class FeedItem(
    val id: String,
    val kind: MediaKind,
    val description: String,
    val createdAtEpochSec: Long = 0L,
    val author: Author,
    val video: VideoAsset? = null,
    val carousel: List<CarouselItem> = emptyList(),
    val sound: SoundInfo? = null,
    val likeCount: Long = 0L,
    val commentCount: Long = 0L,
    val shareCount: Long = 0L,
    val bookmarkCount: Long = 0L,
    val playCount: Long = 0L,
    val isLiked: Boolean = false,
    val isBookmarked: Boolean = false,
    val isAd: Boolean = false,
    val isSponsored: Boolean = false,
    val isShop: Boolean = false,
    val isLive: Boolean = false,
    val hashtags: List<String> = emptyList()
)

data class Comment(
    val id: String,
    val itemId: String,
    val parentId: String? = null,
    val authorUniqueId: String,
    val authorNickname: String,
    val authorAvatarUrl: String,
    val text: String,
    val createdAtEpochSec: Long = 0L,
    val likeCount: Long = 0L,
    val isLiked: Boolean = false,
    val replyCount: Int = 0,
    val replies: List<Comment> = emptyList()
)

data class FeedPage(
    val items: List<FeedItem>,
    val nextCursor: String? = null,
    val hasMore: Boolean = false
)

data class AuthorProfilePage(
    val author: Author,
    val videos: List<FeedItem>,
    val nextCursor: String? = null,
    val hasMore: Boolean = false
)

data class CommentsPage(
    val comments: List<Comment>,
    val nextCursor: String? = null,
    val hasMore: Boolean = false
)

enum class SearchTab(val label: String) {
    VIDEOS("Видео"),
    AUTHORS("Авторы"),
    SOUNDS("Звуки")
}

data class SearchResult(
    val query: String,
    val tab: SearchTab,
    val videos: List<FeedItem> = emptyList(),
    val authors: List<Author> = emptyList(),
    val sounds: List<SoundInfo> = emptyList(),
    val nextCursor: String? = null,
    val hasMore: Boolean = false
)

data class RegionConfig(
    val region: String = "US",
    val language: String = "en-US",
    val timezone: String = "UTC",
    val proxyUrl: String? = null
)

data class ModSettings(
    val blockAds: Boolean = true,
    val blockSponsored: Boolean = true,
    val blockShop: Boolean = true,
    val blockLive: Boolean = true,
    val blockedKeywords: List<String> = emptyList(),
    val minDurationSec: Int = 0,
    val maxDurationSec: Int = 0,
    val autoScroll: Boolean = false,
    val loopVideo: Boolean = true,
    val defaultSpeed: Float = 1.0f,
    val cleanScreenDefault: Boolean = false,
    val forceFullScrubber: Boolean = true,
    val cacheLimitMb: Int = 256,
    val prefetchAhead: Int = 2,
    val useMockProvider: Boolean = true,
    val regionConfig: RegionConfig = RegionConfig()
)

enum class DownloadTarget(val label: String) {
    VIDEO_NO_WATERMARK("Видео без водяного знака"),
    PHOTO_CAROUSEL_ALL("Все фото карусели"),
    AUDIO_ONLY("Только аудио")
}

data class DownloadProgress(
    val taskId: String,
    val itemId: String,
    val target: DownloadTarget,
    val bytesDownloaded: Long = 0L,
    val totalBytes: Long? = null,
    val completedFiles: Int = 0,
    val totalFiles: Int = 1,
    val savedPaths: List<String> = emptyList(),
    val isDone: Boolean = false,
    val isCancelled: Boolean = false,
    val error: String? = null
) {
    val fraction: Float
        get() = when {
            isDone && error == null -> 1f
            totalBytes != null && totalBytes > 0L ->
                (bytesDownloaded.toFloat() / totalBytes.toFloat()).coerceIn(0f, 1f)
            totalFiles > 0 -> (completedFiles.toFloat() / totalFiles.toFloat()).coerceIn(0f, 1f)
            else -> 0f
        }
}

data class CacheStats(
    val usedBytes: Long = 0L,
    val limitBytes: Long = 256L * 1024L * 1024L,
    val entryCount: Int = 0,
    val proxyBaseUrl: String = ""
)
