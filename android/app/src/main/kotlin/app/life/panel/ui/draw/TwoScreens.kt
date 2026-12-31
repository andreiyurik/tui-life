package app.life.panel.ui.draw

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Fill
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.unit.dp
import app.life.panel.ui.theme.LifeTheme
import app.life.panel.ui.theme.Palette
import app.life.panel.ui.theme.Space

enum class Tie { NotYet, Joined, Away }

private const val WIDTH = 372f
private const val MIDDLE = 60f
private const val MARK_AT = 219f
private const val PURPLE = 2
private val Laptop = Rect(Offset(17f, 16f), Size(124f, 80f))
private val Phone = Rect(Offset(301f, 10f), Size(54f, 96f))
private val LaptopPeaks = listOf(37f to 78f, 61f to 44f, 75f to 62f, 85f to 50f, 111f to 78f)
private val PhonePeaks = listOf(310f to 84f, 324f to 56f, 332f to 70f, 338f to 62f, 347f to 84f)
private val Tick = listOf(MARK_AT - 7 to MIDDLE + 0.5f, MARK_AT - 2 to MIDDLE + 5.5f, MARK_AT + 7 to MIDDLE - 4.5f)

private fun Palette.colorOf(tie: Tie) = when (tie) {
    Tie.NotYet -> muted
    Tie.Joined -> good
    Tie.Away -> warn
}

private fun lineThrough(points: List<Pair<Float, Float>>) = Path().apply {
    points.forEachIndexed { index, (x, y) -> if (index == 0) moveTo(x, y) else lineTo(x, y) }
}

private fun DrawScope.screen(place: Rect, corner: Float, palette: Palette) {
    val round = CornerRadius(corner)
    drawRoundRect(palette.raised, place.topLeft, place.size, round, Fill)
    drawRoundRect(palette.text, place.topLeft, place.size, round, Stroke(2.5f))
}

private fun DrawScope.rod(color: Color, from: Offset, to: Offset, width: Float, effect: PathEffect? = null) =
    drawLine(color, from, to, width, StrokeCap.Round, effect)

@Composable
fun TwoScreens(tie: Tie, modifier: Modifier = Modifier) {
    val palette = LifeTheme.palette
    Canvas(modifier.fillMaxWidth().padding(vertical = Space.side).height(120.dp)) {
        val unit = (size.width / WIDTH).coerceAtMost(size.height / (2 * MIDDLE))
        scale(unit, Offset(size.width / 2, 0f)) {
            drawContext.transform.translate((size.width - WIDTH) / 2, 0f)
            screen(Laptop, 7f, palette)
            rod(palette.text, Offset(3f, 104f), Offset(155f, 104f), 5f)
            screen(Phone, 9f, palette)
            listOf(LaptopPeaks, PhonePeaks).forEach { drawPath(lineThrough(it), palette.hue(PURPLE)) }
            val color = palette.colorOf(tie)
            val dots = PathEffect.dashPathEffect(floatArrayOf(2f, 8f)).takeIf { tie != Tie.Joined }
            rod(color, Offset(159f, MIDDLE), Offset(285f, MIDDLE), 3f, dots)
            if (tie != Tie.NotYet) drawCircle(color, 16f, Offset(MARK_AT, MIDDLE))
            if (tie == Tie.Joined) {
                drawPath(
                    lineThrough(Tick),
                    palette.onAccent,
                    style = Stroke(3f, cap = StrokeCap.Round, join = StrokeJoin.Round),
                )
            }
            if (tie == Tie.Away) {
                listOf(-5f, 5f).forEach { aside ->
                    val x = MARK_AT + aside
                    rod(palette.onAccent, Offset(x, MIDDLE - 6), Offset(x, MIDDLE + 6), 4f)
                }
            }
        }
    }
}
