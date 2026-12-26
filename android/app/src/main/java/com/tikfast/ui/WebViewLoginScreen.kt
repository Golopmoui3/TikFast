package com.tikfast.ui

import android.annotation.SuppressLint
import android.graphics.Bitmap
import android.view.ViewGroup
import android.webkit.CookieManager
import android.webkit.WebChromeClient
import android.webkit.WebResourceError
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.compose.foundation.background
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
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import com.tikfast.data.EngineRepository
import com.tikfast.ui.theme.TikBlack
import com.tikfast.ui.theme.TikMuted
import com.tikfast.ui.theme.TikRed
import com.tikfast.ui.theme.TikSurface
import com.tikfast.ui.theme.TikWhite
import kotlinx.coroutines.launch

private const val LOGIN_EMAIL_URL = "https://www.tiktok.com/login/phone-or-email/email"
private const val LOGIN_ALL_URL = "https://www.tiktok.com/login"
private const val FALLBACK_CHROME_UA =
    "Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Mobile Safari/537.36"

@SuppressLint("SetJavaScriptEnabled")
@Composable
fun WebViewLoginScreen(
    repository: EngineRepository,
    onDone: () -> Unit
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()

    var currentUrl by remember { mutableStateOf(LOGIN_EMAIL_URL) }
    var progress by remember { mutableIntStateOf(0) }
    var isLoading by remember { mutableStateOf(true) }
    var errorMessage by remember { mutableStateOf<String?>(null) }
    var showManualDialog by remember { mutableStateOf(false) }
    var manualCookiesText by remember { mutableStateOf("") }

    val webView = remember(context) {
        WebView(context).apply {
            layoutParams = ViewGroup.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT
            )
            setBackgroundColor(android.graphics.Color.parseColor("#121212"))

            settings.apply {
                javaScriptEnabled = true
                domStorageEnabled = true
                databaseEnabled = true
                useWideViewPort = true
                loadWithOverviewMode = true
                javaScriptCanOpenWindowsAutomatically = true
                setSupportMultipleWindows(false)
                mixedContentMode = WebSettings.MIXED_CONTENT_COMPATIBILITY_MODE
                cacheMode = WebSettings.LOAD_DEFAULT
                val rawUa = userAgentString.orEmpty()
                val cleanedUa = rawUa
                    .replace("; wv)", ")")
                    .replace(Regex("Version/\\d+\\.\\d+\\s+"), "")
                    .trim()
                userAgentString = if (cleanedUa.contains("Chrome/")) cleanedUa else FALLBACK_CHROME_UA
            }

            val webViewInstance = this
            CookieManager.getInstance().apply {
                setAcceptCookie(true)
                setAcceptThirdPartyCookies(webViewInstance, true)
            }

            webChromeClient = object : WebChromeClient() {
                override fun onProgressChanged(view: WebView?, newProgress: Int) {
                    progress = newProgress.coerceIn(0, 100)
                    if (newProgress >= 100) {
                        isLoading = false
                    }
                }
            }

            webViewClient = object : WebViewClient() {
                override fun shouldOverrideUrlLoading(
                    view: WebView?,
                    request: WebResourceRequest?
                ): Boolean {
                    val uri = request?.url ?: return false
                    val scheme = uri.scheme?.lowercase().orEmpty()
                    if (scheme == "http" || scheme == "https") {
                        return false
                    }
                    // Block TikTok deep-links (tiktok://, snssdk*://, intent://, market://)
                    // so the login page cannot kick out or blank the WebView.
                    return true
                }

                override fun onPageStarted(view: WebView?, url: String?, favicon: Bitmap?) {
                    isLoading = true
                    errorMessage = null
                    if (!url.isNullOrBlank()) {
                        currentUrl = url
                    }
                }

                override fun onPageFinished(view: WebView?, url: String?) {
                    isLoading = false
                    progress = 100
                    if (!url.isNullOrBlank()) {
                        currentUrl = url
                    }
                    CookieManager.getInstance().flush()
                }

                override fun onReceivedError(
                    view: WebView?,
                    request: WebResourceRequest?,
                    error: WebResourceError?
                ) {
                    if (request?.isForMainFrame == true) {
                        isLoading = false
                        val desc = error?.description?.toString().orEmpty().ifBlank { "Ошибка загрузки" }
                        errorMessage = "Код ${error?.errorCode}: $desc"
                    }
                }

                override fun onReceivedHttpError(
                    view: WebView?,
                    request: WebResourceRequest?,
                    errorResponse: WebResourceResponse?
                ) {
                    if (request?.isForMainFrame == true && (errorResponse?.statusCode ?: 200) >= 400) {
                        isLoading = false
                        errorMessage = "HTTP ${errorResponse?.statusCode}: ${errorResponse?.reasonPhrase ?: "ошибка сервера"}"
                    }
                }
            }

            loadUrl(LOGIN_EMAIL_URL)
        }
    }

    DisposableEffect(Unit) {
        onDispose {
            runCatching {
                webView.stopLoading()
                webView.destroy()
            }
        }
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(TikBlack)
            .statusBarsPadding()
            .navigationBarsPadding()
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 8.dp, vertical = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween
        ) {
            IconButton(onClick = onDone) {
                Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = "Назад", tint = TikWhite)
            }
            Column(modifier = Modifier.weight(1f).padding(horizontal = 4.dp)) {
                Text(
                    "Вход в аккаунт",
                    color = TikWhite,
                    fontWeight = FontWeight.Bold,
                    fontSize = 15.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
                Text(
                    currentUrl,
                    color = TikMuted,
                    fontSize = 11.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
            }
            IconButton(
                onClick = {
                    errorMessage = null
                    isLoading = true
                    webView.reload()
                }
            ) {
                Icon(Icons.Default.Refresh, contentDescription = "Обновить", tint = TikWhite)
            }
            Button(
                onClick = {
                    val merged = collectMergedCookies()
                    scope.launch {
                        repository.setSessionCookies(merged)
                        onDone()
                    }
                }
            ) {
                Text("Сохранить")
            }
        }

        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 8.dp, vertical = 4.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalAlignment = Alignment.CenterVertically
        ) {
            OutlinedButton(
                onClick = {
                    errorMessage = null
                    isLoading = true
                    webView.loadUrl(LOGIN_EMAIL_URL)
                },
                modifier = Modifier.weight(1f)
            ) {
                Text("Email / Логин", fontSize = 12.sp, maxLines = 1)
            }
            OutlinedButton(
                onClick = {
                    errorMessage = null
                    isLoading = true
                    webView.loadUrl(LOGIN_ALL_URL)
                },
                modifier = Modifier.weight(1f)
            ) {
                Text("Все способы", fontSize = 12.sp, maxLines = 1)
            }
            TextButton(onClick = { showManualDialog = true }) {
                Text("Cookies", fontSize = 12.sp, maxLines = 1)
            }
        }

        if (isLoading && progress < 100) {
            LinearProgressIndicator(
                progress = { (progress / 100f).coerceIn(0f, 1f) },
                modifier = Modifier.fillMaxWidth(),
                color = TikRed,
                trackColor = TikSurface
            )
        }

        errorMessage?.let { err ->
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .background(TikSurface)
                    .padding(horizontal = 12.dp, vertical = 10.dp)
            ) {
                Text(
                    "Не удалось открыть tiktok.com ($err)",
                    color = TikRed,
                    fontWeight = FontWeight.SemiBold,
                    fontSize = 13.sp
                )
                Spacer(modifier = Modifier.height(4.dp))
                Text(
                    "Если TikTok заблокирован в сети, включи VPN на телефоне и нажми «Повторить» или вставь cookies вручную.",
                    color = TikMuted,
                    fontSize = 12.sp
                )
                Spacer(modifier = Modifier.height(6.dp))
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Button(
                        onClick = {
                            errorMessage = null
                            isLoading = true
                            webView.reload()
                        }
                    ) {
                        Text("Повторить")
                    }
                    Spacer(modifier = Modifier.width(4.dp))
                    OutlinedButton(onClick = { showManualDialog = true }) {
                        Text("Cookies вручную")
                    }
                }
            }
        }

        Box(
            modifier = Modifier
                .fillMaxWidth()
                .weight(1f)
                .background(TikBlack)
        ) {
            AndroidView(
                factory = { webView },
                modifier = Modifier.fillMaxSize()
            )
        }
    }

    if (showManualDialog) {
        AlertDialog(
            onDismissRequest = { showManualDialog = false },
            containerColor = TikSurface,
            title = { Text("Вставить cookies вручную", color = TikWhite) },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text(
                        "Формат: sessionid=...; ttwid=...; msToken=...",
                        color = TikMuted,
                        fontSize = 12.sp
                    )
                    OutlinedTextField(
                        value = manualCookiesText,
                        onValueChange = { manualCookiesText = it },
                        placeholder = { Text("sessionid=...; ttwid=...") },
                        minLines = 3,
                        maxLines = 6,
                        modifier = Modifier.fillMaxWidth()
                    )
                }
            },
            confirmButton = {
                Button(
                    onClick = {
                        val cleaned = manualCookiesText.trim().ifBlank { null }
                        scope.launch {
                            repository.setSessionCookies(cleaned)
                            showManualDialog = false
                            onDone()
                        }
                    }
                ) {
                    Text("Сохранить")
                }
            },
            dismissButton = {
                TextButton(onClick = { showManualDialog = false }) {
                    Text("Отмена")
                }
            }
        )
    }
}

private fun collectMergedCookies(): String? {
    val cm = CookieManager.getInstance()
    cm.flush()
    val merged = linkedMapOf<String, String>()
    for (host in listOf("https://www.tiktok.com", "https://m.tiktok.com")) {
        val raw = cm.getCookie(host).orEmpty()
        raw.split(';').forEach { part ->
            val trimmed = part.trim()
            val eq = trimmed.indexOf('=')
            if (eq > 0) {
                val key = trimmed.substring(0, eq).trim()
                val value = trimmed.substring(eq + 1).trim()
                if (key.isNotEmpty() && value.isNotEmpty()) {
                    merged[key] = value
                }
            }
        }
    }
    if (merged.isEmpty()) return null
    return merged.entries.joinToString("; ") { "${it.key}=${it.value}" }
}
