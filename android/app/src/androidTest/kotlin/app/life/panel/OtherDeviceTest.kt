package app.life.panel

import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.hasText
import app.life.core.Life
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

class OtherDeviceTest {
    private val phone = Phone()

    @get:Rule
    val rules = phone.rules

    private val here get() = phone.app.vault.real()
    private val laptop by lazy { Life.open(File(phone.app.filesDir, "life").path, "desktop") }
    private val film get() = here.panel(phone.today).home.offers.single().reference

    private fun openTheSheet(): String {
        phone.has("Buy film")
        val reference = film
        phone.launch()
        phone.goTab("Today")
        phone.app.desk.refresh()
        phone.go("Days")
        phone.tap("Buy film")
        phone.see("Move")
        return reference
    }

    @Test
    fun anOpenSheetFollowsWhatAnotherDeviceDid() {
        val reference = openTheSheet()
        laptop.markEntry(reference, true, phone.today)
        phone.app.desk.refresh()
        phone.see("Open again")
        assertTrue(here.entry(reference, phone.today).isDone)
    }

    @Test
    fun doneOnATaskThatIsFinishedElsewhereDoesNotOpenItAgain() {
        val reference = openTheSheet()
        laptop.markEntry(reference, true, phone.today)
        phone.tapExactly("Done")
        phone.see("Already done: Buy film")
        assertTrue(here.entry(reference, phone.today).isDone)
    }

    @Test
    fun aNewNameFromAnotherDeviceIsShownButNeverOverWhatIsTyped() {
        val reference = openTheSheet()
        laptop.renameEntry(reference, "Buy two films")
        phone.app.desk.refresh()
        phone.wait("the new name") { phone.shows(hasSetTextAction().and(hasText("Buy two films"))) }
        phone.type("Buy three films")
        laptop.renameEntry(reference, "Buy four films")
        phone.app.desk.refresh()
        phone.wait("the arrival") { here.entry(reference, phone.today).text == "Buy four films" }
        phone.compose.waitForIdle()
        assertTrue(phone.shows(hasSetTextAction().and(hasText("Buy three films"))))
        assertFalse(phone.shows(hasSetTextAction().and(hasText("Buy four films"))))
        phone.tap("Save text")
        phone.wait("the save") { here.entry(reference, phone.today).text == "Buy three films" }
        assertEquals("Buy three films", here.entry(reference, phone.today).text)
    }
}
