package app.life.panel

import app.life.panel.ui.parts.ahead
import app.life.panel.ui.parts.brief
import app.life.panel.ui.parts.shortDay
import app.life.panel.ui.parts.told
import app.life.panel.ui.parts.weeks
import java.time.DayOfWeek
import java.time.LocalDate
import java.time.YearMonth
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class DatesTest {
    private val today = LocalDate.of(2026, 12, 27)

    @Test
    fun aMonthIsShownInSixWholeWeeksFromMonday() {
        val weeks = YearMonth.of(2027, 1).weeks()
        assertEquals(LocalDate.of(2026, 12, 28), weeks.first().first())
        assertEquals(LocalDate.of(2027, 2, 7), weeks.last().last())
        assertTrue(weeks.all { it.size == 7 && it.first().dayOfWeek == DayOfWeek.MONDAY })
        assertEquals(LocalDate.of(2027, 2, 1), YearMonth.of(2027, 2).weeks().first().first())
        assertEquals(6, YearMonth.of(2027, 2).weeks().size)
    }

    @Test
    fun daysNearTodayHaveNamesAndOtherYearsShowTheYear() {
        assertEquals("Today", today.told(today))
        assertEquals("Tomorrow", today.plusDays(1).told(today))
        assertEquals("Yesterday", today.minusDays(1).told(today))
        assertEquals("Wednesday, 30 December", today.plusDays(3).told(today))
        assertEquals("Friday, 1 January 2027", today.plusDays(5).told(today))
    }

    @Test
    fun distancesReadLikeWords() {
        assertEquals("in 3 days", today.plusDays(3).ahead(today))
        assertEquals("tomorrow", today.plusDays(1).ahead(today))
        assertEquals("yesterday", today.minusDays(1).ahead(today))
        assertEquals("4 days ago", today.minusDays(4).ahead(today))
        assertEquals("Sun 27 December", today.brief())
        assertEquals("27 Dec", today.shortDay())
    }
}
