package app.life.panel.ui.draw

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.unit.dp
import app.life.panel.ui.theme.LifeTheme
import app.life.panel.ui.theme.Type
import kotlin.math.ceil
import kotlin.math.roundToInt

private val Tick = 12.dp
private const val TICKS_IN_ONE = 10
private const val TICKS_IN_HALF = 5

@Composable
fun Ruler(ticks: Int, range: IntRange, spoken: String, onChange: (Int) -> Unit, modifier: Modifier = Modifier) {
    val palette = LifeTheme.palette
    val measurer = rememberTextMeasurer()
    val current by rememberUpdatedState(ticks)
    val tick = with(LocalDensity.current) { Tick.toPx() }
    var dragged by remember { mutableFloatStateOf(0f) }
    val drag = rememberDraggableState { moved ->
        dragged -= moved
        val steps = (dragged / tick).toInt()
        if (steps != 0) {
            dragged -= steps * tick
            onChange((current + steps).coerceIn(range))
        }
    }
    Canvas(
        modifier
            .fillMaxWidth()
            .height(70.dp)
            .clipToBounds()
            .draggable(drag, Orientation.Horizontal, startDragImmediately = true)
            .semantics {
                contentDescription = spoken
                stateDescription = (ticks / TICKS_IN_ONE.toFloat()).toString()
                progressBarRangeInfo = ProgressBarRangeInfo(
                    ticks.toFloat(),
                    range.first.toFloat()..range.last.toFloat(),
                    range.last - range.first - 1,
                )
                setProgress { wanted ->
                    onChange(wanted.roundToInt().coerceIn(range))
                    true
                }
            },
    ) {
        val middle = size.width / 2
        val each = ceil(middle / tick).toInt()
        (ticks - each..ticks + each).filter(range::contains).forEach { at ->
            val x = middle + (at - ticks) * tick - dragged
            val isWhole = at % TICKS_IN_ONE == 0
            val top = if (isWhole) 8 else if (at % TICKS_IN_HALF == 0) 14 else 20
            drawLine(
                if (isWhole) palette.text else palette.faint,
                Offset(x, top.dp.toPx()),
                Offset(x, 40.dp.toPx()),
                (if (isWhole) 2.4f else 2f).dp.toPx(),
                StrokeCap.Round,
            )
            if (isWhole) {
                val shown = measurer.measure((at / TICKS_IN_ONE).toString(), Type.mark.copy(color = palette.muted))
                drawText(shown, topLeft = Offset(x - shown.size.width / 2f, 48.dp.toPx()))
            }
        }
        drawLine(palette.accent, Offset(middle, 0f), Offset(middle, 44.dp.toPx()), 4.dp.toPx(), StrokeCap.Round)
    }
}
