package app.life.panel.ui.pages

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.selection.selectable
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import app.life.core.HealthPage
import app.life.core.MeasureLine
import app.life.panel.ui.parts.ActionText
import app.life.panel.ui.parts.ExampleRow
import app.life.panel.ui.parts.Hint
import app.life.panel.ui.parts.LineChart
import app.life.panel.ui.parts.PageList
import app.life.panel.ui.parts.PageTitle
import app.life.panel.ui.parts.Panel
import app.life.panel.ui.parts.SidePadding
import app.life.panel.ui.parts.Spread
import app.life.panel.ui.parts.TouchHeight
import app.life.panel.ui.parts.ahead
import app.life.panel.ui.parts.dayAndMonth
import app.life.panel.ui.parts.shortDay
import app.life.panel.ui.theme.LifeTheme
import app.life.panel.ui.theme.Palette
import java.time.LocalDate

private const val LEAST_CHART_POINTS = 2

@Composable
fun HealthPage(health: HealthPage, today: LocalDate, onType: (String) -> Unit, onMeasure: () -> Unit) {
    var chosen by rememberSaveable { mutableStateOf<String?>(null) }
    val shown = health.measures.find { it.name == chosen } ?: health.measures.firstOrNull()
    PageList {
        item(key = "title") {
            PageTitle("Health") { ActionText("Measure", onClick = onMeasure) }
        }
        if (shown == null) {
            item(key = "start") { StartHealthPanel(onType) }
            return@PageList
        }
        item(key = "chart") { MeasurePanel(shown, today) }
        item(key = "body") {
            Panel("Body", aside = "since last time") {
                health.measures.forEach { measure ->
                    MeasureRow(measure, measure.name == shown.name) { chosen = measure.name }
                }
            }
        }
        item(key = "next") { NextPanel(health, today, onType) }
    }
}

@Composable
private fun StartHealthPanel(onType: (String) -> Unit) {
    Panel("Start with your weight") {
        ExampleRow("weight 82.4", "today's weight") { onType("weight 82.4") }
        ExampleRow("target weight 78", "the weight you want") { onType("target weight 78") }
        ExampleRow("waist 90", "a tape measurement, asked for again every 2 weeks") { onType("waist 90") }
        Hint("Life calculates your body fat from your height, waist, neck and sex.")
    }
}

private fun MeasureLine.trendColor(palette: Palette) = when (isBetter) {
    true -> palette.good
    false -> palette.warn
    null -> palette.cool
}

@Composable
private fun MeasurePanel(measure: MeasureLine, today: LocalDate) {
    val palette = LifeTheme.palette
    val target = measure.target
    Panel(measure.title, aside = measure.day.ahead(today)) {
        Column(Modifier.padding(horizontal = SidePadding), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Spread(
                start = { Text(measure.value, style = LifeTheme.type.displaySmall, color = palette.bright) },
                end = {
                    if (target != null) {
                        Text("target $target", style = LifeTheme.type.bodyMedium, color = palette.muted)
                    }
                },
            )
            if (measure.points.size >= LEAST_CHART_POINTS) {
                val since = measure.points.first().day.shortDay()
                LineChart(
                    measure.points,
                    measure.trendColor(palette),
                    "${measure.title} since $since, now ${measure.value}",
                    target = measure.targetValue,
                )
                Spread(
                    start = { Text(since, style = LifeTheme.type.bodySmall, color = palette.muted) },
                    end = {
                        Text(measure.day.shortDay(), style = LifeTheme.type.bodySmall, color = palette.muted)
                    },
                )
            }
            val pace = measure.perWeek?.let { "$it a week" }
            val forecast = measure.reachesOn?.let { "on target by ${it.dayAndMonth(today)}" }
            val outlook = listOfNotNull(pace, forecast ?: "on target".takeIf { measure.isOnTarget })
            if (outlook.isNotEmpty()) {
                Text(outlook.joinToString(" · "), style = LifeTheme.type.bodyMedium, color = palette.text)
            }
        }
    }
}

@Composable
private fun MeasureRow(measure: MeasureLine, isShown: Boolean, onShow: () -> Unit) {
    val palette = LifeTheme.palette
    Spread(
        Modifier
            .background(if (isShown) palette.selection else palette.raised)
            .selectable(isShown, role = Role.Tab, onClick = onShow)
            .heightIn(min = TouchHeight)
            .padding(horizontal = SidePadding, vertical = 6.dp),
        start = {
            Column {
                Text(measure.title, style = LifeTheme.type.bodyLarge, color = palette.text)
                measure.target?.let {
                    Text("target $it", style = LifeTheme.type.bodySmall, color = palette.muted)
                }
            }
        },
        end = {
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
                measure.change?.let {
                    val color = if (measure.isBetter == null) palette.muted else measure.trendColor(palette)
                    Text(it, style = LifeTheme.type.bodyMedium, color = color)
                }
                Text(measure.value, style = LifeTheme.type.bodyLarge, color = palette.bright)
            }
        },
    )
}

@Composable
private fun NextPanel(health: HealthPage, today: LocalDate, onType: (String) -> Unit) {
    Panel("Next") {
        Column(Modifier.fillMaxWidth()) {
            health.weighDue?.let { Hint("Weigh yourself ${it.dueText(today)}") }
            health.tapeDue?.let { Hint("Measure with the tape ${it.dueText(today)}") }
            if (health.bodyFatIsCalculated && health.bodyFatNeeds.isEmpty()) {
                Hint("Body fat is calculated from your tape measurements")
            }
            health.bodyFatNeeds.forEach { need ->
                ExampleRow(need, "body fat still needs this") { onType(need) }
            }
        }
    }
}

private fun LocalDate.dueText(today: LocalDate) = if (this <= today) "now" else ahead(today)
