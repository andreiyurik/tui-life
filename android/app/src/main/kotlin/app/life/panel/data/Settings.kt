package app.life.panel.data

import android.content.Context
import androidx.core.content.edit
import java.time.LocalDate
import org.json.JSONObject

private const val SHOWS_SAMPLES = "shows_samples"
private const val REMINDER = "reminder"
private const val REMINDED_ON = "reminded_on"
private const val DRAFT = "draft"
private const val CORRECTIONS = "corrections"
private const val ID = "id"
private const val WORDS = "words"
private const val ALLOWS_A_SPEECH_SERVICE = "allows_a_speech_service"
private const val SPOKEN_LANGUAGE = "spoken_language"

enum class ReminderChoice { Undecided, On, Off }

data class Draft(val id: String, val words: String)

class Settings(context: Context) {
    private val store = context.getSharedPreferences("settings", Context.MODE_PRIVATE)

    var showsSamples: Boolean
        get() = store.getBoolean(SHOWS_SAMPLES, false)
        set(value) = store.edit { putBoolean(SHOWS_SAMPLES, value) }

    var reminder: ReminderChoice
        get() = ReminderChoice.entries.find { it.name == store.getString(REMINDER, null) }
            ?: ReminderChoice.Undecided
        set(value) = store.edit { putString(REMINDER, value.name) }

    var draft: Draft?
        get() = store.getString(DRAFT, null)?.let { draftIn(JSONObject(it)) }
        set(value) = store.edit { putString(DRAFT, value?.let(::written)?.toString()) }

    var corrections: Map<String, Draft>
        get() = JSONObject(store.getString(CORRECTIONS, null) ?: "{}").run {
            keys().asSequence().associateWith { draftIn(getJSONObject(it)) }
        }
        set(value) = store.edit { putString(CORRECTIONS, JSONObject(value.mapValues { written(it.value) }).toString()) }

    private fun draftIn(kept: JSONObject) = Draft(kept.getString(ID), kept.getString(WORDS))

    private fun written(draft: Draft) = JSONObject(mapOf(ID to draft.id, WORDS to draft.words))

    fun putOnTheDisk() = store.edit(commit = true) {}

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
