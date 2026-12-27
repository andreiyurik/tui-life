package app.life.panel.ui.parts

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.PagerState
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.selection.selectable
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.coerceIn
import androidx.compose.ui.unit.dp
import app.life.core.DayMarks
import app.life.panel.R
import app.life.panel.ui.theme.LifeTheme
import java.time.LocalDate
import java.time.YearMonth
import java.time.temporal.ChronoUnit
import kotlinx.coroutines.launch

private const val MONTHS_EACH_WAY = 1200
private const val LARGEST_GRID_FONT = 1.5f
private val WEEKDAYS = listOf("Mo", "Tu", "We", "Th", "Fr", "Sa", "Su")
private val DayHeight = 50.dp
private val WidestMargin = 6.dp

@Composable
fun MonthPicker(
    marks: Map<LocalDate, DayMarks>,
    today: LocalDate,
    chosen: LocalDate,
    onChoose: (LocalDate) -> Unit,
    modifier: Modifier = Modifier,
    canReturnToToday: Boolean = true,
) {
    val origin = YearMonth.from(today)
    fun pageOf(month: YearMonth) = MONTHS_EACH_WAY + ChronoUnit.MONTHS.between(origin, month).toInt()
    val pager = rememberPagerState(pageOf(YearMonth.from(chosen))) { MONTHS_EACH_WAY * 2 + 1 }
    LaunchedEffect(chosen) { pager.animateScrollToPage(pageOf(YearMonth.from(chosen))) }
    val scope = rememberCoroutineScope()
    fun returnToToday() {
        onChoose(today)
        scope.launch { pager.animateScrollToPage(pageOf(origin)) }
    }
    fun monthAt(page: Int) = origin.plusMonths((page - MONTHS_EACH_WAY).toLong())
    CalmFont {
        Column(modifier) {
            MonthHeader(monthAt(pager.currentPage), pager, if (canReturnToToday) ::returnToToday else null)
            BoxWithConstraints {
                val margin = ((maxWidth - TouchHeight * WEEKDAYS.size) / 2).coerceIn(0.dp, WidestMargin)
                Column {
                    WeekdayNames(margin)
                    HorizontalPager(pager, Modifier.fillMaxWidth(), beyondViewportPageCount = 1) { page ->
                        MonthGrid(monthAt(page), marks, today, chosen, onChoose, Modifier.padding(horizontal = margin))
                    }
                }
            }
        }
    }
}

@Composable
private fun CalmFont(content: @Composable () -> Unit) {
    val density = LocalDensity.current
    val calm = Density(density.density, density.fontScale.coerceAtMost(LARGEST_GRID_FONT))
    CompositionLocalProvider(LocalDensity provides calm, content = content)
}

@Composable
private fun MonthHeader(month: YearMonth, pager: PagerState, onToday: (() -> Unit)?) {
    val scope = rememberCoroutineScope()
    fun turn(by: Int) {
        scope.launch { pager.animateScrollToPage(pager.currentPage + by) }
    }
    Row(Modifier.padding(start = SidePadding), verticalAlignment = Alignment.CenterVertically) {
        Text(
            month.title(),
            Modifier.weight(1f),
            style = LifeTheme.type.titleMedium,
            color = LifeTheme.palette.accent,
        )
        IconAction(R.drawable.ic_back, "Previous month") { turn(-1) }
        if (onToday != null) ActionText("today", onClick = onToday)
        IconAction(R.drawable.ic_forward, "Next month") { turn(1) }
    }
}

@Composable
private fun WeekdayNames(margin: Dp) {
    Row(Modifier.padding(horizontal = margin).clearAndSetSemantics {}) {
        WEEKDAYS.forEach { name ->
            Text(
                name,
                Modifier.weight(1f),
                style = LifeTheme.type.bodySmall,
                color = LifeTheme.palette.muted,
                textAlign = TextAlign.Center,
            )
        }
    }
}

@Composable
private fun MonthGrid(
    month: YearMonth,
    marks: Map<LocalDate, DayMarks>,
    today: LocalDate,
    chosen: LocalDate,
    onChoose: (LocalDate) -> Unit,
    modifier: Modifier,
) {
    Column(modifier) {
        month.weeks().forEach { week ->
            Row {
                week.forEach { day ->
                    DayCell(
                        day = day,
                        marks = marks[day],
                        today = today,
                        isChosen = day == chosen,
                        isInMonth = YearMonth.from(day) == month,
                        modifier = Modifier.weight(1f),
                        onChoose = onChoose,
                    )
                }
            }
        }
    }
}

@Composable
private fun DayCell(
    day: LocalDate,
    marks: DayMarks?,
    today: LocalDate,
    isChosen: Boolean,
    isInMonth: Boolean,
    modifier: Modifier,
    onChoose: (LocalDate) -> Unit,
) {
    val palette = LifeTheme.palette
    val shape = MaterialTheme.shapes.small
    val isToday = day == today
    val told = listOfNotNull(
        day.inFull(today) + if (isToday) ", today" else "",
        marks?.told()?.takeIf(String::isNotEmpty),
    ).joinToString(", ")
    Column(
        modifier
            .height(DayHeight)
            .padding(1.dp)
            .clip(shape)
            .background(if (isChosen) palette.selection else palette.raised)
            .then(if (isChosen) Modifier.border(1.dp, palette.accent, shape) else Modifier)
            .selectable(isChosen, role = Role.Button) { onChoose(day) }
            .semantics { contentDescription = told },
        verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text(
            day.dayOfMonth.toString(),
            Modifier.clearAndSetSemantics {},
            style = LifeTheme.type.bodyLarge,
            fontWeight = if (isToday || isChosen) FontWeight.Bold else FontWeight.Normal,
            color = when {
                isToday -> palette.accent
                isInMonth -> palette.text
                else -> palette.muted
            },
        )
        Row(Modifier.height(8.dp), horizontalArrangement = Arrangement.spacedBy(2.dp)) {
            marks?.shown(today, palette)?.take(MOST_MARKS)?.forEach { Mark(it) }
        }
    }
}

@Composable
fun MarkLegend(today: LocalDate) = CalmFont { MarkNames(today) }

@Composable
private fun MarkNames(today: LocalDate) {
    val palette = LifeTheme.palette
    val example = DayMarks(today, 1, 1, 1, 0, 1).shown(today, palette)
    Row(
        Modifier.fillMaxWidth().padding(horizontal = SidePadding, vertical = 6.dp).clearAndSetSemantics {},
        horizontalArrangement = Arrangement.SpaceBetween,
    ) {
        example.forEach { mark ->
            Row(verticalAlignment = Alignment.CenterVertically) {
                Mark(mark)
                Text(
                    mark.shape.name.lowercase(),
                    Modifier.padding(start = 6.dp),
                    style = LifeTheme.type.bodySmall,
                    color = palette.muted,
                )
            }
        }
    }
}
