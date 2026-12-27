package app.life.panel

import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsNode
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.unit.dp
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

private const val ROUNDING = 0.5f

class AccessibilityTest {
    private val phone = Phone()

    @get:Rule
    val rules = phone.rules

    private fun SemanticsNode.spoken(): String = listOfNotNull(
        config.getOrNull(SemanticsProperties.ContentDescription)?.joinToString(),
        config.getOrNull(SemanticsProperties.Text)?.joinToString(),
        config.getOrNull(SemanticsProperties.EditableText)?.text,
    ).joinToString(" ").trim()

    private fun check(place: String) {
        phone.compose.waitForIdle()
        val nodes = phone.compose.onAllNodes(hasClickAction()).fetchSemanticsNodes()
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

    @Test
    fun everyActionIsLargeEnoughAndHasALabel() {
        phone.app.vault.sample(phone.today)
        phone.app.settings.showsSamples = true
        phone.launch()
        phone.see("Needs you")
        check("Today")
        listOf("Calendar", "Money", "Health", "Library").forEach { page ->
            phone.go(page)
            check(page)
        }
        phone.tap("Dune")
        phone.see("Book by")
        check("Item")
        phone.goBack()
        phone.go("Today")
        phone.tapNamed("Add")
        phone.see("One line")
        check("Add")
        phone.goBack()
        phone.goBack()
        phone.tapNamed("More for Call with Marta")
        phone.tap("Move to a day")
        phone.see("Next Monday")
        check("Move")
    }
}
