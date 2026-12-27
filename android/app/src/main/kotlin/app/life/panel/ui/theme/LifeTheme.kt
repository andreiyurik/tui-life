package app.life.panel.ui.theme

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.ui.text.ExperimentalTextApi
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontVariation
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.life.panel.R

@OptIn(ExperimentalTextApi::class)
private fun mono(weight: FontWeight) = Font(
    R.font.jetbrains_mono,
    weight = weight,
    variationSettings = FontVariation.Settings(FontVariation.weight(weight.weight)),
)

private val Mono = FontFamily(mono(FontWeight.Normal), mono(FontWeight.Medium), mono(FontWeight.Bold))

private fun style(size: Int, line: Int, weight: FontWeight = FontWeight.Normal) =
    TextStyle(fontFamily = Mono, fontSize = size.sp, lineHeight = line.sp, fontWeight = weight)

private val LifeTypography = Typography(
    displayLarge = style(40, 48, FontWeight.Bold),
    displayMedium = style(36, 44, FontWeight.Bold),
    displaySmall = style(32, 40, FontWeight.Bold),
    headlineLarge = style(28, 36, FontWeight.Bold),
    headlineMedium = style(24, 32, FontWeight.Bold),
    headlineSmall = style(20, 28, FontWeight.Bold),
    titleLarge = style(20, 28, FontWeight.Bold),
    titleMedium = style(15, 22, FontWeight.Bold),
    titleSmall = style(13, 18, FontWeight.Bold),
    bodyLarge = style(15, 22),
    bodyMedium = style(14, 20),
    bodySmall = style(12, 17),
    labelLarge = style(14, 20, FontWeight.Medium),
    labelMedium = style(11, 15, FontWeight.Medium),
    labelSmall = style(11, 15),
)

private val LifeShapes = Shapes(
    extraSmall = RoundedCornerShape(4.dp),
    small = RoundedCornerShape(6.dp),
    medium = RoundedCornerShape(8.dp),
    large = RoundedCornerShape(10.dp),
    extraLarge = RoundedCornerShape(14.dp),
)

object LifeTheme {
    val palette: Palette
        @Composable @ReadOnlyComposable
        get() = LocalPalette.current

    val type: Typography
        @Composable @ReadOnlyComposable
        get() = MaterialTheme.typography
}

private fun Palette.scheme() = (if (isDark) darkColorScheme() else lightColorScheme()).copy(
    primary = accent,
    onPrimary = if (isDark) base else raised,
    primaryContainer = selection,
    onPrimaryContainer = bright,
    secondary = accent,
    onSecondary = if (isDark) base else raised,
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
    error = warn,
    onError = if (isDark) base else raised,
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
            shapes = LifeShapes,
            content = content,
        )
    }
}
