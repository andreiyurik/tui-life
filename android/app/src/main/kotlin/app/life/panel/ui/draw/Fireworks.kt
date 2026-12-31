package app.life.panel.ui.draw

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.PointMode
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.unit.dp
import app.life.core.Spot
import app.life.panel.ui.theme.mix
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.max
import kotlin.math.pow
import kotlin.math.sin

private const val FAINTEST = 4
private const val RISES = 0.42f
private const val ROUND_LIVES = 1.15f
private const val OWN_LIVES = 1.45f
private val Fading = listOf(1f, 1f, 0.7f, 0.45f, 0.25f)
private val RoundTail = listOf(0.05f to 0, 0.11f to 1, 0.18f to 2)
private val LastTail = listOf(0f, 0.07f, 0.14f)

private class Burst(
    val begins: Float,
    val aside: Float,
    val down: Float,
    val isOwn: Boolean,
    val ink: Int,
    val part: Float,
)

private class Ray(val count: Int, val reach: Float, val ink: Int)

private val Bursts = listOf(
    Burst(2.2f, -0.62f, 0.42f, false, 0, 0.9f),
    Burst(2.65f, 0.6f, 0.34f, false, 1, 1f),
    Burst(2.95f, -0.36f, 0.4f, true, 0, 1f),
    Burst(3.2f, 0.84f, 0.5f, false, 2, 0.8f),
    Burst(3.4f, 0.38f, 0.4f, true, 1, 1f),
    Burst(3.65f, -0.8f, 0.32f, false, 2, 0.9f),
    Burst(3.85f, 0.7f, 0.3f, false, 0, 0.9f),
)

private val LastRays = listOf(Ray(40, 1.05f, 1), Ray(40, 1.32f, 2), Ray(30, 1.62f, 0))

private fun ease(part: Float) = 1 - (1 - part.coerceIn(0f, 1f)).pow(3)

private class Sparks(private val inks: List<Color>) {
    private val points = mutableMapOf<Pair<Int, Int>, MutableList<Offset>>()

    fun put(at: Offset, ink: Int, level: Int) {
        points.getOrPut(ink to level.coerceAtMost(FAINTEST)) { mutableListOf() }.add(at)
    }

    fun draw(scope: DrawScope) = with(scope) {
        points.entries.sortedByDescending { it.key.second }.forEach { (look, places) ->
            val (ink, level) = look
            val color = if (level == 0) mix(inks[ink], Color.White, 0.6f) else inks[ink]
            drawPoints(places, PointMode.Points, color, 3.dp.toPx(), StrokeCap.Square, alpha = Fading[level])
        }
    }
}

private fun levelIn(life: Float) = when {
    life < 0.08f -> 0
    life < 0.5f -> 1
    life < 0.68f -> 2
    life < 0.84f -> 3
    else -> FAINTEST
}

private fun Burst.send(sparks: Sparks, sign: String, time: Float, sky: Size, foot: Float) {
    val radius = sky.width * 0.26f * part
    val middle = Offset(sky.width / 2 + aside * sky.width * 0.4f, max(radius * 0.6f, down * sky.height))
    if (time in -RISES..0f) {
        val head = foot + (middle.y - foot) * ease(1 + time / RISES)
        listOf(0f to 1, 0.02f to 3, 0.04f to 4).forEach { (under, level) ->
            sparks.put(Offset(middle.x, head + under * sky.height), ink, level)
        }
        return
    }
    val life = if (isOwn) OWN_LIVES else ROUND_LIVES
    if (time !in 0f..life) return
    val level = levelIn(time / life)
    val fall = max(time - 0.45f, 0f).pow(2) * radius * if (isOwn) 0.16f else 0.27f
    val speed = if (isOwn) 0.5f else 0.62f
    fun place(spot: Spot, time: Float): Offset {
        val reach = radius * ease(time / speed)
        return Offset(middle.x + spot.x * reach, middle.y - spot.height * reach + fall)
    }
    (if (isOwn) Pictures.outline(sign) else Pictures.burst).forEach { spot ->
        sparks.put(place(spot, time), ink, level)
        if (!isOwn && time < 0.75f) {
            RoundTail.filter { (back, _) -> time > back }.forEach { (back, lower) ->
                sparks.put(place(spot, time - back), ink, max(level, 1) + lower)
            }
        }
    }
}

private fun sendTheLast(sparks: Sparks, place: SignPlace, time: Float, foot: Float) {
    val middle = place.middle
    if (time in -0.35f..0f) {
        val head = foot + (middle.y - foot) * ease(1 + time / 0.35f)
        repeat(3) { sparks.put(Offset(middle.x, head + it * place.pixel), 0, 1 + it) }
    }
    if (time in 0f..SIGN_GATHERS) {
        val grown = ease(time / SIGN_GATHERS)
        place.squares.forEach { sparks.put(middle + (it - middle) * grown, 0, if (time >= 0.2f) 1 else 0) }
    }
    if (time !in 0.1f..1.1f) return
    val level = when {
        time < 0.35f -> 0
        time < 0.65f -> 1
        time < 0.85f -> 2
        else -> FAINTEST
    }
    val grown = ease((time - 0.1f) / 0.7f)
    LastRays.forEach { rays ->
        repeat(rays.count) { ray ->
            val turn = (ray + rays.reach) * 2 * PI.toFloat() / rays.count
            LastTail.forEachIndexed { behind, back ->
                val far = place.width * (0.45f + (rays.reach - 0.45f) * max(grown - back, 0f))
                sparks.put(middle + Offset(cos(turn), sin(turn)) * far, rays.ink, level + behind)
            }
        }
    }
}

const val SIGN_RISES = 4.75f
const val SIGN_GATHERS = 0.45f

class SignPlace(name: String, private val middleX: Float, private val top: Float, val pixel: Float) {
    private val rows = Pictures.sign(name)
    private val height = rows.size * pixel * TALLNESS
    val width = rows.first().length * pixel
    val bottom = top + height
    val middle = Offset(middleX, top + height / 2)
    val squares: List<Offset> = rows.flatMapIndexed { row, line ->
        line.indices.filter { line[it] == DOT }.map { column ->
            Offset(middleX - width / 2 + (column + 0.5f) * pixel, top + (row + 0.5f) * pixel * TALLNESS)
        }
    }
}

fun DrawScope.drawFireworks(sign: String, inks: List<Color>, time: Float, foot: Float, place: SignPlace) {
    val sparks = Sparks(inks)
    val sky = Size(size.width, foot)
    Bursts.forEach { it.send(sparks, sign, time - it.begins, sky, foot) }
    sendTheLast(sparks, place, time - SIGN_RISES, foot)
    sparks.draw(this)
}
