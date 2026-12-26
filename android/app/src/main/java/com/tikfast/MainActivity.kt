package com.tikfast

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import com.tikfast.model.ModSettings
import com.tikfast.ui.FeedScreen
import com.tikfast.ui.ModSettingsSheet
import com.tikfast.ui.ProfileScreen
import com.tikfast.ui.SearchScreen
import com.tikfast.ui.WebViewLoginScreen
import com.tikfast.ui.theme.TikFastTheme
import kotlinx.coroutines.launch

private sealed interface ScreenRoute {
    data object Feed : ScreenRoute
    data object Search : ScreenRoute
    data class Profile(val uniqueId: String) : ScreenRoute
    data object WebViewLogin : ScreenRoute
}

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)

        val container = (application as TikFastApp).container

        setContent {
            TikFastTheme {
                val scope = rememberCoroutineScope()
                var route by remember { mutableStateOf<ScreenRoute>(ScreenRoute.Feed) }
                var settings by remember { mutableStateOf(ModSettings()) }
                var showModSheet by remember { mutableStateOf(false) }

                LaunchedEffect(Unit) {
                    settings = container.engineRepository.getSettings()
                }

                when (val current = route) {
                    ScreenRoute.Feed -> FeedScreen(
                        repository = container.engineRepository,
                        playerPool = container.playerPool,
                        settings = settings,
                        onOpenSearch = { route = ScreenRoute.Search },
                        onOpenProfile = { uid -> route = ScreenRoute.Profile(uid) },
                        onOpenModSettings = { showModSheet = true }
                    )
                    ScreenRoute.Search -> SearchScreen(
                        repository = container.engineRepository,
                        onBack = { route = ScreenRoute.Feed },
                        onOpenProfile = { uid -> route = ScreenRoute.Profile(uid) }
                    )
                    is ScreenRoute.Profile -> ProfileScreen(
                        uniqueId = current.uniqueId,
                        repository = container.engineRepository,
                        onBack = { route = ScreenRoute.Feed },
                        onOpenModSettings = { showModSheet = true }
                    )
                    ScreenRoute.WebViewLogin -> WebViewLoginScreen(
                        repository = container.engineRepository,
                        onDone = { route = ScreenRoute.Feed }
                    )
                }

                if (showModSheet) {
                    ModSettingsSheet(
                        settings = settings,
                        repository = container.engineRepository,
                        onSave = { updated ->
                            settings = updated
                            scope.launch { container.engineRepository.updateSettings(updated) }
                        },
                        onOpenLogin = {
                            showModSheet = false
                            route = ScreenRoute.WebViewLogin
                        },
                        onDismiss = { showModSheet = false }
                    )
                }
            }
        }
    }

    override fun onDestroy() {
        super.onDestroy()
        if (isFinishing) {
            (application as TikFastApp).container.playerPool.releaseAll()
        }
    }
}
