package app.life.panel.data

import android.content.Context
import androidx.core.content.edit
import java.time.LocalDate

private const val SHOWS_SAMPLES = "shows_samples"
private const val REMINDER = "reminder"
private const val REMINDED_ON = "reminded_on"
private const val DRAFT = "draft"
private const val CORRECTED_CARD = "corrected_card"
private const val CORRECTION = "correction"
private const val ALLOWS_A_SPEECH_SERVICE = "allows_a_speech_service"
private const val SPOKEN_LANGUAGE = "spoken_language"

enum class ReminderChoice { Undecided, On, Off }

class Settings(context: Context) {
    private val store = context.getSharedPreferences("settings", Context.MODE_PRIVATE)

    var showsSamples: Boolean
        get() = store.getBoolean(SHOWS_SAMPLES, false)
        set(value) = store.edit { putBoolean(SHOWS_SAMPLES, value) }

    var reminder: ReminderChoice
        get() = ReminderChoice.entries.find { it.name == store.getString(REMINDER, null) }
            ?: ReminderChoice.Undecided
        set(value) = store.edit { putString(REMINDER, value.name) }

    var draft: String
        get() = store.getString(DRAFT, null).orEmpty()
        set(value) = store.edit { putString(DRAFT, value) }

    var correction: Pair<String, String>?
        get() = store.getString(CORRECTED_CARD, null)?.let { it to store.getString(CORRECTION, null).orEmpty() }
        set(value) = store.edit {
            putString(CORRECTED_CARD, value?.first)
            putString(CORRECTION, value?.second)
        }

    var allowsASpeechService: Boolean
        get() = store.getBoolean(ALLOWS_A_SPEECH_SERVICE, false)
        set(value) = store.edit { putBoolean(ALLOWS_A_SPEECH_SERVICE, value) }

    var spokenLanguage: String?
        get() = store.getString(SPOKEN_LANGUAGE, null)
        set(value) = store.edit { putString(SPOKEN_LANGUAGE, value) }

    var remindedOn: LocalDate?
        get() = store.getString(REMINDED_ON, null)?.let(LocalDate::parse)
        set(value) = store.edit { putString(REMINDED_ON, value?.toString()) }
}
