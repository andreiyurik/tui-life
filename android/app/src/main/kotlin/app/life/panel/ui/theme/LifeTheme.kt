package app.life.panel.ui.theme

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.ReadOnlyComposable

private val LifeTypography = Typography(bodyMedium = Type.body, labelLarge = Type.link)

object LifeTheme {
    val palette: Palette
        @Composable @ReadOnlyComposable
        get() = LocalPalette.current
}

private fun Palette.scheme() = (if (isDark) darkColorScheme() else lightColorScheme()).copy(
    primary = accent,
    onPrimary = onAccent,
    primaryContainer = selection,
    onPrimaryContainer = bright,
    secondary = accent,
    onSecondary = onAccent,
    secondaryContainer = selection,
    onSecondaryContainer = bright,
    background = base,
    onBackground = text,
    surface = base,
    onSurface = text,
    surfaceVariant = raised,
    onSurfaceVariant = muted,
    surfaceContainerLowest = base,
    surfaceContainerLow = raised,
    surfaceContainer = raised,
    surfaceContainerHigh = raised,
    surfaceContainerHighest = raised,
    surfaceTint = raised,
    inverseSurface = if (isDark) text else bright,
    inverseOnSurface = base,
    inversePrimary = if (isDark) Day.accent else Night.accent,
    error = bad,
    onError = onAccent,
    outline = muted,
    outlineVariant = faint,
)

@Composable
fun LifeTheme(isDark: Boolean = isSystemInDarkTheme(), content: @Composable () -> Unit) {
    val palette = if (isDark) Night else Day
    CompositionLocalProvider(LocalPalette provides palette) {
        MaterialTheme(
            colorScheme = palette.scheme(),
            typography = LifeTypography,
            content = content,
        )
    }
}
