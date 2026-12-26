package com.tikfast.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Tune
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Tab
import androidx.compose.material3.TabRow
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import coil.compose.AsyncImage
import com.tikfast.data.EngineRepository
import com.tikfast.model.AuthorProfilePage
import com.tikfast.model.FeedItem
import com.tikfast.ui.theme.TikBlack
import com.tikfast.ui.theme.TikMuted
import com.tikfast.ui.theme.TikSurface
import com.tikfast.ui.theme.TikWhite

@Composable
fun ProfileScreen(
    uniqueId: String,
    repository: EngineRepository,
    onBack: () -> Unit,
    onOpenModSettings: () -> Unit
) {
    var profile by remember { mutableStateOf<AuthorProfilePage?>(null) }
    var bookmarks by remember { mutableStateOf<List<FeedItem>>(emptyList()) }
    var selectedTab by remember { mutableIntStateOf(0) }

    LaunchedEffect(uniqueId) {
        profile = repository.fetchProfile(uniqueId)
        bookmarks = repository.getBookmarks()
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(TikBlack)
            .statusBarsPadding()
    ) {
        Row(
            modifier = Modifier.fillMaxWidth().padding(horizontal = 8.dp, vertical = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween
        ) {
            IconButton(onClick = onBack) {
                Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = "Назад", tint = TikWhite)
            }
            Text(
                text = profile?.author?.nickname ?: "@$uniqueId",
                color = TikWhite,
                fontWeight = FontWeight.Bold,
                fontSize = 17.sp
            )
            IconButton(onClick = onOpenModSettings) {
                Icon(Icons.Default.Tune, contentDescription = "Настройки мода", tint = TikWhite)
            }
        }

        profile?.let { data ->
            Column(
                modifier = Modifier.fillMaxWidth().padding(vertical = 12.dp),
                horizontalAlignment = Alignment.CenterHorizontally
            ) {
                AsyncImage(
                    model = data.author.avatarUrl,
                    contentDescription = data.author.nickname,
                    contentScale = ContentScale.Crop,
                    modifier = Modifier.size(88.dp).clip(CircleShape)
                )
                Spacer(Modifier.height(8.dp))
                Text("@${data.author.uniqueId}", color = TikWhite, fontWeight = FontWeight.SemiBold, fontSize = 15.sp)
                if (data.author.bio.isNotBlank()) {
                    Text(
                        text = data.author.bio,
                        color = TikMuted,
                        fontSize = 13.sp,
                        modifier = Modifier.padding(horizontal = 24.dp, vertical = 6.dp)
                    )
                }
                Spacer(Modifier.height(8.dp))
                Row(horizontalArrangement = Arrangement.spacedBy(28.dp)) {
                    StatCounter("Подписки", data.author.followingCount)
                    StatCounter("Подписчики", data.author.followerCount)
                    StatCounter("Лайки", data.author.likesCount)
                }
            }

            TabRow(selectedTabIndex = selectedTab, containerColor = TikBlack, contentColor = TikWhite) {
                Tab(selected = selectedTab == 0, onClick = { selectedTab = 0 }, text = { Text("Видео") })
                Tab(selected = selectedTab == 1, onClick = { selectedTab = 1 }, text = { Text("Закладки") })
            }

            val gridItems = if (selectedTab == 0) data.videos else bookmarks
            LazyVerticalGrid(
                columns = GridCells.Fixed(3),
                verticalArrangement = Arrangement.spacedBy(2.dp),
                horizontalArrangement = Arrangement.spacedBy(2.dp),
                modifier = Modifier.fillMaxSize()
            ) {
                items(gridItems, key = { it.id }) { item ->
                    Box(
                        modifier = Modifier
                            .aspectRatio(9f / 16f)
                            .background(TikSurface)
                            .clickable(onClick = onBack)
                    ) {
                        AsyncImage(
                            model = item.video?.coverUrl ?: item.carousel.firstOrNull()?.imageUrl ?: item.author.avatarUrl,
                            contentDescription = item.description,
                            contentScale = ContentScale.Crop,
                            modifier = Modifier.fillMaxSize()
                        )
                        Text(
                            text = "▶ ${item.playCount}",
                            color = TikWhite,
                            fontSize = 11.sp,
                            fontWeight = FontWeight.SemiBold,
                            modifier = Modifier
                                .align(Alignment.BottomStart)
                                .padding(6.dp)
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun StatCounter(label: String, value: Long) {
    Column(horizontalAlignment = Alignment.CenterHorizontally) {
        Text(value.toString(), color = TikWhite, fontWeight = FontWeight.Bold, fontSize = 16.sp)
        Text(label, color = TikMuted, fontSize = 12.sp)
    }
}
