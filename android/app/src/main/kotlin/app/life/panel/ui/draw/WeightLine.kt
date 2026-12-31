package app.life.panel.ui.draw

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.unit.dp
import app.life.core.MeasureLine
import app.life.panel.ui.parts.shortDay
import app.life.panel.ui.theme.LifeTheme
import app.life.panel.ui.theme.Type
import java.time.temporal.ChronoUnit

private const val SHARE_FOR_THE_PAST = 0.74f
private const val DAYS_SHOWN = 90L

@Composable
fun WeightLine(measure: MeasureLine, modifier: Modifier = Modifier) {
    val palette = LifeTheme.palette
    val measurer = rememberTextMeasurer()
    val first = measure.day.minusDays(DAYS_SHOWN)
    val points = measure.points.filter { !it.day.isBefore(first) }
    val target = measure.targetValue
    val told = listOfNotNull(measure.title, measure.value, measure.target?.let { "target $it" }).joinToString(", ")
    Canvas(modifier.fillMaxWidth().height(120.dp).semantics { contentDescription = told }) {
        val markHeight = measurer.measure("0", Type.mark).size.height
        val underTheLine = 6.dp.toPx()
        val bottom = size.height - markHeight - underTheLine
        val top = 8.dp.toPx()
        val values = points.map { it.value } + listOfNotNull(target)
        val (least, most) = values.min() to values.max()
        fun row(value: Double) =
            if (most == least) (top + bottom) / 2 else (top + (bottom - top) * (most - value) / (most - least)).toFloat()
        val edge = 6.dp.toPx()
        val past = if (target == null) size.width - 2 * edge else size.width * SHARE_FOR_THE_PAST
        val days = ChronoUnit.DAYS.between(points.first().day, measure.day).coerceAtLeast(1)
        fun place(index: Int): Offset {
            val since = ChronoUnit.DAYS.between(points.first().day, points[index].day).toFloat()
            return Offset(if (points.size == 1) past else edge + (past - edge) * since / days, row(points[index].value))
        }
        val path = Path().apply {
            points.indices.map(::place).forEachIndexed { index, at ->
                if (index == 0) moveTo(at.x, at.y) else lineTo(at.x, at.y)
            }
        }
        val last = place(points.lastIndex)
        val color = if (measure.isMovingWell == false) palette.warn else palette.good
        if (target != null) {
            val goal = Offset(size.width - 14.dp.toPx(), row(target))
            fun dashes(on: Float, off: Float) = PathEffect.dashPathEffect(floatArrayOf(on.dp.toPx(), off.dp.toPx()))
            drawLine(palette.muted, Offset(0f, goal.y), Offset(size.width, goal.y), 1.5.dp.toPx(), pathEffect = dashes(3f, 4f))
            drawLine(color, last, goal, 2.dp.toPx(), StrokeCap.Round, dashes(2f, 5f))
            drawCircle(palette.raised, 5.dp.toPx(), goal)
            drawCircle(color, 5.dp.toPx(), goal, style = Stroke(2.dp.toPx()))
            fun mark(text: String, color: Color, placeOf: (Int) -> Float) {
                val shown = measurer.measure(text, Type.mark.copy(color = color))
                drawText(shown, topLeft = Offset(placeOf(shown.size.width), goal.y + underTheLine))
            }
            measure.targetNumber?.let { mark(it, palette.muted) { 0f } }
            measure.reachesOn?.let { day -> mark(day.shortDay(), palette.text) { width -> size.width - width } }
        }
        drawPath(path, color, style = Stroke(2.5.dp.toPx(), join = StrokeJoin.Round, cap = StrokeCap.Round))
        drawCircle(color, 5.dp.toPx(), last)
    }
}
