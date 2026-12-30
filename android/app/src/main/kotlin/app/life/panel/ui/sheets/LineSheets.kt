package app.life.panel.ui.sheets

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.unit.dp
import app.life.core.EntryLine
import app.life.core.Home
import app.life.core.ItemKind
import app.life.core.ItemLine
import app.life.core.LifeException
import app.life.core.LineKind
import app.life.core.Panel
import app.life.core.Shelf
import app.life.panel.ui.LifeActions
import app.life.panel.ui.Sheet
import app.life.panel.ui.parts.ButtonLook
import app.life.panel.ui.parts.Buttons
import app.life.panel.ui.parts.Icons
import app.life.panel.ui.parts.LifeButton
import app.life.panel.ui.parts.LifeField
import app.life.panel.ui.parts.LinkButton
import app.life.panel.ui.parts.MonthPicker
import app.life.panel.ui.parts.OfferRow
import app.life.panel.ui.parts.Problem
import app.life.panel.ui.parts.Rule
import app.life.panel.ui.parts.SheetTitle
import app.life.panel.ui.parts.told
import app.life.panel.ui.theme.LifeTheme
import app.life.panel.ui.theme.Type
import java.time.DayOfWeek
import java.time.LocalDate
import java.time.temporal.TemporalAdjusters

private const val MOVES_TO_NOTICE = 1

@Composable
fun ChooseSheet(home: Home, question: String, actions: LifeActions) {
    SheetTitle(question)
    Column {
        home.offers.forEachIndexed { index, offer ->
            if (index > 0) Rule()
            OfferRow(offer, onChoose = { actions.chooseOne(offer.reference) })
        }
    }
}

@Composable
fun EntrySheet(reference: String, today: LocalDate, actions: LifeActions) {
    val route = actions.route
    val found by produceState<EntryLine?>(null, reference) {
        try {
            value = actions.desk.ask { life, moment -> life.entry(reference, moment.day) }
        } catch (error: LifeException.Refused) {
            actions.desk.tell(error.reason)
            route.close()
        }
    }
    val entry = found ?: return
    val palette = LifeTheme.palette
    var text by rememberSaveable(reference) { mutableStateOf(entry.text) }
    var problem by remember { mutableStateOf<String?>(null) }
    val isChanged = text.isNotBlank() && text != entry.text
    fun rename() {
        if (isChanged) actions.desk.act(route::close, { problem = it }) { life, _ -> life.renameEntry(reference, text) }
    }

    SheetTitle(
        entry.kind.name.lowercase().replaceFirstChar(Char::uppercase),
        listOfNotNull(entry.day?.told(today), entry.time).joinToString(", ").ifEmpty { null },
    )
    LifeField(text, { text = it }, "Text", focusKey = null, onDone = ::rename)
    Problem(problem)
    if (entry.moves > MOVES_TO_NOTICE) {
        Text("Moved ${entry.moves} times. Drop it, or make it smaller?", style = Type.note, color = palette.warn)
    }
    Buttons { each ->
        when {
            isChanged -> LifeButton("Save text", ::rename, each, icon = Icons.Check)
            entry.kind != LineKind.NOTE -> LifeButton(
                if (entry.isDone) "Open again" else "Done",
                {
                    route.close()
                    actions.finish(reference)
                },
                each,
                icon = Icons.Check,
            )
        }
        LifeButton("Move", { route.open(Sheet.Move(reference)) }, each, ButtonLook.Line, Icons.Days)
    }
    LinkButton(
        "Drop",
        { actions.desk.act(route::close) { life, _ -> life.dropEntry(reference) } },
        color = palette.bad,
    )
}

@Composable
fun MoveSheet(reference: String, panel: Panel, actions: LifeActions) {
    val today = panel.today
    val move = { day: LocalDate -> actions.move(reference, day) }
    SheetTitle("Move to a day")
    FlowRow(Modifier.offset(x = (-10).dp)) {
        LinkButton("Today", { move(today) })
        LinkButton("Tomorrow", { move(today.plusDays(1)) })
        LinkButton("Next Monday", { move(today.with(TemporalAdjusters.next(DayOfWeek.MONDAY))) })
    }
    Column { MonthPicker(panel.marks, today, today, move) { title, turns -> MonthName(title, turns) } }
}

@Composable
private fun MonthName(title: String, turns: @Composable RowScope.() -> Unit) {
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        Text(title, Modifier.weight(1f), style = Type.head, color = LifeTheme.palette.bright)
        turns()
    }
}

private val ItemKind.title: String get() = name.lowercase().replaceFirstChar(Char::uppercase)

private val Shelf.title: String
    get() = when (this) {
        Shelf.WANT -> "Want"
        Shelf.NOW -> "Now"
        Shelf.DONE -> "Done"
    }

@Composable
fun ItemSheet(item: ItemLine, actions: LifeActions) {
    val palette = LifeTheme.palette
    val links = LocalUriHandler.current
    SheetTitle(item.title, listOfNotNull(item.kind.title, item.by).joinToString(" by "))
    Buttons { each ->
        listOf(Shelf.WANT, Shelf.NOW, Shelf.DONE).forEach { shelf ->
            val isHere = item.shelf == shelf
            LifeButton(
                shelf.title,
                { if (!isHere) actions.put(item, shelf) },
                each,
                if (isHere) ButtonLook.Main else ButtonLook.Soft,
            )
        }
    }
    listOfNotNull(
        item.rating?.let { "Rated $it of 5" },
        item.why?.let { "Why: $it" },
        item.takeaway?.let { "To remember: $it" },
    ).forEach { Text(it, style = Type.body, color = palette.text) }
    item.link?.let { link -> LinkButton("Open the link", { links.openUri(link) }) }
}
