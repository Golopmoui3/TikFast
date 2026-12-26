package com.tikfast.data

import com.tikfast.ffi.Author as FfiAuthor
import com.tikfast.ffi.AuthorProfilePage as FfiAuthorProfilePage
import com.tikfast.ffi.CacheStats as FfiCacheStats
import com.tikfast.ffi.CarouselItem as FfiCarouselItem
import com.tikfast.ffi.Comment as FfiComment
import com.tikfast.ffi.CommentsPage as FfiCommentsPage
import com.tikfast.ffi.DownloadProgress as FfiDownloadProgress
import com.tikfast.ffi.DownloadProgressListener as FfiDownloadProgressListener
import com.tikfast.ffi.DownloadTarget as FfiDownloadTarget
import com.tikfast.ffi.FeedItem as FfiFeedItem
import com.tikfast.ffi.FeedPage as FfiFeedPage
import com.tikfast.ffi.MediaKind as FfiMediaKind
import com.tikfast.ffi.ModSettings as FfiModSettings
import com.tikfast.ffi.RegionConfig as FfiRegionConfig
import com.tikfast.ffi.SearchResult as FfiSearchResult
import com.tikfast.ffi.SearchTab as FfiSearchTab
import com.tikfast.ffi.SoundInfo as FfiSoundInfo
import com.tikfast.ffi.TikFastEngine
import com.tikfast.ffi.VideoAsset as FfiVideoAsset
import com.tikfast.model.Author
import com.tikfast.model.AuthorProfilePage
import com.tikfast.model.CacheStats
import com.tikfast.model.CarouselItem
import com.tikfast.model.Comment
import com.tikfast.model.CommentsPage
import com.tikfast.model.DownloadProgress
import com.tikfast.model.DownloadTarget
import com.tikfast.model.FeedItem
import com.tikfast.model.FeedPage
import com.tikfast.model.MediaKind
import com.tikfast.model.ModSettings
import com.tikfast.model.RegionConfig
import com.tikfast.model.SearchResult
import com.tikfast.model.SearchTab
import com.tikfast.model.SoundInfo
import com.tikfast.model.VideoAsset
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.File
import java.util.UUID
import java.util.concurrent.ConcurrentHashMap

/**
 * Strongly-typed bridge over the UniFFI-generated `com.tikfast.ffi.TikFastEngine` (`libttfast.so`).
 * Every engine operation routes directly to the Rust core when native bindings are available,
 * falling back to in-memory fixtures only for host-only Compose previews without `libttfast.so`.
 */
class EngineRepository(
    private val dataDir: String,
    private val cacheDir: String,
    private val cookieStore: CookieStore,
    private val mediaStoreSaver: MediaStoreSaver
) {
    private val nativeEngine: TikFastEngine? by lazy {
        runCatching {
            TikFastEngine(dataDir, cacheDir).also { engine ->
                cookieStore.getCookies()?.let { saved ->
                    runCatching { engine.setSessionCookies(saved) }
                }
            }
        }.getOrNull()
    }

    @Volatile
    private var fallbackSettings = ModSettings()
    private val fallbackBookmarks = ConcurrentHashMap<String, FeedItem>()
    private val fallbackSearchHistory = mutableListOf<String>()
    private val fallbackItems: List<FeedItem> by lazy { buildFallbackFixtures() }

    val isNativeEngineLoaded: Boolean
        get() = nativeEngine != null

    suspend fun getSettings(): ModSettings = withContext(Dispatchers.IO) {
        nativeEngine?.let { runCatching { it.getSettings().toApp() }.getOrNull() } ?: fallbackSettings
    }

    suspend fun updateSettings(settings: ModSettings) = withContext(Dispatchers.IO) {
        fallbackSettings = settings
        nativeEngine?.let { runCatching { it.updateSettings(settings.toFfi()) } }
    }

    suspend fun setSessionCookies(cookieHeader: String?) = withContext(Dispatchers.IO) {
        cookieStore.saveCookies(cookieHeader)
        nativeEngine?.let { runCatching { it.setSessionCookies(cookieHeader) } }
    }

    fun hasSavedSession(): Boolean = !cookieStore.getCookies().isNullOrBlank()

    suspend fun fetchFyp(cursor: String? = null): FeedPage = withContext(Dispatchers.IO) {
        nativeEngine?.let { engine ->
            runCatching { engine.fetchFyp(cursor).toApp() }
                .getOrElse { FeedPage(emptyList(), null, false) }
        } ?: fallbackFyp()
    }

    suspend fun fetchFollowing(cursor: String? = null): FeedPage = withContext(Dispatchers.IO) {
        nativeEngine?.let { engine ->
            runCatching { engine.fetchFollowing(cursor).toApp() }
                .getOrElse { FeedPage(emptyList(), null, false) }
        } ?: fallbackFollowing()
    }

    suspend fun search(
        query: String,
        tab: SearchTab,
        cursor: String? = null
    ): SearchResult = withContext(Dispatchers.IO) {
        nativeEngine?.let { engine ->
            runCatching { engine.search(query, tab.toFfi(), cursor).toApp() }
                .getOrElse { SearchResult(query = query, tab = tab) }
        } ?: fallbackSearch(query, tab)
    }

    suspend fun fetchProfile(uniqueId: String, cursor: String? = null): AuthorProfilePage =
        withContext(Dispatchers.IO) {
            nativeEngine?.let { engine ->
                runCatching { engine.fetchProfile(uniqueId, cursor).toApp() }.getOrNull()
            } ?: fallbackProfile(uniqueId)
        }

    suspend fun fetchComments(itemId: String, cursor: String? = null): CommentsPage =
        withContext(Dispatchers.IO) {
            nativeEngine?.let { engine ->
                runCatching { engine.fetchComments(itemId, cursor).toApp() }
                    .getOrElse { CommentsPage(emptyList(), null, false) }
            } ?: fallbackComments(itemId)
        }

    suspend fun toggleBookmark(item: FeedItem): Boolean = withContext(Dispatchers.IO) {
        nativeEngine?.let { engine ->
            runCatching { engine.toggleBookmark(item.toFfi()) }.getOrNull()
        } ?: fallbackToggleBookmark(item)
    }

    suspend fun getBookmarks(): List<FeedItem> = withContext(Dispatchers.IO) {
        nativeEngine?.let { engine ->
            runCatching { engine.getBookmarks().map { it.toApp() } }.getOrNull()
        } ?: fallbackBookmarks.values.toList()
    }

    suspend fun recordWatchHistory(itemId: String, watchedMs: Long) = withContext(Dispatchers.IO) {
        nativeEngine?.let {
            runCatching { it.recordWatchHistory(itemId, watchedMs.coerceAtLeast(0L).toULong()) }
        }
    }

    suspend fun getSearchHistory(): List<String> = withContext(Dispatchers.IO) {
        nativeEngine?.let {
            runCatching { it.getSearchHistory() }.getOrNull()
        } ?: synchronized(fallbackSearchHistory) { fallbackSearchHistory.toList() }
    }

    suspend fun clearSearchHistory() = withContext(Dispatchers.IO) {
        synchronized(fallbackSearchHistory) { fallbackSearchHistory.clear() }
        nativeEngine?.let { runCatching { it.clearSearchHistory() } }
    }

    fun prefetchWindow(items: List<FeedItem>, currentIndex: Int) {
        nativeEngine?.let { engine ->
            runCatching {
                engine.prefetchWindow(
                    items.map { it.toFfi() },
                    currentIndex.coerceAtLeast(0).toUInt()
                )
            }
        }
    }

    fun resolvePlaybackUrl(itemId: String, originalUrl: String): String {
        val engine = nativeEngine ?: return originalUrl
        return runCatching { engine.resolvePlaybackUrl(itemId, originalUrl) }.getOrNull()
            ?: originalUrl
    }

    suspend fun getCacheStats(): CacheStats = withContext(Dispatchers.IO) {
        nativeEngine?.let {
            runCatching { it.getCacheStats().toApp() }.getOrNull()
        } ?: fallbackCacheStats()
    }

    suspend fun clearCache() = withContext(Dispatchers.IO) {
        nativeEngine?.let { runCatching { it.clearCache() } }
        File(cacheDir).listFiles()?.forEach { if (it.isFile) it.delete() }
    }

    suspend fun downloadToMediaStore(
        item: FeedItem,
        target: DownloadTarget,
        onProgress: (DownloadProgress) -> Unit
    ): String = withContext(Dispatchers.IO) {
        val engine = nativeEngine
        if (engine != null) {
            return@withContext downloadViaNativeEngine(engine, item, target, onProgress)
        }
        downloadViaFallback(item, target, onProgress)
    }

    private suspend fun downloadViaNativeEngine(
        engine: TikFastEngine,
        item: FeedItem,
        target: DownloadTarget,
        onProgress: (DownloadProgress) -> Unit
    ): String {
        val stagingDir = File(cacheDir, "dl_staging").apply { mkdirs() }
        val deferred = CompletableDeferred<DownloadProgress>()
        val listener = object : FfiDownloadProgressListener {
            override fun onProgress(progress: FfiDownloadProgress) {
                val mapped = progress.toApp()
                onProgress(mapped)
                if (mapped.isDone || mapped.isCancelled || mapped.error != null) {
                    deferred.complete(mapped)
                }
            }
        }

        val taskId = try {
            engine.startDownload(
                item = item.toFfi(),
                target = target.toFfi(),
                destDir = stagingDir.absolutePath,
                listener = listener
            )
        } catch (e: Throwable) {
            val fallbackId = UUID.randomUUID().toString()
            onProgress(
                DownloadProgress(
                    taskId = fallbackId,
                    itemId = item.id,
                    target = target,
                    isDone = true,
                    error = e.message ?: "Ошибка запуска загрузки"
                )
            )
            return fallbackId
        }

        val finalProgress = deferred.await()
        if (finalProgress.isDone && finalProgress.error == null && !finalProgress.isCancelled) {
            val persistedUris = mutableListOf<String>()
            finalProgress.savedPaths.forEachIndexed { idx, path ->
                val file = File(path)
                if (!file.exists()) return@forEachIndexed
                val ext = file.extension.ifBlank {
                    when (target) {
                        DownloadTarget.VIDEO_NO_WATERMARK -> "mp4"
                        DownloadTarget.PHOTO_CAROUSEL_ALL -> "jpg"
                        DownloadTarget.AUDIO_ONLY -> "mp3"
                    }
                }
                val fileName = file.name.ifBlank { "tikfast_${item.id}_${idx + 1}.$ext" }
                val uri = when (target) {
                    DownloadTarget.VIDEO_NO_WATERMARK -> mediaStoreSaver.saveVideo(file, fileName)
                    DownloadTarget.PHOTO_CAROUSEL_ALL -> mediaStoreSaver.saveImage(file, fileName)
                    DownloadTarget.AUDIO_ONLY -> mediaStoreSaver.saveAudio(file, fileName)
                }
                file.delete()
                if (uri != null) persistedUris.add(uri.toString())
            }
            onProgress(
                finalProgress.copy(
                    savedPaths = persistedUris,
                    isDone = true
                )
            )
        }
        return taskId
    }

    private fun downloadViaFallback(
        item: FeedItem,
        target: DownloadTarget,
        onProgress: (DownloadProgress) -> Unit
    ): String {
        val taskId = UUID.randomUUID().toString()
        val stagingDir = File(cacheDir, "dl_staging").apply { mkdirs() }
        onProgress(
            DownloadProgress(
                taskId = taskId,
                itemId = item.id,
                target = target,
                bytesDownloaded = 0,
                totalFiles = if (target == DownloadTarget.PHOTO_CAROUSEL_ALL) {
                    item.carousel.size.coerceAtLeast(1)
                } else {
                    1
                }
            )
        )

        val urls = when (target) {
            DownloadTarget.VIDEO_NO_WATERMARK -> listOfNotNull(item.video?.playUrl ?: item.video?.fallbackUrl)
            DownloadTarget.PHOTO_CAROUSEL_ALL -> item.carousel.map { it.imageUrl }
            DownloadTarget.AUDIO_ONLY -> listOfNotNull(item.video?.audioUrl ?: item.sound?.playUrl)
        }

        if (urls.isEmpty()) {
            onProgress(
                DownloadProgress(
                    taskId = taskId,
                    itemId = item.id,
                    target = target,
                    isDone = true,
                    error = "Нет доступного медиапотока"
                )
            )
            return taskId
        }

        val savedPaths = mutableListOf<String>()
        var downloadedBytes = 0L

        try {
            urls.forEachIndexed { idx, mediaUrl ->
                val ext = when (target) {
                    DownloadTarget.VIDEO_NO_WATERMARK -> "mp4"
                    DownloadTarget.PHOTO_CAROUSEL_ALL -> "jpg"
                    DownloadTarget.AUDIO_ONLY -> "mp3"
                }
                val fileName = "tikfast_${item.id}_${idx + 1}.$ext"
                val tmp = File(stagingDir, fileName)
                val conn = java.net.URL(mediaUrl).openConnection() as java.net.HttpURLConnection
                conn.connectTimeout = 10_000
                conn.readTimeout = 20_000
                val totalLen = conn.contentLengthLong.takeIf { it > 0L }
                conn.inputStream.use { input ->
                    tmp.outputStream().use { out ->
                        val buf = ByteArray(16 * 1024)
                        while (true) {
                            val read = input.read(buf)
                            if (read <= 0) break
                            out.write(buf, 0, read)
                            downloadedBytes += read
                            onProgress(
                                DownloadProgress(
                                    taskId = taskId,
                                    itemId = item.id,
                                    target = target,
                                    bytesDownloaded = downloadedBytes,
                                    totalBytes = totalLen,
                                    completedFiles = idx,
                                    totalFiles = urls.size
                                )
                            )
                        }
                    }
                }
                val uri = when (target) {
                    DownloadTarget.VIDEO_NO_WATERMARK -> mediaStoreSaver.saveVideo(tmp, fileName)
                    DownloadTarget.PHOTO_CAROUSEL_ALL -> mediaStoreSaver.saveImage(tmp, fileName)
                    DownloadTarget.AUDIO_ONLY -> mediaStoreSaver.saveAudio(tmp, fileName)
                }
                tmp.delete()
                if (uri != null) savedPaths.add(uri.toString())
            }

            onProgress(
                DownloadProgress(
                    taskId = taskId,
                    itemId = item.id,
                    target = target,
                    bytesDownloaded = downloadedBytes,
                    totalBytes = downloadedBytes,
                    completedFiles = urls.size,
                    totalFiles = urls.size,
                    savedPaths = savedPaths,
                    isDone = true
                )
            )
        } catch (e: Exception) {
            onProgress(
                DownloadProgress(
                    taskId = taskId,
                    itemId = item.id,
                    target = target,
                    bytesDownloaded = downloadedBytes,
                    isDone = true,
                    error = e.message ?: "Ошибка скачивания"
                )
            )
        }
        return taskId
    }

    // --- Fallback implementations (used only when libttfast.so is unavailable) ---

    private fun fallbackFyp(): FeedPage {
        val filtered = filterFallback(fallbackItems).map {
            it.copy(isBookmarked = fallbackBookmarks.containsKey(it.id))
        }
        return FeedPage(items = filtered, nextCursor = null, hasMore = false)
    }

    private fun fallbackFollowing(): FeedPage {
        val filtered = filterFallback(fallbackItems.filter { it.author.isFollowing }).map {
            it.copy(isBookmarked = fallbackBookmarks.containsKey(it.id))
        }
        return FeedPage(items = filtered, nextCursor = null, hasMore = false)
    }

    private fun fallbackSearch(query: String, tab: SearchTab): SearchResult {
        val trimmed = query.trim()
        if (trimmed.isNotEmpty()) {
            synchronized(fallbackSearchHistory) {
                fallbackSearchHistory.remove(trimmed)
                fallbackSearchHistory.add(0, trimmed)
            }
        }
        val q = trimmed.lowercase()
        val matched = filterFallback(fallbackItems).filter { item ->
            q.isEmpty() ||
                item.description.lowercase().contains(q) ||
                item.author.uniqueId.lowercase().contains(q) ||
                item.author.nickname.lowercase().contains(q) ||
                item.hashtags.any { it.lowercase().contains(q) }
        }
        return SearchResult(
            query = query,
            tab = tab,
            videos = if (tab == SearchTab.VIDEOS) matched else emptyList(),
            authors = if (tab == SearchTab.AUTHORS) matched.map { it.author }.distinctBy { it.id } else emptyList(),
            sounds = if (tab == SearchTab.SOUNDS) matched.mapNotNull { it.sound }.distinctBy { it.id } else emptyList()
        )
    }

    private fun fallbackProfile(uniqueId: String): AuthorProfilePage {
        val handle = uniqueId.removePrefix("@").lowercase()
        val videos = fallbackItems.filter { it.author.uniqueId.lowercase() == handle }
        val author = videos.firstOrNull()?.author ?: fallbackItems.first().author
        return AuthorProfilePage(author = author, videos = videos, nextCursor = null, hasMore = false)
    }

    private fun fallbackComments(itemId: String): CommentsPage {
        val comments = listOf(
            Comment(
                id = "c-$itemId-1",
                itemId = itemId,
                authorUniqueId = "rustacean_dev",
                authorNickname = "Rustacean",
                authorAvatarUrl = "https://picsum.photos/seed/rustacean/128/128",
                text = "Плавный скролл и 0мс старт через локальный Rust-прокси — топ!",
                likeCount = 142,
                replyCount = 1,
                replies = listOf(
                    Comment(
                        id = "c-$itemId-1-r1",
                        itemId = itemId,
                        parentId = "c-$itemId-1",
                        authorUniqueId = "tikfast_lab",
                        authorNickname = "TikFast Lab",
                        authorAvatarUrl = "https://picsum.photos/seed/tikfast/128/128",
                        text = "В кэше держим текущий + 2 следующих ролика.",
                        likeCount = 37
                    )
                )
            ),
            Comment(
                id = "c-$itemId-2",
                itemId = itemId,
                authorUniqueId = "almaty_vibes",
                authorNickname = "Almaty Vibes",
                authorAvatarUrl = "https://picsum.photos/seed/almaty/128/128",
                text = "Полная перемотка на коротких роликах <10с — наконец-то!",
                likeCount = 58
            )
        )
        return CommentsPage(comments = comments, nextCursor = null, hasMore = false)
    }

    private fun fallbackToggleBookmark(item: FeedItem): Boolean {
        return if (fallbackBookmarks.containsKey(item.id)) {
            fallbackBookmarks.remove(item.id)
            false
        } else {
            fallbackBookmarks[item.id] = item.copy(isBookmarked = true)
            true
        }
    }

    private fun fallbackCacheStats(): CacheStats {
        val dir = File(cacheDir)
        val files = dir.listFiles()?.filter { it.isFile } ?: emptyList()
        return CacheStats(
            usedBytes = files.sumOf { it.length() },
            limitBytes = fallbackSettings.cacheLimitMb.toLong() * 1024L * 1024L,
            entryCount = files.size,
            proxyBaseUrl = "http://127.0.0.1"
        )
    }

    private fun filterFallback(items: List<FeedItem>): List<FeedItem> {
        val s = fallbackSettings
        val kw = s.blockedKeywords.map { it.trim().lowercase() }.filter { it.isNotEmpty() }
        return items.filter { item ->
            if (s.blockAds && item.isAd) return@filter false
            if (s.blockSponsored && item.isSponsored) return@filter false
            if (s.blockShop && item.isShop) return@filter false
            if (s.blockLive && (item.isLive || item.kind == MediaKind.LIVE)) return@filter false
            if (item.kind == MediaKind.VIDEO && item.video != null) {
                if (s.minDurationSec > 0 && item.video.durationMs < s.minDurationSec * 1000L) return@filter false
                if (s.maxDurationSec > 0 && item.video.durationMs > s.maxDurationSec * 1000L) return@filter false
            }
            if (kw.isNotEmpty()) {
                val hay = "${item.description} ${item.author.uniqueId} ${item.author.nickname} ${item.hashtags.joinToString(" ")}".lowercase()
                if (kw.any { hay.contains(it) }) return@filter false
            }
            true
        }
    }

    private fun buildFallbackFixtures(): List<FeedItem> {
        val lab = Author(
            id = "u-1001",
            uniqueId = "tikfast_lab",
            nickname = "TikFast Lab",
            avatarUrl = "https://picsum.photos/seed/tikfast/200/200",
            bio = "Rust + Media3 ExoPlayer. Cold start ~0.5s.",
            verified = true,
            followerCount = 128_400,
            followingCount = 42,
            likesCount = 2_900_000,
            videoCount = 84,
            isFollowing = true
        )
        val mountains = Author(
            id = "u-1002",
            uniqueId = "mountain_frames",
            nickname = "Mountain Frames",
            avatarUrl = "https://picsum.photos/seed/mountains/200/200",
            bio = "Almaty & Tian Shan 4K carousels.",
            followerCount = 45_200,
            followingCount = 118,
            likesCount = 890_000,
            videoCount = 31,
            isFollowing = true
        )
        return listOf(
            FeedItem(
                id = "mock-vid-1",
                kind = MediaKind.VIDEO,
                description = "Ночной пролёт над городом на 60 FPS #timelapse #city #tikfast",
                author = lab,
                video = VideoAsset(
                    playUrl = "https://commondatastorage.googleapis.com/gtv-videos-bucket/sample/ForBiggerBlazes.mp4",
                    coverUrl = "https://picsum.photos/seed/vid1/720/1280",
                    audioUrl = "https://commondatastorage.googleapis.com/gtv-videos-bucket/sample/ForBiggerBlazes.mp4",
                    durationMs = 15_000L
                ),
                sound = SoundInfo("snd-1", "Midnight Synthwave (Original)", "TikFast Lab", "https://picsum.photos/seed/snd1/200/200", durationMs = 15_000L),
                likeCount = 48_210,
                commentCount = 612,
                shareCount = 1_840,
                bookmarkCount = 5_300,
                hashtags = listOf("timelapse", "city", "tikfast")
            ),
            FeedItem(
                id = "mock-carousel-1",
                kind = MediaKind.PHOTO_CAROUSEL,
                description = "Рассвет на Большом Алматинском озере — листай 3 кадра #almaty #mountains",
                author = mountains,
                carousel = listOf(
                    CarouselItem(0, "https://picsum.photos/seed/bao1/1080/1920"),
                    CarouselItem(1, "https://picsum.photos/seed/bao2/1080/1920"),
                    CarouselItem(2, "https://picsum.photos/seed/bao3/1080/1920")
                ),
                sound = SoundInfo("snd-2", "Alpine Breeze Ambient", "Mountain Frames", "https://picsum.photos/seed/snd2/200/200", durationMs = 30_000L),
                likeCount = 19_400,
                commentCount = 284,
                shareCount = 930,
                bookmarkCount = 3_110,
                hashtags = listOf("almaty", "mountains")
            ),
            FeedItem(
                id = "mock-vid-2",
                kind = MediaKind.VIDEO,
                description = "Короткий 7-секундный клип с полным скраб-баром и 2x по удержанию #rust #android",
                author = lab,
                video = VideoAsset(
                    playUrl = "https://commondatastorage.googleapis.com/gtv-videos-bucket/sample/ForBiggerJoyrides.mp4",
                    coverUrl = "https://picsum.photos/seed/vid2/720/1280",
                    durationMs = 7_000L
                ),
                sound = SoundInfo("snd-3", "Fast Beats 140 BPM", "TikFast Lab", "https://picsum.photos/seed/snd3/200/200", durationMs = 7_000L),
                likeCount = 12_850,
                commentCount = 198,
                shareCount = 420,
                bookmarkCount = 1_450,
                hashtags = listOf("rust", "android")
            )
        )
    }
}

// --- Pure UniFFI <-> App model mappers ---

private fun FfiMediaKind.toApp(): MediaKind = when (this) {
    FfiMediaKind.VIDEO -> MediaKind.VIDEO
    FfiMediaKind.PHOTO_CAROUSEL -> MediaKind.PHOTO_CAROUSEL
    FfiMediaKind.LIVE -> MediaKind.LIVE
}

private fun MediaKind.toFfi(): FfiMediaKind = when (this) {
    MediaKind.VIDEO -> FfiMediaKind.VIDEO
    MediaKind.PHOTO_CAROUSEL -> FfiMediaKind.PHOTO_CAROUSEL
    MediaKind.LIVE -> FfiMediaKind.LIVE
}

private fun FfiSearchTab.toApp(): SearchTab = when (this) {
    FfiSearchTab.VIDEOS -> SearchTab.VIDEOS
    FfiSearchTab.AUTHORS -> SearchTab.AUTHORS
    FfiSearchTab.SOUNDS -> SearchTab.SOUNDS
}

private fun SearchTab.toFfi(): FfiSearchTab = when (this) {
    SearchTab.VIDEOS -> FfiSearchTab.VIDEOS
    SearchTab.AUTHORS -> FfiSearchTab.AUTHORS
    SearchTab.SOUNDS -> FfiSearchTab.SOUNDS
}

private fun FfiDownloadTarget.toApp(): DownloadTarget = when (this) {
    FfiDownloadTarget.VIDEO_NO_WATERMARK -> DownloadTarget.VIDEO_NO_WATERMARK
    FfiDownloadTarget.PHOTO_CAROUSEL_ALL -> DownloadTarget.PHOTO_CAROUSEL_ALL
    FfiDownloadTarget.AUDIO_ONLY -> DownloadTarget.AUDIO_ONLY
}

private fun DownloadTarget.toFfi(): FfiDownloadTarget = when (this) {
    DownloadTarget.VIDEO_NO_WATERMARK -> FfiDownloadTarget.VIDEO_NO_WATERMARK
    DownloadTarget.PHOTO_CAROUSEL_ALL -> FfiDownloadTarget.PHOTO_CAROUSEL_ALL
    DownloadTarget.AUDIO_ONLY -> FfiDownloadTarget.AUDIO_ONLY
}

private fun FfiAuthor.toApp(): Author = Author(
    id = id,
    uniqueId = uniqueId,
    nickname = nickname,
    avatarUrl = avatarUrl,
    bio = bio,
    verified = verified,
    followerCount = followerCount.toLong(),
    followingCount = followingCount.toLong(),
    likesCount = likesCount.toLong(),
    videoCount = videoCount.toLong(),
    isFollowing = isFollowing
)

private fun Author.toFfi(): FfiAuthor = FfiAuthor(
    id = id,
    uniqueId = uniqueId,
    nickname = nickname,
    avatarUrl = avatarUrl,
    bio = bio,
    verified = verified,
    followerCount = followerCount.coerceAtLeast(0L).toULong(),
    followingCount = followingCount.coerceAtLeast(0L).toULong(),
    likesCount = likesCount.coerceAtLeast(0L).toULong(),
    videoCount = videoCount.coerceAtLeast(0L).toULong(),
    isFollowing = isFollowing
)

private fun FfiVideoAsset.toApp(): VideoAsset = VideoAsset(
    playUrl = playUrl,
    fallbackUrl = fallbackUrl,
    coverUrl = coverUrl,
    dynamicCoverUrl = dynamicCoverUrl,
    audioUrl = audioUrl,
    width = width.toInt(),
    height = height.toInt(),
    durationMs = durationMs.toLong(),
    bitrate = bitrate.toInt(),
    codec = codec
)

private fun VideoAsset.toFfi(): FfiVideoAsset = FfiVideoAsset(
    playUrl = playUrl,
    fallbackUrl = fallbackUrl,
    coverUrl = coverUrl,
    dynamicCoverUrl = dynamicCoverUrl,
    audioUrl = audioUrl,
    width = width.coerceAtLeast(0).toUInt(),
    height = height.coerceAtLeast(0).toUInt(),
    durationMs = durationMs.coerceAtLeast(0L).toULong(),
    bitrate = bitrate.coerceAtLeast(0).toUInt(),
    codec = codec
)

private fun FfiCarouselItem.toApp(): CarouselItem = CarouselItem(
    index = index.toInt(),
    imageUrl = imageUrl,
    width = width.toInt(),
    height = height.toInt()
)

private fun CarouselItem.toFfi(): FfiCarouselItem = FfiCarouselItem(
    index = index.coerceAtLeast(0).toUInt(),
    imageUrl = imageUrl,
    width = width.coerceAtLeast(0).toUInt(),
    height = height.coerceAtLeast(0).toUInt()
)

private fun FfiSoundInfo.toApp(): SoundInfo = SoundInfo(
    id = id,
    title = title,
    authorName = authorName,
    coverUrl = coverUrl,
    playUrl = playUrl,
    durationMs = durationMs.toLong()
)

private fun SoundInfo.toFfi(): FfiSoundInfo = FfiSoundInfo(
    id = id,
    title = title,
    authorName = authorName,
    coverUrl = coverUrl,
    playUrl = playUrl,
    durationMs = durationMs.coerceAtLeast(0L).toULong()
)

private fun FfiFeedItem.toApp(): FeedItem = FeedItem(
    id = id,
    kind = kind.toApp(),
    description = description,
    createdAtEpochSec = createdAtEpochSec,
    author = author.toApp(),
    video = video?.toApp(),
    carousel = carousel.map { it.toApp() },
    sound = sound?.toApp(),
    likeCount = likeCount.toLong(),
    commentCount = commentCount.toLong(),
    shareCount = shareCount.toLong(),
    bookmarkCount = bookmarkCount.toLong(),
    playCount = playCount.toLong(),
    isLiked = isLiked,
    isBookmarked = isBookmarked,
    isAd = isAd,
    isSponsored = isSponsored,
    isShop = isShop,
    isLive = isLive,
    hashtags = hashtags
)

private fun FeedItem.toFfi(): FfiFeedItem = FfiFeedItem(
    id = id,
    kind = kind.toFfi(),
    description = description,
    createdAtEpochSec = createdAtEpochSec,
    author = author.toFfi(),
    video = video?.toFfi(),
    carousel = carousel.map { it.toFfi() },
    sound = sound?.toFfi(),
    likeCount = likeCount.coerceAtLeast(0L).toULong(),
    commentCount = commentCount.coerceAtLeast(0L).toULong(),
    shareCount = shareCount.coerceAtLeast(0L).toULong(),
    bookmarkCount = bookmarkCount.coerceAtLeast(0L).toULong(),
    playCount = playCount.coerceAtLeast(0L).toULong(),
    isLiked = isLiked,
    isBookmarked = isBookmarked,
    isAd = isAd,
    isSponsored = isSponsored,
    isShop = isShop,
    isLive = isLive,
    hashtags = hashtags
)

private fun FfiComment.toApp(): Comment = Comment(
    id = id,
    itemId = itemId,
    parentId = parentId,
    authorUniqueId = authorUniqueId,
    authorNickname = authorNickname,
    authorAvatarUrl = authorAvatarUrl,
    text = text,
    createdAtEpochSec = createdAtEpochSec,
    likeCount = likeCount.toLong(),
    isLiked = isLiked,
    replyCount = replyCount.toInt(),
    replies = replies.map { it.toApp() }
)

private fun FfiFeedPage.toApp(): FeedPage = FeedPage(
    items = items.map { it.toApp() },
    nextCursor = nextCursor,
    hasMore = hasMore
)

private fun FfiAuthorProfilePage.toApp(): AuthorProfilePage = AuthorProfilePage(
    author = author.toApp(),
    videos = videos.map { it.toApp() },
    nextCursor = nextCursor,
    hasMore = hasMore
)

private fun FfiCommentsPage.toApp(): CommentsPage = CommentsPage(
    comments = comments.map { it.toApp() },
    nextCursor = nextCursor,
    hasMore = hasMore
)

private fun FfiSearchResult.toApp(): SearchResult = SearchResult(
    query = query,
    tab = tab.toApp(),
    videos = videos.map { it.toApp() },
    authors = authors.map { it.toApp() },
    sounds = sounds.map { it.toApp() },
    nextCursor = nextCursor,
    hasMore = hasMore
)

private fun FfiRegionConfig.toApp(): RegionConfig = RegionConfig(
    region = region,
    language = language,
    timezone = timezone,
    proxyUrl = proxyUrl
)

private fun RegionConfig.toFfi(): FfiRegionConfig = FfiRegionConfig(
    region = region,
    language = language,
    timezone = timezone,
    proxyUrl = proxyUrl
)

private fun FfiModSettings.toApp(): ModSettings = ModSettings(
    blockAds = blockAds,
    blockSponsored = blockSponsored,
    blockShop = blockShop,
    blockLive = blockLive,
    blockedKeywords = blockedKeywords,
    minDurationSec = minDurationSec.toInt(),
    maxDurationSec = maxDurationSec.toInt(),
    autoScroll = autoScroll,
    loopVideo = loopVideo,
    defaultSpeed = defaultSpeed,
    cleanScreenDefault = cleanScreenDefault,
    forceFullScrubber = forceFullScrubber,
    cacheLimitMb = cacheLimitMb.toInt(),
    prefetchAhead = prefetchAhead.toInt(),
    useMockProvider = useMockProvider,
    regionConfig = regionConfig.toApp()
)

private fun ModSettings.toFfi(): FfiModSettings = FfiModSettings(
    blockAds = blockAds,
    blockSponsored = blockSponsored,
    blockShop = blockShop,
    blockLive = blockLive,
    blockedKeywords = blockedKeywords,
    minDurationSec = minDurationSec.coerceAtLeast(0).toUInt(),
    maxDurationSec = maxDurationSec.coerceAtLeast(0).toUInt(),
    autoScroll = autoScroll,
    loopVideo = loopVideo,
    defaultSpeed = defaultSpeed,
    cleanScreenDefault = cleanScreenDefault,
    forceFullScrubber = forceFullScrubber,
    cacheLimitMb = cacheLimitMb.coerceAtLeast(32).toUInt(),
    prefetchAhead = prefetchAhead.coerceIn(0, 255).toUByte(),
    useMockProvider = useMockProvider,
    regionConfig = regionConfig.toFfi()
)

private fun FfiDownloadProgress.toApp(): DownloadProgress = DownloadProgress(
    taskId = taskId,
    itemId = itemId,
    target = target.toApp(),
    bytesDownloaded = bytesDownloaded.toLong(),
    totalBytes = totalBytes?.toLong(),
    completedFiles = completedFiles.toInt(),
    totalFiles = totalFiles.toInt(),
    savedPaths = savedPaths,
    isDone = isDone,
    isCancelled = isCancelled,
    error = error
)

private fun FfiCacheStats.toApp(): CacheStats = CacheStats(
    usedBytes = usedBytes.toLong(),
    limitBytes = limitBytes.toLong(),
    entryCount = entryCount.toInt(),
    proxyBaseUrl = proxyBaseUrl
)
