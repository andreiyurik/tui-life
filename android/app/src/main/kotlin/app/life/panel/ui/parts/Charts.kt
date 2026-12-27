package app.life.panel.ui.parts

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import app.life.core.Point
import app.life.panel.ui.theme.LifeTheme

private const val ROOM_ABOVE = 0.08

@Composable
fun Bar(share: Double, color: Color, modifier: Modifier = Modifier, expected: Double? = null) {
    val palette = LifeTheme.palette
    Canvas(modifier.fillMaxWidth().height(8.dp)) {
        val corner = CornerRadius(3.dp.toPx())
        drawRoundRect(palette.faint, cornerRadius = corner)
        val filled = size.width * share.coerceIn(0.0, 1.0).toFloat()
        drawRoundRect(color, size = Size(filled, size.height), cornerRadius = corner)
        if (expected != null) {
            val x = size.width * expected.coerceIn(0.0, 1.0).toFloat()
            drawLine(palette.bright, Offset(x, -2.dp.toPx()), Offset(x, size.height + 2.dp.toPx()), 2.dp.toPx())
        }
    }
}

@Composable
fun LineChart(
    points: List<Point>,
    color: Color,
    description: String,
    modifier: Modifier = Modifier,
    height: Dp = 120.dp,
    target: Double? = null,
) {
    val guide = LifeTheme.palette.muted
    val hasTarget = target != null
    Canvas(modifier.fillMaxWidth().height(height).semantics { contentDescription = description }) {
        if (points.size < 2) return@Canvas
        val values = points.map { it.value } + listOfNotNull(target)
        val room = ((values.max() - values.min()).takeIf { it > 0 } ?: 1.0) * ROOM_ABOVE
        val low = values.min() - room
        val high = values.max() + room
        val firstDay = points.first().day.toEpochDay()
        val days = (points.last().day.toEpochDay() - firstDay).coerceAtLeast(1)
        val edge = 3.dp.toPx()
        fun y(value: Double) = (size.height * (1 - (value - low) / (high - low))).toFloat()
        fun x(point: Point) =
            edge + (size.width - 2 * edge) * (point.day.toEpochDay() - firstDay).toFloat() / days
        if (hasTarget) drawGuide(y(target), guide)
        val line = Path().apply {
            points.forEachIndexed { index, point ->
                if (index == 0) moveTo(x(point), y(point.value)) else lineTo(x(point), y(point.value))
            }
        }
        val filled = Path().apply {
            addPath(line)
            lineTo(x(points.last()), size.height)
            lineTo(x(points.first()), size.height)
            close()
        }
        drawPath(filled, Brush.verticalGradient(listOf(color.copy(alpha = 0.28f), color.copy(alpha = 0f))))
        drawPath(line, color, style = Stroke(2.dp.toPx(), cap = StrokeCap.Round, join = StrokeJoin.Round))
        drawCircle(color, 3.dp.toPx(), Offset(x(points.last()), y(points.last().value)))
    }
}

private fun DrawScope.drawGuide(y: Float, color: Color) {
    val dashes = PathEffect.dashPathEffect(floatArrayOf(5.dp.toPx(), 4.dp.toPx()))
    drawLine(color, Offset(0f, y), Offset(size.width, y), 1.dp.toPx(), pathEffect = dashes)
}
