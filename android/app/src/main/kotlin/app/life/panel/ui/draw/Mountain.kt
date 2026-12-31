package app.life.panel.ui.draw

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathOperation
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.unit.dp
import app.life.core.MountainForm
import app.life.core.SlopeLine
import app.life.core.Spot
import app.life.panel.ui.theme.Palette
import app.life.panel.ui.theme.Shades
import app.life.panel.ui.theme.mix

private const val SHADED = 0.36f
private const val BETWEEN = 0.17f
private const val SNOW_REACHES = 0.27f
private const val SNOW_TEETH = 8
private val FarHills = listOf(0.24f, 0.78f, 0.36f, 0.92f, 0.2f, 0.7f, 0.42f, 0.86f, 0.3f)

class Mountain(
    private val form: MountainForm,
    private val middle: Float,
    private val half: Float,
    private val top: Float,
    private val base: Float,
) {
    private val height = base - top

    val summit: Float get() = at(form.summit)

    private fun at(x: Float) = middle + x * half

    fun rowOf(share: Float) = base - share * height

    private fun place(spot: Spot) = Offset(at(spot.x), rowOf(spot.height))

    fun leftAt(share: Float): Float = form.slopes.mapNotNull { it.leftAt(share) }.minOfOrNull(::at) ?: summit

    private fun pathOf(points: List<Offset>) = Path().apply {
        points.forEachIndexed { index, point ->
            if (index == 0) moveTo(point.x, point.y) else lineTo(point.x, point.y)
        }
        close()
    }

    private fun outlineOf(slope: SlopeLine) = pathOf(slope.outline.map(::place))

    private fun whole() = form.slopes.fold(Path()) { whole, slope ->
        Path().apply { op(whole, outlineOf(slope), PathOperation.Union) }
    }

    private fun shadowOf(slope: SlopeLine): Path {
        val ridge = slope.edge.first()
        val right = slope.outline.filter { it.x > ridge.x }
        return pathOf(slope.edge.map(::place) + right.reversed().map(::place))
    }

    private fun gulliesOf(slope: SlopeLine): List<Path> {
        val ridge = slope.edge.first()
        val left = ridge.x - slope.outline.first().x
        val right = slope.outline.last().x - ridge.x
        fun gully(vararg turns: Pair<Float, Float>) =
            pathOf(turns.map { (x, down) -> place(Spot(ridge.x + x, ridge.height * (1 - down))) })
        val across = -left * 0.34f
        return listOf(
            gully(0f to 0f, across to 0.52f, across + 0.07f to 0.66f, across - 0.1f to 1f, across + 0.16f to 1f, across + 0.17f to 0.7f),
            gully(0f to 0f, right * 0.42f to 0.6f, right * 0.34f to 0.74f, right * 0.52f to 1f, right * 0.3f to 1f, right * 0.2f to 0.66f),
        )
    }

    private fun DrawScope.paint(shades: Shades) {
        form.slopes.forEach { slope ->
            val outline = outlineOf(slope)
            val (lit, shaded) = gulliesOf(slope)
            clipPath(outline) {
                drawPath(outline, shades.lit)
                drawPath(lit, shades.between, alpha = 0.8f)
                drawPath(shadowOf(slope), shades.shaded)
                drawPath(shaded, mix(shades.lit, shades.shaded, 0.62f), alpha = 0.7f)
            }
        }
    }

    private fun DrawScope.paintSnow(shades: Shades) {
        val reach = top + height * SNOW_REACHES
        val teeth = List(SNOW_TEETH + 1) { tooth ->
            val x = -0.42f + 0.84f * tooth / SNOW_TEETH
            Offset(at(x), reach + height * if (tooth % 2 == 1) 0.055f else -0.025f)
        }
        val cap = pathOf(listOf(Offset(at(-0.5f), top - 1), Offset(at(0.5f), top - 1)) + teeth.reversed())
        val shade = pathOf(
            listOf(
                Offset(at(0.02f), top - 1),
                Offset(at(0.5f), top - 1),
                Offset(at(0.42f), reach),
                Offset(at(0.1f), reach + height * 0.045f),
                Offset(at(0.02f), reach - height * 0.03f),
                Offset(at(0.07f), top + height * 0.12f),
            ),
        )
        drawPath(cap, shades.lit)
        drawPath(shade, shades.shaded)
    }

    fun draw(scope: DrawScope, palette: Palette, hue: Color, share: Float, mist: Float = 0f) = with(scope) {
        val scene = palette.scene
        val whole = whole()
        paint(scene.rock)
        if (form.hasSnow) clipPath(whole) { paintSnow(scene.snow) }
        if (share > 0f) {
            val level = rowOf(share)
            clipRect(top = level) {
                paint(Shades(hue, mix(hue, scene.shadow, SHADED), mix(hue, scene.shadow, BETWEEN)))
            }
            clipPath(whole) { drawRect(scene.level, Offset(0f, level), Size(size.width, 1.5.dp.toPx())) }
        }
        if (mist > 0f) drawPath(whole, palette.base, alpha = mist)
    }
}

private fun SlopeLine.leftAt(share: Float): Float? {
    val before = outline.zipWithNext().firstOrNull { (low, high) -> low.height <= share && high.height >= share }
    val (low, high) = before ?: return null
    if (high.height == low.height) return low.x
    return low.x + (high.x - low.x) * (share - low.height) / (high.height - low.height)
}

fun DrawScope.drawSky(
    palette: Palette,
    base: Float,
    hills: Float,
    far: Color = palette.scene.far,
    light: DrawScope.() -> Unit = {},
) {
    drawRect(Brush.verticalGradient(listOf(palette.base, palette.scene.sky), endY = base))
    light()
    val step = size.width / (FarHills.size - 1)
    val path = Path().apply {
        moveTo(0f, base)
        FarHills.forEachIndexed { index, height -> lineTo(index * step, base - hills * height) }
        lineTo(size.width, base)
        close()
    }
    drawPath(path, far)
}

fun DrawScope.drawLamp(middle: Float, foot: Float, isLit: Boolean, scale: Float, palette: Palette) {
    val unit = scale.dp.toPx()
    val scene = palette.scene
    if (isLit) drawCircle(scene.flame, 8 * unit, Offset(middle, foot - 13 * unit), alpha = 0.28f)
    drawRect(scene.post, Offset(middle - unit, foot - 10 * unit), Size(2 * unit, 10 * unit))
    drawRect(
        if (isLit) scene.flame else scene.lamp,
        Offset(middle - 3 * unit, foot - 16 * unit),
        Size(6 * unit, 7 * unit),
    )
}
