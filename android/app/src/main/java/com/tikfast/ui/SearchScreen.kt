package com.tikfast.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Search
import androidx.compose.material3.AssistChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Tab
import androidx.compose.material3.TabRow
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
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
import com.tikfast.model.SearchResult
import com.tikfast.model.SearchTab
import com.tikfast.ui.theme.TikBlack
import com.tikfast.ui.theme.TikMuted
import com.tikfast.ui.theme.TikWhite
import kotlinx.coroutines.launch

@Composable
fun SearchScreen(
    repository: EngineRepository,
    onBack: () -> Unit,
    onOpenProfile: (String) -> Unit
) {
    val scope = rememberCoroutineScope()
    var query by remember { mutableStateOf("") }
    var tab by remember { mutableStateOf(SearchTab.VIDEOS) }
    var history by remember { mutableStateOf<List<String>>(emptyList()) }
    var result by remember { mutableStateOf<SearchResult?>(null) }

    LaunchedEffect(Unit) {
        history = repository.getSearchHistory()
    }

    fun runSearch(q: String, targetTab: SearchTab = tab) {
        scope.launch {
            result = repository.search(q, targetTab)
            history = repository.getSearchHistory()
        }
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(TikBlack)
            .statusBarsPadding()
            .padding(12.dp)
    ) {
        Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.fillMaxWidth()) {
            IconButton(onClick = onBack) {
                Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = "Назад", tint = TikWhite)
            }
            OutlinedTextField(
                value = query,
                onValueChange = { query = it },
                placeholder = { Text("Поиск видео, авторов, звуков") },
                singleLine = true,
                modifier = Modifier.weight(1f)
            )
            IconButton(onClick = { runSearch(query) }) {
                Icon(Icons.Default.Search, contentDescription = "Найти", tint = TikWhite)
            }
        }

        if (history.isNotEmpty() && result == null) {
            Spacer(Modifier.height(10.dp))
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically
            ) {
                Text("История поиска", color = TikMuted, fontSize = 13.sp)
                TextButton(onClick = {
                    scope.launch {
                        repository.clearSearchHistory()
                        history = emptyList()
                    }
                }) { Text("Очистить") }
            }
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                history.take(5).forEach { h ->
                    AssistChip(onClick = { query = h; runSearch(h) }, label = { Text(h) })
                }
            }
        }

        Spacer(Modifier.height(8.dp))
        TabRow(selectedTabIndex = tab.ordinal, containerColor = TikBlack, contentColor = TikWhite) {
            SearchTab.entries.forEach { t ->
                Tab(
                    selected = tab == t,
                    onClick = {
                        tab = t
                        if (query.isNotBlank()) runSearch(query, t)
                    },
                    text = { Text(t.label) }
                )
            }
        }

        LazyColumn(
            modifier = Modifier.fillMaxSize().padding(top = 12.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp)
        ) {
            result?.let { res ->
                when (res.tab) {
                    SearchTab.VIDEOS -> items(res.videos, key = { it.id }) { item ->
                        Row(
                            modifier = Modifier.fillMaxWidth().clickable(onClick = onBack),
                            verticalAlignment = Alignment.CenterVertically
                        ) {
                            AsyncImage(
                                model = item.video?.coverUrl ?: item.carousel.firstOrNull()?.imageUrl,
                                contentDescription = null,
                                contentScale = ContentScale.Crop,
                                modifier = Modifier.size(64.dp)
                            )
                            Spacer(Modifier.width(12.dp))
                            Column {
                                Text(item.description, color = TikWhite, maxLines = 2, fontSize = 14.sp)
                                Text("@${item.author.uniqueId}", color = TikMuted, fontSize = 12.sp)
                            }
                        }
                    }
                    SearchTab.AUTHORS -> items(res.authors, key = { it.id }) { author ->
                        Row(
                            modifier = Modifier.fillMaxWidth().clickable { onOpenProfile(author.uniqueId) },
                            verticalAlignment = Alignment.CenterVertically
                        ) {
                            AsyncImage(
                                model = author.avatarUrl,
                                contentDescription = author.nickname,
                                contentScale = ContentScale.Crop,
                                modifier = Modifier.size(44.dp).clip(CircleShape)
                            )
                            Spacer(Modifier.width(12.dp))
                            Column {
                                Text(author.nickname, color = TikWhite, fontWeight = FontWeight.SemiBold)
                                Text("@${author.uniqueId}", color = TikMuted, fontSize = 12.sp)
                            }
                        }
                    }
                    SearchTab.SOUNDS -> items(res.sounds, key = { it.id }) { sound ->
                        Row(modifier = Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                            AsyncImage(
                                model = sound.coverUrl,
                                contentDescription = sound.title,
                                contentScale = ContentScale.Crop,
                                modifier = Modifier.size(44.dp).clip(CircleShape)
                            )
                            Spacer(Modifier.width(12.dp))
                            Column {
                                Text(sound.title, color = TikWhite, fontWeight = FontWeight.SemiBold)
                                Text(sound.authorName, color = TikMuted, fontSize = 12.sp)
                            }
                        }
                    }
                }
            }
        }
    }
}
