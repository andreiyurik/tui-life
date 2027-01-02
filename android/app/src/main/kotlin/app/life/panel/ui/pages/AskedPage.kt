package app.life.panel.ui.pages

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.relocation.BringIntoViewRequester
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.life.core.AskedLine
import app.life.core.CardState
import app.life.core.CardToAnswer
import app.life.core.ChangeShown
import app.life.core.RequestState
import app.life.core.UndoState
import app.life.panel.data.Conversation
import app.life.panel.data.Correction
import app.life.panel.data.SECOND_TAP
import app.life.panel.ui.LifeActions
import app.life.panel.ui.Sheet
import app.life.panel.ui.Stop
import app.life.panel.ui.parts.ButtonLook
import app.life.panel.ui.parts.Buttons
import app.life.panel.ui.parts.Command
import app.life.panel.ui.parts.DecisionCard
import app.life.panel.ui.parts.Icons
import app.life.panel.ui.parts.LifeButton
import app.life.panel.ui.parts.LinesOf
import app.life.panel.ui.parts.LinkButton
import app.life.panel.ui.parts.PageBody
import app.life.panel.ui.parts.PageHead
import app.life.panel.ui.parts.Picture
import app.life.panel.ui.parts.SeenSoFar
import app.life.panel.ui.parts.inFull
import app.life.panel.ui.parts.inOneLine
import app.life.panel.ui.parts.missing
import app.life.panel.ui.parts.next
import app.life.panel.ui.parts.noting
import app.life.panel.ui.parts.told
import app.life.panel.ui.parts.requestsToday
import app.life.panel.ui.parts.whoAnswers
import app.life.panel.ui.theme.LifeTheme
import app.life.panel.ui.theme.Palette
import app.life.panel.ui.theme.Shape
import app.life.panel.ui.theme.Size
import app.life.panel.ui.theme.Space
import app.life.panel.ui.theme.Type
import java.time.LocalDate
import java.time.LocalDateTime
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

private const val A_NEW_QUESTION_SETTLES = 2 * SECOND_TAP
private const val A_LOOK_FURTHER = 300f
private const val MOST_OUTCOMES = 3
private const val THE_LAPTOP_LETS_IT_GO = "The laptop lets it go first, then it stands in Today."
private const val A_STOP_KEEPS = "Stop leaves what is saved already. You can undo it after that."
private const val YES_IS_ON_ITS_WAY = "Your yes is on its way to the laptop. Nothing is saved yet"

@Composable
fun ColumnScope.AskedPage(today: LocalDate, actions: LifeActions) {
    val desk = actions.desk
    val conversation by desk.asked.conversation.collectAsStateWithLifecycle()
    val partner by desk.laptops.partner.collectAsStateWithLifecycle()
    val question = conversation.question
    val others = conversation.lines.filter { it != question }.asReversed()
    val scroll = rememberScrollState()
    val scope = rememberCoroutineScope()
    val asks = question?.cards?.first { it.state == CardState.OPEN }?.card
    var lastShown by rememberSaveable { mutableStateOf<String?>(null) }
    LaunchedEffect(asks) {
        if (asks != null && asks != lastShown) scroll.scrollTo(0)
        lastShown = asks
    }
    PageHead("Asked", actions::back)
    PageBody(scroll = scroll) {
        partner.laptop?.let { Answering(conversation, it.name, actions) }
        question?.let { line ->
            val open = line.cards.filter { it.state == CardState.OPEN }
            key(open.first().card) { QuestionCard(line, open.first(), open.size - 1, actions) }
            Column(
                Modifier.fillMaxWidth().padding(horizontal = Space.side, vertical = Space.gap),
                verticalArrangement = Arrangement.spacedBy(Space.tiny),
            ) { WhatCameOfIt(line.copy(cards = line.cards - open.toSet()), actions) }
        }
        LinesOf(others) { line ->
            AskedRow(line, today, actions, goToTheQuestion = { scope.launch { scroll.animateScrollTo(0) } })
        }
        if (conversation.lines.isEmpty()) NothingAsked(partner.laptop?.name, actions)
    }
}

@Composable
private fun Answering(conversation: Conversation, laptop: String, actions: LifeActions) {
    val palette = LifeTheme.palette
    val missing = conversation.missing(laptop)
    Column(
        Modifier.fillMaxWidth().padding(horizontal = Space.side).padding(bottom = Space.gap),
        verticalArrangement = Arrangement.spacedBy(Space.small),
    ) {
        if (missing == null) {
            val who = whoAnswers(conversation.destination, laptop)
            Text(who.title, style = Type.strong, color = palette.bright)
            Text(who.next, style = Type.note, color = palette.text)
            conversation.destination?.requestsToday?.let { Text(it, style = Type.note, color = palette.muted) }
            return@Column
        }
        Text(
            missing.title,
            Modifier.semantics { liveRegion = LiveRegionMode.Polite },
            style = Type.head,
            color = palette.warn,
        )
        Text(missing.next, style = Type.body, color = palette.text)
        missing.command?.let { Command(it) }
        if (conversation.trouble != null) {
            LinkButton("Try now", actions.desk.asked::tryNow, Modifier.offset(x = -Space.insideLink))
        }
    }
}

@Composable
private fun NothingAsked(laptop: String?, actions: LifeActions) {
    val palette = LifeTheme.palette
    Column(
        Modifier.fillMaxWidth().padding(horizontal = Space.side, vertical = Space.gap),
        verticalArrangement = Arrangement.spacedBy(Space.small),
    ) {
        Text("Nothing asked yet", style = Type.question, color = palette.bright)
        if (laptop == null) {
            Text(
                "Join your laptop, and the assistant you use there does what you say here.",
                style = Type.body,
                color = palette.text,
            )
            LifeButton("Join the laptop", { actions.route.go(Stop.Laptop) }, Modifier.fillMaxWidth(), icon = Icons.Laptop)
        } else {
            Text("Tap Speak and say, for example:", style = Type.body, color = palette.text)
            Text("\u201CMove the dentist to Friday\u201D", style = Type.quote, color = palette.text)
        }
    }
}

@Composable
private fun QuestionCard(line: AskedLine, card: CardToAnswer, more: Int, actions: LifeActions) {
    val palette = LifeTheme.palette
    val seen = remember { SeenSoFar() }
    val rest = remember { BringIntoViewRequester() }
    val scope = rememberCoroutineScope()
    var isSettled by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) {
        delay(A_NEW_QUESTION_SETTLES)
        isSettled = true
    }
    fun answer(isYes: Boolean) {
        if (!isSettled) return
        actions.desk.asked.act(card.card) { answerCard(line.id, card.card, isYes, seen.isWhole) }
    }
    DecisionCard {
        Text(
            card.question,
            Modifier.semantics {
                heading()
                liveRegion = LiveRegionMode.Polite
            },
            style = Type.question,
            color = palette.bright,
        )
        Text("\u201C${line.words}\u201D", style = Type.note, color = palette.muted)
        card.sumsTogether?.let { Text("In all $it", style = Type.strong, color = palette.bright) }
        if (!seen.isWhole) Text("It is long. The answer is at its end.", style = Type.note, color = palette.muted)
        Column(
            Modifier
                .padding(top = Space.small)
                .fillMaxWidth()
                .bringIntoViewRequester(rest)
                .noting(seen, isInTheOpen = actions.route.sheet == null)
                .background(palette.selection, Shape.box)
                .padding(horizontal = Space.wide, vertical = Space.gap),
            verticalArrangement = Arrangement.spacedBy(Space.gap),
        ) { card.changes.forEach { WholeChange(it) } }
        Column(Modifier.padding(top = Space.small), verticalArrangement = Arrangement.spacedBy(Space.small)) {
            if (seen.isWhole) {
                val verb = card.yes.replaceFirstChar(Char::uppercase)
                LifeButton(verb, { answer(true) }, Modifier.fillMaxWidth(), icon = Icons.Check)
            } else {
                val lookFurther = {
                    scope.launch { rest.bringIntoView(Rect(0f, seen.until, 1f, seen.until + A_LOOK_FURTHER)) }
                    Unit
                }
                LifeButton("Show the rest", lookFurther, Modifier.fillMaxWidth(), icon = Icons.Down)
            }
            Buttons { each ->
                val no = card.no.replaceFirstChar(Char::uppercase)
                LifeButton(no, { answer(false) }, each, ButtonLook.Line)
                val better = Sheet.Speak(line.words, line.planned, Correction(line.id, card.card))
                LifeButton("Correct", { actions.route.open(better) }, each, ButtonLook.Line, Icons.Pen)
            }
        }
        if (more > 0) {
            val then = if (more == 1) "One more question comes after this one." else "$more more questions come after this one."
            Text(then, style = Type.note, color = palette.muted)
        }
    }
}

@Composable
private fun WholeChange(change: ChangeShown) {
    val palette = LifeTheme.palette
    Column(Modifier.semantics(mergeDescendants = true) {}, verticalArrangement = Arrangement.spacedBy(Space.hair)) {
        if (change.isDeleted) Text("Would be deleted", style = Type.name, color = palette.bad)
        Text(change.name, style = Type.head, color = palette.bright)
        change.rows.forEach { row ->
            FlowRow(horizontalArrangement = Arrangement.spacedBy(Space.small)) {
                if (row.quiet.isNotBlank()) Text(row.quiet, style = Type.note, color = palette.muted)
                if (row.told.isNotBlank()) Text(row.told, style = Type.body, color = palette.bright)
            }
        }
    }
}

@Composable
private fun AskedRow(line: AskedLine, today: LocalDate, actions: LifeActions, goToTheQuestion: () -> Unit) {
    val palette = LifeTheme.palette
    Column(
        Modifier.fillMaxWidth().padding(vertical = Space.gap),
        verticalArrangement = Arrangement.spacedBy(Space.tiny),
    ) {
        Text("\u201C${line.words}\u201D", style = Type.strong, color = palette.bright)
        StateOf(line, today)
        line.state.next?.let { Text(it, style = Type.note, color = palette.text) }
        if (line.becomesATask) Text(THE_LAPTOP_LETS_IT_GO, style = Type.note, color = palette.text)
        WhatCameOfIt(line, actions)
        if (line.state == RequestState.WaitsForYourYes) {
            LinkButton("Answer the question above first", goToTheQuestion, Modifier.offset(x = -Space.insideLink))
        }
    }
}

@Composable
private fun WhatCameOfIt(line: AskedLine, actions: LifeActions) {
    val palette = LifeTheme.palette
    if (line.problem.isNotBlank()) Text(line.problem, style = Type.note, color = palette.warn)
    if (line.answer.isNotBlank()) Text(line.answer.trim(), style = Type.body, color = palette.text)
    Outcomes(line)
    WhatToDo(line, actions)
}

@Composable
private fun StateOf(line: AskedLine, today: LocalDate) {
    val palette = LifeTheme.palette
    val hasChanged = line.undo != UndoState.NOTHING
    val isTakenBack = line.undo == UndoState.REDO
    val (icon, color) = when (line.state) {
        RequestState.Done if isTakenBack -> Icons.Undo to palette.muted
        RequestState.Done if !hasChanged -> Icons.Note to palette.muted
        RequestState.Done -> Icons.Check to palette.good
        RequestState.Working -> Icons.Samples to palette.accent
        RequestState.WaitsForYourYes, is RequestState.GoesElsewhere, RequestState.NobodyIsChosen -> Icons.Bell to palette.warn
        RequestState.Failed, RequestState.CutOff, RequestState.TooOld, RequestState.Lost -> Icons.Close to palette.warn
        RequestState.LeftWithAnotherLaptop -> Icons.Laptop to palette.warn
        else -> Icons.Clock to palette.muted
    }
    Row(
        Modifier.semantics(mergeDescendants = true) { liveRegion = LiveRegionMode.Polite },
        horizontalArrangement = Arrangement.spacedBy(Space.small),
    ) {
        Picture(icon, color, Modifier.padding(top = Space.hair), size = Size.smallIcon)
        FlowRow(
            horizontalArrangement = Arrangement.spacedBy(Space.small),
            itemVerticalAlignment = Alignment.CenterVertically,
        ) {
            val hasNothing = !hasChanged && line.facts.isEmpty()
            val isRefused = hasNothing && line.cards.isNotEmpty() && line.cards.all(CardToAnswer::isRefused)
            val told = when {
                line.becomesATask -> "Becomes a task"
                line.state == RequestState.Done && isRefused -> "Not saved"
                line.state != RequestState.Done || (hasChanged && !isTakenBack) -> line.state.told
                isTakenBack -> "Taken back"
                else -> "Answered"
            }
            Text(told, style = Type.link, color = color)
            val saidAt = LocalDateTime.parse(line.saidAt)
            val time = saidAt.toLocalTime().toString()
            val day = saidAt.toLocalDate()
            Text(if (day == today) time else "${day.told(today)}, $time", style = Type.note, color = palette.muted)
            line.planned?.let { Text("for ${it.inFull(today)}", style = Type.note, color = palette.muted) }
        }
    }
}

private data class Outcome(val icon: ImageVector, val color: Color, val told: String)

@Composable
private fun Outcomes(line: AskedLine) {
    val palette = LifeTheme.palette
    val isTakenBack = line.undo == UndoState.REDO
    val (icon, color) = if (isTakenBack) Icons.Undo to palette.muted else Icons.Check to palette.good
    val saved = line.cards.filter { it.state == CardState.SAVED }.flatMap { it.changes }
    val outcomes = (line.saved + saved).map { Outcome(icon, color, it.inOneLine) } +
        line.facts.map { Outcome(icon, color, it) } +
        line.cards.mapNotNull { outcomeOf(it, palette) }
    var showsAll by rememberSaveable(line.id) { mutableStateOf(false) }
    val isLong = outcomes.size > MOST_OUTCOMES + 1
    outcomes.take(if (showsAll || !isLong) outcomes.size else MOST_OUTCOMES).forEach { OutcomeRow(it) }
    if (isLong && !showsAll) {
        LinkButton("Show all ${outcomes.size}", { showsAll = true }, Modifier.offset(x = -Space.insideLink))
    }
}

private val ChangeShown.inOneLine: String
    get() = (listOf(name) + rows.map { it.inOneLine }).joinToString(", ") +
        if (isDeleted) ", deleted" else ""

private val CardToAnswer.isRefused: Boolean
    get() = state == CardState.REFUSED || state == CardState.NO_IS_ON_ITS_WAY

private fun outcomeOf(card: CardToAnswer, palette: Palette): Outcome? = when (card.state) {
    CardState.REFUSED -> Outcome(Icons.Close, palette.muted, card.declined)
    CardState.FAILED -> Outcome(Icons.Close, palette.warn, "${card.declined}. ${card.problem}")
    CardState.YES_IS_ON_ITS_WAY -> Outcome(Icons.Clock, palette.muted, YES_IS_ON_ITS_WAY)
    CardState.NO_IS_ON_ITS_WAY -> Outcome(Icons.Close, palette.muted, card.declined)
    CardState.OPEN -> {
        val asked = card.changes.singleOrNull()?.name ?: "${card.changes.size} changes"
        Outcome(Icons.Clock, palette.muted, "Not answered: $asked")
    }
    CardState.UNKNOWN -> Outcome(Icons.Clock, palette.warn, "Update this app to answer this")
    CardState.REPLACED_BY_A_NEWER_ONE, CardState.SAVED -> null
}

@Composable
private fun OutcomeRow(outcome: Outcome) {
    Row(horizontalArrangement = Arrangement.spacedBy(Space.small)) {
        Picture(outcome.icon, outcome.color, Modifier.padding(top = Space.hair), size = Size.smallIcon)
        Text(outcome.told, style = Type.note, color = LifeTheme.palette.bright)
    }
}

@Composable
private fun WhatToDo(line: AskedLine, actions: LifeActions) {
    val desk = actions.desk
    val asked = desk.asked
    val palette = LifeTheme.palette
    fun undo() {
        desk.letTheAssistant(line.id) { it, _ -> it.undo(line.id) }
    }
    fun redo() {
        desk.letTheAssistant(line.id) { it, _ -> it.redo(line.id) }
    }
    if (line.undo == UndoState.STILL_COMING) {
        Text("Undo comes with the next sync", style = Type.note, color = palette.muted)
    }
    if (line.isUndoOnItsWay) {
        val done = if (line.undo == UndoState.REDO) "Taken back" else "Done again"
        Text("$done here. The laptop has not got it yet", style = Type.note, color = palette.muted)
    }
    if (line.state == RequestState.Working && (line.undo != UndoState.NOTHING || line.facts.isNotEmpty())) {
        Text(A_STOP_KEEPS, style = Type.note, color = palette.text)
    }
    FlowRow(Modifier.offset(x = -Space.insideLink)) {
        (line.state as? RequestState.GoesElsewhere)?.let { state ->
            LinkButton("Send it on", { asked.act(line.id) { letItGoThere(line.id, state.goes) } })
        }
        when (line.undo) {
            UndoState.UNDO -> LinkButton("Undo", ::undo, spoken = "Undo: ${line.words}")
            UndoState.REDO -> LinkButton("Redo", ::redo, spoken = "Redo: ${line.words}")
            else -> Unit
        }
        if (line.mayAskAgain) LinkButton("Ask again", { asked.act(line.id) { askAgain(line.id) } })
        if (line.mayKeepAsTask) {
            LinkButton("Keep as a task", { desk.letTheAssistant(line.id) { it, now -> it.keepAsTask(line.id, now.day) } })
        }
        if (line.mayTakeBack) {
            val verb = if (line.state == RequestState.Working) "Stop" else "Take back"
            LinkButton(verb, { asked.act(line.id) { takeBack(line.id) } }, color = palette.bad)
        }
        if (line.mayHide) {
            LinkButton("Hide", { desk.hide(line) }, spoken = "Hide: ${line.words}", color = palette.muted)
        }
    }
}
