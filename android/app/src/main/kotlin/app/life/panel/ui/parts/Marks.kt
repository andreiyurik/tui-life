package app.life.panel.ui.parts

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.center
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import app.life.core.DayMarks
import app.life.panel.ui.theme.Palette
import java.time.LocalDate

const val MOST_MARKS = 4

enum class MarkShape { Event, Task, Due, Done }

data class DayMark(val shape: MarkShape, val color: Color)

fun DayMarks.shown(today: LocalDate, palette: Palette): List<DayMark> {
    val isPast = day < today
    return List(events) { DayMark(MarkShape.Event, if (isPast) palette.muted else palette.cool) } +
        List(dues) { DayMark(MarkShape.Due, palette.warn) } +
        List(expectedDues) { DayMark(MarkShape.Due, palette.muted) } +
        List(tasks) { DayMark(MarkShape.Task, if (isPast) palette.warn else palette.bright) } +
        List(done) { DayMark(MarkShape.Done, palette.good) }
}

fun DayMarks.told(): String = listOfNotNull(
    counted(events, "event"),
    counted(dues + expectedDues, "thing due", "things due"),
    counted(tasks, "task"),
    counted(done, "done", "done"),
).joinToString(", ")

fun counted(count: Int, one: String, many: String = "${one}s"): String? = when (count) {
    0 -> null
    1 -> "1 $one"
    else -> "$count $many"
}

@Composable
fun Mark(mark: DayMark, modifier: Modifier = Modifier, size: Dp = 7.dp) {
    Canvas(modifier.size(size)) { drawMark(mark) }
}

private fun DrawScope.drawMark(mark: DayMark) {
    val stroke = size.minDimension * 0.2f
    val radius = size.minDimension / 2
    when (mark.shape) {
        MarkShape.Event -> drawCircle(mark.color, radius - stroke / 2, style = Stroke(stroke))
        MarkShape.Task -> drawCircle(mark.color, radius * 0.72f)
        MarkShape.Due -> drawPath(
            Path().apply {
                moveTo(size.center.x, size.height * 0.04f)
                lineTo(size.width, size.height * 0.92f)
                lineTo(0f, size.height * 0.92f)
                close()
            },
            mark.color,
        )
        MarkShape.Done -> {
            val near = size.width * 0.14f
            val far = size.width * 0.86f
            drawLine(mark.color, Offset(near, near), Offset(far, far), stroke, StrokeCap.Round)
            drawLine(mark.color, Offset(near, far), Offset(far, near), stroke, StrokeCap.Round)
        }
    }
}
