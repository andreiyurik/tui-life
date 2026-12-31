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
        phone.showSamples()
        phone.see("Needs you")
        check("Today")
        phone.tap("Another one")
        phone.see("What is the one thing now?")
        check("Choose")
        phone.closeSheet()
        phone.tapNamed("More")
        phone.see("Sun times for")
        check("Menu")
        phone.tap("Sun times for")
        phone.see("Where are you?")
        check("Place")
        phone.closeSheet()
        mapOf("Days" to "Add on this day", "Money" to "All you own", "Health" to "Add weight").forEach { (page, sign) ->
            phone.goTab("Today")
            phone.go(page)
            phone.see(sign)
            check(page)
        }
        phone.tap("Add weight")
        phone.see("Save")
        check("Measure")
        phone.closeSheet()
        phone.goTab("Today")
        phone.go("Books and films")
        phone.tap("Dune")
        phone.see("Book by")
        check("Item")
        phone.closeSheet()
        phone.goTab("Today")
        phone.tap("Back up the photos")
        phone.see("Drop")
        check("Entry")
        phone.tap("Move")
        phone.see("Next Monday")
        check("Move")
        phone.closeSheet()
        phone.goTab("Goals")
        phone.see("Ride across all Japan")
        check("Goals")
        phone.tap("Live from my own product")
        phone.see("Milestones")
        check("Goal")
        phone.tapNamed("Back")
        phone.tap("Ride across all Japan")
        phone.tap("I am at the top")
        phone.see("Reached on")
        check("Victory")
        phone.tap("To the mountains")
        phone.tap("New goal")
        phone.see("What do you want?")
        check("New goal")
        phone.tap("Change the sign")
        phone.see("Choose a sign")
        check("Signs")
    }

    @Test
    fun theWayToTheLaptopIsLargeEnoughAndHasLabels() {
        phone.launch()
        check("Empty Today")
        phone.tap("Join the laptop")
        phone.see("Have the same data on both")
        check("Laptop")
        phone.tap("Type the code")
        phone.see("The long code is under the picture")
        check("Type the code")
    }
}
