package app.life.panel.ui.sheets

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.offset
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalUriHandler
import app.life.core.EntryLine
import app.life.core.Home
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
import app.life.panel.ui.parts.title
import app.life.panel.ui.parts.told
import app.life.panel.ui.theme.LifeTheme
import app.life.panel.ui.theme.Space
import app.life.panel.ui.theme.Type
import java.time.DayOfWeek
import java.time.LocalDate
import java.time.temporal.TemporalAdjusters

@Composable
fun ChooseSheet(home: Home, question: String, actions: LifeActions) {
    LaunchedEffect(home.offers.isEmpty()) { if (home.offers.isEmpty()) actions.route.close() }
    SheetTitle(question)
    Column {
        home.offers.forEachIndexed { index, offer ->
            if (index > 0) Rule()
            OfferRow(offer, actions)
        }
    }
}

@Composable
fun EntrySheet(reference: String, panel: Panel, actions: LifeActions) {
    val route = actions.route
    val found by produceState<EntryLine?>(null, reference, panel) {
        try {
            value = actions.desk.ask { life, moment -> life.entry(reference, moment.day) }
        } catch (error: LifeException.Refused) {
            actions.desk.tell(error.reason)
            route.close()
        }
    }
    val entry = found ?: return
    val palette = LifeTheme.palette
    var typed by rememberSaveable(reference) { mutableStateOf<String?>(null) }
    val text = typed ?: entry.text
    var problem by remember { mutableStateOf<String?>(null) }
    val isChanged = text.isNotBlank() && text != entry.text
    fun rename() {
        if (isChanged) actions.rename(reference, text) { problem = it }
    }

    SheetTitle(
        entry.kind.title,
        listOfNotNull(entry.day?.told(panel.today), entry.time).joinToString(", ").ifEmpty { null },
    )
    LifeField(text, { typed = it }, "Text", focusKey = null, onDone = ::rename)
    Problem(problem)
    entry.movedOften?.let {
        Text("$it. Drop it, or make it smaller?", style = Type.note, color = palette.warn)
    }
    Buttons { each ->
        when {
            isChanged -> LifeButton("Save text", ::rename, each, icon = Icons.Check)
            entry.kind != LineKind.NOTE -> LifeButton(
                if (entry.isDone) "Open again" else "Done",
                {
                    route.close()
                    actions.finish(reference, isDone = !entry.isDone)
                },
                each,
                icon = Icons.Check,
            )
        }
        LifeButton("Move", { route.open(Sheet.Move(reference)) }, each, ButtonLook.Line, Icons.Days)
    }
    LinkButton("Drop", { actions.drop(reference) }, color = palette.bad)
}

@Composable
fun MoveSheet(reference: String, panel: Panel, actions: LifeActions) {
    val today = panel.today
    val move: (LocalDate) -> Unit = { actions.move(reference, it) }
    SheetTitle("Move to a day")
    FlowRow(Modifier.offset(x = -Space.insideLink)) {
        LinkButton("Today", { move(today) })
        LinkButton("Tomorrow", { move(today.plusDays(1)) })
        LinkButton("Next Monday", { move(today.with(TemporalAdjusters.next(DayOfWeek.MONDAY))) })
    }
    Column { MonthPicker(panel.marks, today, today, move) }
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
