package app.life.panel

import androidx.test.platform.app.InstrumentationRegistry
import app.life.core.Laptop
import app.life.core.LinkException
import app.life.core.LinkInterface
import app.life.core.Met
import app.life.panel.data.Joining
import app.life.panel.data.LaptopDesk
import app.life.panel.sync.Rounds
import java.time.LocalDate
import java.util.concurrent.CountDownLatch
import java.util.concurrent.atomic.AtomicInteger
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.async
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

private const val PATIENCE = 10_000L

private class FakeLink : LinkInterface {
    val meetings = AtomicInteger()
    val firstMeetingEnds = CountDownLatch(1)
    var laptop: Laptop? = null
    var refusal: LinkException? = null

    override fun forget() = run { laptop = null }

    override fun join(code: String): Met {
        laptop = Laptop("desktop", null, null, 0)
        throw refusal ?: return Met(0, 0)
    }

    override fun laptop(): Laptop? = laptop

    override fun sync(): Met? {
        if (meetings.incrementAndGet() > 1) return Met(0, 0)
        firstMeetingEnds.await()
        throw LinkException.NotReachable()
    }
}

class LaptopDeskTest {
    private val phone = Phone()

    @get:Rule
    val rules = phone.rules

    private val link = FakeLink()
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private val desk by lazy {
        val rounds = Rounds(InstrumentationRegistry.getInstrumentation().targetContext)
        lateinit var laptops: LaptopDesk
        laptops = LaptopDesk(scope, rounds, { link }) { laptops.look(phone.app.vault.real(), LocalDate.now()) }
        laptops
    }

    private fun within(wait: suspend CoroutineScope.() -> Unit) = runBlocking { withTimeout(PATIENCE, wait) }

    @Test
    fun aTryAskedDuringAFailingOneLooksAgain() = within {
        val failing = async(Dispatchers.Default) { desk.meet() }
        while (link.meetings.get() == 0) delay(20)
        val asked = async(Dispatchers.Default) { desk.meet() }
        delay(200)
        link.firstMeetingEnds.countDown()
        assertTrue(failing.await() && asked.await())
        assertEquals(2, link.meetings.get())
        assertNull(desk.partner.value.trouble)
    }

    @Test
    fun aLaptopForgottenDuringATryLeavesNoTroubleBehind() = within {
        link.laptop = Laptop("desktop", null, null, 0)
        desk.look(phone.app.vault.real(), LocalDate.now())
        assertEquals("desktop", desk.partner.value.laptop?.name)
        val failing = async(Dispatchers.Default) { desk.meet() }
        while (link.meetings.get() == 0) delay(20)
        desk.forget()
        desk.partner.first { it.laptop == null }
        link.firstMeetingEnds.countDown()
        failing.await()
        assertNull(desk.partner.value.trouble)
    }

    @Test
    fun aJoinCutAfterTheWelcomeCountsAsJoinedAndNotReachable() = within {
        link.refusal = LinkException.NotReachable()
        desk.join("LIFE:")
        val partner = desk.partner.first { it.joining == Joining.Done }
        assertEquals("desktop", partner.laptop?.name)
        assertTrue(partner.trouble is LinkException.NotReachable)
        desk.forget()
        assertNull(desk.partner.first { it.laptop == null }.trouble)
    }
}
