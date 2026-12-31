package app.life.panel.ui.parts

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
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
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.unit.dp
import app.life.core.Care
import app.life.core.EntryLine
import app.life.core.GoalMark
import app.life.core.LineKind
import app.life.core.NeedLine
import app.life.core.Offer
import app.life.panel.ui.LifeActions
import app.life.panel.ui.draw.SignMark
import app.life.panel.ui.theme.LifeTheme
import app.life.panel.ui.theme.Shape
import app.life.panel.ui.theme.Size
import app.life.panel.ui.theme.Space
import app.life.panel.ui.theme.Type
import app.life.panel.ui.theme.isTextLarge
import app.life.panel.ui.subject
import app.life.panel.ui.verb

private val BoxSize = 22.dp
private const val LEAVING = 0.45f

val LocalLeaving = compositionLocalOf { emptySet<String>() }

@Composable
fun Modifier.fadedWhileLeaving(reference: String?): Modifier =
    if (reference in LocalLeaving.current) alpha(LEAVING) else this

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
            .border(Space.border, if (isDone) palette.good else color, shape),
        contentAlignment = Alignment.Center,
    ) {
        if (isDone) Picture(Icons.Check, palette.onAccent, size = Size.smallIcon)
    }
}

@Composable
fun TaskRow(entry: EntryLine, onFinish: (reference: String, isDone: Boolean) -> Unit, onOpen: (String) -> Unit) {
    val palette = LifeTheme.palette
    Row(
        Modifier.fadedWhileLeaving(entry.reference).fillMaxWidth().heightIn(min = Space.row),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (entry.kind == LineKind.TASK) {
            TickBox(
                entry.isDone,
                entry.text,
                { onFinish(entry.reference, !entry.isDone) },
                Modifier.offset(x = (-13).dp),
                if (entry.late == null) palette.muted else palette.warn,
            )
        }
        Column(
            Modifier
                .weight(1f)
                .offset(x = if (entry.kind == LineKind.TASK) (-8).dp else 0.dp)
                .clip(Shape.field)
                .clickable(onClickLabel = "Change", role = Role.Button) { onOpen(entry.reference) }
                .heightIn(min = Space.touch)
                .padding(vertical = Space.small),
            verticalArrangement = Arrangement.Center,
        ) {
            Row {
                entry.time?.let {
                    Text(it, Modifier.padding(end = Space.apart), style = Type.sum, color = palette.cool)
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
    amount: String? = null,
    reference: String? = null,
) {
    val palette = LifeTheme.palette
    Row(Modifier.fadedWhileLeaving(reference).fillMaxWidth().heightIn(min = Space.row), verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f).padding(vertical = Space.small)) {
            Text(title, style = Type.body, color = palette.bright)
            note?.let { Text(it, style = Type.note, color = if (isUrgent) palette.warn else palette.muted) }
        }
        amount?.let { Text(it, style = Type.sum, color = palette.bright) }
        LinkButton(verb, onAct, Modifier.offset(x = Space.insideLink), spoken = "$verb: $title")
    }
}

@Composable
fun ActionRow(need: NeedLine, onTake: (Care) -> Unit) =
    ActionRow(need.text, need.care.verb, { onTake(need.care) }, reference = need.care.subject)

@Composable
fun GoalName(goal: GoalMark) {
    Row(
        Modifier.heightIn(min = 26.dp),
        horizontalArrangement = Arrangement.spacedBy(Space.small),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        goal.sign?.let { SignMark(it, LifeTheme.palette.hue(goal.hue), pixel = Size.smallSign) }
        Text(goal.title, style = Type.note, color = LifeTheme.palette.muted)
    }
}

@Composable
fun OfferRow(offer: Offer, actions: LifeActions) {
    val palette = LifeTheme.palette
    Row(
        Modifier.fadedWhileLeaving(offer.reference).fillMaxWidth().heightIn(min = Space.tallRow),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        TickBox(false, "Done: ${offer.text}", { actions.finish(offer.reference, isDone = true) })
        Row(
            Modifier
                .weight(1f)
                .clip(Shape.field)
                .clickable(role = Role.Button) { actions.chooseOne(offer.reference) }
                .heightIn(min = Space.tallRow)
                .padding(end = Space.small),
            horizontalArrangement = Arrangement.spacedBy(Space.small),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(Modifier.weight(1f).padding(vertical = Space.small)) {
                Text(offer.text, style = Type.head, color = palette.bright)
                Row(
                    horizontalArrangement = Arrangement.spacedBy(Space.small),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    offer.goal?.let { goal -> goal.sign?.let { SignMark(it, palette.hue(goal.hue), pixel = Size.smallSign) } }
                    if (offer.why.isNotEmpty()) {
                        Text(offer.why, style = Type.note, color = if (offer.isLate) palette.warn else palette.muted)
                    }
                }
                if (isTextLarge()) ChooseWord()
            }
            if (!isTextLarge()) ChooseWord()
        }
    }
}

@Composable
private fun ChooseWord() = Text("Choose", style = Type.link, color = LifeTheme.palette.accent)

@Composable
fun GoldenHourLine(told: String, modifier: Modifier = Modifier, arrangement: Arrangement.Horizontal = Arrangement.Start) {
    val palette = LifeTheme.palette
    FlowRow(modifier.padding(horizontal = Space.side), arrangement, Arrangement.Center) {
        Text("Golden hour", Modifier.padding(end = Space.small), style = Type.link, color = palette.goldText)
        Text(told, style = Type.note, color = palette.text)
    }
}

@Composable
fun FactRow(title: String, value: String, modifier: Modifier = Modifier) {
    val palette = LifeTheme.palette
    Row(modifier.fillMaxWidth().heightIn(min = Space.shortRow), verticalAlignment = Alignment.CenterVertically) {
        Text(title, Modifier.weight(1f), style = Type.body, color = palette.text)
        Text(value, style = Type.sum, color = palette.bright)
    }
}
