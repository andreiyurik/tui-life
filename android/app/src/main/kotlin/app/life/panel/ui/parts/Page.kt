package app.life.panel.ui.parts

import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.gestures.ScrollableState
import androidx.compose.foundation.gestures.scrollBy
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Modifier
import app.life.panel.ui.theme.Space

@Composable
fun ColumnScope.PageBody(
    modifier: Modifier = Modifier,
    scroll: ScrollState = rememberScrollState(),
    content: @Composable ColumnScope.() -> Unit,
) {
    StayAtTheEnd(scroll) { scroll.viewportSize }
    Column(
        modifier.weight(1f).fillMaxWidth().verticalScroll(scroll).padding(bottom = Space.side),
        content = content,
    )
}

@Composable
fun StayAtTheEnd(scroll: ScrollableState, height: () -> Int) = LaunchedEffect(scroll) {
    var before = height()
    var wasAtTheEnd = !scroll.canScrollForward
    snapshotFlow { height() to scroll.canScrollForward }.collect { (now, canGoOn) ->
        if (now < before && wasAtTheEnd) scroll.scrollBy((before - now).toFloat()) else wasAtTheEnd = !canGoOn
        before = now
    }
}
