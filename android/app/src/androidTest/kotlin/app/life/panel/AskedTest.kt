package app.life.panel

import android.Manifest
import androidx.compose.ui.test.hasScrollAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.onFirst
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeUp
import app.life.panel.speech.Heard
import java.io.File
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test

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

    private fun waitLong(what: String, isReady: () -> Boolean) =
        phone.compose.waitUntil(conditionDescription = what, timeoutMillis = ANSWERS_WITHIN, condition = isReady)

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
        waitLong("an open Life") { phone.app.desk.asked.conversation.value.destination?.isOpen == true }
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
        answer("Do not")
        phone.see("Not saved: coffee")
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
    fun aCorrectionLeavesTheUnfinishedLineAloneAndIsNotLostItself() {
        openLife()
        send("A coffee, I think")
        seeLong("Save this?")
        phone.app.desk.draft = "Buy a boat"
        phone.tapExactly("Correct")
        phone.type("coffee 5.50 usd")
        phone.see("5.50 USD")
        phone.closeSheet()
        assertEquals("Buy a boat", phone.app.desk.draft)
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
        phone.see("Take back")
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
