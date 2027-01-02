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
import app.life.core.BigGoalLine
import app.life.core.LifeException
import app.life.core.Suggested
import app.life.core.Understanding
import app.life.panel.ui.LifeActions
import app.life.panel.ui.Sheet
import app.life.panel.ui.parts.Icons
import app.life.panel.ui.parts.LifeButton
import app.life.panel.ui.parts.LifeField
import app.life.panel.ui.parts.LinesToStartWith
import app.life.panel.ui.parts.LinkButton
import app.life.panel.ui.parts.Picture
import app.life.panel.ui.parts.Problem
import app.life.panel.ui.parts.SheetTitle
import app.life.panel.ui.parts.told
import app.life.panel.ui.theme.LifeTheme
import app.life.panel.ui.theme.Shape
import app.life.panel.ui.theme.Space
import app.life.panel.ui.theme.Type
import java.time.LocalDate

private val NothingYet = Understanding(null, null, emptyList())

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
fun WriteSheet(sheet: Sheet.Write, today: LocalDate, goal: BigGoalLine?, actions: LifeActions) {
    val planned = sheet.day ?: today
    val desk = actions.desk
    val isPlain = sheet == Sheet.Write()
    var typed by rememberSaveable { mutableStateOf(if (isPlain) desk.draft else sheet.words) }
    val partner by desk.laptops.partner.collectAsStateWithLifecycle()
    val canAsk = goal == null && typed.isNotBlank() && partner.laptop != null && !desk.visit.isInSamples
    fun write(text: String) {
        typed = text
        if (isPlain) desk.draft = text
    }
    var understanding by remember { mutableStateOf(NothingYet) }
    var problem by remember { mutableStateOf<String?>(null) }
    val preview = understanding.preview
    val canSave = if (goal == null) preview != null else typed.isNotBlank()
    fun save() {
        if (!canSave) return
        val refuse = { reason: String -> problem = reason }
        if (goal == null) {
            actions.add(typed, planned, { if (isPlain) desk.draft = "" }, refuse)
        } else {
            actions.addStep(goal, typed, refuse)
        }
    }
    LaunchedEffect(typed, planned) {
        problem = null
        understanding = try {
            actions.desk.ask { life, moment -> life.understand(typed, planned, moment.day) }
        } catch (_: LifeException.Refused) {
            NothingYet
        }
    }

    SheetTitle(
        when {
            goal != null -> "Next step"
            planned != today -> planned.told(today)
            else -> "Write"
        },
    )
    LifeField(
        typed,
        ::write,
        label = "One line",
        placeholder = if (goal == null) "What is on your mind?" else "The smallest thing you can do",
        onDone = ::save,
    )
    Problem(problem)
    when {
        goal != null -> if (typed.isNotBlank()) PreviewCard(Icons.Check, typed.trim(), goal.title)
        typed.isBlank() -> Chips(LinesToStartWith, { it }, ::write)
        else -> {
            preview?.let {
                val about = listOfNotNull(it.kind, it.day?.told(today)).joinToString(", ")
                PreviewCard(iconOf(it.kind), it.summary, about)
            }
            understanding.hint?.let { Text(it, style = Type.note, color = LifeTheme.palette.text) }
            Chips(understanding.suggestions, Suggested::shown) { write(it.line) }
        }
    }
    LifeButton("Save", ::save, Modifier.fillMaxWidth(), icon = Icons.Check, isEnabled = canSave)
    if (canAsk) LinkButton("Ask the assistant instead", { actions.route.open(Sheet.Speak(typed)) }, Modifier.fillMaxWidth())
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
