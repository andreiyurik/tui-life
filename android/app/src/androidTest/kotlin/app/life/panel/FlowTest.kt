package app.life.panel

import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.onFirst
import androidx.lifecycle.Lifecycle
import app.life.core.Shelf
import java.io.File
import java.time.LocalDate
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

class FlowTest {
    private val phone = Phone()

    @get:Rule
    val rules = phone.rules

    private fun home() = panel().home

    private fun panel() = phone.app.vault.real().panel(phone.today)

    @Test
    fun anEmptyAppShowsHowToBeginAndAsksForNothing() {
        phone.launch()
        phone.see("Or write the first line")
        assertFalse(phone.shows(hasText("One reminder a day?")))
        phone.tap("weight 82.4")
        phone.see("82.4 kg")
        phone.tap("Save")
        phone.see("Added measurement: Weight 82.4 kg, today")
        assertEquals("82.4 kg", panel().health.measures.single().value)
    }

    @Test
    fun aRussianTaskIsPreviewedAddedFinishedAndUndone() {
        phone.launch()
        phone.tap("Write")
        phone.type("Позвонить маме")
        phone.see("A task, Today")
        phone.see("To ask an assistant, join your laptop in the menu")
        phone.seeNo("one sum per line")
        assertTrue(panel().isEmpty)
        phone.tap("Save")
        phone.see("Added task: Позвонить маме, today")
        phone.see("What is the one thing now?")
        phone.tap("Позвонить маме")
        phone.see("The one thing: Позвонить маме")
        phone.tap("Done")
        phone.see("Finished: Позвонить маме")
        assertTrue(home().one!!.isDone)
        phone.tap("Undo")
        phone.wait("the open task again") { !home().one!!.isDone }
    }

    private fun turnTheBoxOfThreeTimes(text: String, reference: String) = listOf(true, false, true).forEach { isDone ->
        phone.tapNamed(text)
        phone.wait("$text to be ${if (isDone) "done" else "open"}") {
            phone.app.vault.real().entry(reference, phone.today).isDone == isDone
        }
        phone.see((if (isDone) "Finished: " else "Open again: ") + text)
    }

    @Test
    fun theBoxOfATaskTurnsBothWaysOnToday() {
        phone.has("One", "Two", "Three", "Four", "Five")
        phone.launch()
        phone.see("Also today")
        val task = home().others.first()
        turnTheBoxOfThreeTimes(task.text, task.reference)
    }

    @Test
    fun theBoxOfATaskTurnsBothWaysOnDays() {
        phone.has("Buy film")
        phone.launch()
        phone.go("Days")
        turnTheBoxOfThreeTimes("Buy film", home().offers.single().reference)
    }

    @Test
    fun aCommandWithoutValuesCannotBeSavedAndASuggestionCompletesIt() {
        phone.launch()
        phone.tap("Write")
        phone.type("wei")
        phone.tapExactly("weight")
        phone.see("Try: weight 82.4")
        phone.compose.onAllNodes(hasText("Save")).onFirst().assertIsNotEnabled()
    }

    @Test
    fun aTaskAddedOnAnOpenDayStaysOnThatDay() {
        phone.launch()
        phone.go("Days")
        phone.tapNamed("Wednesday, 30 December")
        phone.see("Wednesday, 30 December")
        phone.tap("Add on this day")
        phone.type("Buy fireworks")
        phone.see("task, Wednesday, 30 December")
        phone.tap("Save")
        phone.see("Buy fireworks")
        phone.wait("the mark of the task") {
            phone.shows(hasContentDescription("Wednesday, 30 December, 1 task"))
        }
        assertEquals(LocalDate.of(2026, 12, 30), panel().marks.single().day)
        assertTrue(home().offers.isEmpty())
    }

    @Test
    fun aTaskMovesToAnotherDayAndBackWithUndo() {
        phone.has("Buy bread")
        phone.launch()
        phone.go("Days")
        phone.tap("Buy bread")
        phone.tap("Move")
        phone.tapNamed("Wednesday, 30 December")
        phone.see("Moved to Wednesday 30 December: Buy bread")
        assertTrue(home().offers.isEmpty())
        phone.tap("Undo")
        phone.see("Undone: Buy bread")
        phone.wait("the task today") { home().offers.size == 1 }
    }

    @Test
    fun aTaskIsRenamedAndDropped() {
        phone.has("Buy bred")
        phone.launch()
        phone.go("Days")
        phone.tap("Buy bred")
        phone.type("Buy bread")
        phone.tap("Save text")
        phone.letNoticeLeave("Saved: Buy bread")
        phone.tap("Buy bread")
        phone.tap("Drop")
        phone.see("Dropped: Buy bread")
        assertTrue(home().offers.isEmpty())
    }

    @Test
    fun aBookIsStartedAndFinished() {
        phone.has("book Dune by Frank Herbert")
        phone.launch()
        phone.go("Books and films")
        phone.tapNamed("Start")
        phone.see("Started: Dune")
        phone.tapNamed("Finish")
        phone.see("Finished: Dune")
        assertEquals(Shelf.DONE, panel().library.items.single().shelf)
        phone.tap("Dune")
        phone.tapExactly("Want")
        phone.see("Back on the list: Dune")
        assertEquals(Shelf.WANT, panel().library.items.single().shelf)
    }

    @Test
    fun aPaidBillAddsTheExpenseAndUndoTakesItBack() {
        phone.has("balance bank 900 usd", "bill Rent 800 usd monthly @12-29")
        phone.launch()
        phone.go("Money")
        phone.tapNamed("Paid")
        phone.see("Paid Rent, next on 29 January 2027")
        assertEquals("100 USD", panel().money.netWorth)
        phone.tap("Undo")
        phone.wait("the money back") { panel().money.netWorth == "900 USD" }
        assertEquals(LocalDate.of(2026, 12, 29), panel().money.bills.single().next)
    }

    @Test
    fun aFirstMeasurementIsTypedAndTheNextOneIsNudged() {
        phone.launch()
        phone.go("Health")
        phone.tap("Add weight")
        phone.type("82,4")
        phone.tap("Save")
        phone.letNoticeLeave("Added Weight 82.4 kg")
        phone.tap("Add weight")
        phone.tapNamed("Less")
        phone.tap("Save")
        phone.see("Added Weight 82.3 kg")
        phone.see("82.3 kg")
    }

    @Test
    fun samplesAreLabelledAndStayApartFromRealData() {
        phone.has("Buy bread")
        phone.launch()
        phone.see("Buy bread")
        phone.tapNamed("More")
        phone.tap("Look around with sample data")
        phone.see("Sample data, not yours")
        phone.see("Finish the pricing page")
        phone.tap("Done")
        phone.see("Finished: Finish the pricing page")
        phone.tap("Leave")
        phone.seeNo("Sample data, not yours")
        phone.see("Buy bread")
        assertEquals(1, home().offers.size)
        assertFalse(File(phone.app.noBackupFilesDir, "sample").exists())
    }

    @Test
    fun typedTextSurvivesARotationAndDataSurvivesARestart() {
        phone.launch()
        phone.tap("Write")
        phone.type("Buy milk")
        phone.see("task, Today")
        phone.scenario.recreate()
        phone.see("Buy milk")
        phone.see("task, Today")
        phone.tap("Save")
        phone.see("Added task: Buy milk, today")
        phone.restart()
        phone.see("Buy milk")
    }

    @Test
    fun theOpenDaySurvivesARotationAndBackReturnsToToday() {
        phone.launch()
        phone.go("Days")
        phone.tapNamed("Wednesday, 30 December")
        phone.see("Wednesday, 30 December")
        phone.scenario.recreate()
        phone.see("Wednesday, 30 December")
        phone.goBack()
        phone.see("Sun 27 December")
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
        phone.tapNamed("Write: Look back at the week")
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
        phone.setClock(phone.today.plusDays(1), 12)
        phone.scenario.moveToState(Lifecycle.State.RESUMED)
        phone.see("Mon 28 December")
        phone.see("from yesterday")
    }

    @Test
    fun todayBringsTheMonthBackWhenTodayIsAlreadyOpen() {
        phone.launch()
        phone.go("Days")
        phone.tapNamed("Next month")
        phone.see("January 2027")
        phone.tapNamed("This month")
        phone.see("December 2026")
    }

    @Test
    fun aHabitGrowsByAPortionAndAnotherThingIsChosen() {
        phone.showSamples()
        phone.see("3/8")
        phone.tapNamed("Water")
        phone.see("Water: 4/8 glasses")
        phone.tap("Undo")
        phone.see("3/8")
        phone.tap("Another one")
        phone.see("What is the one thing now?")
        phone.tap("Book the dentist")
        phone.see("The one thing: Book the dentist")
    }

    @Test
    fun inTheEveningTheOneThingWaitsForTomorrow() {
        phone.has("Buy bread")
        phone.app.vault.real().chooseOneThing(home().offers.single().reference, phone.today)
        phone.setClock(phone.today, 22)
        phone.launch()
        phone.tapExactly("Tomorrow")
        phone.see("Moved to tomorrow: Buy bread")
        assertTrue(home().one == null && home().offers.isEmpty())
    }

    @Test
    fun anExpenseIsWrittenAndSeenInMoney() {
        phone.launch()
        phone.tap("Write")
        phone.type("coffee 4.50 usd")
        phone.see("new expense")
        phone.tap("Save")
        phone.see("Spent this month")
        phone.tap("Spent this month")
        phone.see("spent this month")
        assertEquals("4.50 USD", panel().money.figure.value)
    }

    @Test
    fun theGoldenHourIsOnTheFirstScreenAndFollowsTheCity() {
        phone.launch()
        phone.see("Golden hour")
        phone.tap("Golden hour")
        phone.type("Sydney")
        phone.tap("Australia")
        phone.see("Sun times for Sydney")
        phone.tapNamed("More")
        phone.see("Sun times for Sydney")
    }

    @Test
    fun aBigGoalIsBornSurvivesARotationAndGetsItsSteps() {
        phone.launch()
        phone.goTab("Goals")
        phone.tap("New goal")
        phone.type("Открыть пекарню")
        phone.wait("the name is read") { phone.app.vault.real().birth(phone.today).hasAName }
        phone.tap("Next")
        phone.tap("3 years")
        phone.scenario.recreate()
        phone.see("By when?")
        phone.tap("Next")
        phone.see("Why does it matter to you?")
        phone.type("Smell of bread")
        phone.tap("Next")
        phone.see("What is the smallest first step?")
        phone.type("Write to three owners")
        phone.tap("Begin")
        phone.see("First step: Write to three owners")
        phone.tap("To the mountains")
        val goal = panel().goals.big.single()
        assertEquals("Smell of bread", goal.why)
        phone.tapNamed("Done: Write to three owners")
        phone.tapNamed("Add a next step")
        phone.type("Visit one of them")
        phone.tap("Save")
        phone.seeNo("The smallest thing you can do")
        phone.see("Visit one of them")
        assertEquals("Visit one of them", panel().goals.big.single().step?.text)
    }

    @Test
    fun undoRightAfterTheBirthTakesTheGoalBack() {
        phone.launch()
        phone.goTab("Goals")
        phone.tap("New goal")
        phone.type("Open a bakery")
        phone.tap("Next")
        phone.tap("Save now")
        phone.see("To the mountains")
        phone.tap("Undo")
        phone.see("What do you want in a few years?")
        assertTrue(panel().goals.big.isEmpty())
    }

    @Test
    fun aDraftOfAGoalWaitsWhenThePageIsLeft() {
        phone.launch()
        phone.goTab("Goals")
        phone.tap("New goal")
        phone.type("Open a bakery")
        phone.tap("Next")
        phone.see("By when?")
        phone.goBack()
        phone.see("What do you want?")
        phone.tapNamed("Close")
        phone.restart()
        phone.goTab("Goals")
        phone.tap("New goal")
        phone.see("Open a bakery")
    }

    @Test
    fun aMilestoneIsPassedAndOpenedAgain() {
        phone.showSamples()
        fun milestone() = phone.app.vault.sample(phone.today).panel(phone.today).goals.big
            .single { it.title == "Live from my own product" }
            .milestones.single { it.title == "10 people pay" }
        val wasDone = milestone().isDone
        phone.goTab("Goals")
        phone.tap("Live from my own product")
        phone.tap("10 people pay")
        phone.see("Undo")
        phone.wait("the turned milestone") { milestone().isDone != wasDone }
        phone.tap("Undo")
        phone.see("Undone")
        assertEquals(wasDone, milestone().isDone)
    }

    @Test
    fun everyPageSurvivesARotation() {
        phone.showSamples()
        val pages = mapOf(
            "Days" to "December 2026",
            "Money" to "Coming payments",
            "Health" to "Add weight",
            "Books and films" to "Dune",
        )
        pages.forEach { (page, sign) ->
            phone.go(page)
            phone.see(sign)
            phone.scenario.recreate()
            phone.see(sign)
            phone.goTab("Today")
        }
        phone.go("The week")
        phone.type("Three calm mornings")
        phone.scenario.recreate()
        phone.see("Three calm mornings")
    }
}
