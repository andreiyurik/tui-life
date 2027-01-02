package app.life.panel

import android.Manifest
import androidx.compose.ui.test.hasScrollAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.onFirst
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeUp
import app.life.core.CardState
import app.life.core.RequestState
import app.life.core.UndoState
import app.life.core.newIdOfARequest
import app.life.panel.data.Correction
import app.life.panel.data.Draft
import app.life.panel.data.SECOND_TAP
import app.life.panel.speech.Heard
import java.io.File
import java.time.LocalDate
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test

private const val AN_UNDO_TAKES = 8_000L

class AskedTest {
    private val phone = Phone()

    @get:Rule
    val rules = phone.rules

    private val speech get() = phone.app.speech as SpokenAloud

    @Before
    fun joinTheLaptop() {
        phone.allow(Manifest.permission.RECORD_AUDIO, Manifest.permission.CAMERA, "android.permission.ACCESS_LOCAL_NETWORK")
        assertTrue("No sample laptop answers: run scripts/test-on-device", SampleLaptop.isThere())
        SampleLaptop.ask("stay")
        phone.launch()
        phone.go("Laptop")
        phone.tap("Type the code")
        phone.type(SampleLaptop.ask("code"))
        phone.tapExactly("Join")
        waitLong("the join") { phone.shows(hasText("Joined")) }
        phone.tap("Open today")
    }

    @After
    fun leaveTheLaptop() {
        if (SampleLaptop.isThere()) SampleLaptop.ask("away")
    }

    private fun waitLong(what: String, within: Long = ANSWERS_WITHIN, isReady: () -> Boolean) =
        phone.compose.waitUntil(conditionDescription = what, timeoutMillis = within, condition = isReady)

    private fun seeLong(text: String) = waitLong("see $text") { phone.shows(hasText(text, substring = true)) }

    private fun answer(button: String) {
        lookFurtherUntil(button)
        phone.compose.mainClock.advanceTimeBy(1_000)
        phone.tapExactly(button)
    }

    private fun lookFurtherUntil(button: String) = phone.wait("the end of the card") {
        val isThere = phone.shows(hasText(button))
        if (!isThere) phone.compose.onAllNodes(hasScrollAction()).onFirst().performTouchInput { swipeUp() }
        isThere
    }

    private fun openLife() {
        SampleLaptop.ask("open")
        waitLong("an open Life that says where words go") {
            phone.app.desk.asked.conversation.value.destination?.run { isOpen && goes.isNotBlank() } == true
        }
    }

    private fun say(words: String) {
        phone.tap("Speak")
        phone.wait("the microphone") { speech.isListening }
        phone.scenario.onActivity { speech.hear(Heard.Words(words, areAll = true)) }
        phone.see("You said")
    }

    private fun send(words: String) {
        say(words)
        phone.tapExactly("Send")
        phone.see("Asked")
    }

    private fun lines() = phone.app.desk.asked.conversation.value.lines

    private fun openCards() = lines().flatMap { it.cards }.filter { it.state == CardState.OPEN }

    private fun sendInTheBackground(words: String) {
        val draft = Draft(newIdOfARequest(), words)
        phone.wait("the send of $words") {
            var isTaken = false
            phone.scenario.onActivity { isTaken = phone.app.desk.asked.send(draft, null, null, {}, {}) }
            isTaken
        }
        Thread.sleep(2 * SECOND_TAP)
    }

    private fun isInSight(text: String) =
        phone.compose.onAllNodes(hasText(text)).fetchSemanticsNodes().any { it.boundsInRoot.height > 0 }

    private fun hasHere(text: String) = File(phone.app.filesDir, "life/events").walk()
        .any { it.extension == "jsonl" && text in it.readText() }

    @Test
    fun aCardIsAnsweredHereAndTheWholeRequestIsTakenBackAndDoneAgain() {
        openLife()
        say("I had a coffee and have to see the dentist")
        phone.see("Local model on desktop")
        phone.see("What you ask stays on your laptop")
        phone.tapExactly("Send")
        seeLong("Save these 2 changes?")
        phone.see("4.50 USD")
        phone.see("Call the dentist")
        assertFalse(SampleLaptop.has("4.50"))
        answer("Save")
        seeLong("Undo")
        waitLong("the payment here") { SampleLaptop.has("4.50") && hasHere("4.50") }
        phone.tapExactly("Undo")
        phone.see("Taken back")
        waitLong("the undo on the laptop", AN_UNDO_TAKES) { "nothing found" in SampleLaptop.ask("run", "find", "dentist") }
        phone.seeNo("The laptop has not got it yet")
        phone.tapExactly("Redo")
        seeLong("Undo")
        assertEquals("1", SampleLaptop.ask("heard"))
    }

    @Test
    fun aRefusedCardSaysForGoodWhatWasNotSaved() {
        openLife()
        send("A coffee, I think")
        seeLong("Save this?")
        phone.checkActions("A card")
        assertFalse(phone.shows(hasText("Take back")))
        answer("Do not")
        phone.see("Not saved: coffee")
        phone.see("That is all I did.")
        assertTrue(phone.shows(hasText("Not saved")))
        phone.checkActions("Asked")
        phone.restart()
        phone.go("Asked")
        seeLong("Not saved: coffee")
        assertFalse(SampleLaptop.has("4.50"))
    }

    @Test
    fun aLongCardIsAnsweredOnlyAfterItsEndWasOnTheScreen() {
        openLife()
        send("All my shopping")
        seeLong("Save these 12 changes?")
        phone.see("In all 84 USD")
        assertFalse(phone.shows(hasText("Save")))
        phone.see("Show the rest")
        lookFurtherUntil("Save")
        phone.see("12.50 USD")
        answer("Save")
        waitLong("the payments") { SampleLaptop.has("12.50") }
    }

    @Test
    fun thePhoneSaysWhichOfTheTwoIsMissingAndTheWordsGoWhenBothAreBack() {
        seeClosedLife()
        SampleLaptop.ask("away")
        phone.restart()
        phone.go("Asked")
        seeLong("desktop is not reachable")
        phone.see("life sync")
        phone.see("see the dentist")
        SampleLaptop.ask("stay")
        phone.tap("Try now")
        seeLong("Life is closed on desktop")
        SampleLaptop.ask("open")
        seeLong("May it be sent on?")
        phone.see("What you ask stays on your laptop")
        assertEquals("0", SampleLaptop.ask("heard"))
        phone.tapExactly("Send it on")
        seeLong("That is all I did.")
        phone.see("Call the dentist")
        assertEquals("1", SampleLaptop.ask("heard"))
    }

    private fun seeClosedLife() {
        send("I have to see the dentist")
        seeLong("Life is closed on desktop")
        phone.see("Waiting for Life to open on the laptop")
    }

    @Test
    fun wordsThatWaitCanBeTakenBackAndAreThenNeverDone() {
        seeClosedLife()
        phone.tapExactly("Take back")
        seeLong("Keep as a task")
        openLife()
        Thread.sleep(3_000)
        assertEquals("0", SampleLaptop.ask("heard"))
        phone.tapExactly("Keep as a task")
        phone.see("Kept as a task")
        phone.see("Nothing asked yet")
    }

    @Test
    fun wordsThatWaitForAnOpenLifeBecomeATaskInOneTap() {
        seeClosedLife()
        phone.tapExactly("Keep as a task")
        seeLong("Nothing asked yet")
        waitLong("the task on the laptop") { "1 found" in SampleLaptop.ask("run", "find", "dentist") || SampleLaptop.has("see the dentist") }
        openLife()
        Thread.sleep(3_000)
        assertEquals("0", SampleLaptop.ask("heard"))
    }

    @Test
    fun aLineSentFromAnotherDayKeepsItsDayBesideItAndLeavesTheUnfinishedLineAlone() {
        phone.tap("Write")
        phone.type("Ask Anna about the 3")
        phone.closeSheet()
        phone.go("Days")
        phone.tapNamed("Wednesday, 30 December")
        phone.tap("Add on this day")
        phone.type("Put the 2 big boxes and the 3 small ones away")
        phone.tapExactly("Send")
        phone.see("Asked")
        phone.see("Put the 2 big boxes and the 3 small ones away")
        phone.see("for Wednesday, 30 December")
        phone.goTab("Today")
        phone.tap("Write")
        phone.see("Ask Anna about the 3")
    }

    @Test
    fun aSecondQuestionPointsToTheFirstAndIsShort() {
        openLife()
        send("A coffee, I think")
        seeLong("Save this?")
        sendInTheBackground("All my shopping")
        seeLong("Answer the question above first")
        phone.see("Not answered: 12 changes")
        phone.tap("Answer the question above first")
        phone.wait("the first question in sight") { isInSight("Save this?") }
        answer("Do not")
        seeLong("Save these 12 changes?")
    }

    @Test
    fun aNewQuestionOpensAtItsBeginningAlsoWhenThePageWasScrolled() {
        openLife()
        repeat(3) { sendInTheBackground("All my dentists, number $it") }
        waitLong("the answers") { lines().count { it.undo == UndoState.UNDO } == 3 }
        phone.go("Asked")
        sendInTheBackground("All my shopping")
        seeLong("Save these 12 changes?")
        lookFurtherUntil("Save")
        sendInTheBackground("A coffee, I think")
        waitLong("both questions") { lines().count { it.state == RequestState.WaitsForYourYes } == 2 }
        answer("Save")
        seeLong("Save this?")
        phone.wait("the beginning of the next question") { isInSight("Save this?") }
    }

    @Test
    fun aHiddenRequestComesBackAndKeepsItsUndo() {
        openLife()
        send("I have to see the dentist")
        waitLong("Undo") { phone.shows(hasText("Undo")) }
        phone.tapExactly("Hide")
        phone.see("Nothing asked yet")
        phone.see("Hidden. Nothing in your data changed")
        phone.tapExactly("Undo")
        phone.see("I have to see the dentist")
        assertTrue(SampleLaptop.has("Call the dentist"))
    }

    @Test
    fun aCorrectionThatIsSentLeavesAnUnfinishedOneOfAnotherCardAlone() {
        openLife()
        send("All my shopping then a coffee")
        waitLong("both cards") { openCards().size == 2 }
        Thread.sleep(2 * SECOND_TAP)
        val (first, second) = openCards()
        val desk = phone.app.desk
        val unfinished = Draft(newIdOfARequest(), "only the bread")
        phone.scenario.onActivity {
            desk.keepCorrection(first.card, unfinished)
            desk.send(Draft(newIdOfARequest(), "A dentist"), null, Correction(lines().first().id, second.card), {}, {})
            desk.keepCorrection(second.card, Draft(newIdOfARequest(), ""))
        }
        waitLong("the refused card") { openCards().map { it.card } == listOf(first.card) }
        assertEquals(unfinished, desk.correctionOf(first.card))
    }

    @Test
    fun aBetterVersionRefusesTheOldCardOnlyWhenItIsSent() {
        openLife()
        send("A coffee, I think")
        seeLong("Save this?")
        phone.tapExactly("Correct")
        phone.see("Say it better")
        phone.closeSheet()
        phone.see("Save this?")
        phone.tapExactly("Correct")
        phone.type("coffee 5.50 usd")
        phone.see("5.50 USD")
        answer("Save")
        seeLong("Not saved: coffee")
        waitLong("the better one") { SampleLaptop.has("5.50") }
        assertFalse(SampleLaptop.has("4.50"))
    }

    @Test
    fun aBetterVersionOfALineOfAnotherDayStaysOnThatDay() {
        openLife()
        phone.go("Days")
        phone.tapNamed("Wednesday, 30 December")
        phone.tap("Add on this day")
        phone.type("A coffee for the 2 of us, I think")
        phone.tapExactly("Send")
        seeLong("Save this?")
        phone.tapExactly("Correct")
        phone.type("A coffee for the 3 of us, I think")
        phone.tapExactly("Send")
        val better = { lines().singleOrNull { it.words == "A coffee for the 3 of us, I think" } }
        waitLong("the better one") { better() != null }
        assertEquals(LocalDate.of(2026, 12, 30), better()?.planned)
    }

    @Test
    fun aCorrectionLeavesTheUnfinishedLineAloneAndIsNotLostItself() {
        openLife()
        send("A coffee, I think")
        seeLong("Save this?")
        phone.app.desk.run { keep(draft.copy(words = "Buy a boat")) }
        phone.tapExactly("Correct")
        phone.type("coffee 5.50 usd")
        phone.see("5.50 USD")
        phone.closeSheet()
        assertEquals("Buy a boat", phone.app.desk.draft.words)
        phone.tapExactly("Correct")
        phone.see("coffee 5.50 usd")
        phone.see("5.50 USD")
        phone.tapExactly("Save")
        seeLong("Not saved: coffee")
        phone.tap("Write")
        phone.see("Buy a boat")
    }

    @Test
    fun aCardThatCameUnderASheetIsAnsweredOnceTheSheetIsClosed() {
        openLife()
        SampleLaptop.ask("close")
        waitLong("a closed Life") { phone.app.desk.asked.conversation.value.destination?.isOpen == false }
        send("A coffee, I think")
        phone.tap("Speak")
        phone.wait("the microphone") { speech.isListening }
        SampleLaptop.ask("open")
        waitLong("the card") { phone.app.desk.asked.conversation.value.question != null }
        phone.compose.waitForIdle()
        Thread.sleep(1_000)
        phone.closeSheet()
        phone.see("Save this?")
        phone.wait("Save") { phone.shows(hasText("Save")) }
        assertFalse(phone.shows(hasText("Show the rest")))
        answer("Save")
        waitLong("the payment") { SampleLaptop.has("4.50") }
    }

    @Test
    fun whatIsDoneAlreadyStaysInSightWhileAQuestionWaits() {
        openLife()
        send("I have to see the dentist then a coffee")
        seeLong("Save this?")
        seeLong("That is all I did.")
        phone.see("Call the dentist, new task")
        assertFalse(phone.shows(hasText("Take back")))
        waitLong("Undo") { phone.shows(hasText("Undo")) }
        assertFalse(phone.shows(hasText("Not answered", substring = true)))
        phone.tapExactly("Undo")
        phone.see("Redo")
        phone.see("Save this?")
    }

    @Test
    fun aQuestionIsToldOnTodayAndOneTapAway() {
        openLife()
        send("A coffee, I think")
        phone.goTab("Today")
        seeLong("Needs your answer")
        phone.tap("Needs your answer")
        phone.see("Save this?")
    }
}
