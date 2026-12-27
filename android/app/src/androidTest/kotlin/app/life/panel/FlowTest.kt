package app.life.panel

import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isOff
import androidx.compose.ui.test.isOn
import androidx.compose.ui.test.onFirst
import androidx.lifecycle.Lifecycle
import app.life.core.Shelf
import java.io.File
import java.time.LocalDate
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

class FlowTest {
    private val phone = Phone()

    @get:Rule
    val rules = phone.rules

    private fun panel() = phone.app.vault.real().panel(phone.today)

    @Test
    fun anEmptyAppShowsHowToBeginAndAsksForNothing() {
        phone.launch()
        phone.see("Start here")
        phone.see("weight 82.4")
        assertFalse(phone.shows(hasText("One reminder a day?")))
        phone.tap("weight 82.4")
        phone.see("measurement")
        phone.tap("Save")
        phone.see("Added measurement: Weight 82.4 kg, today")
        assertEquals("82.4 kg", panel().health.measures.single().value)
    }

    @Test
    fun aRussianTaskIsPreviewedAddedFinishedAndUndone() {
        phone.launch()
        phone.tapNamed("Add")
        phone.type("Позвонить маме")
        phone.see("task · Today")
        assertTrue(panel().isEmpty)
        phone.tap("Save")
        phone.see("Added task: Позвонить маме, today")
        val task = hasText("Позвонить маме").and(hasClickAction())
        phone.wait("an open task") { phone.shows(task.and(isOff())) }
        phone.tap("Позвонить маме")
        phone.wait("a finished task") { phone.shows(task.and(isOn())) }
        phone.see("Finished: Позвонить маме")
        phone.tap("Undo")
        phone.wait("an open task again") { phone.shows(task.and(isOff())) }
        assertFalse(panel().home.entries.single().isDone)
    }

    @Test
    fun aCommandWithoutValuesCannotBeSavedAndASuggestionCompletesIt() {
        phone.launch()
        phone.tapNamed("Add")
        phone.type("wei")
        phone.tapExactly("weight")
        phone.see("Try: weight 82.4")
        phone.compose.onAllNodes(hasText("Save")).onFirst().assertIsNotEnabled()
    }

    @Test
    fun aTaskAddedOnAnOpenDayStaysOnThatDay() {
        phone.launch()
        phone.go("Calendar")
        phone.tapNamed("Wednesday, 30 December")
        phone.see("Wednesday, 30 December")
        phone.tap("Add on this day")
        phone.type("Buy fireworks")
        phone.see("task · Wednesday, 30 December")
        phone.tap("Save")
        phone.see("Buy fireworks")
        phone.wait("the mark of the task") {
            phone.shows(hasContentDescription("Wednesday, 30 December, 1 task"))
        }
        assertEquals(LocalDate.of(2026, 12, 30), panel().marks.single().day)
        assertTrue(panel().home.entries.isEmpty())
    }

    @Test
    fun aTaskMovesToAnotherDayAndBackWithUndo() {
        phone.has("Buy bread")
        phone.launch()
        phone.tapNamed("More for Buy bread")
        phone.tap("Move to a day")
        phone.tapNamed("Wednesday, 30 December")
        phone.see("Moved to Wednesday 30 December: Buy bread")
        assertTrue(panel().home.entries.isEmpty())
        phone.tap("Undo")
        phone.see("Undone: Buy bread")
        phone.wait("the task today") { panel().home.entries.size == 1 }
    }

    @Test
    fun aTaskIsRenamedAndDropped() {
        phone.has("Buy bred")
        phone.launch()
        phone.tapNamed("More for Buy bred")
        phone.type("Buy bread")
        phone.tap("Save text")
        phone.see("Saved: Buy bread")
        phone.tapNamed("More for Buy bread")
        phone.tap("Drop")
        phone.see("Dropped: Buy bread")
        assertTrue(panel().home.entries.isEmpty())
    }

    @Test
    fun aBookIsStartedAndFinished() {
        phone.has("book Dune by Frank Herbert")
        phone.launch()
        phone.go("Library")
        phone.tap("Start")
        phone.see("Started: Dune")
        phone.tap("Finish")
        phone.see("Finished: Dune")
        assertEquals(Shelf.DONE, panel().library.items.single().shelf)
        phone.tap("Dune")
        phone.tap("Want")
        phone.see("Back on the list: Dune")
        assertEquals(Shelf.WANT, panel().library.items.single().shelf)
    }

    @Test
    fun aPaidBillAddsTheExpenseAndUndoTakesItBack() {
        phone.has("balance bank 900 usd", "bill Rent 800 usd monthly @12-29")
        phone.launch()
        phone.go("Money")
        phone.tap("Paid")
        phone.see("Paid Rent, next on 29 January 2027")
        assertEquals("100", panel().money.netWorth)
        phone.tap("Undo")
        phone.wait("the money back") { panel().money.netWorth == "900" }
        assertEquals(LocalDate.of(2026, 12, 29), panel().money.bills.single().next)
    }

    @Test
    fun severalMeasurementsAreSavedAtOnce() {
        phone.launch()
        phone.go("Health")
        phone.tap("Measure")
        phone.type("82,4")
        phone.tap("Save")
        phone.see("Added Weight 82.4 kg")
        phone.see("82.4 kg")
    }

    @Test
    fun samplesAreLabelledAndStayApartFromRealData() {
        phone.has("Buy bread")
        phone.launch()
        phone.see("Buy bread")
        phone.tapNamed("More")
        phone.tap("Try with sample data")
        phone.see("Sample data, not yours")
        phone.see("Finish the pricing page")
        phone.tap("Finish the pricing page")
        phone.see("Finished: Finish the pricing page")
        phone.tap("Leave")
        phone.seeNo("Sample data, not yours")
        phone.see("Buy bread")
        assertEquals(1, panel().home.entries.size)
        assertFalse(File(phone.app.noBackupFilesDir, "sample").exists())
    }

    @Test
    fun typedTextSurvivesARotationAndDataSurvivesARestart() {
        phone.launch()
        phone.tapNamed("Add")
        phone.type("Buy milk")
        phone.see("task · Today")
        phone.scenario.recreate()
        phone.see("Buy milk")
        phone.see("task · Today")
        phone.tap("Save")
        phone.see("Added task: Buy milk, today")
        phone.restart()
        phone.see("Buy milk")
    }

    @Test
    fun theOpenDaySurvivesARotationAndBackReturnsToToday() {
        phone.launch()
        phone.go("Calendar")
        phone.tapNamed("Wednesday, 30 December")
        phone.see("Wednesday, 30 December")
        phone.scenario.recreate()
        phone.see("Wednesday, 30 December")
        phone.goBack()
        phone.see("Sunday")
        phone.see("Start here")
    }

    @Test
    fun theReminderQuestionComesOnlyWithSomethingToRemindAbout() {
        phone.has("bill Rent 800 usd monthly @12-29")
        phone.launch()
        phone.see("Rent is due in 2 days, 800 USD")
        phone.see("One reminder a day?")
        phone.tap("No, thanks")
        phone.seeNo("One reminder a day?")
    }

    @Test
    fun theWeeklyReviewCanBeWrittenOnThePhone() {
        phone.app.vault.real().add("Old task", phone.today.minusDays(2), phone.today)
        phone.launch()
        phone.tap("Look back at the week")
        phone.type("Slept well")
        phone.tap("Save")
        phone.see("Saved your week")
        phone.seeNo("Look back at the week")
        assertEquals("Slept well", panel().review.wentWell)
    }

    @Test
    fun aNewDayIsShownWhenThePhoneComesBack() {
        phone.has("Buy bread")
        phone.launch()
        phone.see("Buy bread")
        phone.scenario.moveToState(Lifecycle.State.CREATED)
        phone.app.today = { phone.today.plusDays(1) }
        phone.scenario.moveToState(Lifecycle.State.RESUMED)
        phone.see("Monday")
        phone.see("Left over")
        assertNotNull(panel())
    }

    @Test
    fun todayBringsTheMonthBackWhenTodayIsAlreadyOpen() {
        phone.launch()
        phone.go("Calendar")
        phone.tapNamed("Next month")
        phone.see("January 2027")
        phone.tapExactly("today")
        phone.see("December 2026")
    }
}
