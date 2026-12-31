package app.life.panel.ui.draw

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathOperation
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.text.TextMeasurer
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.min
import app.life.core.Band
import app.life.core.HourMark
import app.life.core.LightKind
import app.life.core.NowPage
import app.life.panel.ui.theme.LifeTheme
import app.life.panel.ui.theme.Palette
import app.life.panel.ui.theme.Space
import app.life.panel.ui.theme.Type
import app.life.panel.ui.theme.isTextLarge
import app.life.panel.ui.theme.mix
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.sin

private const val HALF_CIRCLE = 180f
private const val SEAM = 0.003f
private val RoomBesideTheFigure = 0.25f..0.75f

private class Arc(val middle: Offset, val radius: Float, val thickness: Float) {
    fun at(share: Float, inside: Float): Offset {
        val angle = PI * (1 + share)
        val reach = radius - inside
        return middle + Offset((cos(angle) * reach).toFloat(), (sin(angle) * reach).toFloat())
    }

    fun DrawScope.stroke(from: Float, to: Float, inside: Float, width: Float, brush: Brush, cap: StrokeCap) {
        val reach = radius - inside
        drawArc(
            brush,
            startAngle = HALF_CIRCLE * (1 + from),
            sweepAngle = HALF_CIRCLE * (to - from),
            useCenter = false,
            topLeft = middle - Offset(reach, reach),
            size = Size(reach * 2, reach * 2),
            style = Stroke(width, cap = cap),
        )
    }
}

@Composable
fun DayArc(now: NowPage, inside: @Composable BoxScope.() -> Unit) {
    val palette = LifeTheme.palette
    val measurer = rememberTextMeasurer()
    val isLargeText = isTextLarge()
    BoxWithConstraints(Modifier.fillMaxWidth()) {
        val isSmall = isLargeText || maxWidth < Space.smallWindow
        val radius = if (isSmall) min(maxWidth / 2 - 26.dp, 150.dp) else min(maxWidth / 2 - 20.dp, 200.dp)
        val thickness: Dp = if (isSmall) 20.dp else 24.dp
        Box(Modifier.fillMaxWidth().height(radius + 18.dp), contentAlignment = Alignment.BottomCenter) {
            Canvas(Modifier.matchParentSize()) {
                val arc = Arc(Offset(size.width / 2, (radius + 8.dp).toPx()), radius.toPx(), thickness.toPx())
                drawLight(now, arc, palette)
                drawEvents(now, arc, palette)
                val shownHours = if (isSmall) now.hours.filter { it.at in RoomBesideTheFigure } else now.hours
                if (!isLargeText) drawHours(shownHours, arc, palette, measurer)
                drawNeedle(now, arc, palette)
            }
            inside()
        }
    }
}

private fun turnOf(share: Float) = (1 + share) / 2

private fun Palette.colorOf(band: Band, warmth: Float): Color {
    val color = when (band.light) {
        LightKind.NIGHT -> light.night
        LightKind.BLUE -> light.blue
        LightKind.DAY -> light.day
        LightKind.GOLDEN -> mix(light.ember, light.gold, warmth)
    }
    return if (band.isPast) mix(light.ground, color, light.pastShare) else color
}

private fun DrawScope.drawLight(now: NowPage, arc: Arc, palette: Palette) = with(arc) {
    val middle = thickness / 2
    if (now.bands.isEmpty()) {
        stroke(0f, 1f, middle, thickness, SolidColor(palette.light.ground), StrokeCap.Butt)
        stroke(now.nowAt, 1f, middle, thickness, SolidColor(palette.light.day), StrokeCap.Butt)
    }
    now.bands.forEach { band ->
        val light = Brush.sweepGradient(
            turnOf(band.from) to palette.colorOf(band, band.warmthFrom),
            turnOf(band.to) to palette.colorOf(band, band.warmthTo),
            center = arc.middle,
        )
        stroke(band.from, (band.to + SEAM).coerceAtMost(1f), middle, thickness, light, StrokeCap.Butt)
    }
}

private fun DrawScope.drawEvents(now: NowPage, arc: Arc, palette: Palette) = with(arc) {
    now.events.forEach { event ->
        val color = if (event.isOver) palette.faint else palette.cool
        stroke(event.from, event.to, thickness + 9.dp.toPx(), 5.dp.toPx(), SolidColor(color), StrokeCap.Round)
    }
}

private fun DrawScope.drawHours(hours: List<HourMark>, arc: Arc, palette: Palette, measurer: TextMeasurer) {
    hours.forEach { hour ->
        val shown = measurer.measure(hour.text, Type.mark.copy(color = palette.muted))
        val at = arc.at(hour.at, arc.thickness + 27.dp.toPx())
        drawText(shown, topLeft = at - Offset(shown.size.width / 2f, shown.size.height / 2f))
    }
}

private fun DrawScope.drawNeedle(now: NowPage, arc: Arc, palette: Palette) {
    val at = arc.at(now.nowAt, arc.thickness / 2)
    val whole = arc.thickness / 2 + 1.dp.toPx()
    drawCircle(palette.base, whole + 4.dp.toPx(), at)
    if (now.isSunUp) {
        drawCircle(palette.light.sun, whole, at)
    } else {
        val disc = Path().apply { addOval(Rect(at, whole)) }
        val shade = Path().apply {
            addOval(Rect(at + Offset(whole * 0.55f, -whole * 0.35f), whole * 0.9f))
        }
        drawPath(Path().apply { op(disc, shade, PathOperation.Difference) }, palette.light.moon)
    }
}
