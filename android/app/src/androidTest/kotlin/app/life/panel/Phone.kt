package app.life.panel

import android.accessibilityservice.AccessibilityService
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
import org.junit.rules.ExternalResource
import org.junit.rules.RuleChain
import org.junit.rules.TestRule

private const val PATIENCE = 10_000L
private const val SHORT_WAIT = 2_000L
private const val NOTICE_STAYS = 11_000L
private const val STILL_FOR = 120L
private const val SAVING_TAKES = 1_500L

class Phone : ExternalResource() {
    val today: LocalDate = LocalDate.of(2026, 12, 27)
    val app: LifeApp
        get() = InstrumentationRegistry.getInstrumentation().targetContext.applicationContext as LifeApp
    val compose = createEmptyComposeRule()
    val rules: TestRule = RuleChain.outerRule(this).around(compose)
    lateinit var scenario: ActivityScenario<MainActivity>

    override fun before() {
        File(app.filesDir, "life").deleteRecursively()
        listOf("sample", "state", "sample-state").forEach { File(app.noBackupFilesDir, it).deleteRecursively() }
        app.getSharedPreferences("settings", 0).edit().clear().commit()
        app.begin()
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
        val button = matcher.and(hasClickAction())
        fun reachable() = if (shows(isDialog())) button.and(hasAnyAncestor(isDialog())) else button
        wait("reach ${matcher.description}") { shows(reachable()) }
        val found = reachable()
        val target = compose.onAllNodes(found).onFirst()
        if (shows(found.and(hasAnyAncestor(hasScrollAction())))) target.performScrollTo()
        waitUntilStill(found)
        target.act()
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

    fun tapExactly(text: String) = press(hasText(text))

    fun tapNamed(name: String) = press(hasContentDescription(name, substring = true))

    fun goBack() {
        InstrumentationRegistry.getInstrumentation().uiAutomation
            .performGlobalAction(AccessibilityService.GLOBAL_ACTION_BACK)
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
