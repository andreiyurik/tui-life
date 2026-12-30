package app.life.panel.ui.draw

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.unit.dp
import app.life.panel.ui.parts.Icons
import app.life.panel.ui.parts.Picture
import app.life.panel.ui.theme.LifeTheme
import app.life.panel.ui.theme.Type
import app.life.panel.ui.theme.mix

private val Diameter = 60.dp
private val Thickness = 5.dp

@Composable
fun Ring(share: Float, isDone: Boolean, counted: String?) {
    val palette = LifeTheme.palette
    val shown by animateFloatAsState(share.coerceIn(0f, 1f), label = "ring")
    Box(Modifier.size(Diameter), contentAlignment = Alignment.Center) {
        Canvas(Modifier.size(Diameter)) {
            val width = Thickness.toPx()
            val radius = (size.width - width) / 2
            if (isDone) drawCircle(mix(palette.base, palette.good, 0.2f), radius)
            drawCircle(mix(palette.base, palette.text, 0.18f), radius, style = Stroke(width))
            if (shown > 0f) {
                drawArc(
                    palette.good,
                    startAngle = -90f,
                    sweepAngle = 360 * shown,
                    useCenter = false,
                    topLeft = Offset(width / 2, width / 2),
                    size = Size(radius * 2, radius * 2),
                    style = Stroke(width, cap = StrokeCap.Round),
                )
            }
        }
        when {
            isDone -> Picture(Icons.Check, palette.good, size = 32.dp)
            counted != null -> Text(counted, style = Type.name, color = palette.text)
            else -> Picture(Icons.Check, mix(palette.base, palette.text, 0.26f), size = 30.dp)
        }
    }
}
