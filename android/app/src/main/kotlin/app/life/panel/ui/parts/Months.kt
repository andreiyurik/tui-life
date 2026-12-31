package app.life.panel.ui.parts

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.PagerState
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.selection.selectable
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import app.life.core.DayMarks
import app.life.panel.ui.theme.LifeTheme
import app.life.panel.ui.theme.Shape
import app.life.panel.ui.theme.Space
import app.life.panel.ui.theme.TextNoLargerThan
import app.life.panel.ui.theme.Type
import java.time.LocalDate
import java.time.YearMonth
import java.time.temporal.ChronoUnit
import kotlinx.coroutines.launch

private const val MONTHS_EACH_WAY = 1200
private const val LARGEST_DAY = 1.2f
private val WEEKDAYS = listOf("M", "T", "W", "T", "F", "S", "S")

private fun counted(count: Int, one: String, many: String): String? = when (count) {
    0 -> null
    1 -> "1 $one"
    else -> "$count $many"
}

private fun DayMarks.told(): String = listOfNotNull(
    counted(events, "event", "events"),
    counted(dues + expectedDues, "thing due", "things due"),
    counted(tasks, "task", "tasks"),
    counted(done, "done", "done"),
).joinToString(", ")

private fun DayMarks.hasSomethingAhead() = events + dues + expectedDues + tasks > 0

@Composable
fun MonthPicker(
    marks: List<DayMarks>,
    today: LocalDate,
    chosen: LocalDate,
    onChoose: (LocalDate) -> Unit,
) {
    val origin = YearMonth.from(today)
    fun pageOf(day: LocalDate) = MONTHS_EACH_WAY + ChronoUnit.MONTHS.between(origin, YearMonth.from(day)).toInt()
    fun monthAt(page: Int) = origin.plusMonths((page - MONTHS_EACH_WAY).toLong())
    val pager = rememberPagerState(pageOf(chosen)) { MONTHS_EACH_WAY * 2 + 1 }
    val byDay = marks.associateBy { it.day }
    LaunchedEffect(chosen) { pager.animateScrollToPage(pageOf(chosen)) }
    MonthTurns(monthAt(pager.currentPage).title(), pager, pageOf(today))
    TextNoLargerThan(LARGEST_DAY) {
        Column(Modifier.padding(horizontal = Space.gap)) {
            Row(Modifier.clearAndSetSemantics {}) {
                WEEKDAYS.forEach { name ->
                    Text(
                        name,
                        Modifier.weight(1f),
                        style = Type.tab,
                        color = LifeTheme.palette.muted,
                        textAlign = TextAlign.Center,
                    )
                }
            }
            HorizontalPager(pager, Modifier.fillMaxWidth(), beyondViewportPageCount = 1) { page ->
                val month = monthAt(page)
                Column {
                    month.weeks().forEach { week ->
                        Row {
                            week.forEach { day ->
                                DayCell(
                                    day,
                                    byDay[day],
                                    isToday = day == today,
                                    isChosen = day == chosen,
                                    isInMonth = YearMonth.from(day) == month,
                                    told = day.inFull(today),
                                    onChoose = { onChoose(day) },
                                )
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun MonthTurns(title: String, pager: PagerState, pageOfToday: Int) {
    val palette = LifeTheme.palette
    val scope = rememberCoroutineScope()
    fun turnTo(page: Int) {
        scope.launch { pager.animateScrollToPage(page) }
    }
    Row(
        Modifier.fillMaxWidth().padding(horizontal = Space.gap, vertical = Space.tiny),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        TurnButton(Icons.Earlier, "Previous month") { turnTo(pager.currentPage - 1) }
        Row(
            Modifier.weight(1f),
            horizontalArrangement = Arrangement.Center,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(title, Modifier.weight(1f, fill = false), style = Type.head, color = palette.bright)
            if (pager.currentPage != pageOfToday) {
                LinkButton("Today", { turnTo(pageOfToday) }, spoken = "This month")
            }
        }
        TurnButton(Icons.Next, "Next month") { turnTo(pager.currentPage + 1) }
    }
}

@Composable
private fun TurnButton(icon: ImageVector, spoken: String, onTurn: () -> Unit) =
    IconButton(icon, spoken, onTurn, Modifier.background(LifeTheme.palette.selection, Shape.round))

@Composable
private fun RowScope.DayCell(
    day: LocalDate,
    marks: DayMarks?,
    isToday: Boolean,
    isChosen: Boolean,
    isInMonth: Boolean,
    told: String,
    onChoose: () -> Unit,
) {
    val palette = LifeTheme.palette
    val spoken = listOfNotNull(told, "today".takeIf { isToday }, marks?.told()?.takeIf(String::isNotEmpty))
    Column(
        Modifier
            .weight(1f)
            .selectable(isChosen, role = Role.Button, onClick = onChoose)
            .heightIn(min = Space.shortRow)
            .semantics { contentDescription = spoken.joinToString(", ") },
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        Box(
            Modifier
                .size(38.dp)
                .background(if (isChosen) palette.accent else Color.Transparent, Shape.round)
                .then(if (isToday) Modifier.border(Space.border, palette.accent, Shape.round) else Modifier),
            contentAlignment = Alignment.Center,
        ) {
            Text(
                day.dayOfMonth.toString(),
                Modifier.clearAndSetSemantics {},
                style = Type.body,
                fontWeight = if (isToday || isChosen) FontWeight.Bold else FontWeight.Normal,
                color = when {
                    isChosen -> palette.onAccent
                    isInMonth -> palette.bright
                    else -> palette.muted
                },
            )
        }
        val dot = if (marks?.hasSomethingAhead() == true) palette.accent else Color.Transparent
        Box(Modifier.padding(top = Space.hair).size(6.dp).background(dot, Shape.round))
    }
}
