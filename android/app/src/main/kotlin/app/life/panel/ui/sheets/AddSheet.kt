package app.life.panel.ui.sheets

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.dp
import app.life.core.Preview
import app.life.core.Suggested
import app.life.core.Understanding
import app.life.core.examples
import app.life.panel.ui.parts.ActionText
import app.life.panel.ui.parts.ExampleRow
import app.life.panel.ui.parts.SidePadding
import app.life.panel.ui.parts.Spread
import app.life.panel.ui.parts.TouchHeight
import app.life.panel.ui.parts.told
import app.life.panel.ui.theme.LifeTheme
import java.time.LocalDate

private val Nothing = Understanding(null, null, emptyList())

@Composable
fun AddSheet(
    words: String,
    planned: LocalDate,
    today: LocalDate,
    understand: suspend (String) -> Understanding,
    onSave: (text: String, onRefused: (String) -> Unit) -> Unit,
) {
    var typed by rememberSaveable(stateSaver = TextFieldValue.Saver) {
        mutableStateOf(TextFieldValue(words, TextRange(words.length)))
    }
    var understanding by remember { mutableStateOf(Nothing) }
    var problem by remember { mutableStateOf<String?>(null) }
    var isSaving by remember { mutableStateOf(false) }
    val focus = remember { FocusRequester() }
    fun retype(line: String) {
        typed = TextFieldValue(line, TextRange(line.length))
    }
    fun save() {
        if (isSaving || understanding.preview == null) return
        isSaving = true
        onSave(typed.text) { reason ->
            problem = reason
            isSaving = false
        }
    }
    LaunchedEffect(typed.text) {
        problem = null
        understanding = understand(typed.text)
    }
    LaunchedEffect(Unit) { focus.requestFocus() }

    Spread(
        Modifier.padding(start = SidePadding, end = 4.dp),
        start = { SheetTitle(if (planned == today) "Add" else "Add on ${planned.told(today)}") },
        end = { ActionText("Save", isEnabled = understanding.preview != null && !isSaving, onClick = ::save) },
    )
    OutlinedTextField(
        value = typed,
        onValueChange = { typed = it },
        modifier = Modifier.fillMaxWidth().padding(horizontal = SidePadding).focusRequester(focus),
        textStyle = LifeTheme.type.bodyLarge,
        label = { Text("One line") },
        placeholder = { Text("Call Anna tomorrow", style = LifeTheme.type.bodyLarge) },
        shape = MaterialTheme.shapes.small,
        keyboardOptions = KeyboardOptions(KeyboardCapitalization.Sentences, imeAction = ImeAction.Done),
        keyboardActions = KeyboardActions(onDone = { save() }),
        maxLines = 4,
    )
    Told(understanding, problem, today)
    if (typed.text.isBlank()) {
        remember { examples() }.forEach { example ->
            ExampleRow(example.line, example.makes) { retype(example.line) }
        }
    } else {
        understanding.suggestions.forEach { suggested -> SuggestionRow(suggested) { retype(suggested.line) } }
    }
}

@Composable
private fun Told(understanding: Understanding, problem: String?, today: LocalDate) {
    val palette = LifeTheme.palette
    Column(
        Modifier
            .fillMaxWidth()
            .padding(horizontal = SidePadding, vertical = 10.dp)
            .semantics(mergeDescendants = true) { liveRegion = LiveRegionMode.Polite },
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        if (problem != null) Text(problem, style = LifeTheme.type.bodyMedium, color = palette.warn)
        understanding.preview?.let { PreviewCard(it, today) }
        understanding.hint?.let { Text(it, style = LifeTheme.type.bodyMedium, color = palette.muted) }
    }
}

@Composable
private fun PreviewCard(preview: Preview, today: LocalDate) {
    val palette = LifeTheme.palette
    Column(
        Modifier
            .fillMaxWidth()
            .clip(MaterialTheme.shapes.small)
            .background(palette.selection)
            .padding(12.dp),
        verticalArrangement = Arrangement.spacedBy(2.dp),
    ) {
        Text(
            listOfNotNull(preview.kind, preview.day?.told(today)).joinToString(" · "),
            style = LifeTheme.type.bodySmall,
            color = palette.accent,
        )
        Text(preview.summary, style = LifeTheme.type.bodyLarge, color = palette.bright)
    }
}

@Composable
private fun SuggestionRow(suggested: Suggested, onTake: () -> Unit) {
    val palette = LifeTheme.palette
    Spread(
        Modifier
            .clickable(onClickLabel = "use", role = Role.Button, onClick = onTake)
            .heightIn(min = TouchHeight)
            .padding(horizontal = SidePadding, vertical = 6.dp),
        start = {
            Text(
                suggested.shown,
                style = LifeTheme.type.bodyLarge,
                fontWeight = FontWeight.Medium,
                color = palette.text,
            )
        },
        end = { Text(suggested.about, style = LifeTheme.type.bodySmall, color = palette.muted) },
    )
}
