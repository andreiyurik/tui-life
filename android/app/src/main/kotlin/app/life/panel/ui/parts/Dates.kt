package app.life.panel.ui.parts

import java.time.DayOfWeek
import java.time.LocalDate
import java.time.YearMonth
import java.time.format.DateTimeFormatter
import java.time.temporal.ChronoUnit
import java.time.temporal.TemporalAdjusters
import java.util.Locale

private fun pattern(text: String) = DateTimeFormatter.ofPattern(text, Locale.ENGLISH)

private val Weekday = pattern("EEEE")
private val DayAndMonth = pattern("d MMMM")
private val DayAndMonthAndYear = pattern("d MMMM yyyy")
private val FullDay = pattern("EEEE, d MMMM")
private val FullDayAndYear = pattern("EEEE, d MMMM yyyy")
private val ShortDay = pattern("d MMM")
private val MonthAndYear = pattern("MMMM yyyy")
private val Month = pattern("MMMM")

private const val DAYS_IN_WEEK = 7L
private const val WEEKS_SHOWN = 6

fun LocalDate.weekday(): String = format(Weekday)
fun LocalDate.dayAndMonth(): String = format(DayAndMonth)
fun LocalDate.shortDay(): String = format(ShortDay)
fun LocalDate.monthName(): String = format(Month)
fun YearMonth.title(): String = format(MonthAndYear)

fun LocalDate.dayAndMonth(today: LocalDate): String =
    format(if (year == today.year) DayAndMonth else DayAndMonthAndYear)

fun LocalDate.inFull(today: LocalDate): String =
    format(if (year == today.year) FullDay else FullDayAndYear)

fun LocalDate.told(today: LocalDate): String = when (this) {
    today -> "Today"
    today.plusDays(1) -> "Tomorrow"
    today.minusDays(1) -> "Yesterday"
    else -> inFull(today)
}

fun LocalDate.ahead(today: LocalDate): String = when (val days = ChronoUnit.DAYS.between(today, this)) {
    0L -> "today"
    1L -> "tomorrow"
    in 2..Long.MAX_VALUE -> "in $days days"
    -1L -> "yesterday"
    else -> "${-days} days ago"
}

fun daysLeft(days: Long): String = when {
    days < 0 -> "over"
    days == 0L -> "last day"
    days == 1L -> "1 day left"
    else -> "$days days left"
}

fun YearMonth.weeks(): List<List<LocalDate>> {
    val first = atDay(1).with(TemporalAdjusters.previousOrSame(DayOfWeek.MONDAY))
    return List(WEEKS_SHOWN) { week -> List(DAYS_IN_WEEK.toInt()) { first.plusDays(week * DAYS_IN_WEEK + it) } }
}
