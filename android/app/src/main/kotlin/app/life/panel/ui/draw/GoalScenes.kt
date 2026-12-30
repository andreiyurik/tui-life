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
import app.life.core.BigGoalLine
import app.life.core.Birth
import app.life.panel.ui.theme.LifeTheme
import app.life.panel.ui.theme.Palette
import kotlin.math.max
import kotlin.math.min

private const val WAITING_MIST = 0.55f
private const val CROWDED = 6
private val TopsInTheRange = listOf(0.30f, 0.18f, 0.27f, 0.2f, 0.38f, 0.24f, 0.33f)

private fun Palette.colorOf(goal: BigGoalLine): Color = if (goal.isWaiting) muted else hue(goal.hue)

@Composable
fun GoalRange(goals: List<BigGoalLine>, modifier: Modifier = Modifier) {
    val palette = LifeTheme.palette
    Canvas(modifier) {
        drawSky(palette, size.height, size.height * 0.42f)
        val mountains = goals.mapIndexed { index, goal -> goal to mountainInRange(goal, index, goals.size) }
        val farFirst = mountains.indices.sortedByDescending { TopsInTheRange[it % TopsInTheRange.size] }.reversed()
        farFirst.map(mountains::get).forEach { (goal, mountain) ->
            val mist = if (goal.isWaiting) WAITING_MIST else 0f
            mountain.draw(this, palette, palette.hue(goal.hue), goal.share.toFloat(), mist)
        }
        mountains.forEach { (goal, mountain) ->
            val pixel = (if (goals.size > CROWDED) 1.7f else 2.2f).dp.toPx()
            drawSign(goal.sign, palette.colorOf(goal), mountain.summit, mountain.rowOf(1f) - 3.dp.toPx(), pixel)
            if (!goal.isWaiting) drawWhereYouAre(goal, mountain, 1.3f, palette)
        }
    }
}

private fun DrawScope.mountainInRange(goal: BigGoalLine, index: Int, count: Int): Mountain {
    val width = size.width
    val middle = if (count == 1) width / 2 else width * (0.13f + 0.76f * index / (count - 1))
    val half = if (count == 1) width * 0.46f else max(width * 0.13f, width * 0.9f / count)
    val top = size.height * TopsInTheRange[index % TopsInTheRange.size] + 24.dp.toPx()
    return Mountain(Pictures.mountain(goal.shape), middle, half, top, size.height)
}

private fun DrawScope.drawWhereYouAre(goal: BigGoalLine, mountain: Mountain, scale: Float, palette: Palette) {
    val share = min(goal.share.toFloat(), 0.94f)
    val foot = mountain.rowOf(share) + 1.dp.toPx()
    val edge = mountain.leftAt(share).coerceAtLeast(2.dp.toPx())
    if (goal.isStill) {
        drawTent(edge + 4.dp.toPx() * scale, foot, (scale * 1.7f).dp.toPx(), palette)
    } else {
        drawClimber(edge - 2.dp.toPx(), foot, scale.dp.toPx(), palette)
    }
}

@Composable
fun GoalMountain(goal: BigGoalLine, modifier: Modifier = Modifier) {
    val palette = LifeTheme.palette
    Canvas(modifier) {
        val base = size.height
        val top = 78.dp.toPx()
        val half = min(196.dp.toPx(), size.width * 0.475f)
        val mountain = Mountain(Pictures.mountain(goal.shape), size.width / 2, half, top, base)
        drawSky(palette, base, 96.dp.toPx())
        mountain.draw(this, palette, palette.hue(goal.hue), goal.share.toFloat(), if (goal.isWaiting) 0.45f else 0f)
        drawSign(goal.sign, palette.colorOf(goal), mountain.summit, top - 3.dp.toPx(), 4.dp.toPx())
        goal.milestones.forEachIndexed { index, milestone ->
            val height = (index + 1) / (goal.milestones.size + 0.6f)
            val aside = (1 - height) * half * 0.42f * 0.62f * if (index % 2 == 1) -1 else 1
            drawLamp(mountain.summit + aside, base - 8.dp.toPx() - height * (base - top - 14.dp.toPx()), milestone.isDone, 0.95f, palette)
        }
        if (!goal.isWaiting) drawWhereYouAre(goal, mountain, 2f, palette)
    }
}

@Composable
fun BirthScene(birth: Birth, modifier: Modifier = Modifier, isBorn: Boolean = false) {
    val palette = LifeTheme.palette
    Canvas(modifier) {
        val base = size.height
        val hue = palette.hue(birth.hue)
        val half = min(200.dp.toPx(), size.width * 0.48f)
        val top = if (birth.hasAName) min(104.dp.toPx(), base * 0.36f + 24.dp.toPx()) else base * 0.62f
        val mountain = Mountain(Pictures.mountain(birth.shape), size.width / 2, half, top, base)
        drawSky(palette, base, 90.dp.toPx())
        mountain.draw(this, palette, hue, 0f, if (birth.number == 0 && !isBorn) 0.45f else 0f)
        if (birth.hasAName) drawSign(birth.sign, hue, mountain.summit, top - 3.dp.toPx(), 4.4.dp.toPx())
        if (!isBorn) drawMist(palette, birth.number)
        if (isBorn) {
            val foot = base - 12.dp.toPx()
            if (birth.firstStep.isNotEmpty()) drawLamp(size.width * 0.38f, foot, true, 1.6f, palette)
            drawClimber(size.width * 0.22f, foot, 2.7.dp.toPx(), palette)
        }
    }
}

private fun DrawScope.drawMist(palette: Palette, answered: Int) {
    val height = size.height * (0.5f - answered * 0.13f)
    if (height <= 0f) return
    val top = size.height - height
    val mist = palette.scene.mist
    drawRect(
        Brush.verticalGradient(listOf(mist.copy(alpha = 0f), mist, mist.copy(alpha = 0f)), top, size.height),
        Offset(0f, top),
        Size(size.width, height),
    )
}
