package app.life.panel

import androidx.test.platform.app.InstrumentationRegistry
import app.life.core.Laptop
import app.life.core.Life
import app.life.core.LifeException
import app.life.core.LinkException
import app.life.core.LinkInterface
import app.life.core.Met
import app.life.panel.data.Joining
import app.life.panel.data.LaptopDesk
import app.life.panel.sync.Rounds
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
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

private const val PATIENCE = 10_000L

private fun laptopCalled(name: String) = Laptop(name, null, null, 0, "phone")

private class FakeLink : LinkInterface {
    val meetings = AtomicInteger()
    val firstMeetingEnds = CountDownLatch(1)
    var laptop: Laptop? = null
    var refusal: LinkException? = null
    var joined = "desktop"

    override fun forget() = run { laptop = null }

    override fun join(code: String): Met {
        laptop = laptopCalled(joined)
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
    private var life: () -> Life = { phone.app.vault.real() }
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private val desk by lazy {
        val rounds = Rounds(InstrumentationRegistry.getInstrumentation().targetContext)
        lateinit var laptops: LaptopDesk
        laptops = LaptopDesk(scope, rounds, { link }, { life() }) { laptops.look(phone.today) }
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
        link.laptop = laptopCalled("desktop")
        desk.look(phone.today)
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

    @Test
    fun nothingIsInSyncBeforeAnExchangeHasEndedWell() = within {
        link.laptop = laptopCalled("desktop")
        desk.look(phone.today)
        assertFalse(desk.partner.value.isInSync)
        link.firstMeetingEnds.countDown()
        assertFalse(desk.meet())
        assertFalse(desk.partner.value.isInSync)
        assertTrue(desk.meet())
        assertTrue(desk.partner.value.isInSync)
        phone.has("Buy film")
        desk.look(phone.today)
        assertFalse(desk.partner.value.isInSync)
    }

    @Test
    fun aNewLaptopThatIsCutAfterItsWelcomeIsTheOneThePhoneHas() = within {
        link.laptop = laptopCalled("old")
        desk.look(phone.today)
        link.joined = "new"
        link.refusal = LinkException.NotReachable()
        desk.join("LIFE:")
        assertEquals("new", desk.partner.first { it.joining == Joining.Done }.laptop?.name)
    }

    @Test
    fun aJoinThatIsForgottenBeforeItEndsLeavesNothingBehind() = within {
        link.refusal = LinkException.Left()
        desk.join("LIFE:")
        val partner = desk.partner.first { it.joining == Joining.NotYet }
        assertNull(partner.trouble)
    }

    @Test
    fun dataThatCannotBeReadIsToldAndDoesNotStopTheApp() {
        link.laptop = laptopCalled("desktop")
        life = { throw LifeException.Refused("the disk is gone") }
        desk.look(phone.today)
        assertTrue(desk.partner.value.trouble is LinkException.Broken)
    }

    @Test
    fun onlyWhatCanStillGoOverIsTriedAgain() {
        phone.has("Buy film")
        link.laptop = laptopCalled("desktop")
        desk.look(phone.today)
        val partner = desk.partner.value
        assertTrue(partner.isWorthAnotherTry)
        assertFalse(partner.copy(trouble = LinkException.Forgotten()).isWorthAnotherTry)
    }
}
