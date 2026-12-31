package app.life.panel.ui.pages

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.selection.toggleable
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import app.life.core.BigGoalLine
import app.life.core.MilestoneLine
import app.life.panel.ui.LifeActions
import app.life.panel.ui.Sheet
import app.life.panel.ui.Stop
import app.life.panel.ui.draw.GoalMountain
import app.life.panel.ui.parts.ActionRow
import app.life.panel.ui.parts.AroundTheMountain
import app.life.panel.ui.parts.DecisionCard
import app.life.panel.ui.parts.FactRow
import app.life.panel.ui.parts.Icons
import app.life.panel.ui.parts.LifeButton
import app.life.panel.ui.parts.LinesOf
import app.life.panel.ui.parts.LinkButton
import app.life.panel.ui.parts.PageBody
import app.life.panel.ui.parts.PageHead
import app.life.panel.ui.parts.SectionHead
import app.life.panel.ui.parts.TickMark
import app.life.panel.ui.parts.fadedWhileLeaving
import app.life.panel.ui.theme.LifeTheme
import app.life.panel.ui.theme.Space
import app.life.panel.ui.theme.Type
import app.life.panel.ui.theme.isTextLarge

private const val I_AM_AT_THE_TOP = "I am at the top"

private class Seen(var goal: BigGoalLine?)

@Composable
fun ColumnScope.GoalPage(current: BigGoalLine?, actions: LifeActions) {
    val seen = remember { Seen(current) }
    if (current != null) seen.goal = current
    val isLeaving = actions.route.stop !is Stop.Goal
    val goal = current ?: seen.goal.takeIf { isLeaving }
    PageHead(goal?.title ?: "Goal", actions::back, under = goal?.by)
    PageBody {
        if (goal == null) {
            GoalIsGone()
        } else {
            Box {
                GoalMountain(goal, Modifier.fillMaxWidth().height(if (isTextLarge()) 230.dp else 262.dp))
                AroundTheMountain(goal.why, by = null)
            }
            val top = goal.atTheTop
            if (top == null) NextStep(goal, actions) else AtTheTop(goal, top, actions)
            goal.number?.let {
                FactRow("So far", it, Modifier.padding(horizontal = Space.side))
            }
            if (goal.milestones.isNotEmpty()) {
                SectionHead("Milestones")
                LinesOf(goal.milestones) { MilestoneRow(it) { actions.finish(it, goal) } }
            } else if (goal.atTheTop == null) {
                LinkButton(
                    I_AM_AT_THE_TOP,
                    { actions.reachTheTop(goal) },
                    Modifier.padding(horizontal = Space.close),
                    color = LifeTheme.palette.muted,
                )
            }
        }
    }
}

@Composable
private fun GoalIsGone() {
    DecisionCard(Modifier.padding(top = Space.side)) {
        Text("This goal is reached or no longer here", style = Type.question, color = LifeTheme.palette.bright)
    }
}

@Composable
private fun AtTheTop(goal: BigGoalLine, told: String, actions: LifeActions) {
    DecisionCard(Modifier.offset(y = (-18).dp)) {
        Text(told, style = Type.question, color = LifeTheme.palette.bright)
        LifeButton(
            I_AM_AT_THE_TOP,
            { actions.reachTheTop(goal) },
            Modifier.fillMaxWidth().padding(top = Space.small),
            icon = Icons.Goals,
        )
    }
    goal.step?.let { step ->
        Column(Modifier.padding(horizontal = Space.side)) {
            ActionRow(
                step.text,
                "Done",
                { actions.finish(step.reference, isDone = true) },
                note = "Next step",
                reference = step.reference,
            )
        }
    }
}

@Composable
private fun NextStep(goal: BigGoalLine, actions: LifeActions) {
    val palette = LifeTheme.palette
    val step = goal.step
    val wide = Modifier.fillMaxWidth().padding(top = Space.small)
    DecisionCard(Modifier.offset(y = (-18).dp).fadedWhileLeaving(step?.reference)) {
        if (step != null) {
            Text("Next step", style = Type.name, color = palette.muted)
            Text(step.text, style = Type.question, color = palette.bright)
            LifeButton("Done", { actions.finish(step.reference, isDone = true) }, wide, icon = Icons.Check)
        } else {
            val ink = if (goal.isStill) palette.warn else palette.bright
            Text(goal.withoutAStep, style = Type.head, color = ink)
            LifeButton(
                "Add a next step",
                { actions.route.open(Sheet.Write(goal = goal.reference)) },
                wide,
                icon = Icons.Pen,
            )
        }
    }
}

@Composable
private fun MilestoneRow(milestone: MilestoneLine, onTurn: () -> Unit) {
    val palette = LifeTheme.palette
    Row(
        Modifier
            .fillMaxWidth()
            .toggleable(
                milestone.isDone,
                enabled = !milestone.isPassedByItself,
                role = Role.Checkbox,
                onValueChange = { onTurn() },
            )
            .heightIn(min = Space.shortRow)
            .padding(vertical = Space.small),
        horizontalArrangement = Arrangement.spacedBy(Space.apart),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        TickMark(milestone.isDone)
        Column(Modifier.weight(1f)) {
            Text(milestone.title, style = Type.body, color = if (milestone.isDone) palette.muted else palette.bright)
            milestone.by?.let { Text(it, style = Type.note, color = palette.muted) }
        }
    }
}
