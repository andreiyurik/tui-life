package app.life.panel.ui

import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import app.life.panel.data.SECOND_TAP
import app.life.panel.ui.theme.Space

fun Modifier.ignoringASecondTapOnTheNextPage(route: Route) = pointerInput(route) {
    var lastTap = 0L
    var tappedAt = Offset.Zero
    var tappedPage = route.places.last()
    awaitEachGesture {
        val down = awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
        val isSecond = down.uptimeMillis - lastTap < SECOND_TAP &&
            (down.position - tappedAt).getDistance() < Space.touch.toPx()
        if (isSecond && route.places.last() != tappedPage) {
            down.consume()
        } else {
            lastTap = down.uptimeMillis
            tappedAt = down.position
            tappedPage = route.places.last()
        }
    }
}
