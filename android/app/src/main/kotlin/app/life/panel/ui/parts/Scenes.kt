package app.life.panel.ui.parts

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import app.life.panel.ui.LifeActions
import app.life.panel.ui.theme.Space
import kotlin.math.max

val MostScene = 400.dp
private val LeastScene = 72.dp

@Composable
fun SceneAboveWords(
    room: Dp,
    modifier: Modifier,
    most: Dp = MostScene,
    scene: @Composable () -> Unit,
    words: @Composable () -> Unit,
) {
    Layout(listOf(scene, words), modifier) { (scenes, told), limits ->
        val loose = limits.copy(minHeight = 0, maxHeight = Constraints.Infinity)
        val under = told.single().measure(loose)
        val left = room.roundToPx() - under.height
        val height = left.coerceAtMost(most.roundToPx()).takeIf { left >= LeastScene.roundToPx() }
        val drawn = height?.let { scenes.single().measure(Constraints.fixed(limits.maxWidth, it)) }
        val whole = max(room.roundToPx(), under.height)
        layout(limits.maxWidth, whole) {
            drawn?.place(0, 0)
            under.place(0, if (drawn == null) 0 else whole - under.height)
        }
    }
}

@Composable
fun ToTheMountains(change: String?, actions: LifeActions, onUndone: () -> Unit) {
    Column(
        Modifier.padding(horizontal = Space.wide, vertical = Space.gap),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        LifeButton("To the mountains", { actions.route.toGoals() }, Modifier.fillMaxWidth())
        change?.let { LinkButton("Undo", { actions.desk.undo(it, onUndone) }) }
    }
}
