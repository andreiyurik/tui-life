package app.life.panel.data

import app.life.core.AskedLine
import app.life.core.AssistantInterface
import app.life.core.CardState
import app.life.core.CardToAnswer
import app.life.core.Life
import app.life.core.LifeException
import app.life.core.Moment
import app.life.core.NowPage
import app.life.core.Panel
import app.life.core.Said
import app.life.core.StepBack
import app.life.core.newIdOfARequest
import app.life.panel.reminder.Reminders
import app.life.panel.sync.Rounds
import java.time.LocalDate
import java.time.ZonedDateTime
import java.time.temporal.ChronoField
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

private const val SECONDS_IN_A_MINUTE = 60
const val SECOND_TAP = 300L
private const val SCREEN_FOLLOWS = 100L
private const val AFTER_A_SAVE = 2_000L

data class Shown(
    val panel: Panel? = null,
    val now: NowPage? = null,
    val showsSamples: Boolean = false,
    val reminder: ReminderChoice = ReminderChoice.Undecided,
    val failure: String? = null,
)

class Notice(val text: String, val back: StepBack = StepBack.Nothing, val bringBack: (() -> Boolean)? = null)

class Visit(val number: Int, val isInSamples: Boolean)

fun ZonedDateTime.toMoment() = Moment(
    day = toLocalDate(),
    minute = get(ChronoField.MINUTE_OF_DAY),
    zone = zone.id,
    minutesFromGreenwich = offset.totalSeconds / SECONDS_IN_A_MINUTE,
)

class LifeDesk(
    private val vault: Vault,
    val settings: Settings,
    private val reminders: Reminders,
    rounds: Rounds,
    private val clock: () -> ZonedDateTime,
) {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private val oneAtATime = Dispatchers.IO.limitedParallelism(1)
    private val shownNow = MutableStateFlow(Shown(showsSamples = settings.showsSamples))
    private val noticeNow = MutableStateFlow<Notice?>(null)
    private val leavingNow = MutableStateFlow(emptySet<String>())
    private val beingDone = mutableSetOf<Any>()
    private var stillLeaving = 0
    private var passingOn: Job? = null

    private var sampleDraft = Draft("", "")
    private var isInFront = false

    val laptops = LaptopDesk(scope, rounds, vault::link, vault::real, ::load, ::tell)
    val asked = AssistantDesk(scope, laptops, vault::assistant, { clock().toMoment() }, ::once, ::tell)

    val draft: Draft
        get() {
            if (visit.isInSamples) return sampleDraft
            val kept = settings.draft ?: return Draft(newIdOfARequest(), "")
            if (!hasAsked(kept)) return kept
            settings.draft = null
            return Draft(newIdOfARequest(), "")
        }

    fun keep(draft: Draft) {
        if (visit.isInSamples) sampleDraft = draft else settings.draft = draft.takeIf { it.words.isNotBlank() }
    }

    fun correctionOf(card: String): Draft? = settings.corrections[card]

    fun keepCorrection(card: String, draft: Draft) {
        val cards = asked.conversation.value.lines.flatMap(AskedLine::cards)
        val open = cards.filter { it.state == CardState.OPEN }.map(CardToAnswer::card)
        val known = settings.corrections.filterKeys { card !in open || it in open }
        settings.corrections = if (draft.words.isBlank()) known - card else known + (card to draft)
    }

    fun send(
        draft: Draft,
        planned: LocalDate?,
        corrects: Correction?,
        onSent: () -> Unit,
        onRefused: (String) -> Unit,
    ): Boolean {
        corrects?.let { keepCorrection(it.card, draft) }
        settings.putOnTheDisk()
        return asked.send(draft, planned, corrects, onSent, onRefused)
    }

    private fun hasAsked(draft: Draft): Boolean = try {
        vault.assistant().hasAsked(draft.id, draft.words)
    } catch (_: LifeException.Refused) {
        false
    }

    var visit = Visit(0, settings.showsSamples)
        private set

    val shown: StateFlow<Shown> = shownNow.asStateFlow()
    val notice: StateFlow<Notice?> = noticeNow.asStateFlow()
    val leaving: StateFlow<Set<String>> = leavingNow.asStateFlow()

    fun refresh() {
        scope.launch {
            load()
            if (!visit.isInSamples && shownNow.value.failure == null) laptops.meet()
        }
    }

    fun comeToTheFront() {
        isInFront = true
        refresh()
        if (!visit.isInSamples) asked.stayInTouch()
    }

    fun leave() {
        isInFront = false
        val isWaiting = asked.conversation.value.lines.any(AskedLine::isStillOpen)
        laptops.leave(isSaving = isWaiting || beingDone.isNotEmpty() || stillLeaving > 0)
        asked.leave()
    }

    suspend fun <Answer> ask(question: (Life, Moment) -> Answer): Answer = visit.let { here ->
        withContext(oneAtATime) { question(lifeOf(here), clock().toMoment()) }
    }

    suspend fun <Answer> askTheAssistant(question: (AssistantInterface, Moment) -> Answer): Answer = visit.let { here ->
        withContext(oneAtATime) {
            val now = clock()
            val assistant = if (here.isInSamples) vault.sampleAssistant(now.toLocalDate()) else vault.assistant()
            question(assistant, now.toMoment())
        }
    }

    fun once(what: Any, work: suspend () -> Unit): Boolean {
        val isFirst = beingDone.add(what)
        if (isFirst) {
            scope.launch {
                work()
                delay(SECOND_TAP)
                beingDone.remove(what)
            }
        }
        return isFirst
    }

    fun act(
        what: Any,
        onDone: () -> Unit = {},
        onRefused: (String) -> Unit = ::tell,
        goesAfter: Long = AFTER_A_SAVE,
        work: (Life, LocalDate) -> Said,
    ) = carryOutWith(what, { ask { life, moment -> work(life, moment.day) } }, onRefused, goesAfter) { said ->
        noticeNow.value = Notice(said.text, said.back)
        onDone()
    }

    fun letTheAssistant(
        what: Any,
        onDone: () -> Unit = {},
        onRefused: (String) -> Unit = ::tell,
        work: (AssistantInterface, Moment) -> Said,
    ) = carryOutWith(what, { askTheAssistant(work) }, onRefused, goesAfter = 0) { said ->
        noticeNow.value = Notice(said.text, said.back)
        onDone()
    }

    fun letGo(row: String, onDone: () -> Unit = {}, work: (Life, LocalDate) -> Said) {
        if (row in leavingNow.value) return
        leavingNow.update { it + row }
        stillLeaving++
        val here = visit
        scope.launch {
            val told = try {
                val said = ask { life, moment -> work(life, moment.day) }
                if (here === visit) onDone()
                Notice(said.text, said.back)
            } catch (error: LifeException.Refused) {
                Notice(error.reason)
            }
            delay(SECOND_TAP)
            stillLeaving--
            load()
            passOn()
            if (here === visit && stillLeaving == 0) noticeNow.value = told
        }
    }

    fun <Answer> carryOut(
        what: Any,
        work: (Life, LocalDate) -> Answer,
        onRefused: (String) -> Unit,
        onDone: (Answer) -> Unit,
    ): Boolean = carryOutWith(what, { ask { life, moment -> work(life, moment.day) } }, onRefused, onDone = onDone)

    private fun <Answer> carryOutWith(
        what: Any,
        work: suspend () -> Answer,
        onRefused: (String) -> Unit,
        goesAfter: Long = AFTER_A_SAVE,
        onDone: (Answer) -> Unit,
    ): Boolean {
        val here = visit
        return once(what) {
            val then: () -> Unit = try {
                val answer = work();
                { onDone(answer) }
            } catch (error: LifeException.Refused) {
                { onRefused(error.reason) }
            }
            load()
            passOn(goesAfter)
            if (here === visit) then()
        }
    }

    fun undo(change: String? = null, onDone: () -> Unit = {}) = stepThrough(onDone) { it.undo(change) }

    fun step(back: StepBack) = when (back) {
        is StepBack.Undo -> undo(back.change)
        is StepBack.Redo -> stepThrough { it.redo(back.change) }
        StepBack.Nothing -> true
    }

    private fun stepThrough(onDone: () -> Unit = {}, step: (Life) -> Said) =
        act(StepBack::class, onDone, goesAfter = 0) { life, _ -> step(life) }

    fun tell(text: String) {
        noticeNow.value = Notice(text)
    }

    fun hide(line: AskedLine) {
        fun turn(isHidden: Boolean, onDone: () -> Unit = {}) = asked.act(line.id, onDone) { hide(line.id, isHidden) }
        turn(isHidden = true) {
            noticeNow.value = Notice("Hidden. Nothing in your data changed", bringBack = { turn(isHidden = false) })
        }
    }

    fun forget(notice: Notice?) {
        noticeNow.compareAndSet(notice, null)
    }

    fun showSamples(isShown: Boolean) {
        visit = Visit(visit.number + 1, isShown)
        settings.showsSamples = isShown
        sampleDraft = Draft("", "")
        if (isShown) asked.leave() else if (isInFront) asked.stayInTouch()
        noticeNow.value = null
        leavingNow.value = emptySet()
        shownNow.value = Shown(showsSamples = isShown, reminder = settings.reminder)
        scope.launch {
            withContext(oneAtATime) { if (!isShown) vault.forgetSample() }
            load()
        }
    }

    fun chooseReminder(choice: ReminderChoice) {
        settings.reminder = choice
        if (choice == ReminderChoice.On) reminders.schedule() else reminders.cancel()
        shownNow.update { it.copy(reminder = choice) }
    }

    private fun lifeOf(visit: Visit): Life =
        if (visit.isInSamples) vault.sample(clock().toLocalDate()) else vault.real()

    private fun passOn(after: Long = AFTER_A_SAVE) {
        if (visit.isInSamples || !laptops.partner.value.hasWaiting) return
        passingOn?.cancel()
        passingOn = scope.launch {
            delay(after)
            laptops.meet()
        }
    }

    private suspend fun load() {
        if (stillLeaving > 0) return
        val here = visit
        val shown = Shown(showsSamples = here.isInSamples, reminder = settings.reminder)
        var clock: String? = null
        val read = try {
            ask { life, moment ->
                clock = life.putRightAfterAWrongClock()
                val panel = life.panel(moment.day)
                laptops.look(moment.day)
                shown.copy(panel = panel, now = life.now(moment))
            }
        } catch (error: LifeException.Refused) {
            shown.copy(failure = error.reason)
        }
        if (here === visit && stillLeaving == 0) {
            shownNow.value = read
            clock?.let(::tell)
            val gone = leavingNow.value
            scope.launch {
                delay(SCREEN_FOLLOWS)
                leavingNow.update { it - gone }
            }
            if (!here.isInSamples && read.failure == null) asked.look()
        }
    }
}
