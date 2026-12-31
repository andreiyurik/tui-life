package app.life.panel.ui.draw

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import app.life.core.Drawings
import app.life.core.MountainForm
import app.life.core.SignPicture
import app.life.core.Spot
import app.life.core.drawings
import app.life.panel.ui.theme.Palette
import kotlin.math.round

const val TALLNESS = 4f / 3f
const val DOT = '#'
private const val EMPTY = '.'

object Pictures {
    private val all: Drawings by lazy { drawings() }
    private val signsByName by lazy { all.signs.associateBy { it.name } }
    private val forms by lazy { all.mountains.associateBy { it.shape } }

    val signs get() = all.signs
    val climbers: List<List<String>> get() = all.climber
    val cheers: List<List<String>> get() = all.cheer
    val burst: List<Spot> get() = all.burst
    val tent: List<String> get() = all.tent

    private fun pictureOf(name: String): SignPicture = signsByName[name] ?: all.signs.first()

    fun sign(name: String): List<String> = pictureOf(name).rows

    fun outline(name: String): List<Spot> = pictureOf(name).outline

    fun mountain(shape: String): MountainForm = forms[shape] ?: all.mountains.first()
}

fun DrawScope.drawPixels(rows: List<String>, left: Float, bottom: Float, pixel: Float, inkOf: (Char) -> Color?) {
    val height = pixel * TALLNESS
    val top = bottom - rows.size * height
    fun corner(row: Int, column: Int) = Offset(round(left + column * pixel), round(top + row * height))
    rows.forEachIndexed { row, line ->
        line.forEachIndexed { column, letter ->
            val ink = if (letter == EMPTY) null else inkOf(letter)
            if (ink != null) {
                drawRect(ink, corner(row, column), (corner(row + 1, column + 1) - corner(row, column)).let { Size(it.x, it.y) })
            }
        }
    }
}

fun DrawScope.drawSign(name: String, color: Color, middle: Float, bottom: Float, pixel: Float) {
    val rows = Pictures.sign(name)
    drawPixels(rows, middle - rows.first().length * pixel / 2, bottom, pixel) { color }
}

fun DrawScope.drawClimber(left: Float, foot: Float, pixel: Float, palette: Palette) =
    drawFigure(Pictures.climbers.first(), left, foot, pixel, palette)

fun DrawScope.drawFigure(rows: List<String>, left: Float, foot: Float, pixel: Float, palette: Palette) {
    val scene = palette.scene
    drawPixels(rows, left, foot, pixel) {
        when (it) {
            'H' -> scene.head
            'B' -> scene.pack
            'J' -> scene.jacket
            else -> scene.trousers
        }
    }
}

fun DrawScope.drawTent(left: Float, foot: Float, pixel: Float, palette: Palette) {
    drawPixels(Pictures.tent, left, foot, pixel) { if (it == DOT) palette.scene.tent else palette.scene.flame }
}

@Composable
fun SignMark(name: String, color: Color, modifier: Modifier = Modifier, pixel: Dp = 2.2.dp) {
    val rows = Pictures.sign(name)
    val width = rows.first().length
    Canvas(modifier.size(pixel * width, pixel * TALLNESS * rows.size)) {
        drawSign(name, color, size.width / 2, size.height, pixel.toPx())
    }
}
