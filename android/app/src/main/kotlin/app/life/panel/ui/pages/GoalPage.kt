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
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import app.life.core.BigGoalLine
import app.life.core.MilestoneLine
import app.life.panel.ui.LifeActions
import app.life.panel.ui.Sheet
import app.life.panel.ui.draw.GoalMountain
import app.life.panel.ui.parts.DecisionCard
import app.life.panel.ui.parts.FactRow
import app.life.panel.ui.parts.Icons
import app.life.panel.ui.parts.LifeButton
import app.life.panel.ui.parts.LinesOf
import app.life.panel.ui.parts.PageBody
import app.life.panel.ui.parts.PageHead
import app.life.panel.ui.parts.Quote
import app.life.panel.ui.parts.SectionHead
import app.life.panel.ui.parts.TickMark
import app.life.panel.ui.theme.LifeTheme
import app.life.panel.ui.theme.Space
import app.life.panel.ui.theme.Type
import app.life.panel.ui.theme.isTextLarge

private const val SHARE_FOR_THE_QUOTE = 0.4f

@Composable
fun ColumnScope.GoalPage(goal: BigGoalLine?, actions: LifeActions) {
    PageHead(goal?.title ?: "Goal", actions.route::back, under = goal?.by)
    PageBody {
        if (goal == null) {
            GoalIsGone()
        } else {
            Box {
                GoalMountain(goal, Modifier.fillMaxWidth().height(if (isTextLarge()) 230.dp else 262.dp))
                goal.why?.let {
                    Quote(it, Modifier.fillMaxWidth(SHARE_FOR_THE_QUOTE).padding(start = Space.side, top = 6.dp))
                }
            }
            NextStep(goal, actions)
            goal.number?.let {
                FactRow("So far", it, Modifier.padding(horizontal = Space.side))
            }
            if (goal.milestones.isNotEmpty()) {
                SectionHead("Milestones")
                LinesOf(goal.milestones) { MilestoneRow(it) { actions.finish(it, goal) } }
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
private fun NextStep(goal: BigGoalLine, actions: LifeActions) {
    val palette = LifeTheme.palette
    val step = goal.step
    val wide = Modifier.fillMaxWidth().padding(top = Space.small)
    DecisionCard(Modifier.offset(y = (-18).dp)) {
        if (step != null) {
            Text("Next step", style = Type.name, color = palette.muted)
            Text(step.text, style = Type.question, color = palette.bright)
            LifeButton("Done", { actions.finish(step.reference) }, wide, icon = Icons.Check)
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
            .heightIn(min = 52.dp)
            .padding(vertical = Space.small),
        horizontalArrangement = Arrangement.spacedBy(14.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        TickMark(milestone.isDone)
        Column(Modifier.weight(1f)) {
            Text(milestone.title, style = Type.body, color = if (milestone.isDone) palette.muted else palette.bright)
            milestone.by?.let { Text(it, style = Type.note, color = palette.muted) }
        }
    }
}
