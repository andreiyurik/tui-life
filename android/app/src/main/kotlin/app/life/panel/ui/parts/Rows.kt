package app.life.panel.ui.parts

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.selection.toggleable
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import app.life.core.DueLine
import app.life.core.EntryLine
import app.life.core.LineKind
import app.life.panel.R
import app.life.panel.ui.theme.LifeTheme
import java.time.LocalDate

@Composable
fun CheckBox(isDone: Boolean, kind: LineKind = LineKind.TASK) {
    val palette = LifeTheme.palette
    val (text, color) = when {
        isDone -> "[×]" to palette.good
        kind == LineKind.EVENT -> " ○ " to palette.cool
        kind == LineKind.NOTE -> " – " to palette.muted
        else -> "[ ]" to palette.muted
    }
    Text(
        text,
        Modifier.padding(end = 10.dp).clearAndSetSemantics {},
        style = LifeTheme.type.bodyLarge,
        color = color,
        maxLines = 1,
    )
}

@Composable
fun EntryRow(entry: EntryLine, today: LocalDate, onFinish: () -> Unit, onMore: () -> Unit) {
    val palette = LifeTheme.palette
    val tap = if (entry.kind == LineKind.NOTE) {
        Modifier.clickable(onClickLabel = "change", role = Role.Button, onClick = onMore)
    } else {
        Modifier.toggleable(value = entry.isDone, role = Role.Checkbox) { onFinish() }
    }
    Row(verticalAlignment = Alignment.CenterVertically) {
        Row(
            Modifier
                .weight(1f)
                .then(tap)
                .heightIn(min = TouchHeight)
                .padding(start = SidePadding, top = 8.dp, bottom = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            CheckBox(entry.isDone, entry.kind)
            Column(Modifier.weight(1f)) {
                Text(
                    listOfNotNull(entry.time, entry.text).joinToString(" "),
                    style = LifeTheme.type.bodyLarge,
                    fontWeight = if (entry.isTop && !entry.isDone) FontWeight.Bold else FontWeight.Normal,
                    color = when {
                        entry.isDone -> palette.muted
                        entry.isTop -> palette.bright
                        else -> palette.text
                    },
                )
                val about = entry.about(today)
                if (about.isNotEmpty() && !entry.isDone) {
                    Text(about, style = LifeTheme.type.bodySmall, color = palette.muted)
                }
            }
        }
        IconAction(R.drawable.ic_more, "More for ${entry.text}", onClick = onMore)
    }
}

private fun EntryLine.about(today: LocalDate): String {
    val from = day?.takeIf { it < today }?.let { "from ${it.dayAndMonth(today)}" }
    return listOfNotNull(goal, from).joinToString(" · ")
}

@Composable
fun DueRow(due: DueLine) {
    val palette = LifeTheme.palette
    Row(
        Modifier.fillMaxWidth().heightIn(min = 40.dp).padding(horizontal = SidePadding, vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            " ▲ ",
            Modifier.padding(end = 10.dp).clearAndSetSemantics {},
            style = LifeTheme.type.bodyLarge,
            color = if (due.isExpected) palette.muted else palette.warn,
        )
        Column {
            Text(due.text, style = LifeTheme.type.bodyLarge, color = palette.text)
            val about = when {
                due.kind == LineKind.DEADLINE -> "Goal ends"
                due.isExpected -> "Expected payment"
                else -> "Payment"
            }
            Text(about, style = LifeTheme.type.bodySmall, color = palette.muted)
        }
    }
}
