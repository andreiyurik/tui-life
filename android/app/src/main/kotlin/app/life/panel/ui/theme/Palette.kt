package app.life.panel.ui.theme

import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance

private const val READABLE_STEPS = 20
private const val TEXT_CONTRAST = 7f
private const val BRIGHT_CONTRAST = 9f
private const val LABEL_CONTRAST = 4.6f

data class Palette(
    val base: Color,
    val raised: Color,
    val selection: Color,
    val text: Color,
    val bright: Color,
    val muted: Color,
    val faint: Color,
    val accent: Color,
    val good: Color,
    val warn: Color,
    val cool: Color,
    val isDark: Boolean,
)

fun Color.contrast(other: Color): Float {
    val (lighter, darker) = listOf(luminance(), other.luminance()).sortedDescending()
    return (lighter + 0.05f) / (darker + 0.05f)
}

private fun mix(from: Color, to: Color, amount: Float) = Color(
    red = from.red + (to.red - from.red) * amount,
    green = from.green + (to.green - from.green) * amount,
    blue = from.blue + (to.blue - from.blue) * amount,
)

private fun Color.readableOn(grounds: List<Color>, toward: Color, ratio: Float): Color =
    (0..READABLE_STEPS)
        .map { step -> mix(this, toward, step / READABLE_STEPS.toFloat()) }
        .firstOrNull { color -> grounds.all { color.contrast(it) >= ratio } }
        ?: toward

private fun palette(
    base: Color,
    raised: (Color) -> Color,
    text: Color,
    bright: Color,
    muted: Color,
    accent: Color,
    good: Color,
    warn: Color,
    cool: Color,
    isDark: Boolean,
): Palette {
    val end = if (isDark) Color.White else Color.Black
    val readableText = text.readableOn(listOf(base), end, TEXT_CONTRAST)
    val card = raised(readableText)
    val grounds = listOf(base, card)
    fun label(color: Color) = color.readableOn(grounds, readableText, LABEL_CONTRAST)
    val readableAccent = label(accent)
    return Palette(
        base = base,
        raised = card,
        selection = mix(card, readableAccent, if (isDark) 0.2f else 0.14f),
        text = readableText.readableOn(grounds, end, TEXT_CONTRAST),
        bright = bright.readableOn(grounds, end, BRIGHT_CONTRAST),
        muted = label(muted),
        faint = mix(base, readableText, 0.24f),
        accent = readableAccent,
        good = label(good),
        warn = label(warn),
        cool = label(cool),
        isDark = isDark,
    )
}

val Night = palette(
    base = Color(0xFF1A1B26),
    raised = { text -> mix(Color(0xFF1A1B26), text, 0.055f) },
    text = Color(0xFFC0CAF5),
    bright = Color(0xFFE6EAFF),
    muted = Color(0xFF7A83AB),
    accent = Color(0xFF7AA2F7),
    good = Color(0xFF9ECE6A),
    warn = Color(0xFFE0AF68),
    cool = Color(0xFF7DCFFF),
    isDark = true,
)

val Day = palette(
    base = Color(0xFFECEEF5),
    raised = { Color(0xFFFBFCFF) },
    text = Color(0xFF3B4261),
    bright = Color(0xFF1F2335),
    muted = Color(0xFF68709A),
    accent = Color(0xFF2E5FD0),
    good = Color(0xFF4C7A1F),
    warn = Color(0xFF9A5A00),
    cool = Color(0xFF00739C),
    isDark = false,
)

val LocalPalette = staticCompositionLocalOf { Night }
