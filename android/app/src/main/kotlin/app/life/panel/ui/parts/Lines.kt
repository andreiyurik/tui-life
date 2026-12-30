package app.life.panel.ui.parts

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.unit.dp
import app.life.core.EntryLine
import app.life.core.LineKind
import app.life.panel.ui.theme.LifeTheme
import app.life.panel.ui.theme.Shape
import app.life.panel.ui.theme.Space
import app.life.panel.ui.theme.Type

private val BoxSize = 22.dp

@Composable
fun Rule(modifier: Modifier = Modifier) {
    Box(modifier.fillMaxWidth().height(Space.line).background(LifeTheme.palette.line))
}

@Composable
fun <Item> LinesOf(items: List<Item>, modifier: Modifier = Modifier, line: @Composable (Item) -> Unit) {
    Column(modifier.padding(horizontal = Space.side)) {
        items.forEachIndexed { index, item ->
            if (index > 0) Rule()
            line(item)
        }
    }
}

@Composable
fun TickBox(isDone: Boolean, spoken: String, onTurn: () -> Unit, modifier: Modifier = Modifier, color: Color = LifeTheme.palette.muted) {
    Box(
        modifier
            .clip(Shape.round)
            .toggleable(isDone, role = Role.Checkbox) { onTurn() }
            .size(Space.touch)
            .semantics { contentDescription = spoken },
        contentAlignment = Alignment.Center,
    ) {
        TickMark(isDone, color)
    }
}

@Composable
fun TickMark(isDone: Boolean, color: Color = LifeTheme.palette.muted) {
    val palette = LifeTheme.palette
    val shape = RoundedCornerShape(5.dp)
    Box(
        Modifier
            .size(BoxSize)
            .background(if (isDone) palette.good else Color.Transparent, shape)
            .border(2.dp, if (isDone) palette.good else color, shape),
        contentAlignment = Alignment.Center,
    ) {
        if (isDone) Picture(Icons.Check, palette.onAccent, size = 18.dp)
    }
}

@Composable
fun TaskRow(entry: EntryLine, onFinish: (EntryLine) -> Unit, onOpen: (EntryLine) -> Unit) {
    val palette = LifeTheme.palette
    Row(Modifier.fillMaxWidth().heightIn(min = Space.row), verticalAlignment = Alignment.CenterVertically) {
        if (entry.kind == LineKind.TASK) {
            TickBox(
                entry.isDone,
                entry.text,
                { onFinish(entry) },
                Modifier.offset(x = (-13).dp),
                if (entry.late == null) palette.muted else palette.warn,
            )
        }
        Column(
            Modifier
                .weight(1f)
                .offset(x = if (entry.kind == LineKind.TASK) (-8).dp else 0.dp)
                .clip(Shape.field)
                .clickable(onClickLabel = "Change", role = Role.Button) { onOpen(entry) }
                .heightIn(min = Space.touch)
                .padding(vertical = Space.small),
            verticalArrangement = androidx.compose.foundation.layout.Arrangement.Center,
        ) {
            Row {
                entry.time?.let {
                    Text(it, Modifier.padding(end = 14.dp), style = Type.sum, color = palette.cool)
                }
                Text(
                    entry.text,
                    style = Type.body.struck(entry.isDone),
                    color = if (entry.isDone) palette.muted else palette.bright,
                )
            }
            entry.late?.takeIf { !entry.isDone }?.let { Text(it, style = Type.note, color = palette.warn) }
        }
    }
}

fun TextStyle.struck(isDone: Boolean) =
    if (isDone) copy(textDecoration = TextDecoration.LineThrough) else this

@Composable
fun ActionRow(
    title: String,
    verb: String,
    onAct: () -> Unit,
    note: String? = null,
    isUrgent: Boolean = false,
    middle: @Composable RowScope.() -> Unit = {},
) {
    val palette = LifeTheme.palette
    Row(Modifier.fillMaxWidth().heightIn(min = 60.dp), verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f).padding(vertical = Space.small)) {
            Text(title, style = Type.body, color = palette.bright)
            note?.let { Text(it, style = Type.note, color = if (isUrgent) palette.warn else palette.muted) }
        }
        middle()
        LinkButton(verb, onAct, Modifier.offset(x = 10.dp), spoken = "$verb: $title")
    }
}

@Composable
fun FactRow(title: String, value: String, modifier: Modifier = Modifier) {
    val palette = LifeTheme.palette
    Row(modifier.fillMaxWidth().heightIn(min = 52.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(title, Modifier.weight(1f), style = Type.body, color = palette.text)
        Text(value, style = Type.sum, color = palette.bright)
    }
}
