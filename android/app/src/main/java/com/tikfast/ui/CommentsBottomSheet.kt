package com.tikfast.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Favorite
import androidx.compose.material.icons.outlined.FavoriteBorder
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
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
import com.tikfast.model.Comment
import com.tikfast.ui.theme.TikMuted
import com.tikfast.ui.theme.TikRed
import com.tikfast.ui.theme.TikSurface
import com.tikfast.ui.theme.TikWhite

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun CommentsBottomSheet(
    itemId: String,
    repository: EngineRepository,
    onDismiss: () -> Unit
) {
    var comments by remember { mutableStateOf<List<Comment>>(emptyList()) }
    val likedIds = remember { mutableStateMapOf<String, Boolean>() }
    val expandedReplies = remember { mutableStateMapOf<String, Boolean>() }

    LaunchedEffect(itemId) {
        comments = repository.fetchComments(itemId).comments
    }

    ModalBottomSheet(
        onDismissRequest = onDismiss,
        containerColor = TikSurface
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 16.dp, vertical = 8.dp)
        ) {
            Text(
                text = "Комментарии (${comments.size})",
                color = TikWhite,
                fontWeight = FontWeight.Bold,
                fontSize = 16.sp,
                modifier = Modifier.align(Alignment.CenterHorizontally)
            )
            Spacer(Modifier.height(12.dp))
            LazyColumn(verticalArrangement = Arrangement.spacedBy(14.dp)) {
                items(comments, key = { it.id }) { comment ->
                    CommentRow(
                        comment = comment,
                        isLiked = likedIds[comment.id] ?: comment.isLiked,
                        onToggleLike = { likedIds[comment.id] = !(likedIds[comment.id] ?: comment.isLiked) }
                    )
                    if (comment.replies.isNotEmpty()) {
                        val isOpen = expandedReplies[comment.id] == true
                        Text(
                            text = if (isOpen) "Скрыть ответы" else "Показать ответы (${comment.replies.size})",
                            color = TikMuted,
                            fontSize = 12.sp,
                            fontWeight = FontWeight.SemiBold,
                            modifier = Modifier
                                .padding(start = 46.dp, top = 6.dp)
                                .clickable { expandedReplies[comment.id] = !isOpen }
                        )
                        if (isOpen) {
                            Column(
                                modifier = Modifier.padding(start = 46.dp, top = 8.dp),
                                verticalArrangement = Arrangement.spacedBy(10.dp)
                            ) {
                                comment.replies.forEach { reply ->
                                    CommentRow(
                                        comment = reply,
                                        isLiked = likedIds[reply.id] ?: reply.isLiked,
                                        onToggleLike = { likedIds[reply.id] = !(likedIds[reply.id] ?: reply.isLiked) }
                                    )
                                }
                            }
                        }
                    }
                }
            }
            Spacer(Modifier.height(24.dp))
        }
    }
}

@Composable
private fun CommentRow(
    comment: Comment,
    isLiked: Boolean,
    onToggleLike: () -> Unit
) {
    Row(modifier = Modifier.fillMaxWidth(), verticalAlignment = Alignment.Top) {
        AsyncImage(
            model = comment.authorAvatarUrl,
            contentDescription = comment.authorNickname,
            contentScale = ContentScale.Crop,
            modifier = Modifier
                .size(34.dp)
                .clip(CircleShape)
        )
        Spacer(Modifier.width(12.dp))
        Column(modifier = Modifier.weight(1f)) {
            Text(comment.authorNickname, color = TikMuted, fontSize = 12.sp, fontWeight = FontWeight.SemiBold)
            Spacer(Modifier.height(2.dp))
            Text(comment.text, color = TikWhite, fontSize = 14.sp)
        }
        Column(
            horizontalAlignment = Alignment.CenterHorizontally,
            modifier = Modifier
                .padding(start = 8.dp)
                .clickable(onClick = onToggleLike)
        ) {
            Icon(
                imageVector = if (isLiked) Icons.Filled.Favorite else Icons.Outlined.FavoriteBorder,
                contentDescription = "Лайк",
                tint = if (isLiked) TikRed else TikMuted,
                modifier = Modifier.size(18.dp)
            )
            Text(
                text = (comment.likeCount + if (isLiked && !comment.isLiked) 1 else 0).toString(),
                color = TikMuted,
                fontSize = 11.sp
            )
        }
    }
}
