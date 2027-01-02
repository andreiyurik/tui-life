package app.life.panel

import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsNode
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.unit.dp
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue

private const val ROUNDING = 0.5f

private fun SemanticsNode.spoken(): String = listOfNotNull(
    config.getOrNull(SemanticsProperties.ContentDescription)?.joinToString(),
    config.getOrNull(SemanticsProperties.Text)?.joinToString(),
    config.getOrNull(SemanticsProperties.EditableText)?.text,
).joinToString(" ").trim()

fun Phone.checkActions(place: String) {
    compose.waitForIdle()
    val nodes = compose.onAllNodes(hasClickAction()).fetchSemanticsNodes()
    assertTrue("$place has actions", nodes.isNotEmpty())
    val silent = nodes.filter { it.spoken().isEmpty() && !it.config.contains(SemanticsActions.SetText) }
    assertEquals("$place: actions without a label", emptyList<String>(), silent.map { it.boundsInRoot.toString() })
    val small = nodes.filter { node ->
        val least = with(node.layoutInfo.density) { 48.dp.toPx() } - ROUNDING
        val isWhole = node.boundsInRoot.size.width >= node.size.width - ROUNDING &&
            node.boundsInRoot.size.height >= node.size.height - ROUNDING
        isWhole && (node.touchBoundsInRoot.width < least || node.touchBoundsInRoot.height < least)
    }
    assertEquals("$place: actions that are too small", emptyList<String>(), small.map { it.spoken() })
}
