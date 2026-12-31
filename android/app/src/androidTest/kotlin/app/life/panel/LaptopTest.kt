package app.life.panel

import android.Manifest
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasText
import androidx.test.platform.app.InstrumentationRegistry
import androidx.work.ListenableWorker.Result
import androidx.work.WorkInfo
import androidx.work.WorkManager
import androidx.work.testing.TestListenableWorkerBuilder
import app.life.panel.data.Partner
import app.life.panel.sync.HOURLY_ROUND
import app.life.panel.sync.LaptopWorker
import app.life.panel.sync.NEXT_ROUND
import java.io.File
import java.io.IOException
import java.net.InetSocketAddress
import java.net.Socket
import java.time.LocalDate
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test

private const val HOST_OF_THE_EMULATOR = "10.0.2.2"
private const val PORT = 8790
private const val ANSWERS_WITHIN = 40_000L

private object SampleLaptop {
    fun ask(vararg words: String): String = Socket().use { socket ->
        socket.connect(InetSocketAddress(HOST_OF_THE_EMULATOR, PORT), 2_000)
        socket.getOutputStream().write((words.joinToString("\t") + "\n").toByteArray())
        socket.getInputStream().bufferedReader().readLine()
    }

    fun isThere(): Boolean = try {
        ask("fresh") == "fresh"
    } catch (_: IOException) {
        false
    }

    fun add(text: String, day: LocalDate) = ask("run", "add", "$text @$day")

    fun has(text: String) = ask("has", text) == "yes"
}

class LaptopTest {
    private val phone = Phone()

    @get:Rule
    val rules = phone.rules

    private val laptops get() = phone.app.desk.laptops
    private val partner: Partner get() = laptops.partner.value
    private val work get() = WorkManager.getInstance(phone.app)

    @Before
    fun findTheLaptop() {
        listOf(Manifest.permission.CAMERA, "android.permission.ACCESS_LOCAL_NETWORK").forEach {
            InstrumentationRegistry.getInstrumentation().uiAutomation.grantRuntimePermission(phone.app.packageName, it)
        }
        work.cancelAllWork().result.get()
        assertTrue("No sample laptop answers: run scripts/test-on-device", SampleLaptop.isThere())
        SampleLaptop.ask("stay")
    }

    @After
    fun leaveTheLaptop() {
        if (SampleLaptop.isThere()) SampleLaptop.ask("away")
        work.cancelAllWork().result.get()
    }

    private fun waitLong(what: String, isReady: () -> Boolean) =
        phone.compose.waitUntil(conditionDescription = what, timeoutMillis = ANSWERS_WITHIN, condition = isReady)

    private fun joinWith(code: String) {
        phone.type(code)
        phone.tapExactly("Join")
    }

    private fun waitUntilJoined() = waitLong("the join") { phone.shows(hasText("Joined")) }

    private fun join() {
        phone.go("Laptop")
        phone.tap("Type the code")
        joinWith(SampleLaptop.ask("code"))
        waitUntilJoined()
    }

    private fun joinAndOpenToday() {
        phone.launch()
        join()
        phone.tap("Open today")
    }

    private fun writeWhileTheLaptopIsAway(vararg lines: String) {
        SampleLaptop.ask("away")
        phone.has(*lines)
        phone.app.desk.refresh()
        waitLong("the mark") { phone.shows(hasContentDescription("Laptop not reachable", substring = true)) }
    }

    private fun lookForIt(button: String) {
        phone.tap(button)
        waitLong("the answer") { !partner.isLookedFor }
    }

    private fun isPlanned(round: String) = work.getWorkInfosForUniqueWork(round).get().any { !it.state.isFinished }

    @Test
    fun aCodeBringsTheDataOfBothAndASaveGoesOverByItself() {
        SampleLaptop.add("Written on the laptop", phone.today)
        phone.launch()
        phone.see("Is Life on your laptop?")
        assertFalse(isPlanned(HOURLY_ROUND))
        join()
        phone.see("The phone and desktop now have the same data.")
        assertTrue(isPlanned(HOURLY_ROUND))
        phone.tap("Open today")
        phone.see("Written on the laptop")
        phone.tap("Write")
        phone.type("Written on the phone")
        phone.tap("Save")
        waitLong("the save to go over") { SampleLaptop.has("Written on the phone") }
        phone.go("Laptop")
        phone.see("In sync")
        phone.see("with desktop, just now")
        phone.goBack()
        phone.tapNamed("More")
        phone.see("is on this phone and on desktop")
    }

    @Test
    fun whatIsWrittenWhileTheLaptopIsAwayWaitsAndGoesOverLater() {
        joinAndOpenToday()
        writeWhileTheLaptopIsAway("Buy film", "Call Anna")
        assertFalse(runBlocking { laptops.meet() })
        assertFalse(partner.isInSync)
        phone.restart()
        waitLong("the mark again") { phone.shows(hasContentDescription("2 changes wait", substring = true)) }
        phone.tapNamed("Laptop not reachable")
        phone.see("2 changes wait")
        phone.see("Buy film")
        phone.see("life sync")
        SampleLaptop.ask("stay")
        lookForIt("Try now")
        phone.see("In sync")
        phone.seeNo("Buy film")
        assertTrue(SampleLaptop.has("Buy film") && SampleLaptop.has("Call Anna"))
    }

    @Test
    fun theSystemCarriesWhatWaitsAfterTheAppIsLeft() {
        joinAndOpenToday()
        writeWhileTheLaptopIsAway("Buy film")
        assertFalse(isPlanned(NEXT_ROUND))
        phone.app.desk.leave()
        assertTrue(isPlanned(NEXT_ROUND))
        fun round() = runBlocking { TestListenableWorkerBuilder<LaptopWorker>(phone.app).build().doWork() }
        assertEquals(Result.retry(), round())
        SampleLaptop.ask("stay")
        assertEquals(Result.success(), round())
        assertTrue(SampleLaptop.has("Buy film"))
    }

    @Test
    fun whatArrivesLeavesAnOpenSheetAndItsTextAlone() {
        joinAndOpenToday()
        phone.tap("Write")
        phone.type("Not saved yet")
        SampleLaptop.add("Came in between", phone.today)
        phone.app.desk.refresh()
        waitLong("the arrival") { phone.shows(hasText("Came in between")) }
        phone.see("Not saved yet")
        phone.tap("Save")
        phone.tap("Undo")
        phone.see("Undone: Not saved yet")
        assertTrue(phone.shows(hasText("Came in between")))
    }

    @Test
    fun aUsedCodeIsRefusedInPlainWords() {
        phone.launch()
        val code = SampleLaptop.ask("code")
        phone.go("Laptop")
        phone.tap("Type the code")
        joinWith(code)
        waitUntilJoined()
        phone.goBack()
        phone.go("Laptop")
        phone.tap("Forget this laptop")
        phone.see("life devices forget ${phone.device()}")
        phone.tap("Forget it")
        phone.see("Have the same data on both")
        assertNull(partner.laptop)
        assertFalse(isPlanned(HOURLY_ROUND))
        phone.tap("Type the code")
        phone.type("life devices")
        phone.see("This is not the whole code yet")
        joinWith(code)
        waitLong("the refusal") { phone.shows(hasText("This code no longer works")) }
        joinWith(SampleLaptop.ask("code"))
        waitUntilJoined()
    }

    @Test
    fun aPhoneThatTheLaptopForgotIsToldHowToJoinAgain() {
        joinAndOpenToday()
        SampleLaptop.ask("run", "devices", "forget", phone.device())
        phone.go("Laptop")
        lookForIt("Sync now")
        phone.see("desktop no longer knows this phone")
        phone.tap("Type the code")
        phone.see("If the code is of another laptop, this phone will leave desktop.")
        joinWith(SampleLaptop.ask("code"))
        waitUntilJoined()
    }

    @Test
    fun aLineThatIsTooNewForTheLaptopIsKeptAndTold() {
        phone.has("Buy film")
        val log = File(phone.app.filesDir, "life/events/${phone.device()}").walk().first { it.extension == "jsonl" }
        val id = "2026-12-27T13:00:00.000Z/0/${phone.device()}"
        log.appendText("""{"id":"$id","by":"me","do":"set","kind":"wish","ref":"fly","fields":{"title":"Fly"}}""" + "\n")
        joinAndOpenToday()
        phone.tapNamed("More")
        phone.see("1 change came from a newer Life")
        phone.tapExactly("Laptop")
        phone.see("1 change will show on desktop after you update Life there. Nothing is lost.")
        assertTrue(SampleLaptop.has("wish"))
    }

    @Test
    fun sampleDataKnowsNoLaptopAndNothingOfItGoesOver() {
        joinAndOpenToday()
        phone.tap("Look around with sample data")
        phone.see("Sample data, not yours")
        phone.tap("Done")
        phone.see("Finished: Finish the pricing page")
        assertTrue(runBlocking { laptops.meet() })
        phone.tapNamed("More")
        phone.see("Days")
        assertFalse(phone.shows(hasText("Laptop")))
        assertFalse(SampleLaptop.has("pricing page"))
    }
}
