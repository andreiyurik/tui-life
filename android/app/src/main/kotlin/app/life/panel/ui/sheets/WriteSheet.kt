package app.life.panel.ui.sheets

import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import app.life.core.BigGoalLine
import app.life.core.CameFrom
import app.life.core.newIdOfARequest
import app.life.panel.data.Draft
import app.life.panel.ui.LifeActions
import app.life.panel.ui.Sheet
import app.life.panel.ui.parts.Icons
import app.life.panel.ui.parts.LifeButton
import app.life.panel.ui.parts.LifeField
import app.life.panel.ui.parts.Problem
import app.life.panel.ui.parts.SheetTitle
import app.life.panel.ui.parts.told
import java.time.LocalDate

@Composable
fun WriteSheet(sheet: Sheet.Write, today: LocalDate, actions: LifeActions) {
    val planned = sheet.day ?: today
    val desk = actions.desk
    val isPlain = sheet == Sheet.Write()
    val kept = remember { if (isPlain) desk.draft else Draft(newIdOfARequest(), sheet.words) }
    val id = rememberSaveable { kept.id }
    var typed by rememberSaveable { mutableStateOf(kept.words) }
    fun write(text: String) {
        typed = text
        if (isPlain) desk.keep(Draft(id, text))
    }
    LineSheet(
        if (planned == today) "Write" else planned.told(today),
        YourLine(Draft(id, typed), planned, CameFrom.WRITE),
        today,
        actions,
        ::write,
    ) { onDone ->
        LifeField(typed, ::write, label = "One line", placeholder = "What is on your mind?", onDone = onDone)
    }
}

@Composable
fun NextStep(goal: BigGoalLine, actions: LifeActions) {
    var typed by rememberSaveable { mutableStateOf("") }
    var problem by remember { mutableStateOf<String?>(null) }
    fun save() {
        if (typed.isNotBlank()) actions.addStep(goal, typed) { problem = it }
    }
    SheetTitle("Next step")
    LifeField(
        typed,
        { typed = it; problem = null },
        label = "One line",
        placeholder = "The smallest thing you can do",
        onDone = ::save,
    )
    Problem(problem)
    if (typed.isNotBlank()) PreviewCard(Icons.Check, typed.trim(), goal.title)
    LifeButton("Save", ::save, Modifier.fillMaxWidth(), icon = Icons.Check, isEnabled = typed.isNotBlank())
}
