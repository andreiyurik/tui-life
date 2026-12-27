package app.life.panel.ui.sheets

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.SheetValue
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.rememberBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.mapSaver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import app.life.core.DayMarks
import app.life.core.EntryLine
import app.life.core.ItemLine
import app.life.core.LineKind
import app.life.core.MeasureField
import app.life.core.Measured
import app.life.core.ReviewPage
import app.life.core.Shelf
import app.life.panel.ui.pages.title
import app.life.panel.ui.parts.ActionText
import app.life.panel.ui.parts.Hint
import app.life.panel.ui.parts.MonthPicker
import app.life.panel.ui.parts.SidePadding
import app.life.panel.ui.parts.TouchHeight
import app.life.panel.ui.parts.dayAndMonth
import app.life.panel.ui.theme.LifeTheme
import java.time.DayOfWeek
import java.time.LocalDate
import java.time.temporal.TemporalAdjusters

typealias OnRefused = (String) -> Unit

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun BottomSheet(onClose: () -> Unit, content: @Composable ColumnScope.() -> Unit) {
    ModalBottomSheet(
        onDismissRequest = onClose,
        sheetState = rememberBottomSheetState(SheetValue.Hidden, setOf(SheetValue.Hidden, SheetValue.Expanded)),
        containerColor = LifeTheme.palette.raised,
        contentColor = LifeTheme.palette.text,
        dragHandle = null,
    ) {
        Handle(Modifier.align(Alignment.CenterHorizontally))
        Column(
            Modifier.verticalScroll(rememberScrollState()).imePadding().padding(bottom = 16.dp),
            content = content,
        )
    }
}

@Composable
private fun Handle(modifier: Modifier) {
    Box(
        modifier
            .padding(top = 12.dp, bottom = 8.dp)
            .size(width = 32.dp, height = 4.dp)
            .background(LifeTheme.palette.faint, CircleShape),
    )
}

@Composable
fun SheetTitle(text: String, modifier: Modifier = Modifier) {
    Text(
        text,
        modifier.semantics { heading() },
        style = LifeTheme.type.titleLarge,
        color = LifeTheme.palette.bright,
    )
}

@Composable
private fun Problem(text: String?) {
    if (text != null) {
        Text(
            text,
            Modifier.padding(horizontal = SidePadding, vertical = 6.dp),
            style = LifeTheme.type.bodyMedium,
            color = LifeTheme.palette.warn,
        )
    }
}

@Composable
fun EntrySheet(
    entry: EntryLine,
    onFinish: () -> Unit,
    onMove: () -> Unit,
    onRename: (String, OnRefused) -> Unit,
    onDrop: () -> Unit,
) {
    var text by rememberSaveable(entry.reference) { mutableStateOf(entry.text) }
    var problem by remember { mutableStateOf<String?>(null) }
    val isChanged = text.isNotBlank() && text != entry.text
    SheetTitle(entry.kind.name.lowercase().replaceFirstChar(Char::uppercase), Modifier.padding(horizontal = SidePadding))
    OutlinedTextField(
        value = text,
        onValueChange = { text = it },
        modifier = Modifier.fillMaxWidth().padding(horizontal = SidePadding, vertical = 8.dp),
        textStyle = LifeTheme.type.bodyLarge,
        label = { Text("Text") },
        shape = MaterialTheme.shapes.small,
        keyboardOptions = KeyboardOptions(KeyboardCapitalization.Sentences, imeAction = ImeAction.Done),
        keyboardActions = KeyboardActions(onDone = { if (isChanged) onRename(text) { problem = it } }),
        maxLines = 4,
    )
    Problem(problem)
    FlowRow(Modifier.padding(horizontal = 4.dp)) {
        if (isChanged) ActionText("Save text") { onRename(text) { problem = it } }
        if (entry.kind != LineKind.NOTE) {
            ActionText(if (entry.isDone) "Open again" else "Finish", onClick = onFinish)
        }
        ActionText("Move to a day", onClick = onMove)
        ActionText("Drop", onClick = onDrop)
    }
    if (entry.moves > 1) Hint("Moved ${entry.moves} times. Drop it, or make it smaller?")
}

@Composable
fun MoveSheet(
    entry: EntryLine,
    marks: Map<LocalDate, DayMarks>,
    today: LocalDate,
    onMove: (LocalDate) -> Unit,
) {
    val monday = today.with(TemporalAdjusters.next(DayOfWeek.MONDAY))
    SheetTitle("Move to a day", Modifier.padding(horizontal = SidePadding))
    Hint(entry.text)
    FlowRow(Modifier.padding(horizontal = 4.dp)) {
        ActionText("Today") { onMove(today) }
        ActionText("Tomorrow") { onMove(today.plusDays(1)) }
        ActionText("Next Monday") { onMove(monday) }
    }
    val planned = entry.day ?: today
    MonthPicker(marks, today, planned, onChoose = { if (it != planned) onMove(it) }, canReturnToToday = false)
}

@Composable
fun MeasureSheet(fields: List<MeasureField>, onSave: (List<Measured>, OnRefused) -> Unit) {
    val typed = rememberSaveable(
        saver = mapSaver(
            save = { it.toMap() },
            restore = { saved ->
                mutableStateMapOf<String, String>().apply { saved.forEach { (name, value) -> put(name, value as String) } }
            },
        ),
    ) { mutableStateMapOf<String, String>() }
    var problem by remember { mutableStateOf<String?>(null) }
    var isSaving by remember { mutableStateOf(false) }
    fun save() {
        if (isSaving) return
        isSaving = true
        onSave(fields.map { Measured(it.name, typed[it.name].orEmpty()) }) {
            problem = it
            isSaving = false
        }
    }
    Row(Modifier.padding(start = SidePadding, end = 4.dp), verticalAlignment = Alignment.CenterVertically) {
        SheetTitle("Measure", Modifier.weight(1f))
        ActionText("Save", isEnabled = !isSaving && typed.values.any(String::isNotBlank), onClick = ::save)
    }
    Hint("Fill in only what you measured.")
    Problem(problem)
    fields.forEachIndexed { index, field ->
        val isLast = index == fields.lastIndex
        OutlinedTextField(
            value = typed[field.name].orEmpty(),
            onValueChange = { typed[field.name] = it },
            modifier = Modifier.fillMaxWidth().padding(horizontal = SidePadding, vertical = 4.dp),
            textStyle = LifeTheme.type.bodyLarge,
            label = { Text(listOfNotNull("${field.title}, ${field.unit}", field.last?.let { "last\u00A0$it" }).joinToString(" · ")) },
            singleLine = true,
            shape = MaterialTheme.shapes.small,
            keyboardOptions = KeyboardOptions(
                keyboardType = KeyboardType.Decimal,
                imeAction = if (isLast) ImeAction.Done else ImeAction.Next,
            ),
            keyboardActions = KeyboardActions(onDone = { save() }),
        )
    }
}

@Composable
fun ReviewSheet(review: ReviewPage, today: LocalDate, onSave: (List<String>, OnRefused) -> Unit) {
    var wentWell by rememberSaveable { mutableStateOf(review.wentWell) }
    var change by rememberSaveable { mutableStateOf(review.change) }
    var focus by rememberSaveable { mutableStateOf(review.focus) }
    var problem by remember { mutableStateOf<String?>(null) }
    Row(Modifier.padding(start = SidePadding, end = 4.dp), verticalAlignment = Alignment.CenterVertically) {
        SheetTitle("Your week", Modifier.weight(1f))
        ActionText("Save") { onSave(listOf(wentWell, change, focus)) { problem = it } }
    }
    Hint("${review.week.dayAndMonth(today)} to ${review.lastDay.dayAndMonth(today)}")
    Problem(problem)
    Answer("What went well?", wentWell) { wentWell = it }
    Answer("What will you change?", change) { change = it }
    Answer("What matters next week?", focus) { focus = it }
}

@Composable
private fun Answer(question: String, text: String, onType: (String) -> Unit) {
    OutlinedTextField(
        value = text,
        onValueChange = onType,
        modifier = Modifier.fillMaxWidth().padding(horizontal = SidePadding, vertical = 4.dp),
        textStyle = LifeTheme.type.bodyLarge,
        label = { Text(question) },
        shape = MaterialTheme.shapes.small,
        keyboardOptions = KeyboardOptions(KeyboardCapitalization.Sentences),
        maxLines = 4,
    )
}

@Composable
fun ItemSheet(item: ItemLine, onPut: (Shelf) -> Unit) {
    val links = LocalUriHandler.current
    SheetTitle(item.title, Modifier.padding(horizontal = SidePadding))
    Hint(listOfNotNull(item.kind.title, item.by).joinToString(" by "))
    Row(Modifier.padding(horizontal = SidePadding), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        listOf(Shelf.WANT, Shelf.NOW, Shelf.DONE).forEach { shelf ->
            FilterChip(
                selected = item.shelf == shelf,
                onClick = { if (item.shelf != shelf) onPut(shelf) },
                label = { Text(shelf.title, style = LifeTheme.type.labelLarge) },
            )
        }
    }
    item.why?.let { Hint("Why: $it") }
    item.takeaway?.let { Hint("To remember: $it") }
    item.link?.let { link ->
        ActionText("Open the link", Modifier.padding(horizontal = 4.dp)) { links.openUri(link) }
    }
}

@Composable
fun MoreSheet(
    showsSamples: Boolean,
    isReminded: Boolean,
    version: String,
    onUndo: () -> Unit,
    onRemind: (Boolean) -> Unit,
    onSamples: (Boolean) -> Unit,
) {
    SheetTitle("More", Modifier.padding(horizontal = SidePadding))
    Row(
        Modifier
            .fillMaxWidth()
            .toggleable(value = isReminded, role = Role.Switch, onValueChange = onRemind)
            .heightIn(min = TouchHeight)
            .padding(horizontal = SidePadding, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f).padding(end = 12.dp)) {
            Text("Daily reminder", style = LifeTheme.type.bodyLarge, color = LifeTheme.palette.text)
            Text(
                "At 9:00, only when something is due",
                style = LifeTheme.type.bodySmall,
                color = LifeTheme.palette.muted,
            )
        }
        Switch(checked = isReminded, onCheckedChange = null)
    }
    Column(Modifier.padding(horizontal = 4.dp)) {
        ActionText("Undo the last change", onClick = onUndo)
        ActionText(if (showsSamples) "Leave sample data" else "Try with sample data") { onSamples(!showsSamples) }
    }
    Hint("Life $version. Your data stays on this phone.")
}
