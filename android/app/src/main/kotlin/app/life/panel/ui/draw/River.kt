package app.life.panel.ui.draw

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.max
import app.life.core.Stream
import app.life.core.StreamKind
import app.life.panel.ui.theme.LifeTheme
import app.life.panel.ui.theme.Palette
import app.life.panel.ui.theme.Space
import app.life.panel.ui.theme.Type

private val WholeWidth = 228.dp
private val Bank = 9.dp
private val LeastPitch = 48.dp
private val GapOfSources = 18.dp
private val Edge = 8.dp
private const val WATER = 0.42f
private const val DIMMED = 0.25f

private data class Bed(val stream: Stream, val color: Color, val width: Dp, val from: Dp, val to: Dp, val space: Dp)

private fun Palette.colorOf(stream: Stream): Color = when (stream.kind) {
    StreamKind.SPENDING -> hue(stream.hue)
    StreamKind.FROM_ACCOUNTS -> muted
    StreamKind.INCOME, StreamKind.STAYS -> good
}

private fun widthOf(stream: Stream) = max(WholeWidth * stream.share.toFloat(), 2.dp)

@Composable
fun River(
    sources: List<Stream>,
    branches: List<Stream>,
) {
    var chosen by rememberSaveable { mutableStateOf<String?>(null) }
    val palette = LifeTheme.palette
    val pitch = LeastPitch * LocalDensity.current.fontScale.coerceIn(1f, 1.35f)
    val fullHeight = max(
        branches.fold(Edge * 2) { height, stream -> height + max(widthOf(stream) + Space.wide, pitch) },
        sources.fold(Edge * 2) { height, stream -> height + max(widthOf(stream) + GapOfSources, pitch) },
    )
    BoxWithConstraints(Modifier.fillMaxWidth().height(fullHeight)) {
        val isNarrow = maxWidth < 380.dp
        val left = if (isNarrow) 96.dp else 108.dp
        val trunk = left + 44.dp
        val right = maxWidth - if (isNarrow) 144.dp else 160.dp
        val trunkTop = (fullHeight - WholeWidth) / 2
        val incoming = bedsOf(sources, palette, trunkTop) { max(widthOf(it) + GapOfSources, pitch) }
            .centredIn(fullHeight)
        val outgoing = bedsOf(branches, palette, trunkTop) { max(widthOf(it) + Space.wide, pitch) }
        Canvas(Modifier.matchParentSize()) {
            incoming.forEach { drawWater(left, trunk, it.from, it.to, it.width, it.color, palette.good, 1f) }
            incoming.forEach { drawBank(left - Bank, it.from, it.width, it.color) }
            drawBank(trunk, trunkTop, WholeWidth, palette.good)
            outgoing.forEach {
                val shown = if (chosen == null || chosen == it.stream.title) 1f else DIMMED
                drawWater(trunk + Bank, right, it.to, it.from, it.width, palette.good, it.color, shown)
                drawBank(right, it.from, it.width, it.color.copy(alpha = shown))
            }
        }
        incoming.forEach { bed ->
            SourceName(bed.stream, palette, Modifier.offset(14.dp, bed.from + bed.width / 2 - 20.dp).width(left - 26.dp))
        }
        outgoing.forEach { bed ->
            val isChosen = chosen == bed.stream.title
            Box(Modifier.offset(right + 14.dp, bed.from + bed.width / 2 - pitch / 2).width(maxWidth - right - 14.dp)) {
                BranchName(bed.stream, isChosen, pitch) { chosen = if (isChosen) null else bed.stream.title }
            }
        }
    }
}

private fun bedsOf(streams: List<Stream>, palette: Palette, trunkTop: Dp, spaceOf: (Stream) -> Dp): List<Bed> {
    var outside = Edge
    var inside = trunkTop
    return streams.map { stream ->
        val width = widthOf(stream)
        val space = spaceOf(stream)
        val bed = Bed(stream, palette.colorOf(stream), width, outside + (space - width) / 2, inside, space)
        outside += space
        inside += WholeWidth * stream.share.toFloat()
        bed
    }
}

private fun List<Bed>.centredIn(height: Dp): List<Bed> {
    val own = fold(0.dp) { sum, bed -> sum + bed.space }
    val by = (height - own) / 2 - Edge
    return map { it.copy(from = it.from + by) }
}

private fun DrawScope.drawBank(left: Dp, top: Dp, height: Dp, color: Color) =
    drawRect(color, Offset(left.toPx(), top.toPx()), Size(Bank.toPx(), height.toPx()))

private fun DrawScope.drawWater(
    left: Dp,
    right: Dp,
    leftTop: Dp,
    rightTop: Dp,
    width: Dp,
    from: Color,
    to: Color,
    shown: Float,
) {
    val (x0, x1) = left.toPx() to right.toPx()
    val middle = (x0 + x1) / 2
    val (y0, y1, thickness) = Triple(leftTop.toPx(), rightTop.toPx(), width.toPx())
    val path = Path().apply {
        moveTo(x0, y0)
        cubicTo(middle, y0, middle, y1, x1, y1)
        lineTo(x1, y1 + thickness)
        cubicTo(middle, y1 + thickness, middle, y0 + thickness, x0, y0 + thickness)
        close()
    }
    val water = WATER * shown
    drawPath(path, Brush.horizontalGradient(listOf(from.copy(alpha = water), to.copy(alpha = water)), x0, x1))
}

@Composable
private fun SourceName(stream: Stream, palette: Palette, modifier: Modifier) {
    Column(modifier) {
        Text(stream.title, style = Type.note, color = palette.text, maxLines = 2, overflow = TextOverflow.Ellipsis)
        val color = if (stream.kind == StreamKind.INCOME) palette.good else palette.muted
        Text(stream.amount, style = Type.amount.copy(fontWeight = FontWeight.Bold), color = color)
    }
}

@Composable
private fun BranchName(stream: Stream, isChosen: Boolean, height: Dp, onChoose: () -> Unit) {
    val palette = LifeTheme.palette
    val over = stream.over
    val amount = if (isChosen) over ?: stream.budget ?: stream.amount else over ?: stream.amount
    Column(
        Modifier.clickable(role = Role.Button, onClick = onChoose).fillMaxWidth().height(height),
        verticalArrangement = Arrangement.Center,
    ) {
        Text(
            stream.title,
            style = Type.name.copy(fontWeight = FontWeight.SemiBold),
            color = if (stream.kind == StreamKind.STAYS) palette.good else palette.bright,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
        Text(
            amount,
            style = Type.amount,
            color = if (over == null) palette.muted else palette.bad,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}
