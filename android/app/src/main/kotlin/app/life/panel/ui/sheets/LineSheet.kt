package app.life.panel.ui.sheets

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.life.core.AssistantInterface
import app.life.core.CameFrom
import app.life.core.LifeException
import app.life.core.Reading
import app.life.core.Said
import app.life.core.Suggested
import app.life.panel.data.Conversation
import app.life.panel.data.Correction
import app.life.panel.data.Draft
import app.life.panel.ui.LifeActions
import app.life.panel.ui.Stop
import app.life.panel.ui.parts.Buttons
import app.life.panel.ui.parts.Icons
import app.life.panel.ui.parts.LifeButton
import app.life.panel.ui.parts.LinesToStartWith
import app.life.panel.ui.parts.LinkButton
import app.life.panel.ui.parts.Picture
import app.life.panel.ui.parts.Problem
import app.life.panel.ui.parts.SheetBodyBy
import app.life.panel.ui.parts.SheetTitle
import app.life.panel.ui.parts.inOneLine
import app.life.panel.ui.parts.missing
import app.life.panel.ui.parts.told
import app.life.panel.ui.parts.whoAnswers
import app.life.panel.ui.theme.LifeTheme
import app.life.panel.ui.theme.Shape
import app.life.panel.ui.theme.Space
import app.life.panel.ui.theme.Type
import app.life.panel.ui.theme.isTextLarge
import app.life.panel.ui.theme.isWindowLow
import java.time.LocalDate

private const val MORE_THAN_A_TASK = "More than a task needs the assistant on your laptop: join it in the menu."
private const val ONE_SUM_PER_LINE = "Or write one sum per line: Life understands that by itself."
private const val HOW_TO_ASK = "To ask an assistant, join your laptop in the menu."
private const val NOT_WITH_SAMPLES = "The assistant does not work with sample data."

data class YourLine(
    val draft: Draft,
    val planned: LocalDate,
    val cameFrom: CameFrom,
    val corrects: Correction? = null,
) {
    val words get() = draft.words
}

private class Way(val name: String, val icon: ImageVector, val go: () -> Unit)

private fun iconOf(kind: String): ImageVector = when (kind) {
    "expense", "income", "account", "transfer", "budget", "bill", "exchange rate" -> Icons.Money
    "measurement", "target" -> Icons.Body
    "event", "countdown" -> Icons.Days
    "note" -> Icons.Note
    "book", "film", "article" -> Icons.Books
    "goal", "big goal" -> Icons.Goals
    else -> Icons.Check
}

@Composable
fun LineSheet(
    title: String,
    line: YourLine,
    today: LocalDate,
    actions: LifeActions,
    onWrite: (String) -> Unit,
    problem: String? = null,
    note: String? = null,
    speak: (@Composable (Modifier) -> Unit)? = null,
    field: @Composable (onDone: () -> Unit) -> Unit,
) {
    val desk = actions.desk
    val words = line.words
    val conversation by desk.asked.conversation.collectAsStateWithLifecycle()
    val partner by desk.laptops.partner.collectAsStateWithLifecycle()
    val laptop = partner.laptop?.name?.takeIf { !desk.visit.isInSamples }
    var refused by remember { mutableStateOf<String?>(null) }
    var asksInstead by rememberSaveable { mutableStateOf(false) }
    var read by remember { mutableStateOf<Pair<YourLine, Reading?>?>(null) }
    LaunchedEffect(line) {
        refused = null
        val reading = try {
            desk.askTheAssistant { it, moment -> it.understand(words, line.cameFrom, line.planned, moment.day) }
        } catch (_: LifeException.Refused) {
            null
        }
        read = line to reading
    }
    val look = read?.takeIf { words.isNotBlank() && it.first.words.isNotBlank() }
    val reading = look?.second
    val canGoOn = words.isNotBlank() && reading?.isUnfinished != true
    val isReady = canGoOn && read?.first == line
    val alone = reading?.understood.takeIf { laptop == null || !asksInstead }
    val refuse = { reason: String -> refused = reason }
    fun leaveTheWords() {
        onWrite("")
        line.corrects?.let { old ->
            desk.asked.act(old) { answerCard(old.request, old.card, isYes = false, sawWhole = true) }
        }
    }
    fun letLife(work: (it: AssistantInterface, today: LocalDate) -> Said) {
        val onDone = { leaveTheWords(); actions.route.close() }
        desk.letTheAssistant(YourLine::class, onDone, refuse) { it, moment -> work(it, moment.day) }
    }
    fun send() {
        val anotherDay = line.planned.takeIf { it != today }
        desk.send(line.draft, anotherDay, line.corrects, { onWrite(""); actions.route.go(Stop.Asked) }, refuse)
    }
    val isReadyToBeWritten = line.cameFrom == CameFrom.WRITE && (look == null || !canGoOn)
    val keep = { letLife { it, _ -> it.saveAsATask(words, line.planned) } }
    val main = when {
        alone != null ->
            Way("Save", Icons.Check) { letLife { it, now -> it.saveAsUnderstood(words, line.cameFrom, line.planned, alone, now) } }
        isReadyToBeWritten -> Way("Save", Icons.Check) {}
        laptop != null -> Way("Send", Icons.Laptop, ::send)
        else -> Way("Keep as a task", Icons.Check, keep)
    }
    val goOn = { if (isReady) main.go() }
    val isCramped = isTextLarge() || isWindowLow()

    SheetBodyBy(
        footer = { hasMoreBelow ->
            if (hasMoreBelow && isReady && alone == null && laptop != null) {
                val who = whoAnswers(conversation.destination, laptop)
                Text(who.title, Modifier.padding(bottom = Space.tight), style = Type.note, color = LifeTheme.palette.text)
            }
            Buttons { each ->
                if (!isCramped) speak?.invoke(each)
                LifeButton(main.name, goOn, each, icon = main.icon, isEnabled = canGoOn)
            }
        },
    ) {
        if (!isWindowLow()) SheetTitle(title)
        note?.let { Text(it, style = Type.note, color = LifeTheme.palette.text) }
        field(goOn)
        Problem(refused ?: problem)
        when {
            words.isBlank() -> if (speak == null) Chips(LinesToStartWith, { it }, onWrite)
            alone != null && reading?.isAPlainTask == true ->
                PreviewCard(Icons.Check, alone.single().name, "A task, ${line.planned.told(today)}")
            alone != null -> alone.forEach { change ->
                PreviewCard(iconOf(reading?.kind.orEmpty()), change.name, change.rows.joinToString(", ") { it.inOneLine })
            }
            look == null || !canGoOn -> Unit
            laptop != null -> Receiver(conversation, laptop)
            reading != null -> KeptAsATask(line.planned.told(today), desk.visit.isInSamples, reading.hasSeveralSums)
        }
        if (reading?.isAPlainTask == true && laptop == null) {
            val why = if (desk.visit.isInSamples) NOT_WITH_SAMPLES else HOW_TO_ASK
            Text(why, style = Type.note, color = LifeTheme.palette.muted)
        }
        reading?.hint?.let { Text(it, style = Type.note, color = LifeTheme.palette.text) }
        if (!reading?.suggestions.isNullOrEmpty()) Chips(reading.suggestions, Suggested::shown) { onWrite(it.line) }
        if (isCramped) speak?.invoke(Modifier.fillMaxWidth())
        if (isReady && laptop != null) {
            val (name, turn) = when {
                alone != null -> "Ask the assistant instead" to { asksInstead = true }
                reading?.understood != null -> "Save it here instead" to { asksInstead = false }
                else -> "Keep as a task instead" to keep
            }
            LinkButton(name, turn, Modifier.fillMaxWidth())
        }
    }
}

@Composable
private fun KeptAsATask(day: String, isInSamples: Boolean, hasSeveralSums: Boolean) {
    val why = if (isInSamples) NOT_WITH_SAMPLES else MORE_THAN_A_TASK
    PreviewCard(Icons.Check, "A task as you wrote it, $day", if (hasSeveralSums) "$why $ONE_SUM_PER_LINE" else why)
}

@Composable
fun PreviewCard(icon: ImageVector, title: String, about: String) {
    val palette = LifeTheme.palette
    Row(
        Modifier
            .fillMaxWidth()
            .background(palette.selection, Shape.box)
            .heightIn(min = Space.tallRow)
            .padding(horizontal = Space.wide, vertical = Space.gap)
            .semantics(mergeDescendants = true) { liveRegion = LiveRegionMode.Polite },
        horizontalArrangement = Arrangement.spacedBy(Space.apart),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Picture(icon, palette.accent)
        Column(Modifier.weight(1f)) {
            Text(title, style = Type.head, color = palette.bright)
            Text(about, style = Type.note, color = palette.text)
        }
    }
}

@Composable
private fun <Choice> Chips(choices: List<Choice>, shown: (Choice) -> String, onTake: (Choice) -> Unit) {
    val palette = LifeTheme.palette
    FlowRow(
        horizontalArrangement = Arrangement.spacedBy(Space.small),
        verticalArrangement = Arrangement.spacedBy(Space.small),
    ) {
        choices.forEach { choice ->
            Box(
                Modifier
                    .clip(Shape.round)
                    .border(Space.border, palette.faint, Shape.round)
                    .clickable(role = Role.Button) { onTake(choice) }
                    .heightIn(min = Space.touch)
                    .padding(horizontal = Space.wide),
                contentAlignment = Alignment.Center,
            ) {
                Text(shown(choice), style = Type.name, color = palette.text)
            }
        }
    }
}

@Composable
private fun Receiver(conversation: Conversation, laptop: String) {
    val who = whoAnswers(conversation.destination, laptop)
    PreviewCard(Icons.Laptop, who.title, who.next)
    conversation.missing(laptop)?.let { missing ->
        val next = missing.command?.let { "Your words wait. Run \u201C$it\u201D there." } ?: missing.next
        Text("${missing.title}. $next", style = Type.note, color = LifeTheme.palette.warn)
    }
}
