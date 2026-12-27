package app.life.panel

import app.life.core.Reminder
import app.life.panel.data.ReminderChoice
import app.life.panel.reminder.isTimeToRemind
import app.life.panel.reminder.nextReminder
import java.time.LocalDate
import java.time.ZoneId
import java.time.ZonedDateTime
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ReminderTest {
    private val today = LocalDate.of(2026, 12, 27)
    private val due = Reminder(listOf("Rent is due today"))

    @Test
    fun aReminderComesOnceADayAndOnlyWhenSomethingIsDue() {
        assertTrue(isTimeToRemind(ReminderChoice.On, null, today, due))
        assertTrue(isTimeToRemind(ReminderChoice.On, today.minusDays(1), today, due))
        assertFalse(isTimeToRemind(ReminderChoice.On, today, today, due))
        assertFalse(isTimeToRemind(ReminderChoice.On, null, today, null))
        assertFalse(isTimeToRemind(ReminderChoice.Off, null, today, due))
        assertFalse(isTimeToRemind(ReminderChoice.Undecided, null, today, due))
    }

    @Test
    fun theNextReminderIsAtNineEvenWhenTheClocksChange() {
        val zone = ZoneId.of("Europe/Berlin")
        val early = ZonedDateTime.of(2026, 12, 27, 7, 30, 0, 0, zone)
        assertEquals(early.withHour(9).withMinute(0), nextReminder(early))
        val beforeSummerTime = ZonedDateTime.of(2027, 3, 27, 9, 0, 0, 0, zone)
        assertEquals(ZonedDateTime.of(2027, 3, 28, 9, 0, 0, 0, zone), nextReminder(beforeSummerTime))
    }
}
