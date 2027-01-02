package app.life.panel

import androidx.test.platform.app.InstrumentationRegistry
import app.life.core.AssistantInterface
import app.life.core.Moment
import app.life.panel.data.AssistantDesk
import app.life.panel.data.LaptopDesk
import app.life.panel.sync.Rounds
import java.lang.reflect.Proxy
import java.util.concurrent.atomic.AtomicInteger
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

class AssistantDeskTest {
    private val phone = Phone()

    @get:Rule
    val rules = phone.rules

    private val talks = AtomicInteger()
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)

    private val answersAtOnceWithNothingNew = Proxy.newProxyInstance(
        AssistantInterface::class.java.classLoader,
        arrayOf(AssistantInterface::class.java),
    ) { _, method, _ ->
        when (method.name) {
            "talk" -> talks.incrementAndGet() > 0
            "lines" -> emptyList<Any>()
            else -> null
        }
    } as AssistantInterface

    @Test
    fun aLaptopThatAnswersAtOnceWithNothingNewIsNotAskedWithoutAPause() = runBlocking {
        val rounds = Rounds(InstrumentationRegistry.getInstrumentation().targetContext)
        val link = FakeLink().apply { laptop = laptopCalled("desktop") }
        val laptops = LaptopDesk(scope, rounds, { link }, { phone.app.vault.real() }, {}, {})
        val moment = { Moment(phone.today, 720, "Europe/London", 0) }
        val once = { _: Any, work: suspend () -> Unit -> runBlocking { work() }.let { true } }
        val desk = AssistantDesk(scope, laptops, { answersAtOnceWithNothingNew }, moment, once, {})
        withContext(Dispatchers.Main) {
            laptops.look(phone.today)
            desk.stayInTouch()
        }
        delay(5_000)
        scope.cancel()
        assertTrue("${talks.get()} talks in 5 seconds", talks.get() in 1..4)
    }
}
