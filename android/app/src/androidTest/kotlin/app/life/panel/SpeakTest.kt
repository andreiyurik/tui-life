package app.life.panel

import android.Manifest
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasText
import app.life.core.Moment
import app.life.panel.speech.Heard
import app.life.panel.speech.Way
import app.life.panel.speech.WhyNothing
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test

class SpeakTest {
    private val phone = Phone()

    @get:Rule
    val rules = phone.rules

    private fun panel() = phone.app.vault.real().panel(phone.today)

    @Before
    fun allowTheMicrophone() = phone.allow(Manifest.permission.RECORD_AUDIO)

    private fun hearing(speech: SpokenAloud = SpokenAloud()): SpokenAloud {
        phone.app.speech = speech
        phone.launch()
        phone.tap("Speak")
        return speech
    }

    private fun SpokenAloud.tell(heard: Heard) {
        phone.wait("the microphone") { isListening }
        phone.scenario.onActivity { hear(heard) }
    }

    private fun SpokenAloud.saying(words: String) = tell(Heard.Words(words, areAll = true))

    @Test
    fun aPlainLineIsUnderstoodOnThePhoneShownAndSavedByATap() {
        val speech = hearing()
        speech.tell(Heard.Words("coffee", areAll = false))
        phone.see("Listening")
        phone.see("coffee")
        phone.checkActions("Listening")
        speech.saying("coffee 4.50 usd")
        phone.see("You said")
        phone.see("4.50 USD")
        phone.checkActions("You said")
        assertTrue(panel().isEmpty)
        phone.tapExactly("Save")
        phone.see("Undo")
        assertFalse(panel().isEmpty)
        assertEquals("", phone.app.desk.draft.words)
    }

    @Test
    fun withoutALaptopOtherWordsAreKeptAsATaskAndThePhoneSaysWhy() {
        hearing().saying("Move the dentist to Friday")
        phone.see("More than a task needs the assistant on your laptop")
        assertFalse(phone.shows(hasText("Send")))
        phone.tap("Keep as a task")
        phone.see("Kept as a task")
    }

    @Test
    fun writeAndSpeakOfferTheSameForALineWithTwoSumsAndNeverOneExpense() {
        val line = "spent 20 on lunch and 5 on the bus"
        val offers = {
            phone.see("Or write one sum per line")
            assertFalse(phone.shows(hasText("Save")) || phone.shows(hasText("Send")))
            phone.shows(hasText("Keep as a task"))
        }
        hearing().saying(line)
        phone.see("You said")
        assertTrue(offers())
        phone.closeSheet()
        phone.tap("Write")
        phone.see(line)
        assertTrue(offers())
        phone.tap("Keep as a task")
        phone.see("Kept as a task")
        assertEquals(listOf(line), panel().home.offers.map { it.text })
        assertEquals("", phone.app.desk.draft.words)
    }

    @Test
    fun aLineThatWasQueuedBeforeLifeWasKilledDoesNotStandReadyToBeSentAgain() {
        val desk = phone.app.desk
        val draft = desk.draft.copy(words = "Move the dentist")
        desk.keep(draft)
        assertEquals("Move the dentist", phone.app.desk.draft.words)
        phone.app.vault.assistant().ask(draft.id, draft.words, null, "", Moment(phone.today, 720, "Europe/London", 0))
        phone.app.begin()
        assertEquals("", phone.app.desk.draft.words)
        assertNotEquals(draft.id, phone.app.desk.draft.id)
        hearing()
        phone.see("Listening")
    }

    @Test
    fun wordsSurviveAClosedSheetAndAClosedApp() {
        val speech = hearing()
        speech.saying("Move the dentist")
        phone.see("You said")
        phone.closeSheet()
        phone.restart()
        phone.tap("Write")
        phone.see("Move the dentist")
        phone.closeSheet()
        phone.tap("Speak")
        phone.see("Move the dentist")
        phone.see("You did not finish this line")
        assertFalse(speech.isListening)
        phone.tap("Say more")
        speech.saying("to Friday")
        phone.see("Move the dentist to Friday")
    }

    @Test
    fun whatWasHeardBeforeTheServiceStoppedStays() {
        val speech = hearing()
        speech.tell(Heard.Words("Move the dentist", areAll = false))
        speech.tell(Heard.Nothing(WhyNothing.NoNetwork))
        phone.see("You said")
        phone.see("Move the dentist")
    }

    @Test
    fun aServiceThatMaySendTheSoundOutIsAskedAboutBeforeItListens() {
        val speech = hearing(SpokenAloud(listOf(Way.ThroughAService)))
        phone.see("Your voice may leave this phone")
        assertFalse(speech.isListening)
        phone.tap("Use the speech service")
        speech.saying("Move the dentist")
        phone.see("You said")
        phone.type("")
        phone.closeSheet()
        phone.tap("Speak")
        phone.see("Listening")
        phone.see("may send the sound out")
        assertEquals(listOf(Way.ThroughAService, Way.ThroughAService), speech.asked.map { it.first })
    }

    @Test
    fun theYesForASpeechServiceIsTakenBackInTheMenu() {
        phone.app.settings.allowsASpeechService = false
        val speech = hearing(SpokenAloud(listOf(Way.ThroughAService)))
        phone.tap("Write instead")
        phone.closeSheet()
        phone.tapNamed("More")
        phone.see("Sun times for")
        phone.seeNo("Speech service")
        phone.closeSheet()
        phone.tap("Speak")
        phone.tap("Use the speech service")
        phone.wait("the microphone") { speech.isListening }
        phone.closeSheet()
        phone.tapNamed("More")
        phone.tap("Speech service")
        phone.closeSheet()
        phone.tap("Speak")
        phone.see("Your voice may leave this phone")
    }

    @Test
    fun aSecondWeightOfADayShowsTheOneItReplaces() {
        val speech = hearing()
        speech.saying("weight 81.4")
        phone.tapExactly("Save")
        phone.tap("Speak")
        speech.saying("weight 80.9")
        phone.see("81.4 kg →")
        phone.see("80.9")
    }

    @Test
    fun aLanguageThePhoneDoesNotHaveIsNotSentToTheServiceBeforeAYes() {
        val speech = hearing(SpokenAloud(listOf(Way.OnThisPhone, Way.ThroughAService), listOf("en-GB", "ru-RU")))
        phone.tapNamed("Language: English. Change")
        phone.wait("Russian") { speech.asked.last() == Way.OnThisPhone to "ru-RU" }
        speech.tell(Heard.Nothing(WhyNothing.NotThisLanguage))
        phone.see("Your voice may leave this phone")
        phone.tap("Write instead")
        phone.wait("the line") { phone.shows(hasContentDescription("Your words")) }
        assertEquals(listOf(Way.OnThisPhone, Way.OnThisPhone), speech.asked.map { it.first })
    }

    @Test
    fun aPhoneWithoutSpeechTakesWrittenWords() {
        hearing(SpokenAloud(emptyList()))
        phone.see("This phone has no speech recognition")
        assertFalse(phone.shows(hasText("Say more")) || phone.shows(hasContentDescription("I have said it")))
        phone.type("coffee 4.50 usd")
        phone.closeSheet()
        phone.tap("Speak")
        phone.see("You did not finish this line. This phone has no speech recognition")
        phone.tapExactly("Save")
        phone.see("Undo")
        assertFalse(panel().isEmpty)
    }
}
