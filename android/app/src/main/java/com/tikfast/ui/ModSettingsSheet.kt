package com.tikfast.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Slider
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.tikfast.data.EngineRepository
import com.tikfast.model.CacheStats
import com.tikfast.model.ModSettings
import com.tikfast.ui.theme.TikMuted
import com.tikfast.ui.theme.TikSurface
import com.tikfast.ui.theme.TikWhite
import kotlinx.coroutines.launch

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ModSettingsSheet(
    settings: ModSettings,
    repository: EngineRepository,
    onSave: (ModSettings) -> Unit,
    onOpenLogin: () -> Unit,
    onDismiss: () -> Unit
) {
    val scope = rememberCoroutineScope()
    var draft by remember(settings) { mutableStateOf(settings) }
    var keywordsText by remember(settings) { mutableStateOf(settings.blockedKeywords.joinToString(", ")) }
    var proxyText by remember(settings) { mutableStateOf(settings.regionConfig.proxyUrl.orEmpty()) }
    var regionText by remember(settings) { mutableStateOf(settings.regionConfig.region) }
    var languageText by remember(settings) { mutableStateOf(settings.regionConfig.language) }
    var timezoneText by remember(settings) { mutableStateOf(settings.regionConfig.timezone) }
    var cacheStats by remember { mutableStateOf(CacheStats()) }

    LaunchedEffect(Unit) {
        cacheStats = repository.getCacheStats()
    }

    ModalBottomSheet(onDismissRequest = onDismiss, containerColor = TikSurface) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 16.dp, vertical = 8.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp)
        ) {
            Text("TikFast Mod Settings", color = TikWhite, fontSize = 18.sp, fontWeight = FontWeight.Bold)
            Text(
                text = if (repository.isNativeEngineLoaded) "Rust Core (libttfast.so): активен" else "Режим превью (без libttfast.so)",
                color = TikMuted,
                fontSize = 12.sp
            )

            HorizontalDivider()
            SectionTitle("Фильтрация ленты (Rust)")
            SettingSwitch("Вырезать рекламу", draft.blockAds) { draft = draft.copy(blockAds = it) }
            SettingSwitch("Вырезать спонсорские карточки", draft.blockSponsored) { draft = draft.copy(blockSponsored = it) }
            SettingSwitch("Вырезать TikTok Shop", draft.blockShop) { draft = draft.copy(blockShop = it) }
            SettingSwitch("Скрывать LIVE-эфиры", draft.blockLive) { draft = draft.copy(blockLive = it) }
            OutlinedTextField(
                value = keywordsText,
                onValueChange = { keywordsText = it },
                label = { Text("Стоп-слова (через запятую)") },
                singleLine = true,
                modifier = Modifier.fillMaxWidth()
            )

            HorizontalDivider()
            SectionTitle("Плеер")
            SettingSwitch("Автоскролл по окончании ролика", draft.autoScroll) { draft = draft.copy(autoScroll = it) }
            SettingSwitch("Зацикливать видео", draft.loopVideo) { draft = draft.copy(loopVideo = it) }
            SettingSwitch("Полная перемотка всех роликов (<10с)", draft.forceFullScrubber) { draft = draft.copy(forceFullScrubber = it) }
            SettingSwitch("Чистый экран по умолчанию", draft.cleanScreenDefault) { draft = draft.copy(cleanScreenDefault = it) }

            HorizontalDivider()
            SectionTitle("Регион, язык и прокси (SOCKS5 / HTTP)")
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
                OutlinedTextField(
                    value = regionText,
                    onValueChange = { regionText = it.uppercase().take(2) },
                    label = { Text("Регион") },
                    singleLine = true,
                    modifier = Modifier.weight(1f)
                )
                OutlinedTextField(
                    value = languageText,
                    onValueChange = { languageText = it },
                    label = { Text("Язык") },
                    singleLine = true,
                    modifier = Modifier.weight(1f)
                )
            }
            OutlinedTextField(
                value = timezoneText,
                onValueChange = { timezoneText = it },
                label = { Text("Часовой пояс (IANA)") },
                singleLine = true,
                modifier = Modifier.fillMaxWidth()
            )
            OutlinedTextField(
                value = proxyText,
                onValueChange = { proxyText = it },
                label = { Text("Прокси (socks5h://host:port или http://host:port)") },
                singleLine = true,
                modifier = Modifier.fillMaxWidth()
            )
            SettingSwitch("Оффлайн Mock-провайдер", draft.useMockProvider) { draft = draft.copy(useMockProvider = it) }

            HorizontalDivider()
            SectionTitle("Кэш и аккаунт")
            Text(
                text = "Лимит кэша: ${draft.cacheLimitMb} МБ (занято: ${cacheStats.usedBytes / (1024 * 1024)} МБ, файлов: ${cacheStats.entryCount})",
                color = TikMuted,
                fontSize = 13.sp
            )
            Slider(
                value = draft.cacheLimitMb.toFloat(),
                onValueChange = { draft = draft.copy(cacheLimitMb = it.toInt()) },
                valueRange = 64f..1024f
            )
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp), modifier = Modifier.fillMaxWidth()) {
                OutlinedButton(
                    onClick = {
                        scope.launch {
                            repository.clearCache()
                            cacheStats = repository.getCacheStats()
                        }
                    },
                    modifier = Modifier.weight(1f)
                ) { Text("Очистить кэш") }

                OutlinedButton(
                    onClick = onOpenLogin,
                    modifier = Modifier.weight(1f)
                ) {
                    Text(if (repository.hasSavedSession()) "Обновить сессию" else "Войти (WebView)")
                }
            }

            Spacer(Modifier.height(6.dp))
            Button(
                onClick = {
                    val updated = draft.copy(
                        blockedKeywords = keywordsText.split(",").map { it.trim() }.filter { it.isNotEmpty() },
                        regionConfig = draft.regionConfig.copy(
                            region = regionText.ifBlank { "US" },
                            language = languageText.ifBlank { "en-US" },
                            timezone = timezoneText.ifBlank { "UTC" },
                            proxyUrl = proxyText.trim().ifBlank { null }
                        )
                    )
                    onSave(updated)
                    onDismiss()
                },
                modifier = Modifier.fillMaxWidth()
            ) {
                Text("Сохранить настройки")
            }
            Spacer(Modifier.height(20.dp))
        }
    }
}

@Composable
private fun SectionTitle(title: String) {
    Text(title, color = TikWhite, fontWeight = FontWeight.SemiBold, fontSize = 14.sp)
}

@Composable
private fun SettingSwitch(label: String, checked: Boolean, onCheckedChange: (Boolean) -> Unit) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween
    ) {
        Text(label, color = TikWhite, fontSize = 14.sp, modifier = Modifier.weight(1f))
        Switch(checked = checked, onCheckedChange = onCheckedChange)
    }
}
