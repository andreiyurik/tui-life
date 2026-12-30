package app.life.panel

import android.app.Application
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.viewModelScope
import app.life.core.DayPage
import app.life.core.Life
import app.life.core.LifeException
import app.life.core.Moment
import app.life.core.Panel
import app.life.core.Understanding
import app.life.panel.data.ReminderChoice
import app.life.panel.reminder.Reminders
import java.time.LocalDate
import java.time.ZoneId
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.receiveAsFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

private const val CHOSEN_DAY = "chosen_day"

data class Screen(
    val panel: Panel? = null,
    val day: DayPage? = null,
    val showsSamples: Boolean = false,
    val reminder: ReminderChoice = ReminderChoice.Undecided,
    val failure: String? = null,
)

enum class StepBack { None, Undo, Redo }

data class Notice(val text: String, val stepBack: StepBack = StepBack.None)

class LifeModel(app: Application, private val saved: SavedStateHandle) : AndroidViewModel(app) {
    private val life = app as LifeApp
    private val oneAtATime: CoroutineDispatcher = Dispatchers.IO.limitedParallelism(1)
    private val screens = MutableStateFlow(Screen())
    private val told = Channel<Notice>(Channel.BUFFERED)

    val screen: StateFlow<Screen> = screens.asStateFlow()
    val notices: Flow<Notice> = told.receiveAsFlow()

    fun refresh() {
        viewModelScope.launch { load() }
    }

    fun openDay(day: LocalDate) {
        saved[CHOSEN_DAY] = day.takeIf { it != life.today() }?.toString()
        refresh()
    }

    fun act(
        onDone: () -> Unit = {},
        onRefused: ((String) -> Unit)? = null,
        work: (Life, LocalDate) -> String,
    ) = run(StepBack.Undo, onDone, onRefused, work)

    fun undo() = run(StepBack.Redo) { life, _ -> life.undo() }

    fun redo() = run(StepBack.Undo) { life, _ -> life.redo() }

    suspend fun understand(text: String, planned: LocalDate): Understanding = withContext(oneAtATime) {
        try {
            current().understand(text, planned, life.today())
        } catch (_: LifeException) {
            Understanding(null, null, emptyList())
        }
    }

    fun showSamples(isShown: Boolean) {
        viewModelScope.launch {
            withContext(oneAtATime) {
                if (!isShown) life.vault.forgetSample()
                life.settings.showsSamples = isShown
            }
            load()
        }
    }

    fun chooseReminder(choice: ReminderChoice) {
        life.settings.reminder = choice
        val reminders = Reminders(life)
        if (choice == ReminderChoice.On) reminders.schedule() else reminders.cancel()
        screens.update { it.copy(reminder = choice) }
    }

    fun tell(text: String) {
        told.trySend(Notice(text))
    }

    private fun run(
        stepBack: StepBack,
        onDone: () -> Unit = {},
        onRefused: ((String) -> Unit)? = null,
        work: (Life, LocalDate) -> String?,
    ) {
        viewModelScope.launch {
            try {
                val said = withContext(oneAtATime) { work(current(), life.today()) }
                load()
                told.send(if (said == null) Notice("Nothing to change") else Notice(said, stepBack))
                onDone()
            } catch (error: LifeException.Refused) {
                load()
                if (onRefused == null) tell(error.reason) else onRefused(error.reason)
            }
        }
    }

    private fun current(): Life =
        if (life.settings.showsSamples) life.vault.sample(life.today()) else life.vault.real()

    private suspend fun load() {
        val next = withContext(oneAtATime) {
            val today = life.today()
            val chosen = saved.get<String>(CHOSEN_DAY)?.let(LocalDate::parse) ?: today
            val showsSamples = life.settings.showsSamples
            val screen = Screen(showsSamples = showsSamples, reminder = life.settings.reminder)
            try {
                screen.copy(panel = current().panel(today), day = current().day(chosen, Moment(today, 0, ZoneId.systemDefault().id, 0)))
            } catch (error: LifeException.Refused) {
                screen.copy(failure = error.reason)
            }
        }
        screens.value = next
    }
}
