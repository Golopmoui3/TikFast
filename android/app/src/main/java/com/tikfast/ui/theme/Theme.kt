package com.tikfast.ui.theme

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color

val TikBlack = Color(0xFF000000)
val TikSurface = Color(0xFF121212)
val TikSurfaceElevated = Color(0xFF1E1E1E)
val TikRed = Color(0xFFFE2C55)
val TikCyan = Color(0xFF25F4EE)
val TikWhite = Color(0xFFFFFFFF)
val TikMuted = Color(0xFFB0B0B0)

private val TikFastColorScheme = darkColorScheme(
    primary = TikRed,
    secondary = TikCyan,
    background = TikBlack,
    surface = TikSurface,
    surfaceVariant = TikSurfaceElevated,
    onPrimary = TikWhite,
    onSecondary = TikBlack,
    onBackground = TikWhite,
    onSurface = TikWhite,
    onSurfaceVariant = TikMuted
)

@Composable
fun TikFastTheme(content: @Composable () -> Unit) {
    MaterialTheme(
        colorScheme = TikFastColorScheme,
        content = content
    )
}
