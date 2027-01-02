package app.life.panel.ui.theme

import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.text.ExperimentalTextApi
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontVariation
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import app.life.panel.R

@OptIn(ExperimentalTextApi::class)
private fun font(file: Int, weight: FontWeight) =
    Font(file, weight = weight, variationSettings = FontVariation.Settings(FontVariation.weight(weight.weight)))

private val Weights = listOf(FontWeight.Normal, FontWeight.Medium, FontWeight.SemiBold, FontWeight.Bold)
private val Inter = FontFamily(Weights.map { font(R.font.inter, it) })
private val Mono = FontFamily(Weights.map { font(R.font.jetbrains_mono, it) })

private fun words(size: Double, line: Double, weight: FontWeight = FontWeight.Normal) =
    TextStyle(fontFamily = Inter, fontSize = size.sp, lineHeight = line.sp, fontWeight = weight)

private fun title(size: Double, line: Double) =
    words(size, line, FontWeight.Bold).copy(letterSpacing = (-0.015).em)

private fun number(size: Double, line: Double, weight: FontWeight = FontWeight.Bold) =
    TextStyle(fontFamily = Mono, fontSize = size.sp, lineHeight = line.sp, fontWeight = weight)

object Type {
    val large = title(26.0, 32.0)
    val title = title(22.0, 28.0)
    val question = title(21.0, 27.0)
    val head = words(17.0, 24.0, FontWeight.SemiBold)
    val body = words(16.0, 23.0)
    val strong = words(16.0, 23.0, FontWeight.Medium)
    val button = words(16.0, 22.0, FontWeight.SemiBold)
    val link = words(15.0, 21.0, FontWeight.SemiBold)
    val note = words(14.0, 20.0)
    val name = words(14.0, 20.0, FontWeight.Medium)
    val quote = note.copy(fontStyle = FontStyle.Italic)
    val tab = words(12.0, 16.0, FontWeight.Medium)
    val figure = number(42.0, 52.0)
    val total = number(38.0, 48.0)
    val tile = number(22.0, 30.0)
    val command = number(17.0, 25.0)
    val sum = number(15.5, 23.0)
    val amount = number(13.5, 19.0, FontWeight.Normal)
    val mark = number(12.0, 16.0, FontWeight.Normal)
}

@Composable
fun TextNoLargerThan(scale: Float, content: @Composable () -> Unit) {
    val density = LocalDensity.current
    CompositionLocalProvider(
        LocalDensity provides Density(density.density, density.fontScale.coerceAtMost(scale)),
        content = content,
    )
}

private const val LARGE_FROM = 1.2f

@Composable
@ReadOnlyComposable
fun isWindowLow(): Boolean =
    with(LocalDensity.current) { LocalWindowInfo.current.containerSize.height.toDp() } < Space.lowWindow

@Composable
@ReadOnlyComposable
fun isTextLarge(): Boolean = LocalDensity.current.fontScale > LARGE_FROM
