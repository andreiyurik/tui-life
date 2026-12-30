package app.life.panel.ui.draw

import androidx.compose.foundation.Canvas
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.unit.dp
import app.life.panel.ui.theme.LifeTheme

private typealias Side = List<Pair<Float, Float>>

private val Head = listOf(
    0f to 0f, 0.015f to 0.12f, 0.06f to 0.225f, 0.15f to 0.31f, 0.3f to 0.365f, 0.46f to 0.37f,
    0.6f to 0.35f, 0.74f to 0.3f, 0.86f to 0.225f, 0.95f to 0.14f, 1f to 0f,
)
private val Hair = listOf(
    0f to 0f, 0.015f to 0.12f, 0.06f to 0.225f, 0.15f to 0.31f, 0.3f to 0.365f, 0.36f to 0.35f,
    0.3f to 0.2f,
)
private val Neck = listOf(
    0.8f to 0.18f, 0.92f to 0.215f, 1.08f to 0.222f, 1.17f to 0.26f, 1.26f to 0.38f, 1.34f to 0.57f,
)
private val OuterArm = listOf(
    2.02f to 1.08f, 2.15f to 1.1f, 2.5f to 1.16f, 2.85f to 1.225f, 3.1f to 1.295f, 3.35f to 1.345f,
    3.6f to 1.36f, 3.82f to 1.36f, 3.98f to 1.405f, 4.16f to 1.42f, 4.34f to 1.395f, 4.47f to 1.335f,
    4.54f to 1.25f,
)
private val InnerArm = listOf(
    2.02f to 0.72f, 2.15f to 0.755f, 2.5f to 0.84f, 2.85f to 0.915f, 3.1f to 0.96f, 3.4f to 1.03f,
    3.7f to 1.11f, 3.86f to 1.14f, 4f to 1.1f, 4.24f to 1.15f, 4.4f to 1.17f, 4.54f to 1.22f,
)
private val OuterSleeve = listOf(
    1.7f to 1.02f, 1.82f to 1.055f, 2.02f to 1.085f, 2.15f to 1.1f, 2.52f to 1.162f,
)
private val InnerSleeve = listOf(
    1.7f to 0.6f, 2.02f to 0.72f, 2.15f to 0.755f, 2.52f to 0.845f,
)
private val Shirt = listOf(
    1.24f to 0.34f, 1.26f to 0.38f, 1.34f to 0.57f, 1.42f to 0.77f, 1.51f to 0.91f, 1.63f to 1f,
    1.82f to 1.055f, 2.05f to 0.735f, 2.3f to 0.685f, 2.6f to 0.615f, 2.85f to 0.585f, 3.05f to 0.595f,
    3.3f to 0.65f,
)
private val Hips = listOf(
    3.3f to 0.65f, 3.55f to 0.695f, 3.8f to 0.715f, 4.1f to 0.71f, 4.6f to 0.65f,
)
private const val LEFT = -1
private const val RIGHT = 1
private const val UNIT = 62
private const val NECK_AT = 1.23f
private const val CHEST_AT = 2.22f
private const val WAIST_AT = 3.22f

private class Figure(private val middle: Float, private val top: Float, private val unit: Float) {
    private fun Side.on(side: Int) = map { (down, aside) -> Offset(middle + side * aside * unit, top + down * unit) }

    fun row(down: Float) = top + down * unit

    fun between(outer: Side, inner: Side, side: Int) = closed(outer.on(side) + inner.on(side).reversed())

    fun both(half: Side) = closed(half.on(LEFT) + half.on(RIGHT).reversed())

    private fun closed(points: List<Offset>) = Path().apply {
        moveTo(points.first().x, points.first().y)
        points.drop(1).forEach { lineTo(it.x, it.y) }
        close()
    }
}

private val RoomForLabels = 98.dp
val BodyHeight = 300.dp
val NeckLabelAt = 56.dp
val ChestLabelAt = 116.dp
val WaistLabelAt = 182.dp

@Composable
fun BodyShape(modifier: Modifier = Modifier) {
    val palette = LifeTheme.palette
    val colors = palette.figure
    Canvas(modifier) {
        val unit = UNIT.dp.toPx()
        val figure = Figure(size.width / 2, 8.dp.toPx(), unit)
        drawPath(figure.both(Head), colors.skin)
        drawPath(figure.both(Hair), colors.hair)
        drawPath(figure.both(Neck), colors.skin)
        listOf(LEFT, RIGHT).forEach { side ->
            drawPath(figure.between(OuterArm, InnerArm, side), colors.skin)
            drawPath(figure.between(OuterSleeve, InnerSleeve, side), colors.shirt)
        }
        drawPath(figure.both(Shirt), colors.shirt)
        drawPath(figure.both(Hips), colors.trousers)
        val reach = size.width / 2 - RoomForLabels.toPx()
        fun pointer(from: Float, to: Float, down: Float) = drawPointer(figure.row(down), from, to, palette.faint)
        pointer(-reach, -54.dp.toPx(), CHEST_AT)
        pointer(-reach, -34.dp.toPx(), WAIST_AT)
        pointer(16.dp.toPx(), reach, NECK_AT)
        val fade = size.height - 40.dp.toPx()
        drawRect(
            Brush.verticalGradient(listOf(palette.base.copy(alpha = 0f), palette.base), fade, size.height),
            Offset(0f, fade),
        )
    }
}

private fun DrawScope.drawPointer(row: Float, from: Float, to: Float, color: Color) {
    val middle = size.width / 2
    drawLine(color, Offset(middle + from, row), Offset(middle + to, row), 1.5.dp.toPx())
}
