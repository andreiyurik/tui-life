package app.life.panel.ui.pages

import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import app.life.core.DayPage
import app.life.core.EntryLine
import app.life.core.Panel as LifePanel
import app.life.panel.ui.parts.ActionText
import app.life.panel.ui.parts.Card
import app.life.panel.ui.parts.DueRow
import app.life.panel.ui.parts.EntryRow
import app.life.panel.ui.parts.Hint
import app.life.panel.ui.parts.MarkLegend
import app.life.panel.ui.parts.MonthPicker
import app.life.panel.ui.parts.PageList
import app.life.panel.ui.parts.PageTitle
import app.life.panel.ui.parts.Panel
import app.life.panel.ui.parts.told
import java.time.LocalDate

@Composable
fun CalendarPage(
    panel: LifePanel,
    day: DayPage,
    onChoose: (LocalDate) -> Unit,
    onFinish: (EntryLine) -> Unit,
    onMore: (EntryLine) -> Unit,
    onAdd: () -> Unit,
) {
    val marks = remember(panel.marks) { panel.marks.associateBy { it.day } }
    PageList {
        item(key = "title") { PageTitle("Calendar") }
        item(key = "month") {
            Card {
                MonthPicker(marks, panel.today, day.day, onChoose)
                MarkLegend(panel.today)
            }
        }
        item(key = "day") {
            Panel(day.day.told(panel.today)) {
                day.dues.forEach { DueRow(it) }
                day.entries.forEach { entry ->
                    EntryRow(entry, day.day, { onFinish(entry) }, { onMore(entry) })
                }
                if (day.dues.isEmpty() && day.entries.isEmpty()) Hint("Nothing planned.")
                ActionText("+ Add on this day", Modifier.padding(horizontal = 4.dp), onClick = onAdd)
            }
        }
    }
}
