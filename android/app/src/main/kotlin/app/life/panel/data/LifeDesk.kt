package app.life.panel.data

import app.life.core.Life
import app.life.core.LifeException
import app.life.core.Moment
import app.life.core.NowPage
import app.life.core.Panel
import app.life.panel.reminder.Reminders
import java.time.LocalDate
import java.time.ZonedDateTime
import java.time.temporal.ChronoField
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.receiveAsFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

private const val SECONDS_IN_A_MINUTE = 60

data class Shown(
    val panel: Panel? = null,
    val now: NowPage? = null,
    val showsSamples: Boolean = false,
    val reminder: ReminderChoice = ReminderChoice.Undecided,
    val failure: String? = null,
)

enum class StepBack { None, Undo, Redo }

data class Notice(val text: String, val stepBack: StepBack = StepBack.None)

fun ZonedDateTime.toMoment() = Moment(
    day = toLocalDate(),
    minute = get(ChronoField.MINUTE_OF_DAY),
    zone = zone.id,
    minutesFromGreenwich = offset.totalSeconds / SECONDS_IN_A_MINUTE,
)

class LifeDesk(
    private val vault: Vault,
    private val settings: Settings,
    private val reminders: Reminders,
    private val clock: () -> ZonedDateTime,
) {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private val oneAtATime = Dispatchers.IO.limitedParallelism(1)
    private val shownNow = MutableStateFlow(Shown())
    private val told = Channel<Notice>(Channel.BUFFERED)

    val shown: StateFlow<Shown> = shownNow.asStateFlow()
    val notices: Flow<Notice> = told.receiveAsFlow()

    fun refresh() {
        scope.launch { load() }
    }

    suspend fun <Answer> ask(question: (Life, Moment) -> Answer): Answer =
        withContext(oneAtATime) { question(current(), clock().toMoment()) }

    fun act(
        onDone: () -> Unit = {},
        onRefused: (String) -> Unit = ::tell,
        isQuiet: Boolean = false,
        work: (Life, LocalDate) -> String,
    ) = run(StepBack.Undo, onDone, onRefused, isQuiet, work)

    fun undo(onDone: () -> Unit = {}) = run(StepBack.Redo, onDone) { life, _ -> life.undo() }

    fun redo() = run(StepBack.Undo) { life, _ -> life.redo() }

    fun tell(text: String) {
        told.trySend(Notice(text))
    }

    fun showSamples(isShown: Boolean) {
        scope.launch {
            withContext(oneAtATime) {
                if (!isShown) vault.forgetSample()
                settings.showsSamples = isShown
            }
            load()
        }
    }

    fun chooseReminder(choice: ReminderChoice) {
        settings.reminder = choice
        if (choice == ReminderChoice.On) reminders.schedule() else reminders.cancel()
        shownNow.update { it.copy(reminder = choice) }
    }

    private fun run(
        stepBack: StepBack,
        onDone: () -> Unit = {},
        onRefused: (String) -> Unit = ::tell,
        isQuiet: Boolean = false,
        work: (Life, LocalDate) -> String?,
    ) {
        scope.launch {
            try {
                val said = ask { life, moment -> work(life, moment.day) }
                load()
                if (!isQuiet) told.send(if (said == null) Notice("Nothing to change") else Notice(said, stepBack))
                onDone()
            } catch (error: LifeException.Refused) {
                load()
                onRefused(error.reason)
            }
        }
    }

    private fun current(): Life =
        if (settings.showsSamples) vault.sample(clock().toLocalDate()) else vault.real()

    private suspend fun load() {
        shownNow.value = withContext(oneAtATime) {
            val shown = Shown(showsSamples = settings.showsSamples, reminder = settings.reminder)
            try {
                val moment = clock().toMoment()
                val life = current()
                shown.copy(panel = life.panel(moment.day), now = life.now(moment))
            } catch (error: LifeException.Refused) {
                shown.copy(failure = error.reason)
            }
        }
    }
}
