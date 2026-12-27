package app.life.panel

import android.accessibilityservice.AccessibilityService
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.SemanticsNodeInteraction
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasScrollAction
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onFirst
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTextReplacement
import androidx.test.core.app.ActivityScenario
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import java.time.LocalDate
import org.junit.rules.ExternalResource
import org.junit.rules.RuleChain
import org.junit.rules.TestRule

private const val PATIENCE = 10_000L
private const val SHORT_WAIT = 2_000L
private const val STILL_FOR = 120L

class Phone : ExternalResource() {
    val today: LocalDate = LocalDate.of(2026, 12, 27)
    val app: LifeApp
        get() = InstrumentationRegistry.getInstrumentation().targetContext.applicationContext as LifeApp
    val compose = createEmptyComposeRule()
    val rules: TestRule = RuleChain.outerRule(this).around(compose)
    lateinit var scenario: ActivityScenario<MainActivity>

    override fun before() {
        File(app.filesDir, "life").deleteRecursively()
        File(app.noBackupFilesDir, "sample").deleteRecursively()
        app.getSharedPreferences("settings", 0).edit().clear().commit()
        app.begin()
        app.today = { today }
    }

    override fun after() {
        if (::scenario.isInitialized) scenario.close()
    }

    fun launch() {
        scenario = ActivityScenario.launch(MainActivity::class.java)
        see(today.dayOfWeek.name.lowercase().replaceFirstChar(Char::uppercase))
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

    fun reach(matcher: SemanticsMatcher): SemanticsNodeInteraction {
        val lists = SemanticsMatcher.keyIsDefined(SemanticsProperties.VerticalScrollAxisRange)
        if (!shows(matcher)) {
            compose.onAllNodes(hasScrollAction().and(lists)).onFirst().performScrollToNode(matcher)
        }
        wait("reach ${matcher.description}") { shows(matcher) }
        return compose.onAllNodes(matcher).onFirst()
    }

    private fun press(matcher: SemanticsMatcher) {
        val target = reach(matcher.and(hasClickAction()))
        if (shows(matcher.and(hasClickAction()).and(hasAnyAncestor(hasScrollAction())))) target.performScrollTo()
        waitUntilStill(matcher.and(hasClickAction()))
        target.performClick()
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

    fun tapExactly(text: String) = press(hasText(text))

    fun tapNamed(name: String) = press(hasContentDescription(name, substring = true))

    fun goBack() {
        InstrumentationRegistry.getInstrumentation().uiAutomation
            .performGlobalAction(AccessibilityService.GLOBAL_ACTION_BACK)
        compose.waitForIdle()
    }

    fun goBackFrom(text: String) {
        goBack()
        val hasLeft = runCatching { compose.waitUntil(timeoutMillis = SHORT_WAIT) { !shows(hasText(text)) } }.isSuccess
        if (!hasLeft) goBack()
        seeNo(text)
    }

    fun go(page: String) {
        val tab = SemanticsMatcher.keyIsDefined(SemanticsProperties.Selected)
        compose.onAllNodes(hasText(page).and(tab)).onFirst().performClick()
    }

    fun type(text: String) {
        wait("a text field") { shows(hasSetTextAction()) }
        compose.onAllNodes(hasSetTextAction()).onFirst().performTextReplacement(text)
    }

    fun add(text: String) {
        tapNamed("Add")
        type(text)
        see("·")
        tap("Save")
        see("Added")
    }
}
