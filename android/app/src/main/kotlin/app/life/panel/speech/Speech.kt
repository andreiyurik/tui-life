package app.life.panel.speech

import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.Bundle
import android.speech.RecognitionListener
import android.speech.RecognizerIntent
import android.speech.SpeechRecognizer
import android.view.inputmethod.InputMethodManager
import java.util.Locale

enum class Way { OnThisPhone, ThroughAService }

enum class WhyNothing { Silence, NotAllowed, NotThisLanguage, NoNetwork, Busy, Other }

sealed interface Heard {
    data class Words(val text: String, val areAll: Boolean) : Heard
    data class Loud(val level: Float) : Heard
    data class Nothing(val why: WhyNothing) : Heard
}

interface Listening {
    fun finish()
    fun cancel()
}

interface Speech {
    val ways: List<Way>
    val languages: List<String>
    fun listen(way: Way, language: String, tell: (Heard) -> Unit): Listening
}

fun nameOfLanguage(tag: String): String {
    val language = Locale.forLanguageTag(tag)
    return language.getDisplayLanguage(language).replaceFirstChar { it.titlecase(language) }
}

private const val QUIET = -2f
private const val FULL_RANGE = 12f

class PhoneSpeech(private val context: Context) : Speech {
    override val ways: List<Way>
        get() = listOfNotNull(
            Way.OnThisPhone.takeIf {
                Build.VERSION.SDK_INT >= Build.VERSION_CODES.S && SpeechRecognizer.isOnDeviceRecognitionAvailable(context)
            },
            Way.ThroughAService.takeIf { SpeechRecognizer.isRecognitionAvailable(context) },
        )

    override val languages: List<String>
        get() {
            val locales = context.resources.configuration.locales
            val ofThePhone = List(locales.size()) { locales[it].toLanguageTag() }
            val keyboards = context.getSystemService(InputMethodManager::class.java)
            val ofTheKeyboard = keyboards.getEnabledInputMethodSubtypeList(null, true).map { it.languageTag }
            return (ofThePhone + ofTheKeyboard).filter(String::isNotBlank)
                .distinctBy { Locale.forLanguageTag(it).language }
        }

    override fun listen(way: Way, language: String, tell: (Heard) -> Unit): Listening {
        val isOnThisPhone = way == Way.OnThisPhone && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S
        val recognizer = if (isOnThisPhone) {
            SpeechRecognizer.createOnDeviceSpeechRecognizer(context)
        } else {
            SpeechRecognizer.createSpeechRecognizer(context)
        }
        val ear = Ear(recognizer, tell)
        recognizer.setRecognitionListener(ear)
        recognizer.startListening(
            Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH)
                .putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM)
                .putExtra(RecognizerIntent.EXTRA_LANGUAGE, language)
                .putExtra(RecognizerIntent.EXTRA_PARTIAL_RESULTS, true)
                .putExtra(RecognizerIntent.EXTRA_PREFER_OFFLINE, true),
        )
        return ear
    }
}

private class Ear(private val recognizer: SpeechRecognizer, private val tell: (Heard) -> Unit) :
    RecognitionListener, Listening {
    private var isOver = false

    private fun end(heard: Heard?) {
        if (isOver) return
        isOver = true
        recognizer.destroy()
        heard?.let(tell)
    }

    private fun wordsOf(results: Bundle?) =
        results?.getStringArrayList(SpeechRecognizer.RESULTS_RECOGNITION)?.firstOrNull()?.trim().orEmpty()

    override fun finish() {
        if (!isOver) recognizer.stopListening()
    }

    override fun cancel() = end(null)

    override fun onPartialResults(partialResults: Bundle?) {
        val words = wordsOf(partialResults)
        if (!isOver && words.isNotEmpty()) tell(Heard.Words(words, areAll = false))
    }

    override fun onResults(results: Bundle?) {
        val words = wordsOf(results)
        end(if (words.isEmpty()) Heard.Nothing(WhyNothing.Silence) else Heard.Words(words, areAll = true))
    }

    override fun onRmsChanged(rmsdB: Float) {
        if (!isOver) tell(Heard.Loud(((rmsdB - QUIET) / FULL_RANGE).coerceIn(0f, 1f)))
    }

    override fun onError(error: Int) = end(
        Heard.Nothing(
            when (error) {
                SpeechRecognizer.ERROR_NO_MATCH, SpeechRecognizer.ERROR_SPEECH_TIMEOUT -> WhyNothing.Silence
                SpeechRecognizer.ERROR_INSUFFICIENT_PERMISSIONS -> WhyNothing.NotAllowed
                SpeechRecognizer.ERROR_LANGUAGE_NOT_SUPPORTED,
                SpeechRecognizer.ERROR_LANGUAGE_UNAVAILABLE -> WhyNothing.NotThisLanguage
                SpeechRecognizer.ERROR_NETWORK, SpeechRecognizer.ERROR_NETWORK_TIMEOUT -> WhyNothing.NoNetwork
                SpeechRecognizer.ERROR_RECOGNIZER_BUSY -> WhyNothing.Busy
                else -> WhyNothing.Other
            },
        ),
    )

    override fun onReadyForSpeech(params: Bundle?) = Unit
    override fun onBeginningOfSpeech() = Unit
    override fun onBufferReceived(buffer: ByteArray?) = Unit
    override fun onEndOfSpeech() = Unit
    override fun onEvent(eventType: Int, params: Bundle?) = Unit
}
