package app.life.panel.ui.parts

import androidx.compose.foundation.layout.size
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

private const val GRID = 24f
private const val STROKE = 2f
private const val THICK = 3.4f

private fun icon(path: String, stroke: Float = STROKE): ImageVector =
    ImageVector.Builder(defaultWidth = GRID.dp, defaultHeight = GRID.dp, viewportWidth = GRID, viewportHeight = GRID)
        .addPath(
            pathData = PathParser().parsePathString(path).toNodes(),
            stroke = SolidColor(Color.Black),
            strokeLineWidth = stroke,
            strokeLineCap = StrokeCap.Round,
            strokeLineJoin = StrokeJoin.Round,
        )
        .build()

object Icons {
    val Today = icon(
        "M12 8a4 4 0 1 0 0 8a4 4 0 0 0 0-8M12 3v2M12 19v2M3 12h2M19 12h2M5.6 5.6L7 7M17 17l1.4 1.4M18.4 5.6L17 7M7 17l-1.4 1.4",
    )
    val Goals = icon("M3 19L9.5 7l3.5 6 2.5-4L21 19z")
    val Pen = icon("M5 19l1-4L16 5l3 3L9 18z")
    val Mic = icon("M12 4a2.5 2.5 0 0 0-2.5 2.5v5a2.5 2.5 0 0 0 5 0v-5A2.5 2.5 0 0 0 12 4M6.5 11.5a5.5 5.5 0 0 0 11 0M12 17v3")
    val Stop = icon("M8 8h8v8H8z", THICK)
    val Clock = icon("M12 4a8 8 0 1 0 0 16a8 8 0 0 0 0-16M12 8v4l2.5 2")
    val Check = icon("M5 12.5l4.5 4.5L19 7.5")
    val Plus = icon("M12 5v14M5 12h14")
    val Back = icon("M20 12H5M11.5 5.5L5 12l6.5 6.5")
    val Earlier = icon("M15 6l-6 6 6 6")
    val Next = icon("M9 6l6 6-6 6")
    val Down = icon("M6 9l6 6 6-6")
    val Close = icon("M6 6l12 12M18 6L6 18")
    val More = icon("M12 5.5v.01M12 12v.01M12 18.5v.01", THICK)
    val Days = icon("M5 6h14v13H5zM5 10h14M9 4v3M15 4v3")
    val Money = icon("M4 8c5 0 6 3 16 1M4 12c5 0 7 3 16 3M4 8v8c6 0 8 3 16 3")
    val Body = icon("M12 4a2.2 2.2 0 1 0 0 4.4a2.2 2.2 0 0 0 0-4.4M7 11h10M12 11v5M9.5 21l2.5-5 2.5 5")
    val Books = icon("M6 4v16M10 4v16M14.5 4.5l4 15.5")
    val Book = icon("M7 3h11v18H7a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2M9 3v18")
    val Film = icon("M3 6h18v12H3zM10 9.500l5 2.500-5 2.500z")
    val Article = icon("M6 3h9l4 4v14H6zM9 11h7M9 15h7")
    val Note = icon("M5 5h14v10l-4 4H5zM8 9h8M8 13h5")
    val Bell = icon("M6 17h12l-1.6-2.4V11a4.4 4.4 0 0 0-8.8 0v3.6zM10.6 20h2.8")
    val Undo = icon("M8 5L4 9l4 4M4 9h10a5 5 0 0 1 0 10h-3")
    val Sun = icon("M4 18h16M7 18a5 5 0 0 1 10 0M12 6v3M5 10l2 2M19 10l-2 2")
    val Laptop = icon("M6 6h12v9H6zM3.500 18.500h17")
    val Scan = icon("M4 8V4h4M16 4h4v4M20 16v4h-4M8 20H4v-4M8.500 8.500h3v3h-3zM12.500 12.500h3v3h-3z")
    val Samples = icon("M12 3l2 6.5 6.5 2.5-6.5 2.5-2 6.5-2-6.5-6.5-2.5 6.5-2.5z")
}

@Composable
fun Picture(icon: ImageVector, tint: Color, modifier: Modifier = Modifier, size: Dp = 24.dp) {
    Icon(icon, contentDescription = null, modifier = modifier.size(size), tint = tint)
}
