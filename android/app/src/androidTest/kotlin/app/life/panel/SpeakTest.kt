package app.life.panel

import android.Manifest
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasText
import app.life.panel.speech.Heard
import app.life.panel.speech.Way
import app.life.panel.speech.WhyNothing
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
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
        assertEquals("", phone.app.desk.draft)
    }

    @Test
    fun withoutALaptopOtherWordsAreKeptAsATaskAndThePhoneSaysWhy() {
        hearing().saying("Move the dentist to Friday")
        phone.see("To ask an assistant, join your laptop in the menu")
        assertFalse(phone.shows(hasText("Send")))
        phone.tap("Keep as a task")
        phone.see("Added task")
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
        phone.tapExactly("Save")
        phone.see("Undo")
        assertFalse(panel().isEmpty)
    }
}
