package com.tikfast.ui

import android.content.Intent
import android.view.SurfaceView
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.basicMarquee
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.VerticalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Bookmark
import androidx.compose.material.icons.filled.ChatBubble
import androidx.compose.material.icons.filled.Download
import androidx.compose.material.icons.filled.Favorite
import androidx.compose.material.icons.filled.MusicNote
import androidx.compose.material.icons.filled.Search
import androidx.compose.material.icons.filled.Share
import androidx.compose.material.icons.filled.Tune
import androidx.compose.material.icons.filled.Visibility
import androidx.compose.material.icons.filled.VisibilityOff
import androidx.compose.material.icons.outlined.BookmarkBorder
import androidx.compose.material.icons.outlined.FavoriteBorder
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.draw.scale
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.media3.common.PlaybackParameters
import androidx.media3.common.Player
import coil.compose.AsyncImage
import com.tikfast.data.EngineRepository
import com.tikfast.model.DownloadProgress
import com.tikfast.model.DownloadTarget
import com.tikfast.model.FeedItem
import com.tikfast.model.MediaKind
import com.tikfast.model.ModSettings
import com.tikfast.player.PlayerPool
import com.tikfast.ui.theme.TikBlack
import com.tikfast.ui.theme.TikCyan
import com.tikfast.ui.theme.TikRed
import com.tikfast.ui.theme.TikWhite
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

enum class FeedTab { FOLLOWING, FOR_YOU }

@Composable
fun FeedScreen(
    repository: EngineRepository,
    playerPool: PlayerPool,
    settings: ModSettings,
    onOpenSearch: () -> Unit,
    onOpenProfile: (String) -> Unit,
    onOpenModSettings: () -> Unit
) {
    val scope = rememberCoroutineScope()
    var activeTab by remember { mutableStateOf(FeedTab.FOR_YOU) }
    var items by remember { mutableStateOf<List<FeedItem>>(emptyList()) }
    var cleanScreen by remember(settings.cleanScreenDefault) { mutableStateOf(settings.cleanScreenDefault) }
    var commentsItemId by remember { mutableStateOf<String?>(null) }
    var downloadProgress by remember { mutableStateOf<DownloadProgress?>(null) }
    var speedOverride by remember(settings.defaultSpeed) { mutableFloatStateOf(settings.defaultSpeed) }
    var holdingFastForward by remember { mutableStateOf(false) }

    LaunchedEffect(activeTab, settings) {
        val page = if (activeTab == FeedTab.FOR_YOU) {
            repository.fetchFyp()
        } else {
            repository.fetchFollowing()
        }
        items = page.items
    }

    val pagerState = rememberPagerState(pageCount = { items.size })

    LaunchedEffect(pagerState.currentPage, items) {
        if (items.isNotEmpty()) {
            playerPool.pauseExcept(pagerState.currentPage)
            repository.prefetchWindow(items, pagerState.currentPage)
        }
    }

    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(TikBlack)
    ) {
        if (items.isEmpty()) {
            CircularProgressIndicator(
                color = TikRed,
                modifier = Modifier.align(Alignment.Center)
            )
        } else {
            VerticalPager(
                state = pagerState,
                beyondViewportPageCount = 1,
                modifier = Modifier.fillMaxSize()
            ) { page ->
                val item = items[page]
                val isCurrent = pagerState.currentPage == page
                FeedPageContent(
                    item = item,
                    pageIndex = page,
                    isActive = isCurrent,
                    repository = repository,
                    playerPool = playerPool,
                    settings = settings,
                    effectiveSpeed = if (holdingFastForward) 2.0f else speedOverride,
                    cleanScreen = cleanScreen,
                    downloadProgress = downloadProgress?.takeIf { it.itemId == item.id },
                    onToggleCleanScreen = { cleanScreen = !cleanScreen },
                    onLongPressModMenu = onOpenModSettings,
                    onHoldRightEdge2x = { holdingFastForward = it },
                    onSpeedSelect = { speedOverride = it },
                    onVideoEnded = {
                        if (settings.autoScroll && page + 1 < items.size) {
                            scope.launch { pagerState.animateScrollToPage(page + 1) }
                        }
                    },
                    onLikeToggle = {
                        items = items.toMutableList().apply {
                            val old = this[page]
                            val nextLiked = !old.isLiked
                            this[page] = old.copy(
                                isLiked = nextLiked,
                                likeCount = (old.likeCount + if (nextLiked) 1 else -1).coerceAtLeast(0)
                            )
                        }
                    },
                    onBookmarkToggle = {
                        scope.launch {
                            val bookmarked = repository.toggleBookmark(item)
                            items = items.toMutableList().apply {
                                val old = this[page]
                                this[page] = old.copy(
                                    isBookmarked = bookmarked,
                                    bookmarkCount = (old.bookmarkCount + if (bookmarked) 1 else -1).coerceAtLeast(0)
                                )
                            }
                        }
                    },
                    onOpenComments = { commentsItemId = item.id },
                    onOpenProfile = { onOpenProfile(item.author.uniqueId) },
                    onDownload = { target ->
                        scope.launch {
                            repository.downloadToMediaStore(item, target) { progress ->
                                downloadProgress = progress
                            }
                        }
                    }
                )
            }
        }

        // Top bar: Подписки | Рекомендации + Search
        if (!cleanScreen) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .statusBarsPadding()
                    .padding(horizontal = 16.dp, vertical = 10.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween
            ) {
                IconButton(onClick = onOpenModSettings) {
                    Icon(Icons.Default.Tune, contentDescription = "Мод", tint = TikWhite)
                }

                Row(
                    horizontalArrangement = Arrangement.spacedBy(18.dp),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    TopTabLabel(
                        text = "Подписки",
                        selected = activeTab == FeedTab.FOLLOWING,
                        onClick = { activeTab = FeedTab.FOLLOWING }
                    )
                    TopTabLabel(
                        text = "Рекомендации",
                        selected = activeTab == FeedTab.FOR_YOU,
                        onClick = { activeTab = FeedTab.FOR_YOU }
                    )
                }

                IconButton(onClick = onOpenSearch) {
                    Icon(Icons.Default.Search, contentDescription = "Поиск", tint = TikWhite)
                }
            }
        } else {
            // Minimal restore button in Clean Screen mode
            IconButton(
                onClick = { cleanScreen = false },
                modifier = Modifier
                    .align(Alignment.TopEnd)
                    .statusBarsPadding()
                    .padding(12.dp)
                    .background(Color.Black.copy(alpha = 0.45f), CircleShape)
            ) {
                Icon(Icons.Default.Visibility, contentDescription = "Показать UI", tint = TikWhite)
            }
        }

        if (holdingFastForward) {
            Box(
                modifier = Modifier
                    .align(Alignment.TopCenter)
                    .statusBarsPadding()
                    .padding(top = 56.dp)
                    .background(Color.Black.copy(alpha = 0.65f), RoundedCornerShape(16.dp))
                    .padding(horizontal = 12.dp, vertical = 4.dp)
            ) {
                Text("2.0x ▶▶", color = TikCyan, fontSize = 13.sp, fontWeight = FontWeight.Bold)
            }
        }
    }

    commentsItemId?.let { id ->
        CommentsBottomSheet(
            itemId = id,
            repository = repository,
            onDismiss = { commentsItemId = null }
        )
    }
}

@Composable
private fun TopTabLabel(text: String, selected: Boolean, onClick: () -> Unit) {
    Column(
        horizontalAlignment = Alignment.CenterHorizontally,
        modifier = Modifier.clickable(onClick = onClick)
    ) {
        Text(
            text = text,
            color = if (selected) TikWhite else TikWhite.copy(alpha = 0.65f),
            fontWeight = if (selected) FontWeight.Bold else FontWeight.Medium,
            fontSize = 16.sp
        )
        Spacer(Modifier.height(4.dp))
        Box(
            modifier = Modifier
                .width(26.dp)
                .height(2.5.dp)
                .background(if (selected) TikWhite else Color.Transparent, RoundedCornerShape(2.dp))
        )
    }
}

@Composable
private fun FeedPageContent(
    item: FeedItem,
    pageIndex: Int,
    isActive: Boolean,
    repository: EngineRepository,
    playerPool: PlayerPool,
    settings: ModSettings,
    effectiveSpeed: Float,
    cleanScreen: Boolean,
    downloadProgress: DownloadProgress?,
    onToggleCleanScreen: () -> Unit,
    onLongPressModMenu: () -> Unit,
    onHoldRightEdge2x: (Boolean) -> Unit,
    onSpeedSelect: (Float) -> Unit,
    onVideoEnded: () -> Unit,
    onLikeToggle: () -> Unit,
    onBookmarkToggle: () -> Unit,
    onOpenComments: () -> Unit,
    onOpenProfile: () -> Unit,
    onDownload: (DownloadTarget) -> Unit
) {
    val context = LocalContext.current
    var positionMs by remember(item.id) { mutableLongStateOf(0L) }
    var durationMs by remember(item.id) { mutableLongStateOf(item.video?.durationMs ?: 0L) }
    var isPaused by remember(item.id) { mutableStateOf(false) }
    var expandedDesc by remember(item.id) { mutableStateOf(false) }
    var showDownloadMenu by remember { mutableStateOf(false) }
    var showSpeedMenu by remember { mutableStateOf(false) }

    val activePlayer = remember(item.id, isActive) {
        val url = item.video?.playUrl
        if (item.kind == MediaKind.VIDEO && !url.isNullOrBlank()) {
            val resolved = repository.resolvePlaybackUrl(item.id, url)
            playerPool.acquireForPage(
                pageIndex = pageIndex,
                playbackUrl = resolved,
                speed = effectiveSpeed,
                loopVideo = settings.loopVideo && !settings.autoScroll
            )
        } else {
            null
        }
    }

    LaunchedEffect(activePlayer, isActive, isPaused, effectiveSpeed, settings.autoScroll, settings.loopVideo) {
        activePlayer?.let { p ->
            p.playbackParameters = PlaybackParameters(effectiveSpeed)
            p.repeatMode = if (settings.loopVideo && !settings.autoScroll) Player.REPEAT_MODE_ONE else Player.REPEAT_MODE_OFF
            p.playWhenReady = isActive && !isPaused
        }
    }

    DisposableEffect(activePlayer, isActive) {
        val listener = object : Player.Listener {
            override fun onPlaybackStateChanged(playbackState: Int) {
                if (playbackState == Player.STATE_ENDED && isActive) {
                    onVideoEnded()
                }
            }
        }
        activePlayer?.addListener(listener)
        onDispose {
            activePlayer?.removeListener(listener)
        }
    }

    LaunchedEffect(activePlayer, isActive) {
        while (isActive && activePlayer != null) {
            positionMs = activePlayer.currentPosition.coerceAtLeast(0L)
            val d = activePlayer.duration
            if (d > 0L) durationMs = d
            delay(200)
        }
    }

    Box(modifier = Modifier.fillMaxSize()) {
        // Media layer: SurfaceView ExoPlayer or Photo Carousel HorizontalPager
        if (item.kind == MediaKind.PHOTO_CAROUSEL && item.carousel.isNotEmpty()) {
            val carouselPager = rememberPagerState(pageCount = { item.carousel.size })
            Box(Modifier.fillMaxSize()) {
                HorizontalPager(state = carouselPager, modifier = Modifier.fillMaxSize()) { slideIdx ->
                    AsyncImage(
                        model = item.carousel[slideIdx].imageUrl,
                        contentDescription = null,
                        contentScale = ContentScale.Crop,
                        modifier = Modifier.fillMaxSize()
                    )
                }
                Row(
                    modifier = Modifier
                        .align(Alignment.BottomCenter)
                        .navigationBarsPadding()
                        .padding(bottom = 110.dp),
                    horizontalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    repeat(item.carousel.size) { idx ->
                        Box(
                            modifier = Modifier
                                .size(if (carouselPager.currentPage == idx) 8.dp else 6.dp)
                                .clip(CircleShape)
                                .background(
                                    if (carouselPager.currentPage == idx) TikWhite else TikWhite.copy(alpha = 0.4f)
                                )
                        )
                    }
                }
            }
        } else if (activePlayer != null) {
            AndroidView(
                factory = { ctx ->
                    SurfaceView(ctx).also { sv -> playerPool.attachSurface(activePlayer, sv) }
                },
                update = { sv -> playerPool.attachSurface(activePlayer, sv) },
                modifier = Modifier.fillMaxSize()
            )
        } else {
            AsyncImage(
                model = item.video?.coverUrl ?: item.author.avatarUrl,
                contentDescription = null,
                contentScale = ContentScale.Crop,
                modifier = Modifier.fillMaxSize()
            )
        }

        // Gesture layer: tap pause/play, double-tap like, long-press mod menu, right-edge hold 2x
        Row(modifier = Modifier.fillMaxSize()) {
            Box(
                modifier = Modifier
                    .weight(0.75f)
                    .fillMaxSize()
                    .pointerInput(item.id) {
                        detectTapGestures(
                            onTap = { isPaused = !isPaused },
                            onDoubleTap = { onLikeToggle() },
                            onLongPress = { onLongPressModMenu() }
                        )
                    }
            )
            Box(
                modifier = Modifier
                    .weight(0.25f)
                    .fillMaxSize()
                    .pointerInput(item.id) {
                        detectTapGestures(
                            onPress = {
                                onHoldRightEdge2x(true)
                                tryAwaitRelease()
                                onHoldRightEdge2x(false)
                            },
                            onDoubleTap = { onLikeToggle() }
                        )
                    }
            )
        }

        if (!cleanScreen) {
            // Subtle bottom gradient for readability
            Box(
                modifier = Modifier
                    .align(Alignment.BottomCenter)
                    .fillMaxWidth()
                    .height(260.dp)
                    .background(
                        Brush.verticalGradient(
                            colors = listOf(Color.Transparent, Color.Black.copy(alpha = 0.78f))
                        )
                    )
            )

            // Right action column (1:1 TikTok layout)
            Column(
                modifier = Modifier
                    .align(Alignment.BottomEnd)
                    .navigationBarsPadding()
                    .padding(end = 10.dp, bottom = 54.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(16.dp)
            ) {
                // Author avatar with '+' badge
                Box(
                    modifier = Modifier
                        .size(52.dp)
                        .clickable(onClick = onOpenProfile)
                ) {
                    AsyncImage(
                        model = item.author.avatarUrl,
                        contentDescription = item.author.nickname,
                        contentScale = ContentScale.Crop,
                        modifier = Modifier
                            .size(48.dp)
                            .clip(CircleShape)
                            .border(1.5.dp, TikWhite, CircleShape)
                            .align(Alignment.TopCenter)
                    )
                    if (!item.author.isFollowing) {
                        Box(
                            modifier = Modifier
                                .size(20.dp)
                                .clip(CircleShape)
                                .background(TikRed)
                                .align(Alignment.BottomCenter),
                            contentAlignment = Alignment.Center
                        ) {
                            Icon(Icons.Default.Add, contentDescription = null, tint = TikWhite, modifier = Modifier.size(14.dp))
                        }
                    }
                }

                // Animated Like
                val likeScale by animateFloatAsState(
                    targetValue = if (item.isLiked) 1.18f else 1f,
                    label = "likeScale"
                )
                ActionColumnButton(
                    icon = if (item.isLiked) Icons.Filled.Favorite else Icons.Outlined.FavoriteBorder,
                    label = formatCount(item.likeCount),
                    tint = if (item.isLiked) TikRed else TikWhite,
                    iconModifier = Modifier.scale(likeScale),
                    onClick = onLikeToggle
                )

                // Comments
                ActionColumnButton(
                    icon = Icons.Filled.ChatBubble,
                    label = formatCount(item.commentCount),
                    onClick = onOpenComments
                )

                // Bookmark
                ActionColumnButton(
                    icon = if (item.isBookmarked) Icons.Filled.Bookmark else Icons.Outlined.BookmarkBorder,
                    label = formatCount(item.bookmarkCount),
                    tint = if (item.isBookmarked) Color(0xFFFFD600) else TikWhite,
                    onClick = onBookmarkToggle
                )

                // Share
                ActionColumnButton(
                    icon = Icons.Filled.Share,
                    label = formatCount(item.shareCount),
                    onClick = {
                        val shareIntent = Intent(Intent.ACTION_SEND).apply {
                            type = "text/plain"
                            putExtra(Intent.EXTRA_TEXT, "${item.author.uniqueId}: ${item.description}")
                        }
                        context.startActivity(Intent.createChooser(shareIntent, "Поделиться"))
                    }
                )

                // Dedicated Download button with progress & target selector
                Box {
                    Column(
                        horizontalAlignment = Alignment.CenterHorizontally,
                        modifier = Modifier.clickable { showDownloadMenu = true }
                    ) {
                        if (downloadProgress != null && !downloadProgress.isDone) {
                            CircularProgressIndicator(
                                progress = { downloadProgress.fraction },
                                color = TikCyan,
                                strokeWidth = 3.dp,
                                modifier = Modifier.size(30.dp)
                            )
                        } else {
                            Icon(
                                imageVector = Icons.Filled.Download,
                                contentDescription = "Скачать",
                                tint = if (downloadProgress?.isDone == true && downloadProgress.error == null) TikCyan else TikWhite,
                                modifier = Modifier.size(30.dp)
                            )
                        }
                        Text(
                            text = when {
                                downloadProgress != null && !downloadProgress.isDone ->
                                    "${(downloadProgress.fraction * 100).toInt()}%"
                                downloadProgress?.isDone == true && downloadProgress.error == null -> "Готово"
                                else -> "Скачать"
                            },
                            color = TikWhite,
                            fontSize = 11.sp
                        )
                    }
                    DropdownMenu(expanded = showDownloadMenu, onDismissRequest = { showDownloadMenu = false }) {
                        if (item.video != null) {
                            DropdownMenuItem(
                                text = { Text("Видео (Movies/TikFast)") },
                                onClick = {
                                    showDownloadMenu = false
                                    onDownload(DownloadTarget.VIDEO_NO_WATERMARK)
                                }
                            )
                        }
                        if (item.carousel.isNotEmpty()) {
                            DropdownMenuItem(
                                text = { Text("Все фото карусели (${item.carousel.size})") },
                                onClick = {
                                    showDownloadMenu = false
                                    onDownload(DownloadTarget.PHOTO_CAROUSEL_ALL)
                                }
                            )
                        }
                        if (item.video?.audioUrl != null || item.sound?.playUrl != null) {
                            DropdownMenuItem(
                                text = { Text("Аудио (Music/TikFast)") },
                                onClick = {
                                    showDownloadMenu = false
                                    onDownload(DownloadTarget.AUDIO_ONLY)
                                }
                            )
                        }
                    }
                }

                // Speed pill + Clean Screen icon
                Box {
                    Text(
                        text = "${effectiveSpeed}x",
                        color = TikCyan,
                        fontSize = 12.sp,
                        fontWeight = FontWeight.Bold,
                        modifier = Modifier
                            .clip(RoundedCornerShape(10.dp))
                            .background(Color.Black.copy(alpha = 0.55f))
                            .clickable { showSpeedMenu = true }
                            .padding(horizontal = 8.dp, vertical = 3.dp)
                    )
                    DropdownMenu(expanded = showSpeedMenu, onDismissRequest = { showSpeedMenu = false }) {
                        listOf(0.5f, 1.0f, 1.25f, 1.5f, 2.0f, 3.0f).forEach { spd ->
                            DropdownMenuItem(
                                text = { Text("${spd}x") },
                                onClick = {
                                    showSpeedMenu = false
                                    onSpeedSelect(spd)
                                }
                            )
                        }
                    }
                }

                IconButton(onClick = onToggleCleanScreen, modifier = Modifier.size(32.dp)) {
                    Icon(Icons.Default.VisibilityOff, contentDescription = "Чистый экран", tint = TikWhite, modifier = Modifier.size(20.dp))
                }

                // Spinning sound disc
                val infiniteTransition = rememberInfiniteTransition(label = "disc")
                val angle by infiniteTransition.animateFloat(
                    initialValue = 0f,
                    targetValue = 360f,
                    animationSpec = infiniteRepeatable(tween(4500, easing = LinearEasing), RepeatMode.Restart),
                    label = "discAngle"
                )
                Box(
                    modifier = Modifier
                        .size(44.dp)
                        .rotate(if (isActive && !isPaused) angle else 0f)
                        .clip(CircleShape)
                        .background(Color(0xFF222222))
                        .border(6.dp, Color(0xFF141414), CircleShape),
                    contentAlignment = Alignment.Center
                ) {
                    AsyncImage(
                        model = item.sound?.coverUrl ?: item.author.avatarUrl,
                        contentDescription = null,
                        contentScale = ContentScale.Crop,
                        modifier = Modifier.size(24.dp).clip(CircleShape)
                    )
                }
            }

            // Bottom-left metadata block
            Column(
                modifier = Modifier
                    .align(Alignment.BottomStart)
                    .fillMaxWidth(0.78f)
                    .navigationBarsPadding()
                    .padding(start = 14.dp, bottom = 52.dp)
            ) {
                Text(
                    text = "@${item.author.uniqueId}",
                    color = TikWhite,
                    fontWeight = FontWeight.Bold,
                    fontSize = 16.sp,
                    modifier = Modifier.clickable(onClick = onOpenProfile)
                )
                Spacer(Modifier.height(6.dp))
                Text(
                    text = item.description,
                    color = TikWhite,
                    fontSize = 14.sp,
                    maxLines = if (expandedDesc) 8 else 2,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.clickable { expandedDesc = !expandedDesc }
                )
                Spacer(Modifier.height(8.dp))
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Icon(Icons.Default.MusicNote, contentDescription = null, tint = TikWhite, modifier = Modifier.size(15.dp))
                    Spacer(Modifier.width(6.dp))
                    Text(
                        text = item.sound?.let { "${it.title} — ${it.authorName}" } ?: "Оригинальный звук",
                        color = TikWhite,
                        fontSize = 13.sp,
                        maxLines = 1,
                        modifier = Modifier.basicMarquee()
                    )
                }
            }

            // Full thin scrub-bar at bottom (enabled even on <10s videos!)
            if (settings.forceFullScrubber && item.kind == MediaKind.VIDEO && durationMs > 0L) {
                Slider(
                    value = (positionMs.toFloat() / durationMs.toFloat()).coerceIn(0f, 1f),
                    onValueChange = { frac ->
                        val target = (frac * durationMs).toLong()
                        positionMs = target
                        activePlayer?.seekTo(target)
                    },
                    colors = SliderDefaults.colors(
                        thumbColor = TikWhite,
                        activeTrackColor = TikWhite,
                        inactiveTrackColor = TikWhite.copy(alpha = 0.3f)
                    ),
                    modifier = Modifier
                        .align(Alignment.BottomCenter)
                        .fillMaxWidth()
                        .navigationBarsPadding()
                        .padding(horizontal = 8.dp)
                        .height(28.dp)
                )
            }
        }
    }
}

@Composable
private fun ActionColumnButton(
    icon: ImageVector,
    label: String,
    tint: Color = TikWhite,
    iconModifier: Modifier = Modifier,
    onClick: () -> Unit
) {
    Column(
        horizontalAlignment = Alignment.CenterHorizontally,
        modifier = Modifier.clickable(onClick = onClick)
    ) {
        Icon(icon, contentDescription = label, tint = tint, modifier = iconModifier.size(32.dp))
        Text(label, color = TikWhite, fontSize = 12.sp, fontWeight = FontWeight.Medium)
    }
}

private fun formatCount(n: Long): String = when {
    n >= 1_000_000 -> String.format("%.1fM", n / 1_000_000.0)
    n >= 1_000 -> String.format("%.1fK", n / 1_000.0)
    else -> n.toString()
}
