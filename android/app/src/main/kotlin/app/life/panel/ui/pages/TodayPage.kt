package app.life.panel.ui.pages

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.wrapContentHeight
import androidx.compose.foundation.selection.toggleable
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.life.core.EntryLine
import app.life.core.HabitLine
import app.life.core.Home
import app.life.core.NeedLine
import app.life.core.NextEvent
import app.life.core.NowPage
import app.life.core.Panel
import app.life.panel.data.Conversation
import app.life.panel.data.Partner
import app.life.panel.data.ReminderChoice
import app.life.panel.data.Shown
import app.life.panel.ui.LifeActions
import app.life.panel.ui.Sheet
import app.life.panel.ui.Stop
import app.life.panel.ui.draw.DayArc
import app.life.panel.ui.draw.Ring
import app.life.panel.ui.parts.ActionRow
import app.life.panel.ui.parts.ButtonLook
import app.life.panel.ui.parts.Buttons
import app.life.panel.ui.parts.DecisionCard
import app.life.panel.ui.parts.GoalName
import app.life.panel.ui.parts.GoldenHourLine
import app.life.panel.ui.parts.IconButton
import app.life.panel.ui.parts.Icons
import app.life.panel.ui.parts.LifeButton
import app.life.panel.ui.parts.LinesOf
import app.life.panel.ui.parts.LinesToStartWith
import app.life.panel.ui.parts.LinkButton
import app.life.panel.ui.parts.OfferRow
import app.life.panel.ui.parts.PageBody
import app.life.panel.ui.parts.Picture
import app.life.panel.ui.parts.Rule
import app.life.panel.ui.parts.SectionHead
import app.life.panel.ui.parts.TaskRow
import app.life.panel.ui.parts.brief
import app.life.panel.ui.parts.changesWait
import app.life.panel.ui.parts.fadedWhileLeaving
import app.life.panel.ui.parts.needsThePerson
import app.life.panel.ui.parts.struck
import app.life.panel.ui.parts.told
import app.life.panel.ui.theme.LifeTheme
import app.life.panel.ui.theme.Shape
import app.life.panel.ui.theme.Size
import app.life.panel.ui.theme.Space
import app.life.panel.ui.theme.TextNoLargerThan
import app.life.panel.ui.theme.Type
import app.life.panel.ui.theme.isTextLarge

private const val LARGEST_FIGURE = 1.2f
private const val LARGEST_HABIT = 1.3f
private const val HABITS_IN_A_ROW = 4
private const val HABITS_IN_A_ROW_OF_LARGE_TEXT = 2

@Composable
fun ColumnScope.TodayPage(shown: Shown, panel: Panel, now: NowPage, actions: LifeActions) {
    val route = actions.route
    val partner by actions.desk.laptops.partner.collectAsStateWithLifecycle()
    val conversation by actions.desk.asked.conversation.collectAsStateWithLifecycle()
    TodayHead(panel, partner.takeIf { it.trouble != null && it.hasWaiting && !shown.showsSamples }, actions)
    PageBody {
        DayArc(now) { TimeLeft(now) }
        now.golden?.let {
            val changePlace = Modifier
                .fillMaxWidth()
                .clickable(onClickLabel = "Change the place", role = Role.Button) { route.open(Sheet.Place) }
                .heightIn(min = Space.touch)
            GoldenHourLine(it, changePlace, Arrangement.Center)
        }
        now.next.forEach { NextEventLine(it) { route.go(Stop.Days) } }
        if (!shown.showsSamples) AskedLook(conversation) { route.go(Stop.Asked) }
        if (panel.isEmpty) {
            FirstLines(partner.laptop == null && !shown.showsSamples, actions)
        } else {
            TheOneThing(panel.home, now, actions)
            Habits(panel.home.habits, actions::press)
            Figures(panel, actions)
            AlsoToday(panel.home.others, actions)
            Needs(panel.home.needs, actions)
            val asksAboutReminder = panel.canRemind && !shown.showsSamples && shown.reminder == ReminderChoice.Undecided
            if (asksAboutReminder) ReminderQuestion(actions.remind)
        }
    }
}

@Composable
private fun TodayHead(panel: Panel, away: Partner?, actions: LifeActions) {
    val palette = LifeTheme.palette
    Row(
        Modifier.fillMaxWidth().padding(start = Space.gap, end = Space.small),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Row(
            Modifier
                .weight(1f, fill = false)
                .clip(Shape.round)
                .clickable(onClickLabel = "Open the month", role = Role.Button) { actions.route.go(Stop.Days) }
                .heightIn(min = Space.touch)
                .padding(horizontal = Space.small),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                panel.today.brief(),
                Modifier.weight(1f, fill = false).semantics { heading() },
                style = Type.head,
                color = palette.bright,
            )
            Picture(Icons.Next, palette.muted, size = Size.smallIcon)
        }
        away?.let { WaitingMark(it) { actions.route.go(Stop.Laptop) } }
        IconButton(Icons.More, "More", { actions.route.open(Sheet.Menu) })
    }
}

@Composable
private fun WaitingMark(away: Partner, onOpen: () -> Unit) {
    val count = away.waiting.size
    val reason = away.trouble?.told(away.laptop?.name)?.title.orEmpty()
    val palette = LifeTheme.palette
    Row(
        Modifier
            .clip(Shape.round)
            .clickable(role = Role.Button, onClick = onOpen)
            .heightIn(min = Space.touch)
            .padding(horizontal = Space.small)
            .semantics(mergeDescendants = true) {
                contentDescription = "$reason, ${changesWait(count)}"
            },
        horizontalArrangement = Arrangement.spacedBy(Space.tight),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Picture(Icons.Laptop, palette.warn, size = Size.icon)
        Text("$count wait", Modifier.clearAndSetSemantics {}, style = Type.link, color = palette.warn)
    }
}

@Composable
private fun TimeLeft(now: NowPage) = TextNoLargerThan(LARGEST_FIGURE) {
    val palette = LifeTheme.palette
    Column(
        Modifier.semantics(mergeDescendants = true) {},
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text(now.left, style = Type.figure, color = palette.bright)
        Text(now.told, style = Type.note, color = palette.muted)
    }
}

@Composable
private fun NextEventLine(event: NextEvent, onOpen: () -> Unit) {
    val palette = LifeTheme.palette
    Row(
        Modifier
            .fillMaxWidth()
            .clickable(onClickLabel = "Open the day", role = Role.Button, onClick = onOpen)
            .heightIn(min = Space.touch)
            .padding(horizontal = Space.side),
        horizontalArrangement = Arrangement.spacedBy(Space.close),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.size(width = 4.dp, height = 28.dp).background(palette.cool, Shape.round))
        Text(event.time, style = Type.sum, color = palette.cool)
        Text(event.title, Modifier.weight(1f), style = Type.strong, color = palette.bright)
        Text(event.told, style = Type.note, color = palette.muted)
    }
}

@Composable
private fun AskedLook(conversation: Conversation, onOpen: () -> Unit) {
    val needing = conversation.lines.filter { it.state.needsThePerson }
    val first = conversation.question ?: needing.firstOrNull() ?: return
    val palette = LifeTheme.palette
    val more = needing.size - 1
    Row(
        Modifier
            .fillMaxWidth()
            .padding(start = Space.gap, end = Space.gap, top = Space.tiny, bottom = Space.gap)
            .clip(Shape.box)
            .background(palette.selection)
            .clickable(onClickLabel = "Look", role = Role.Button, onClick = onOpen)
            .heightIn(min = Space.tallRow)
            .padding(horizontal = Space.wide, vertical = Space.gap),
        horizontalArrangement = Arrangement.spacedBy(Space.apart),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Picture(Icons.Bell, palette.warn)
        Column(Modifier.weight(1f)) {
            Text(
                first.state.told + if (more > 0) ", and $more more" else "",
                style = Type.head,
                color = palette.bright,
            )
            Text(
                "\u201C${first.words}\u201D",
                style = Type.note,
                color = palette.text,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
        }
        Picture(Icons.Next, palette.accent, size = Size.icon)
    }
}

@Composable
private fun FirstLines(canJoin: Boolean, actions: LifeActions) {
    val palette = LifeTheme.palette
    if (canJoin) {
        DecisionCard(Modifier.padding(top = Space.small)) {
            Text("Is Life on your laptop?", style = Type.question, color = palette.bright)
            LifeButton(
                "Join the laptop",
                { actions.route.go(Stop.Laptop) },
                Modifier.fillMaxWidth().padding(top = Space.small),
                icon = Icons.Scan,
            )
        }
    }
    SectionHead(if (canJoin) "Or write the first line" else "Write the first line")
    LinesOf(LinesToStartWith) { line ->
        Row(
            Modifier
                .fillMaxWidth()
                .clickable(role = Role.Button) { actions.route.open(Sheet.Write(line)) }
                .heightIn(min = Space.button),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(line, Modifier.weight(1f), style = Type.strong, color = palette.bright)
            Picture(Icons.Next, palette.accent, size = Size.icon)
        }
    }
    Box(Modifier.fillMaxWidth().padding(top = Space.small), contentAlignment = Alignment.Center) {
        LinkButton("Look around with sample data", { actions.desk.showSamples(true) })
    }
}

@Composable
private fun TheOneThing(home: Home, now: NowPage, actions: LifeActions) {
    val palette = LifeTheme.palette
    val one = home.one
    val choose = { actions.route.open(Sheet.Choose) }
    if (one == null) {
        if (home.offers.isEmpty()) return NothingPlanned(home, now, actions)
        DecisionCard(inside = PaddingValues(start = Space.tiny, end = Space.gap, top = Space.card, bottom = Space.close)) {
            Text(
                now.question,
                Modifier.padding(horizontal = Space.wide),
                style = Type.question,
                color = palette.bright,
            )
            home.offers.forEachIndexed { index, offer ->
                if (index > 0) Rule()
                OfferRow(offer, actions)
            }
        }
        return
    }
    DecisionCard(Modifier.fadedWhileLeaving(one.reference)) {
        if (one.isDone) {
            Row(horizontalArrangement = Arrangement.spacedBy(Space.close), verticalAlignment = Alignment.CenterVertically) {
                Box(Modifier.size(28.dp).background(palette.good, Shape.round), contentAlignment = Alignment.Center) {
                    Picture(Icons.Check, palette.onAccent, size = Size.icon)
                }
                Text(one.text, style = Type.question.struck(true), color = palette.muted)
            }
            if (home.offers.isNotEmpty() && !now.isEvening) {
                LifeButton(
                    "Choose the next one",
                    choose,
                    Modifier.fillMaxWidth().padding(top = Space.small),
                    ButtonLook.Soft,
                )
            }
        } else {
            Text("The one thing", style = Type.name, color = palette.muted)
            Text(
                one.text,
                Modifier.clickable(onClickLabel = "Change", role = Role.Button) { actions.openEntry(one.reference) }
                    .fillMaxWidth()
                    .heightIn(min = Space.touch)
                    .wrapContentHeight(Alignment.CenterVertically),
                style = Type.large,
                color = palette.bright,
            )
            one.leadsTo?.let { GoalName(it) }
            one.late?.let { Text(it, style = Type.note, color = palette.warn) }
            Buttons(Modifier.padding(top = Space.small)) { each ->
                LifeButton("Done", { actions.finish(one.reference, isDone = true) }, each, icon = Icons.Check)
                if (now.isEvening || home.offers.isEmpty()) {
                    LifeButton("Tomorrow", { actions.putOff(one.reference) }, each, ButtonLook.Line)
                } else {
                    LifeButton("Another one", choose, each, ButtonLook.Line)
                }
            }
        }
    }
}

@Composable
private fun NothingPlanned(home: Home, now: NowPage, actions: LifeActions) {
    val hasOtherPlans = home.others.isNotEmpty() || now.events.isNotEmpty() || now.next.isNotEmpty()
    FlowRow(
        Modifier.fillMaxWidth().padding(horizontal = Space.side),
        horizontalArrangement = Arrangement.Center,
        itemVerticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            if (hasOtherPlans) "Nothing else planned today" else "Nothing planned today",
            style = Type.body,
            color = LifeTheme.palette.muted,
        )
        LinkButton("Write one thing", { actions.route.open(Sheet.Write()) })
    }
}

@Composable
private fun Habits(habits: List<HabitLine>, onPress: (HabitLine) -> Unit) {
    if (habits.isEmpty()) return
    SectionHead("Habits")
    val inARow = if (isTextLarge()) HABITS_IN_A_ROW_OF_LARGE_TEXT else HABITS_IN_A_ROW
    val columns = inARow.coerceAtMost(habits.size)
    TextNoLargerThan(LARGEST_HABIT) {
        habits.chunked(inARow).forEach { row ->
            Row(Modifier.fillMaxWidth().padding(horizontal = Space.small)) {
                row.forEach { habit -> Habit(habit, onPress, Modifier.weight(1f)) }
                repeat(columns - row.size) { Box(Modifier.weight(1f)) }
            }
        }
    }
}

@Composable
private fun Habit(habit: HabitLine, onPress: (HabitLine) -> Unit, modifier: Modifier) {
    val palette = LifeTheme.palette
    Column(
        modifier
            .clip(Shape.box)
            .toggleable(habit.doneToday, role = Role.Checkbox) { onPress(habit) }
            .semantics {
                contentDescription = habit.title
                habit.progress?.let { stateDescription = it }
            }
            .padding(vertical = Space.small),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(Space.tiny),
    ) {
        Ring(habit.share.toFloat(), habit.doneToday, habit.progress?.substringBefore(' '))
        Text(
            habit.title,
            Modifier.clearAndSetSemantics {},
            style = Type.name,
            color = if (habit.doneToday) palette.muted else palette.text,
            textAlign = TextAlign.Center,
        )
    }
}

private data class Figure(val title: String, val value: String, val onOpen: () -> Unit)

@Composable
private fun Figures(panel: Panel, actions: LifeActions) {
    val weight = panel.health.measures.find { it.name == panel.health.weightName }
    val money = panel.money.figure
    val figures = listOfNotNull(
        Figure(money.title, money.value) { actions.route.go(Stop.Money) }.takeIf { panel.money.hasMoved },
        weight?.let { Figure(it.title, it.value) { actions.route.open(Sheet.Measure(it.name)) } },
    )
    if (figures.isEmpty()) return
    val palette = LifeTheme.palette
    Rule(Modifier.padding(top = Space.gap))
    if (isTextLarge()) {
        figures.forEachIndexed { index, figure ->
            if (index > 0) Rule()
            FigureTile(figure, Modifier.fillMaxWidth())
        }
    } else {
        Row(Modifier.height(IntrinsicSize.Min)) {
            figures.forEachIndexed { index, figure ->
                if (index > 0) Box(Modifier.width(Space.line).fillMaxHeight().background(palette.line))
                FigureTile(figure, Modifier.weight(1f))
            }
        }
    }
    Rule()
}

@Composable
private fun FigureTile(figure: Figure, modifier: Modifier) {
    val palette = LifeTheme.palette
    Row(
        modifier
            .clickable(role = Role.Button, onClick = figure.onOpen)
            .heightIn(min = 72.dp)
            .padding(start = Space.side, end = Space.small, top = Space.close, bottom = Space.close),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(figure.title, style = Type.name, color = palette.muted)
            Text(figure.value, style = Type.tile, color = palette.bright)
        }
        Picture(Icons.Next, palette.muted, size = Size.smallIcon)
    }
}

@Composable
private fun AlsoToday(others: List<EntryLine>, actions: LifeActions) {
    if (others.isEmpty()) return
    SectionHead("Also today")
    LinesOf(others) { TaskRow(it, actions::finish, actions::openEntry) }
}

@Composable
private fun Needs(needs: List<NeedLine>, actions: LifeActions) {
    if (needs.isEmpty()) return
    SectionHead("Needs you")
    LinesOf(needs) { need -> ActionRow(need, actions::take) }
}

@Composable
private fun ReminderQuestion(remind: (Boolean) -> Unit) {
    val palette = LifeTheme.palette
    DecisionCard(Modifier.padding(top = Space.wide)) {
        Text("One reminder a day?", style = Type.question, color = palette.bright)
        Text("At 9:00, only when something is due.", style = Type.note, color = palette.text)
        Buttons(Modifier.padding(top = Space.small)) { each ->
            LifeButton("Remind me", { remind(true) }, each, icon = Icons.Bell)
            LifeButton("No, thanks", { remind(false) }, each, ButtonLook.Line)
        }
    }
}
