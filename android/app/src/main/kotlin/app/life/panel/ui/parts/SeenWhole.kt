package app.life.panel.ui.parts

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.layout.boundsInWindow
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInWindow
import androidx.compose.ui.unit.toSize

private const val ROUNDING = 1f

class SeenSoFar {
    private var size = Size.Zero
    var until by mutableFloatStateOf(0f)
        private set
    var isWhole by mutableStateOf(false)
        private set

    fun see(whole: Size, from: Float, to: Float) {
        if (whole != size) {
            size = whole
            until = 0f
        }
        if (to > from && from <= until + ROUNDING) until = maxOf(until, to)
        isWhole = whole.height > 0f && until >= whole.height - ROUNDING
    }
}

fun Modifier.noting(seen: SeenSoFar, isInTheOpen: Boolean): Modifier = onGloballyPositioned { place ->
    val top = place.positionInWindow().y
    val visible = place.boundsInWindow()
    if (isInTheOpen) seen.see(place.size.toSize(), visible.top - top, visible.bottom - top)
}
