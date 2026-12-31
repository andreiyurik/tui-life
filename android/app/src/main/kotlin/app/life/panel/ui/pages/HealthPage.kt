package app.life.panel.ui.pages

import androidx.compose.foundation.clickable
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
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import app.life.core.HealthPage
import app.life.core.MeasureLine
import app.life.panel.ui.LifeActions
import app.life.panel.ui.Sheet
import app.life.panel.ui.draw.BodyHeight
import app.life.panel.ui.draw.BodyShape
import app.life.panel.ui.draw.ChestLabelAt
import app.life.panel.ui.draw.NeckLabelAt
import app.life.panel.ui.draw.WaistLabelAt
import app.life.panel.ui.draw.WeightLine
import app.life.panel.ui.parts.DecisionCard
import app.life.panel.ui.parts.FactRow
import app.life.panel.ui.parts.Icons
import app.life.panel.ui.parts.LifeButton
import app.life.panel.ui.parts.LinesOf
import app.life.panel.ui.parts.PageBody
import app.life.panel.ui.parts.PageHead
import app.life.panel.ui.theme.LifeTheme
import app.life.panel.ui.theme.Shape
import app.life.panel.ui.theme.Space
import app.life.panel.ui.theme.TextNoLargerThan
import app.life.panel.ui.theme.Type

private const val LARGEST_LABEL = 1.2f

private data class Label(val name: String, val top: Dp, val isRight: Boolean)

private val LabelsOnTheBody = listOf(
    Label("neck", NeckLabelAt, true),
    Label("chest", ChestLabelAt, false),
    Label("waist", WaistLabelAt, false),
)

@Composable
fun ColumnScope.HealthPage(health: HealthPage, actions: LifeActions) {
    val measure = { name: String -> actions.route.open(Sheet.Measure(name)) }
    val known = health.measures.associateBy { it.name }
    val weight = known[health.weightName]
    val shownOnTheBody = LabelsOnTheBody.map { it.name } + health.weightName
    PageHead("Health", actions::back)
    PageBody {
        if (weight == null) AskForWeight { measure(health.weightName) }
        Body(health, known, measure)
        if (weight != null) WeightCard(weight) { measure(health.weightName) }
        LinesOf(health.facts, Modifier.padding(top = Space.small)) { FactRow(it.title, it.value) }
        LinesOf(health.measures.filter { it.name !in shownOnTheBody }) { line ->
            FactRow(line.title, line.value, Modifier.clickable(role = Role.Button) { measure(line.name) })
        }
    }
}

@Composable
private fun Body(health: HealthPage, known: Map<String, MeasureLine>, onMeasure: (String) -> Unit) {
    Box(Modifier.fillMaxWidth().height(BodyHeight)) {
        BodyShape(Modifier.matchParentSize())
        LabelsOnTheBody.forEach { label ->
            val title = health.fields.find { it.name == label.name }?.title ?: label.name
            BodyLabel(
                title,
                known[label.name]?.value,
                Modifier
                    .align(if (label.isRight) Alignment.TopEnd else Alignment.TopStart)
                    .offset(y = label.top)
                    .padding(horizontal = Space.small),
                if (label.isRight) TextAlign.End else TextAlign.Start,
            ) { onMeasure(label.name) }
        }
    }
}

@Composable
private fun BodyLabel(title: String, value: String?, modifier: Modifier, align: TextAlign, onMeasure: () -> Unit) {
    val palette = LifeTheme.palette
    TextNoLargerThan(LARGEST_LABEL) {
        Column(
            modifier
                .clip(Shape.field)
                .clickable(onClickLabel = "Measure", role = Role.Button, onClick = onMeasure)
                .width(112.dp)
                .heightIn(min = Space.shortRow)
                .padding(horizontal = Space.small, vertical = Space.tiny),
        ) {
            Text(title, Modifier.fillMaxWidth(), style = Type.name, color = palette.muted, textAlign = align)
            Text(
                value ?: "Measure",
                Modifier.fillMaxWidth(),
                style = if (value == null) Type.link else Type.sum,
                color = if (value == null) palette.accent else palette.bright,
                textAlign = align,
            )
        }
    }
}

@Composable
private fun AskForWeight(onMeasure: () -> Unit) {
    DecisionCard(Modifier.padding(top = Space.side)) {
        Text("What do you weigh?", style = Type.question, color = LifeTheme.palette.bright)
        AddWeight(onMeasure)
    }
}

@Composable
private fun AddWeight(onMeasure: () -> Unit) =
    LifeButton("Add weight", onMeasure, Modifier.fillMaxWidth().padding(top = Space.gap), icon = Icons.Plus)

@Composable
private fun WeightCard(weight: MeasureLine, onMeasure: () -> Unit) {
    val palette = LifeTheme.palette
    DecisionCard {
        Row(horizontalArrangement = Arrangement.spacedBy(Space.small)) {
            Text(weight.title, Modifier.weight(1f), style = Type.name, color = palette.muted)
            weight.perWeek?.let { pace ->
                val ink = if (weight.isMovingWell == false) palette.warn else palette.good
                Text("$pace a week", style = Type.name, color = ink)
            }
        }
        Row(horizontalArrangement = Arrangement.spacedBy(Space.small), verticalAlignment = Alignment.Bottom) {
            val value = buildAnnotatedString {
                append(weight.number)
                withStyle(Type.body.toSpanStyle().copy(color = palette.muted)) { append(" ${weight.unit}") }
            }
            Text(value, Modifier.weight(1f), style = Type.total, color = palette.bright)
            weight.toGo?.let {
                Text(it, Modifier.padding(bottom = Space.close), style = Type.body, color = palette.text)
            }
        }
        if (weight.points.size > 1 || weight.targetValue != null) WeightLine(weight)
        AddWeight(onMeasure)
    }
}
