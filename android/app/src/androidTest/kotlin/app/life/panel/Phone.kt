package app.life.panel

import android.accessibilityservice.AccessibilityService
import android.os.SystemClock
import android.view.InputDevice
import android.view.MotionEvent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.SemanticsNodeInteraction
import androidx.compose.ui.test.doubleClick
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasScrollAction
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isDialog
import androidx.compose.ui.test.isEnabled
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onFirst
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextReplacement
import androidx.compose.ui.test.performTouchInput
import androidx.test.core.app.ActivityScenario
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import java.time.LocalDate
import java.time.ZoneId
import kotlin.concurrent.thread
import org.junit.rules.ExternalResource
import org.junit.rules.RuleChain
import org.junit.rules.TestRule

private const val PATIENCE = 10_000L
private const val SHORT_WAIT = 2_000L
private const val NOTICE_STAYS = 11_000L
private const val STILL_FOR = 120L
private const val SAVING_TAKES = 1_500L
private const val BETWEEN_TWO_TAPS = 200L
private const val ONE_LOOK = 20L

class Phone : ExternalResource() {
    val today: LocalDate = LocalDate.of(2026, 12, 27)
    val app: LifeApp
        get() = InstrumentationRegistry.getInstrumentation().targetContext.applicationContext as LifeApp
    private val uiAutomation get() = InstrumentationRegistry.getInstrumentation().uiAutomation
    val compose = createEmptyComposeRule()
    val rules: TestRule = RuleChain.outerRule(this).around(compose)
    lateinit var scenario: ActivityScenario<MainActivity>

    override fun before() {
        File(app.filesDir, "life").deleteRecursively()
        listOf("sample", "state", "sample-state").forEach { File(app.noBackupFilesDir, it).deleteRecursively() }
        app.getSharedPreferences("settings", 0).edit().clear().commit()
        app.begin()
        app.speech = SpokenAloud()
        setClock(today, 12)
    }

    fun setClock(day: LocalDate, hour: Int) {
        app.now = { day.atTime(hour, 0).atZone(ZoneId.of("Europe/London")) }
    }

    override fun after() {
        if (::scenario.isInitialized) scenario.close()
    }

    fun launch() {
        scenario = ActivityScenario.launch(MainActivity::class.java)
        see("Sun 27 December")
    }

    fun restart() {
        scenario.close()
        app.begin()
        launch()
    }

    fun allow(vararg permissions: String) = permissions.forEach {
        uiAutomation.grantRuntimePermission(app.packageName, it)
    }

    fun device(): String = File(app.noBackupFilesDir, "device").readText()

    fun has(vararg lines: String) {
        lines.forEach { app.vault.real().add(it, today, today) }
    }

    fun shows(matcher: SemanticsMatcher): Boolean =
        compose.onAllNodes(matcher).fetchSemanticsNodes(atLeastOneRootRequired = false).isNotEmpty()

    fun wait(what: String, isReady: () -> Boolean) =
        compose.waitUntil(conditionDescription = what, timeoutMillis = PATIENCE, condition = isReady)

    fun see(text: String) = wait("see $text") { shows(hasText(text, substring = true)) }

    fun seeNo(text: String) = wait("no longer see $text") { !shows(hasText(text, substring = true)) }

    fun letNoticeLeave(text: String) {
        see(text)
        compose.mainClock.advanceTimeBy(NOTICE_STAYS)
        seeNo(text)
    }

    private fun press(
        matcher: SemanticsMatcher,
        act: SemanticsNodeInteraction.() -> Unit = { performClick() },
    ) {
        val button = matcher.and(hasClickAction()).and(isEnabled())
        fun reachable() = if (shows(isDialog())) button.and(hasAnyAncestor(isDialog())) else button
        wait("reach ${matcher.description}") { shows(reachable()) }
        val found = reachable()
        bringOut(found)
        compose.onAllNodes(found).onFirst().act()
    }

    private fun bringOut(found: SemanticsMatcher) {
        val canScroll = shows(found.and(hasAnyAncestor(hasScrollAction())))
        if (canScroll) compose.onAllNodes(found).onFirst().performScrollTo()
        waitUntilStill(found)
    }

    private fun waitUntilStill(matcher: SemanticsMatcher) {
        var last: Offset? = null
        wait("${matcher.description} to stop moving") {
            val now = compose.onAllNodes(matcher).fetchSemanticsNodes().firstOrNull()?.positionOnScreen
            val isStill = now != null && now == last
            last = now
            if (!isStill) Thread.sleep(STILL_FOR)
            isStill
        }
    }

    fun tap(text: String) = press(hasText(text, substring = true))

    fun tapTwice(text: String) {
        press(hasText(text, substring = true)) { performTouchInput { doubleClick() } }
        compose.waitForIdle()
        Thread.sleep(SAVING_TAKES)
    }

    fun tapTwiceInPlace(name: String) = tapTwiceInPlace(buttonNamed(name))

    fun tapTwiceInPlace(button: SemanticsMatcher) {
        wait("reach ${button.description}") { shows(button) }
        bringOut(button)
        tapAt(placeOf(button).let { listOf(it, it) })
    }

    fun tapQuickly(vararg names: String) {
        val buttons = names.map(::buttonNamed)
        buttons.forEach { button ->
            wait("reach ${button.description}") { shows(button) }
            bringOut(button)
        }
        tapAt(buttons.map(::placeOf))
    }

    private fun buttonNamed(name: String) = hasContentDescription(name, substring = true).and(hasClickAction())

    private fun placeOf(button: SemanticsMatcher): Offset {
        val seen = compose.onAllNodes(button).onFirst().fetchSemanticsNode()
        check(!seen.boundsInRoot.isEmpty) { "${button.description} is out of the screen" }
        return seen.boundsInRoot.center
    }

    private fun tapAt(places: List<Offset>) {
        val finger = thread {
            places.forEach { place ->
                touch(MotionEvent.ACTION_DOWN, place)
                touch(MotionEvent.ACTION_UP, place)
                Thread.sleep(BETWEEN_TWO_TAPS)
            }
        }
        while (finger.isAlive) letTheScreenLive(ONE_LOOK)
        letTheScreenLive(SAVING_TAKES)
    }

    private fun letTheScreenLive(howLong: Long) {
        val end = SystemClock.uptimeMillis() + howLong
        while (SystemClock.uptimeMillis() < end) {
            compose.waitForIdle()
            Thread.sleep(ONE_LOOK)
        }
    }

    private fun touch(action: Int, place: Offset) {
        val now = SystemClock.uptimeMillis()
        val event = MotionEvent.obtain(now, now, action, place.x, place.y, 0)
        event.source = InputDevice.SOURCE_TOUCHSCREEN
        check(uiAutomation.injectInputEvent(event, false))
        event.recycle()
    }

    fun tapExactly(text: String) = press(hasText(text))

    fun tapNamed(name: String) = press(hasContentDescription(name, substring = true))

    fun goBack() {
        uiAutomation.performGlobalAction(AccessibilityService.GLOBAL_ACTION_BACK)
        compose.waitForIdle()
    }

    fun closeSheet() {
        wait("a sheet") { shows(isDialog()) }
        goBack()
        val hasLeft = runCatching { compose.waitUntil(timeoutMillis = SHORT_WAIT) { !shows(isDialog()) } }.isSuccess
        if (!hasLeft) goBack()
        wait("the sheet to close") { !shows(isDialog()) }
    }

    fun go(page: String) {
        tapNamed("More")
        tapExactly(page)
    }

    fun goTab(name: String) {
        val tab = SemanticsMatcher.keyIsDefined(SemanticsProperties.Selected)
        press(hasText(name).and(tab))
    }

    fun showSamples() {
        app.settings.showsSamples = true
        app.begin()
        app.vault.sample(today)
        launch()
    }

    fun type(text: String) {
        wait("a text field") { shows(hasSetTextAction()) }
        compose.onAllNodes(hasSetTextAction()).onFirst().performTextReplacement(text)
    }
}
