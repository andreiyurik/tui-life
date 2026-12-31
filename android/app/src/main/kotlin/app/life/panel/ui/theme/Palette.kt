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
    val bad: Color,
    val line: Color,
    val onAccent: Color,
    val goldText: Color,
    val terminal: Color,
    val hues: List<Color>,
    val light: LightColors,
    val scene: SceneColors,
    val figure: FigureColors,
    val isDark: Boolean,
) {
    fun hue(number: Int): Color = hues[number.mod(hues.size)]
}

data class LightColors(
    val ground: Color,
    val night: Color,
    val blue: Color,
    val ember: Color,
    val gold: Color,
    val day: Color,
    val sun: Color,
    val moon: Color,
    val pastShare: Float,
)

data class Shades(val lit: Color, val shaded: Color, val between: Color)

data class SceneColors(
    val sky: Color,
    val far: Color,
    val rock: Shades,
    val snow: Shades,
    val level: Color,
    val mist: Color,
    val shadow: Color,
    val head: Color,
    val pack: Color,
    val jacket: Color,
    val trousers: Color,
    val tent: Color,
    val flame: Color,
    val lamp: Color,
    val post: Color,
    val shelf: Color,
)

data class FigureColors(val skin: Color, val shirt: Color, val hair: Color, val trousers: Color)

fun Color.contrast(other: Color): Float {
    val (lighter, darker) = listOf(luminance(), other.luminance()).sortedDescending()
    return (lighter + 0.05f) / (darker + 0.05f)
}

fun mix(from: Color, to: Color, amount: Float) = Color(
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
    bad: Color,
    gold: Color,
    ember: Color,
    sun: Color,
    hues: List<Color>,
    scene: SceneColors,
    figure: FigureColors,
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
        bad = label(bad),
        line = mix(base, readableText, if (isDark) 0.13f else 0.14f),
        onAccent = if (isDark) base else card,
        goldText = label(gold),
        terminal = if (isDark) mix(base, Color.Black, 0.3f) else bright,
        hues = hues,
        light = LightColors(
            ground = mix(base, readableText, 0.13f),
            night = if (isDark) mix(base, readableAccent, 0.3f) else mix(base, mix(readableText, readableAccent, 0.3f), 0.62f),
            blue = accent,
            ember = ember,
            gold = gold,
            day = if (isDark) mix(base, readableText, 0.5f) else mix(base, readableAccent, 0.24f),
            sun = sun,
            moon = if (isDark) bright else muted,
            pastShare = if (isDark) 0.28f else 0.34f,
        ),
        scene = scene,
        figure = figure,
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
    bad = Color(0xFFF7768E),
    gold = Color(0xFFF1C460),
    ember = Color(0xFFF2A65A),
    sun = Color(0xFFFFF6DC),
    hues = listOf(0xFF7DCFFF, 0xFFFF9E64, 0xFFBB9AF7, 0xFFE0AF68, 0xFFF5A9D0, 0xFF73DACA).map(::Color),
    scene = SceneColors(
        sky = Color(0xFF252A3D),
        far = Color(0xFF262A3B),
        rock = Shades(Color(0xFF4A4E64), Color(0xFF343749), Color(0xFF3F4357)),
        snow = Shades(Color(0xFFC9CDE1), Color(0xFF8F94AB), Color(0xFFC9CDE1)),
        level = Color(0x99FFFFFF),
        mist = Color(0x803A4058),
        shadow = Color(0xFF1A1B26),
        head = Color(0xFFF2F4FF),
        pack = Color(0xFF8F2F3C),
        jacket = Color(0xFFE0384C),
        trousers = Color(0xFFC9CFE8),
        tent = Color(0xFFF2F4FF),
        flame = Color(0xFFFFC777),
        lamp = Color(0xFF7F86A6),
        post = Color(0xFF15161F),
        shelf = Color(0xFF4B4358),
    ),
    figure = FigureColors(Color(0xFF97A0CF), Color(0xFF5D7FC4), Color(0xFF5D617C), Color(0xFF4D5474)),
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
    bad = Color(0xFFC01F45),
    gold = Color(0xFFF2AB12),
    ember = Color(0xFFEE7915),
    sun = Color(0xFFF0730F),
    hues = listOf(0xFF2E7DE9, 0xFFCF5F27, 0xFFAB66A4, 0xFFB07A2C, 0xFF8839EF, 0xFF179299).map(::Color),
    scene = SceneColors(
        sky = Color(0xFFD5E0F3),
        far = Color(0xFFDBE1EE),
        rock = Shades(Color(0xFFD3D6E1), Color(0xFFB4B7C7), Color(0xFFC5C8D5)),
        snow = Shades(Color(0xFFFFFFFF), Color(0xFFDCDFE9), Color(0xFFFFFFFF)),
        level = Color(0x731F2335),
        mist = Color(0xCCFFFFFF),
        shadow = Color(0xFF2B2440),
        head = Color(0xFF1F2335),
        pack = Color(0xFF8F2F3C),
        jacket = Color(0xFFE0384C),
        trousers = Color(0xFF3B4261),
        tent = Color(0xFF2B3050),
        flame = Color(0xFFE09A2C),
        lamp = Color(0xFF8D92AB),
        post = Color(0xFF3B4261),
        shelf = Color(0xFFB9A58D),
    ),
    figure = FigureColors(Color(0xFFC2C8E2), Color(0xFF7F9FE0), Color(0xFF6D7390), Color(0xFF9AA1BF)),
    isDark = false,
)

val LocalPalette = staticCompositionLocalOf { Night }
