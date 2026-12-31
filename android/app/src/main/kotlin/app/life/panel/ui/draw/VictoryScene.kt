package app.life.panel.ui.draw

import androidx.compose.foundation.Canvas
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.unit.dp
import app.life.core.Peak
import app.life.panel.ui.theme.LifeTheme
import app.life.panel.ui.theme.Palette
import app.life.panel.ui.theme.mix
import kotlin.math.abs
import kotlin.math.floor
import kotlin.math.min
import kotlin.math.round
import kotlin.math.sin

const val VICTORY_LASTS = 6.6f
const val VICTORY_IS_TOLD = 5.3f
private const val WALK = 1.6f
private const val FLAG = 1.9f
private const val DAWN = 2.1f
private const val DAWN_LASTS = 2.4f
private const val SUN = 2.5f
private const val SUN_RISES = 1.9f
private const val FROM_SHARE = 0.62f
private const val STEPS_UP = 11
private const val STANDS_AT = 0.97f
private const val STRIPS = 72
private const val DEEP = 7
private val CurtainLight = listOf(0f, 0.05f, 0.14f, 0.27f, 0.42f, 0.5f, 0.3f, 0f)

private fun part(time: Float, begins: Float, lasts: Float) = ((time - begins) / lasts).coerceIn(0f, 1f)

private fun beat(time: Float, begins: Float, speed: Float) =
    if (time < VICTORY_IS_TOLD) ((time - begins).coerceAtLeast(0f) * speed).toInt() % 2 else 0

@Composable
fun VictoryScene(peak: Peak, hasNorthernLights: Boolean, time: () -> Float, modifier: Modifier = Modifier) {
    val palette = LifeTheme.palette
    Canvas(modifier) { drawVictory(peak, hasNorthernLights, time(), palette) }
}

private fun DrawScope.drawVictory(peak: Peak, hasNorthernLights: Boolean, time: Float, palette: Palette) {
    val hue = palette.hue(peak.hue)
    val dawn = part(time, DAWN, DAWN_LASTS)
    val pixel = min(2.dp.toPx(), size.height / 150)
    val top = size.height * 0.6f
    val mountain = Mountain(
        Pictures.mountain(peak.shape),
        size.width / 2,
        min(196.dp.toPx(), size.width * 0.475f),
        top,
        size.height,
    )
    val sign = SignPlace(peak.sign, mountain.summit, size.height * 0.13f, pixel * 2)
    val walked = floor(part(time, 0f, WALK) * STEPS_UP) / STEPS_UP
    val share = FROM_SHARE + (1 - FROM_SHARE) * walked

    drawSky(palette, size.height, size.height * 0.3f, mix(palette.scene.far, palette.warn, 0.3f * dawn)) {
        drawDawn(palette, dawn)
        if (hasNorthernLights) drawNorthernLights(listOf(palette.good, palette.hue(2)), dawn)
        drawSun(palette, part(time, SUN, SUN_RISES))
    }
    drawFireworks(peak.sign, listOf(hue, palette.warn, palette.accent), time, size.height * 0.8f, sign)
    mountain.draw(this, palette, hue, share)
    drawFlag(mountain.summit + 3 * pixel, top + pixel, pixel, time, palette)
    val stands = min(share, STANDS_AT)
    val isWalking = time < WALK
    drawFigure(
        if (isWalking) Pictures.climbers[(time * 6.9f).toInt() % 2] else Pictures.cheers[beat(time, WALK, 3.3f)],
        mountain.leftAt(stands) - 6 * pixel,
        mountain.rowOf(stands) + pixel,
        pixel,
        palette,
    )
    if (time >= SIGN_RISES + SIGN_GATHERS) {
        drawSign(peak.sign, hue, mountain.summit, sign.bottom, sign.pixel)
    }
}

private fun DrawScope.drawDawn(palette: Palette, dawn: Float) {
    if (dawn == 0f) return
    val deep = if (palette.isDark) 0.5f else 0.35f
    val colors = listOf(palette.cool to 0.4f, mix(palette.cool, palette.warn, 0.5f) to 0.8f, palette.warn to 1f)
    val light = colors.map { (color, share) -> mix(palette.base, color, deep * share) }
    drawRect(Brush.verticalGradient(light, endY = size.height * 0.85f), alpha = dawn)
}

private fun DrawScope.drawSun(palette: Palette, risen: Float) {
    if (risen == 0f) return
    val middle = Offset(size.width * 0.78f, size.height * (0.93f - 0.33f * risen))
    val sun = mix(palette.warn, Color.White, if (palette.isDark) 0.35f else 0.6f)
    drawCircle(sun, 38.dp.toPx(), middle, alpha = 0.2f)
    drawCircle(sun, 22.dp.toPx(), middle)
}

private fun DrawScope.drawNorthernLights(colors: List<Color>, dawn: Float) {
    fun edge(strip: Int) = round(size.width * strip / STRIPS)
    colors.forEachIndexed { index, color ->
        repeat(STRIPS) { strip ->
            val turn = strip * 0.085f
            val middle = 0.24f + index * 0.12f + 0.06f * sin(turn + index * 2) + 0.03f * sin(turn * 2.7f + 1)
            val tall = 0.24f * (1 - 0.3f * (1 + sin(strip * 0.55f + index * 1.7f)) / 2)
            val (from, to) = (middle - tall) * size.height to middle * size.height
            val light = CurtainLight.map { color.copy(alpha = it) }
            drawRect(
                Brush.verticalGradient(light, from, to),
                Offset(edge(strip), from),
                Size(edge(strip + 1) - edge(strip), to - from),
                alpha = dawn,
            )
        }
    }
}

private fun DrawScope.drawFlag(left: Float, foot: Float, pixel: Float, time: Float, palette: Palette) {
    val tall = floor(part(time, WALK, FLAG - WALK) * 20)
    if (tall == 0f) return
    fun square(x: Float, y: Float, color: Color) =
        drawRect(color, Offset(left + x * pixel, foot - y * pixel), Size(pixel + 0.5f, pixel + 0.5f))
    drawRect(palette.bright, Offset(left, foot - tall * pixel), Size(1.6f * pixel, tall * pixel))
    val wide = (part(time, FLAG, 0.25f) * 14).toInt()
    val wave = beat(time, FLAG, 5f)
    repeat(DEEP) { down ->
        val fromMiddle = abs(down - (DEEP - 1) / 2f)
        val notch = if (wide > DEEP) (DEEP / 2f - fromMiddle * 1.1f).toInt() else 0
        repeat(wide - notch) { across ->
            val bent = if ((across / 4 + wave) % 2 == 1) 1f else 0f
            square(1.6f + across, tall - down - bent, palette.warn)
        }
    }
}
