package app.life.panel

import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.assertTextContains
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.hasText
import app.life.core.Care
import java.io.File
import java.time.Instant
import java.time.format.DateTimeFormatter
import java.time.temporal.ChronoUnit
import java.util.concurrent.CountDownLatch
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

private const val A_WEEK = 7L
private const val A_LATE_NOTICE = 1_000L

class TrustTest {
    private val phone = Phone()

    @get:Rule
    val rules = phone.rules

    private fun panel() = phone.app.vault.real().panel(phone.today)

    private fun savedLines(): Int = File(phone.app.filesDir, "life/events").walk()
        .filter { it.extension == "jsonl" }
        .sumOf { it.readLines().size }

    @Test
    fun aChosenCityOffersNoUndo() {
        phone.has("Buy bread")
        phone.launch()
        phone.tap("Golden hour")
        phone.type("Sydney")
        phone.tap("Australia")
        phone.see("Sun times for Sydney")
        assertFalse(phone.shows(hasText("Undo")))
        assertEquals("Buy bread", panel().home.offers.single().text)
    }

    @Test
    fun aHabitFilledByFocusTimeOffersNoUndo() {
        phone.has("habit Stretch 10 min", "focus 10m Stretch")
        phone.launch()
        phone.tapNamed("Stretch")
        phone.see("Done with focus time: Stretch")
        assertFalse(phone.shows(hasText("Undo")))
    }

    @Test
    fun theReviewOfTheNextWeekBeginsEmpty() {
        phone.has("Buy bread")
        phone.launch()
        phone.go("The week")
        phone.type("Three calm mornings")
        phone.see("Three calm mornings")
        phone.tapNamed("Back")
        phone.see("Buy bread")
        phone.setClock(phone.today.plusDays(A_WEEK), 12)
        phone.app.desk.refresh()
        phone.see("Sun 3 January")
        phone.go("The week")
        phone.see("What went well?")
        assertFalse(phone.shows(hasText("Three calm mornings")))
    }

    @Test
    fun answersAreSavedToTheWeekTheyWereWrittenFor() {
        phone.has("Buy bread")
        val week = panel().review.week
        phone.launch()
        phone.go("The week")
        phone.type("Three calm mornings")
        phone.setClock(phone.today.plusDays(A_WEEK), 12)
        phone.app.desk.refresh()
        phone.wait("the next week") { phone.app.desk.shown.value.panel?.review?.week != week }
        phone.tap("Save")
        phone.see("Saved your week")
        assertEquals("Three calm mornings", panel().review.wentWell)
    }

    @Test
    fun answersAboutSamplesStayInTheSamples() {
        phone.app.vault.real().add("Buy bread", phone.today, phone.today)
        phone.showSamples()
        phone.go("The week")
        phone.type("A sample answer")
        phone.tap("Leave")
        phone.see("Buy bread")
        phone.go("The week")
        phone.see("What went well?")
        assertFalse(phone.shows(hasText("A sample answer")))
    }

    @Test
    fun aNoticeOfTheSamplesCannotUndoRealData() {
        phone.has("Buy bread")
        phone.showSamples()
        phone.tap("Done")
        phone.see("Finished: Finish the pricing page")
        phone.tap("Leave")
        phone.see("Buy bread")
        assertFalse(phone.shows(hasText("Undo")))
        assertEquals("Buy bread", panel().home.offers.single().text)
    }

    @Test
    fun anActionStillRunningAtTheSwitchTellsNothingInTheOtherData() {
        phone.has("Buy bread")
        phone.showSamples()
        phone.see("Finish the pricing page")
        val go = CountDownLatch(1)
        val saved = CountDownLatch(1)
        phone.scenario.onActivity {
            phone.app.desk.act("slow") { life, today ->
                go.await()
                life.add("Sample milk", today, today).also { saved.countDown() }
            }
            phone.app.desk.showSamples(false)
        }
        go.countDown()
        saved.await()
        phone.see("Buy bread")
        Thread.sleep(A_LATE_NOTICE)
        assertFalse(phone.shows(hasText("Sample milk", substring = true)))
        assertEquals(listOf("Buy bread"), panel().home.offers.map { it.text })
    }

    @Test
    fun aDoubleTapWritesOneReview() {
        phone.has("Buy bread")
        phone.launch()
        phone.go("The week")
        phone.type("Slept well")
        val before = savedLines()
        phone.tapTwice("Save")
        phone.see("Buy bread")
        assertEquals(before + 1, savedLines())
    }

    @Test
    fun aDoubleTapOnAnOfferOnlyChoosesIt() {
        phone.has("Buy bread")
        phone.launch()
        val before = savedLines()
        phone.tapTwice("Buy bread")
        phone.see("The one thing")
        assertEquals(before + 1, savedLines())
        assertFalse(panel().home.one!!.isDone)
    }

    @Test
    fun aDoubleTapOnDoneFinishesOnce() {
        phone.has("Buy bread")
        phone.app.vault.real().chooseOneThing(panel().home.offers.single().reference, phone.today)
        phone.launch()
        phone.tapTwice("Done")
        assertTrue(panel().home.one!!.isDone)
    }

    @Test
    fun aDoubleTapOnUndoAfterTheBirthTakesBackOnlyTheGoal() {
        phone.has("Buy bread")
        phone.launch()
        phone.goTab("Goals")
        phone.tap("New goal")
        phone.type("Open a bakery")
        phone.tap("Next")
        phone.tap("Save now")
        phone.see("To the mountains")
        phone.tapTwice("Undo")
        phone.see("What do you want in a few years?")
        assertTrue(panel().goals.big.isEmpty())
        assertEquals("Buy bread", panel().home.offers.single().text)
    }

    @Test
    fun daysOpensOnToday() {
        phone.launch()
        phone.go("Days")
        phone.tapNamed("Wednesday, 30 December")
        phone.see("Wednesday, 30 December")
        phone.goBack()
        phone.go("Days")
        phone.see("Today")
        phone.wait("today") { phone.shows(hasContentDescription("Sunday, 27 December, today", substring = true)) }
        assertFalse(phone.shows(hasText("Wednesday, 30 December")))
    }

    @Test
    fun aSmallGoalAtItsEndAsksBeforeItIsMarkedAsReached() {
        phone.has("goal Pushups 0..100 reps @2027-06-01")
        phone.has((panel().goals.small.single().care as Care.Type).words + "100")
        phone.launch()
        phone.goTab("Goals")
        phone.see("Pushups")
        assertFalse(phone.shows(hasText("Pushups").and(hasClickAction())))
        phone.tap("Mark as reached")
        phone.see("Reached: Pushups")
        assertTrue(panel().goals.small.isEmpty())
    }

    @Test
    fun aWordThatIsNoNumberCannotBeSavedAsAMeasurement() {
        phone.launch()
        phone.go("Health")
        phone.tap("Add weight")
        phone.type("NaN")
        phone.see("Save")
        phone.compose.onNode(hasText("Save")).assertIsNotEnabled()
    }

    @Test
    fun aLateAnswerDoesNotOverwriteNewerTyping() {
        phone.launch()
        phone.goTab("Goals")
        phone.tap("New goal")
        phone.type("Open a bakery")
        phone.tap("Next")
        phone.see("By when?")
        val (first, second) = CountDownLatch(1) to CountDownLatch(1)
        holdTheDesk("first", first)
        phone.type("Dec 2028")
        holdTheDesk("second", second)
        phone.type("Dec 2029")
        first.countDown()
        Thread.sleep(A_LATE_NOTICE)
        phone.compose.onNode(hasSetTextAction()).assertTextContains("Dec 2029")
        second.countDown()
        phone.wait("both lines") { panel().home.offers.size == 2 }
        phone.compose.onNode(hasSetTextAction()).assertTextContains("Dec 2029")
    }

    private fun holdTheDesk(name: String, until: CountDownLatch) = phone.scenario.onActivity {
        phone.app.desk.act(name) { life, today ->
            until.await()
            life.add(name, today, today)
        }
    }

    @Test
    fun aDraftThatCannotBeKeptIsToldAndDoesNotCloseTheApp() {
        File(phone.app.noBackupFilesDir, "state").writeText("in the way")
        phone.app.begin()
        phone.launch()
        phone.goTab("Goals")
        phone.tap("New goal")
        phone.type("Open a bakery")
        phone.tapNamed("Close")
        phone.see("What do you want in a few years?")
        phone.see("state")
    }

    @Test
    fun aClockThatWasAYearAheadIsToldOnceAndLosesNothing() {
        phone.has("Buy film")
        val log = File(phone.app.filesDir, "life/events/${phone.device()}").walk().first { it.extension == "jsonl" }
        val inAYear = Instant.now().plus(365, ChronoUnit.DAYS).truncatedTo(ChronoUnit.MILLIS)
        val id = DateTimeFormatter.ISO_INSTANT.format(inAYear) + "/0/${phone.device()}"
        val task = """{"type":"task","text":"Call Anna","state":"open","day":"${phone.today}"}"""
        log.appendText("""{"id":"$id","by":"me","do":"set","kind":"entry","ref":"anna","fields":$task}""" + "\n")
        phone.app.begin()
        phone.launch()
        phone.see("The clock of this phone was about a year ahead. 1 change from then now counts as made today.")
        phone.see("Call Anna")
        assertNull(phone.app.vault.real().putRightAfterAWrongClock())
    }
}
