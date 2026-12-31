package app.life.panel.ui.pages

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import app.life.core.BigGoalLine
import app.life.core.Care
import app.life.core.GoalLine
import app.life.core.GoalsPage
import app.life.panel.ui.LifeActions
import app.life.panel.ui.Sheet
import app.life.panel.ui.Stop
import app.life.panel.ui.draw.GoalRange
import app.life.panel.ui.draw.SignMark
import app.life.panel.ui.parts.DecisionCard
import app.life.panel.ui.parts.Icons
import app.life.panel.ui.parts.LifeButton
import app.life.panel.ui.parts.LinesOf
import app.life.panel.ui.parts.LinkButton
import app.life.panel.ui.parts.PageBody
import app.life.panel.ui.parts.Picture
import app.life.panel.ui.parts.SectionHead
import app.life.panel.ui.parts.TickBox
import app.life.panel.ui.parts.fadedWhileLeaving
import app.life.panel.ui.subject
import app.life.panel.ui.theme.LifeTheme
import app.life.panel.ui.theme.Shape
import app.life.panel.ui.theme.Size
import app.life.panel.ui.theme.Space
import app.life.panel.ui.theme.Type
import app.life.panel.ui.verb

@Composable
fun ColumnScope.GoalsPage(goals: GoalsPage, actions: LifeActions) {
    val palette = LifeTheme.palette
    val begin = { actions.route.go(Stop.NewGoal) }
    Row(
        Modifier.fillMaxWidth().heightIn(min = Space.button).padding(start = Space.side, end = Space.small),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text("Goals", Modifier.weight(1f).semantics { heading() }, style = Type.title, color = palette.bright)
        if (goals.big.isNotEmpty()) LinkButton("New goal", begin)
    }
    PageBody {
        if (goals.big.isEmpty()) {
            DecisionCard(Modifier.padding(top = Space.side)) {
                Text("What do you want in a few years?", style = Type.question, color = palette.bright)
                LifeButton("New goal", begin, Modifier.fillMaxWidth().padding(top = Space.small), icon = Icons.Plus)
            }
        } else {
            GoalRange(goals.big, Modifier.fillMaxWidth().height(220.dp))
            LinesOf(goals.big) { BigGoalRow(it, actions) }
        }
        if (goals.small.isNotEmpty()) {
            SectionHead("Small goals")
            LinesOf(goals.small) { SmallGoalRow(it, actions) }
        }
    }
}

@Composable
private fun BigGoalRow(goal: BigGoalLine, actions: LifeActions) {
    val palette = LifeTheme.palette
    val step = goal.step
    Row(Modifier.fadedWhileLeaving(step?.reference).heightIn(min = 78.dp), verticalAlignment = Alignment.CenterVertically) {
        Row(
            Modifier
                .weight(1f)
                .clip(Shape.field)
                .clickable(role = Role.Button) { actions.route.go(Stop.Goal(goal.reference)) }
                .heightIn(min = 76.dp)
                .padding(vertical = Space.small),
            horizontalArrangement = Arrangement.spacedBy(Space.gap),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Box(Modifier.width(40.dp), contentAlignment = Alignment.Center) {
                SignMark(goal.sign, if (goal.isWaiting) palette.muted else palette.hue(goal.hue))
            }
            Column(Modifier.weight(1f)) {
                Text(goal.title, style = Type.head, color = if (goal.isWaiting) palette.muted else palette.bright)
                when {
                    step != null -> Text(step.text, style = Type.note, color = palette.text)
                    goal.isWaiting -> Text(goal.withoutAStep, style = Type.note, color = palette.muted)
                    else -> Text(goal.withoutAStep, style = Type.name, color = palette.warn)
                }
            }
        }
        when {
            step != null ->
                TickBox(false, "Done: ${step.text}", { actions.finish(step.reference, isDone = true) }, Modifier.offset(x = Space.gap))
            goal.isWaiting -> Picture(Icons.Next, palette.muted, size = Size.smallIcon)
            else -> LinkButton(
                "Add",
                { actions.route.open(Sheet.Write(goal = goal.reference)) },
                Modifier.offset(x = Space.insideLink),
                spoken = "Add a next step: ${goal.title}",
            )
        }
    }
}

@Composable
private fun SmallGoalRow(goal: GoalLine, actions: LifeActions) {
    val palette = LifeTheme.palette
    val isReached = goal.care is Care.Reached
    val open = Modifier.clickable(role = Role.Button) { actions.take(goal.care) }
    Column(
        Modifier
            .fadedWhileLeaving(goal.care.subject)
            .fillMaxWidth()
            .then(if (isReached) Modifier else open)
            .heightIn(min = Space.row)
            .padding(vertical = Space.gap),
        verticalArrangement = Arrangement.spacedBy(Space.small),
    ) {
        Row(horizontalArrangement = Arrangement.spacedBy(Space.gap), verticalAlignment = Alignment.CenterVertically) {
            Text(goal.title, Modifier.weight(1f), style = Type.body, color = palette.bright)
            Text("${goal.current} / ${goal.target}", style = Type.amount, color = palette.muted)
        }
        Box(Modifier.fillMaxWidth().height(6.dp).clip(Shape.round).background(palette.line)) {
            Box(
                Modifier
                    .fillMaxWidth(goal.progress.toFloat().coerceIn(0f, 1f))
                    .fillMaxHeight()
                    .background(palette.good),
            )
        }
        if (isReached) {
            LinkButton(
                goal.care.verb,
                { actions.take(goal.care) },
                Modifier.align(Alignment.End).offset(x = Space.insideLink),
                spoken = "${goal.care.verb}: ${goal.title}",
            )
        }
    }
}
