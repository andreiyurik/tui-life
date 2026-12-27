package app.life.panel.data

import android.content.Context
import androidx.core.content.edit
import java.time.LocalDate

private const val SHOWS_SAMPLES = "shows_samples"
private const val REMINDER = "reminder"
private const val REMINDED_ON = "reminded_on"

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

    var remindedOn: LocalDate?
        get() = store.getString(REMINDED_ON, null)?.let(LocalDate::parse)
        set(value) = store.edit { putString(REMINDED_ON, value?.toString()) }
}
