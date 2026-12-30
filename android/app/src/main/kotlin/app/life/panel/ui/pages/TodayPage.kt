package app.life.panel.ui.pages

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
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
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import app.life.core.Care
import app.life.core.EntryLine
import app.life.core.GoalLine
import app.life.core.HabitLine
import app.life.core.NeedLine
import app.life.core.Panel as LifePanel
import app.life.panel.R
import app.life.panel.data.ReminderChoice
import app.life.panel.ui.parts.ActionText
import app.life.panel.ui.parts.Bar
import app.life.panel.ui.parts.CheckBox
import app.life.panel.ui.parts.EntryRow
import app.life.panel.ui.parts.ExampleRow
import app.life.panel.ui.parts.Hint
import app.life.panel.ui.parts.IconAction
import app.life.panel.ui.parts.PageList
import app.life.panel.ui.parts.PageTitle
import app.life.panel.ui.parts.Panel
import app.life.panel.ui.parts.SidePadding
import app.life.panel.ui.parts.Spread
import app.life.panel.ui.parts.TouchHeight
import app.life.panel.ui.parts.dayAndMonth
import app.life.panel.ui.parts.daysLeft
import app.life.panel.ui.parts.weekday
import app.life.panel.ui.theme.LifeTheme
import java.time.LocalDate
import kotlin.math.roundToInt

private const val DAYS_SHOWN = 7

interface TodayActions {
    fun finish(entry: EntryLine)
    fun finishLeftover(entry: EntryLine)
    fun check(habit: HabitLine)
    fun more(entry: EntryLine)
    fun take(care: Care)
    fun type(words: String)
    fun showSamples()
    fun openMore()
    fun chooseReminder(choice: ReminderChoice)
}

@Composable
fun TodayPage(panel: LifePanel, reminder: ReminderChoice, showsSamples: Boolean, actions: TodayActions) {
    val home = panel.home
    PageList {
        item(key = "title") {
            PageTitle(panel.today.weekday(), panel.today.dayAndMonth()) {
                IconAction(R.drawable.ic_more, "More", onClick = actions::openMore)
            }
        }
        if (panel.isEmpty) {
            item(key = "start") { StartPanel(panel.firstSteps, actions) }
            return@PageList
        }
        if (panel.unreadableLines > 0) {
            item(key = "unreadable") { UnreadablePanel(panel.unreadableLines) }
        }
        if (home.needs.isNotEmpty()) {
            item(key = "needs") { NeedsPanel(home.needs, actions) }
        }
        if (panel.canRemind && reminder == ReminderChoice.Undecided && !showsSamples) {
            item(key = "reminder") { ReminderPanel(actions) }
        }
        item(key = "day") { DayPanel(home.entries, home.tasksDone, home.tasks, panel.today, actions) }
        if (home.leftovers.isNotEmpty()) {
            item(key = "leftovers") {
                Panel("Left over", aside = "from earlier days") {
                    home.leftovers.forEach { entry ->
                        EntryRow(entry, panel.today, { actions.finishLeftover(entry) }, { actions.more(entry) })
                    }
                }
            }
        }
        item(key = "habits") { HabitsPanel(home.habits, actions) }
        item(key = "goals") { GoalsPanel(home.goals, actions) }
    }
}

@Composable
private fun StartPanel(steps: List<String>, actions: TodayActions) {
    Panel("Start here") {
        Hint("Write one line and Life understands it. Tap an example, change it and save.")
        ExampleRow("Call Anna tomorrow", "a task") { actions.type("Call Anna tomorrow") }
        steps.forEach { step -> ExampleRow(step, aboutStep(step)) { actions.type(step) } }
        Hint("Not sure yet? Look around with invented data. It stays apart from yours.")
        ActionText("Try with sample data", Modifier.padding(horizontal = 4.dp), onClick = actions::showSamples)
    }
}

private fun aboutStep(step: String): String = when (step.substringBefore(' ')) {
    "weight" -> "a measurement"
    "balance" -> "an account and what is on it"
    "goal" -> "a goal with a last day"
    "habit" -> "a habit and when you do it"
    else -> "one line"
}

@Composable
private fun UnreadablePanel(lines: Int) {
    Panel("Some data could not be read") {
        Hint("$lines damaged lines were left out. Nothing was deleted.")
    }
}

@Composable
private fun NeedsPanel(needs: List<NeedLine>, actions: TodayActions) {
    Panel("Needs you", aside = needs.size.toString()) {
        needs.forEach { need -> NeedRow(need) { actions.take(need.care) } }
    }
}

private val NeedLine.verb: String
    get() = when (care) {
        is Care.Pay -> "Paid"
        is Care.Type -> "Add"
        is Care.Measure -> "Measure"
        Care.Review -> "Write"
        Care.Money -> "Look"
        is Care.Reached -> "Done"
    }

@Composable
private fun NeedRow(need: NeedLine, onTake: () -> Unit) {
    val palette = LifeTheme.palette
    Row(
        Modifier
            .fillMaxWidth()
            .clickable(onClickLabel = need.verb, role = Role.Button, onClick = onTake)
            .heightIn(min = TouchHeight)
            .padding(horizontal = SidePadding, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            " ▲ ",
            Modifier.padding(end = 10.dp).clearAndSetSemantics {},
            style = LifeTheme.type.bodyLarge,
            color = if (need.isUrgent) palette.warn else palette.muted,
        )
        Spread(
            Modifier.weight(1f),
            start = { Text(need.text, style = LifeTheme.type.bodyLarge, color = palette.text) },
            end = {
                Text(
                    need.verb,
                    style = LifeTheme.type.labelLarge,
                    fontWeight = FontWeight.Bold,
                    color = palette.accent,
                )
            },
        )
    }
}

@Composable
private fun ReminderPanel(actions: TodayActions) {
    Panel("One reminder a day?") {
        Hint("At 9:00, and only when a payment, a deadline, a measurement or your weekly review is due.")
        Row(Modifier.padding(horizontal = 4.dp)) {
            ActionText("Remind me") { actions.chooseReminder(ReminderChoice.On) }
            ActionText("No, thanks") { actions.chooseReminder(ReminderChoice.Off) }
        }
    }
}

@Composable
private fun DayPanel(entries: List<EntryLine>, done: Int, tasks: Int, today: LocalDate, actions: TodayActions) {
    Panel("Today", aside = if (tasks > 0) "$done of $tasks done" else null) {
        if (tasks > 0) {
            Bar(
                done.toDouble() / tasks,
                LifeTheme.palette.good,
                Modifier.padding(horizontal = SidePadding, vertical = 4.dp),
            )
        }
        if (entries.isEmpty()) Hint("Nothing planned yet. Tap + to add the first thing.")
        entries.forEach { entry ->
            EntryRow(entry, today, { actions.finish(entry) }, { actions.more(entry) })
        }
    }
}

@Composable
private fun HabitsPanel(habits: List<HabitLine>, actions: TodayActions) {
    Panel("Habits", aside = if (habits.isEmpty()) null else "this week") {
        if (habits.isEmpty()) {
            ExampleRow("habit Read 20 pages, in bed", "adds a habit and when you do it") {
                actions.type("habit Read 20 pages, in bed")
            }
        }
        habits.forEach { habit -> HabitRow(habit) { actions.check(habit) } }
    }
}

@Composable
private fun HabitRow(habit: HabitLine, onCheck: () -> Unit) {
    val palette = LifeTheme.palette
    Row(
        Modifier
            .fillMaxWidth()
            .toggleable(value = habit.doneToday, role = Role.Checkbox) { onCheck() }
            .heightIn(min = TouchHeight)
            .padding(horizontal = SidePadding, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        CheckBox(habit.doneToday)
        Spread(
            Modifier.weight(1f),
            start = {
                Column {
                    Text(
                        habit.title,
                        style = LifeTheme.type.bodyLarge,
                        color = if (habit.doneToday) palette.muted else palette.text,
                    )
                    Text(
                        listOfNotNull(habit.cue, habit.often).joinToString(" · "),
                        style = LifeTheme.type.bodySmall,
                        color = palette.muted,
                    )
                }
            },
            end = {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    HabitDays(habit.recent.takeLast(DAYS_SHOWN))
                    Text(
                        "${habit.doneThisWeek}/${habit.timesAWeek}",
                        Modifier.padding(start = 10.dp).semantics {
                            contentDescription = "${habit.doneThisWeek} of ${habit.timesAWeek} this week"
                        },
                        style = LifeTheme.type.bodyMedium,
                        color = if (habit.doneThisWeek >= habit.timesAWeek) palette.good else palette.text,
                    )
                }
            },
        )
    }
}

@Composable
private fun HabitDays(days: List<Boolean>) {
    val palette = LifeTheme.palette
    Row(Modifier.clearAndSetSemantics {}, horizontalArrangement = Arrangement.spacedBy(1.dp)) {
        days.forEach { isDone ->
            Text(
                if (isDone) "×" else "·",
                style = LifeTheme.type.bodyMedium,
                color = if (isDone) palette.good else palette.muted,
            )
        }
    }
}

@Composable
private fun GoalsPanel(goals: List<GoalLine>, actions: TodayActions) {
    Panel("Goals", aside = if (goals.isEmpty()) null else "line shows the pace") {
        if (goals.isEmpty()) {
            ExampleRow("goal Spanish 0..500 words @06-01", "adds a goal with a last day") {
                actions.type("goal Spanish 0..500 words @06-01")
            }
        }
        goals.forEach { goal -> GoalRow(goal) { actions.take(goal.care) } }
    }
}

@Composable
private fun GoalRow(goal: GoalLine, onTake: () -> Unit) {
    val palette = LifeTheme.palette
    val color = if (goal.isOnTrack) palette.good else palette.warn
    val label = when (goal.care) {
        is Care.Reached -> "mark as reached"
        Care.Money -> "open Money"
        else -> "add progress"
    }
    Column(
        Modifier
            .fillMaxWidth()
            .clickable(onClickLabel = label, role = Role.Button, onClick = onTake)
            .padding(horizontal = SidePadding, vertical = 8.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Spread(
            start = { Text(goal.title, style = LifeTheme.type.bodyLarge, color = palette.text) },
            end = {
                Text(
                    "${goal.current} → ${goal.target}",
                    style = LifeTheme.type.bodyMedium,
                    color = color,
                )
            },
        )
        Bar(goal.progress, color, expected = goal.expected)
        Text(
            "${(goal.progress * 100).roundToInt()}% · ${if (goal.isReached) "reached, tap to finish" else daysLeft(goal.daysLeft)}",
            style = LifeTheme.type.bodySmall,
            color = palette.muted,
        )
    }
}
