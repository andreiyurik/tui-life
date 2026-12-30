package app.life.panel.ui.pages

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import app.life.core.DayPage
import app.life.core.DueLine
import app.life.core.LifeException
import app.life.core.Panel
import app.life.panel.ui.LifeActions
import app.life.panel.ui.Sheet
import app.life.panel.ui.parts.ActionRow
import app.life.panel.ui.parts.FactRow
import app.life.panel.ui.parts.LinesOf
import app.life.panel.ui.parts.LinkButton
import app.life.panel.ui.parts.MonthPicker
import app.life.panel.ui.parts.PageBody
import app.life.panel.ui.parts.PageHead
import app.life.panel.ui.parts.Rule
import app.life.panel.ui.parts.SectionHead
import app.life.panel.ui.parts.TaskRow
import app.life.panel.ui.parts.told
import app.life.panel.ui.theme.LifeTheme
import app.life.panel.ui.theme.Space
import app.life.panel.ui.theme.Type
import java.time.LocalDate

@Composable
fun ColumnScope.DaysPage(panel: Panel, actions: LifeActions) {
    var chosen by rememberSaveable { mutableStateOf(panel.today) }
    var day by remember { mutableStateOf<DayPage?>(null) }
    LaunchedEffect(chosen, panel) {
        day = try {
            actions.desk.ask { life, moment -> life.day(chosen, moment) }
        } catch (error: LifeException.Refused) {
            actions.desk.tell(error.reason)
            null
        }
    }
    MonthPicker(panel.marks, panel.today, chosen, { chosen = it }) { title, turns ->
        PageHead(title, actions.route::back, trailing = turns)
    }
    PageBody {
        SectionHead(chosen.told(panel.today))
        day?.takeIf { it.day == chosen }?.let { DayLines(it, panel.today, actions) }
    }
}

@Composable
private fun DayLines(day: DayPage, today: LocalDate, actions: LifeActions) {
    val palette = LifeTheme.palette
    day.golden?.let { golden ->
        FlowRow(
            Modifier.padding(horizontal = Space.side).padding(bottom = Space.small),
            horizontalArrangement = Arrangement.spacedBy(Space.small),
        ) {
            Text("Golden hour", style = Type.link, color = palette.goldText)
            Text(golden, style = Type.note, color = palette.text)
        }
    }
    LinesOf(day.entries) { TaskRow(it, actions::finish, actions::openEntry) }
    if (day.entries.isNotEmpty() && day.dues.isNotEmpty()) Rule(Modifier.padding(horizontal = Space.side))
    LinesOf(day.dues) { DueRow(it, day.day, actions) }
    LinkButton(
        "Add on this day",
        { actions.route.open(Sheet.Write(day = day.day.takeIf { it != today })) },
        Modifier.padding(horizontal = 10.dp),
    )
}

@Composable
private fun DueRow(due: DueLine, day: LocalDate, actions: LifeActions) {
    val bill = due.bill
    if (bill != null) {
        ActionRow(due.text, "Paid", { actions.pay(bill, day) })
    } else {
        FactRow(due.text, if (due.isExpected) "expected" else "due")
    }
}
