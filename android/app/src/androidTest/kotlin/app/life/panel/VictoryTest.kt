package app.life.panel

import android.content.res.Configuration
import androidx.compose.ui.test.assertIsFocused
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.onFirst
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Rule
import org.junit.Test

private const val PRODUCT = "Live from my own product"
private const val TOP = "I am at the top"
private const val STILL_THERE = 8_000L

class VictoryTest {
    private val phone = Phone()

    @get:Rule
    val rules = phone.rules

    private fun goals() = phone.app.vault.sample(phone.today).panel(phone.today).goals

    private fun openTheProduct() {
        phone.showSamples()
        phone.goTab("Goals")
        phone.tap(PRODUCT)
        phone.see("Next step")
    }

    private fun passEveryMilestone() = listOf("10 people pay", "100 people pay", "Rent paid from it").forEach {
        phone.tapExactly(it)
        phone.see("Passed: $it")
    }

    @Test
    fun aGoalWithEveryMilestonePassedIsFinishedWithItsVictoryAndUndone() {
        openTheProduct()
        assertFalse(phone.shows(hasText(TOP)))
        passEveryMilestone()
        phone.see("Every milestone is passed. Is this the top?")
        phone.see("Finish the pricing page")
        phone.tap(TOP)
        phone.see("Reached on")
        phone.see("5 milestones")
        assertEquals(listOf(PRODUCT), goals().peaks.map { it.title })
        phone.tap("Undo")
        phone.see("Every milestone is passed. Is this the top?")
        assertTrue(goals().peaks.isEmpty())
        phone.tap(TOP)
        phone.see("Reached on")
        phone.tap("To the mountains")
        phone.see("Buy a house")
        phone.seeNo(PRODUCT)
    }

    @Test
    fun aGoalWithoutMilestonesIsReachedFromAQuietRow() {
        phone.showSamples()
        phone.goTab("Goals")
        phone.tap("Ride across all Japan")
        phone.tap(TOP)
        phone.see("Reached on")
        assertEquals("Ride across all Japan", goals().peaks.single().title)
    }

    @Test
    fun theVictoryStaysAfterARotation() {
        openTheProduct()
        passEveryMilestone()
        phone.tap(TOP)
        phone.see("Reached on")
        phone.scenario.recreate()
        phone.see("5 milestones")
        phone.tap("Undo")
        phone.see("Every milestone is passed. Is this the top?")
    }

    @Test
    fun undoStaysForTenSecondsAndANoticeWithoutItLeavesSooner() {
        phone.has("Call Olga")
        phone.launch()
        phone.tapNamed("Call Olga")
        phone.see("Finished: Call Olga")
        phone.compose.mainClock.advanceTimeBy(STILL_THERE)
        assertTrue(phone.shows(hasText("Undo")))
        phone.letNoticeLeave("Finished: Call Olga")
    }

    @Test
    fun aBareHourIsShownBeforeItIsSaved() {
        phone.launch()
        phone.tap("Write")
        phone.type("Позвонить маме завтра в 10")
        phone.see("10:00")
        phone.tap("Save")
        phone.see("10:00 Позвонить маме, tomorrow")
    }

    @Test
    fun withAKeyboardTheDayOfANewGoalIsTypedAtOnce() {
        assumeTrue(phone.app.resources.configuration.keyboard != Configuration.KEYBOARD_NOKEYS)
        phone.launch()
        phone.goTab("Goals")
        phone.tap("New goal")
        phone.type("Open a bakery")
        phone.tap("Next")
        phone.see("By when?")
        phone.compose.waitForIdle()
        phone.compose.onAllNodes(hasSetTextAction()).onFirst().assertIsFocused()
    }
}
