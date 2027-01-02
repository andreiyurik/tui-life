package app.life.panel.data

import app.life.core.AskedLine
import app.life.core.AssistantInterface
import app.life.core.Destination
import app.life.core.LifeException
import app.life.core.LinkException
import app.life.core.Moment
import app.life.core.RequestState
import app.life.core.UndoState
import java.io.Serializable
import java.time.LocalDate
import kotlin.time.Duration.Companion.seconds
import kotlin.time.TimeSource
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull

private const val SHORTEST_PAUSE = 2_000L
private const val LONGEST_PAUSE = 60_000L
private val A_TALK_WITHOUT_NEWS_TAKES = 1.seconds

data class Correction(val request: String, val card: String) : Serializable

data class Conversation(
    val lines: List<AskedLine> = emptyList(),
    val destination: Destination? = null,
    val trouble: LinkException? = null,
    val hasTalked: Boolean = false,
) {
    val question: AskedLine? get() = lines.firstOrNull { it.state == RequestState.WaitsForYourYes }
}

class AssistantDesk(
    private val scope: CoroutineScope,
    private val laptops: LaptopDesk,
    private val assistant: () -> AssistantInterface,
    private val moment: () -> Moment,
    private val once: (Any, suspend () -> Unit) -> Boolean,
    private val tell: (String) -> Unit,
) {
    private val conversationNow = MutableStateFlow(Conversation())
    private val wakeUp = Channel<Unit>(Channel.CONFLATED)
    private var talking: Job? = null

    val conversation: StateFlow<Conversation> = conversationNow.asStateFlow()

    fun stayInTouch() {
        if (talking?.isActive == true) return
        talking = scope.launch {
            laptops.partner.map { it.laptop?.name }.distinctUntilChanged().collectLatest {
                if (it != null) talkOn() else talk(waits = false)
            }
        }
    }

    fun leave() {
        talking?.cancel()
        talking = null
        scope.launch(Dispatchers.IO) { assistant().leave() }
    }

    fun tryNow() {
        wakeUp.trySend(Unit)
    }

    suspend fun look() {
        try {
            val (lines, destination) = withContext(Dispatchers.IO) {
                assistant().run { lines(moment().day) to destination() }
            }
            conversationNow.update { it.copy(lines = lines, destination = destination) }
        } catch (error: LifeException.Refused) {
            tell(error.reason)
        } catch (error: LinkException) {
            conversationNow.update { it.copy(trouble = error) }
        }
    }

    suspend fun passOnWhatWaits() {
        look()
        if (conversationNow.value.lines.any { it.isStillOpen }) talk(waits = false)
    }

    fun send(
        draft: Draft,
        planned: LocalDate?,
        corrects: Correction?,
        onSent: () -> Unit,
        onRefused: (String) -> Unit,
    ) = act(AskedLine::class, onSent, onRefused) {
        ask(draft.id, draft.words, planned, conversationNow.value.destination?.goes.orEmpty(), moment())
        corrects?.let { answerCard(it.request, it.card, isYes = false, sawWhole = true) }
    }

    fun act(
        what: Any,
        onDone: () -> Unit = {},
        onRefused: (String) -> Unit = tell,
        work: AssistantInterface.() -> Unit,
    ) = once(what) {
        try {
            withContext(Dispatchers.IO) { assistant().work() }
            onDone()
        } catch (error: LifeException.Refused) {
            onRefused(error.reason)
        }
        look()
        tryNow()
    }

    private suspend fun talkOn() {
        var pause = SHORTEST_PAUSE
        conversationNow.update { it.copy(trouble = null, hasTalked = false) }
        while (true) {
            val began = TimeSource.Monotonic.markNow()
            val before = conversationNow.value
            val hasReached = talk(waits = true)
            val now = conversationNow.value
            val hasNews = now.lines != before.lines || now.destination != before.destination
            if (hasReached && (hasNews || began.elapsedNow() >= A_TALK_WITHOUT_NEWS_TAKES)) {
                pause = SHORTEST_PAUSE
            } else {
                withTimeoutOrNull(pause) { wakeUp.receive() }
                pause = (pause * 2).coerceAtMost(LONGEST_PAUSE)
            }
        }
    }

    private suspend fun talk(waits: Boolean): Boolean {
        var hasReached = false
        val trouble = withContext(Dispatchers.IO) {
            try {
                hasReached = assistant().talk(waits, moment().day)
                null
            } catch (error: LinkException) {
                error
            }
        }
        conversationNow.update { it.copy(trouble = trouble, hasTalked = true) }
        val becameTasks = conversationNow.value.lines.filter(AskedLine::becomesATask)
        look()
        val lines = conversationNow.value.lines
        val isATaskNow = becameTasks.any { before -> lines.none { it.id == before.id } }
        if (isATaskNow || lines.any(AskedLine::isStillToBeShared)) scope.launch { laptops.meet() }
        return hasReached
    }
}

private val AskedLine.isStillToBeShared: Boolean
    get() = undo == UndoState.STILL_COMING || isUndoOnItsWay

val AskedLine.isStillOpen: Boolean
    get() = mayTakeBack || state == RequestState.Stopping || state == RequestState.WaitsForYourYes || isStillToBeShared
