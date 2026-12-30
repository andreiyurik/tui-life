package app.life.panel

import android.Manifest
import android.app.NotificationManager
import android.os.Build
import androidx.test.platform.app.InstrumentationRegistry
import androidx.work.ListenableWorker.Result
import androidx.work.testing.TestListenableWorkerBuilder
import app.life.panel.data.ReminderChoice
import app.life.panel.reminder.REMINDER_NOTIFICATION
import app.life.panel.reminder.ReminderWorker
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Before
import org.junit.Rule
import org.junit.Test

class ReminderWorkerTest {
    private val phone = Phone()

    @get:Rule
    val rules = phone.rules

    private val manager: NotificationManager
        get() = phone.app.getSystemService(NotificationManager::class.java)

    @Before
    fun allowNotifications() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            InstrumentationRegistry.getInstrumentation().uiAutomation
                .grantRuntimePermission(phone.app.packageName, Manifest.permission.POST_NOTIFICATIONS)
        }
        clear()
    }

    @After
    fun clear() {
        manager.cancelAll()
        phone.wait("no notification") { manager.activeNotifications.isEmpty() }
    }

    private fun work() = runBlocking {
        val worker = TestListenableWorkerBuilder<ReminderWorker>(phone.app).build()
        assertEquals(Result.success(), worker.doWork())
    }

    private fun shown(): String? {
        repeat(20) {
            val found = manager.activeNotifications.find { it.id == REMINDER_NOTIFICATION }
            if (found != null) return found.notification.extras.getCharSequence("android.text").toString()
            Thread.sleep(50)
        }
        return null
    }

    @Test
    fun somethingDueIsToldOnceADay() {
        phone.has("bill Rent 800 usd monthly @12-29")
        phone.app.settings.reminder = ReminderChoice.On
        work()
        assertEquals("Rent is due in 2 days, 800 USD", shown())
        assertEquals(phone.today, phone.app.settings.remindedOn)
        clear()
        work()
        assertNull(shown())
        phone.setClock(phone.today.plusDays(1), 12)
        work()
        assertEquals("Rent is due tomorrow, 800 USD", shown())
    }

    @Test
    fun nothingIsToldWithoutAReasonOrWithoutAYes() {
        phone.has("Buy bread")
        phone.app.settings.reminder = ReminderChoice.On
        work()
        assertNull(shown())
        phone.has("bill Rent 800 usd monthly @12-29")
        phone.app.settings.reminder = ReminderChoice.Off
        work()
        assertNull(shown())
    }

    @Test
    fun sampleDataNeverReminds() {
        phone.app.vault.sample(phone.today)
        phone.app.settings.showsSamples = true
        phone.app.settings.reminder = ReminderChoice.On
        work()
        assertNull(shown())
    }
}
