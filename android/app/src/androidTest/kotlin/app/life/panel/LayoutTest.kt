package app.life.panel

import android.app.UiAutomation
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsNode
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasScrollAction
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isRoot
import androidx.compose.ui.test.onFirst
import androidx.compose.ui.test.performKeyInput
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.pressKey
import androidx.compose.ui.test.swipeUp
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.unit.dp
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import androidx.test.platform.app.InstrumentationRegistry
import app.life.panel.ui.pages.SCENE_OF_A_NEW_GOAL
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

class LayoutTest {
    private val phone = Phone()

    @get:Rule
    val rules = phone.rules

    private fun nodes(matcher: SemanticsMatcher): List<SemanticsNode> =
        phone.compose.onAllNodes(matcher).fetchSemanticsNodes()

    private fun node(matcher: SemanticsMatcher): SemanticsNode = nodes(matcher).first()

    private fun topOfTheKeyboard(): Int? {
        var top: Int? = null
        phone.scenario.onActivity { activity ->
            val window = activity.window.decorView
            val keyboard = ViewCompat.getRootWindowInsets(window)?.getInsets(WindowInsetsCompat.Type.ime())?.bottom ?: 0
            top = (window.height - keyboard).takeIf { keyboard > 0 }
        }
        return top
    }

    private fun checkNoGapAboveTheQuestion() {
        phone.see("What do you want?")
        phone.wait("the keyboard") { topOfTheKeyboard() != null }
        phone.compose.waitForIdle()
        Thread.sleep(500)
        phone.compose.waitForIdle()
        val question = node(hasText("What do you want?"))
        val head = node(hasContentDescription("Question 1 of 4"))
        val scenes = nodes(hasTestTag(SCENE_OF_A_NEW_GOAL))
        val ends = scenes.firstOrNull()?.boundsInRoot?.bottom ?: head.boundsInRoot.bottom
        val gap = with(question.layoutInfo.density) { (question.boundsInRoot.top - ends).toDp() }
        assertTrue("a gap of $gap above the question", gap < 40.dp)
        val next = node(hasText("Next"))
        assertTrue("Next is over the keyboard", next.boundsInRoot.bottom <= topOfTheKeyboard()!!)
    }

    @Test
    fun theFirstQuestionLeavesNoGapOverTheKeyboard() {
        phone.launch()
        phone.goTab("Goals")
        phone.tap("New goal")
        checkNoGapAboveTheQuestion()
    }

    @Test
    fun theFirstQuestionLeavesNoGapUnderTheBandOfSamples() {
        phone.showSamples()
        phone.goTab("Goals")
        phone.tap("New goal")
        checkNoGapAboveTheQuestion()
    }

    @Test
    fun aDayWithoutTasksSaysSoAndOffersToWrite() {
        phone.app.vault.real().add("Buy bread", phone.today.plusDays(2), phone.today)
        phone.launch()
        phone.see("Nothing planned today")
        phone.tap("Write one thing")
        phone.type("Call Anna")
        phone.tap("Save")
        phone.see("What is the one thing now?")
    }

    @Test
    fun theOnlyCandidateIsFinishedInOneTap() {
        phone.has("Buy bread")
        phone.launch()
        phone.see("Choose")
        phone.tapNamed("Done: Buy bread")
        phone.see("Finished: Buy bread")
        assertTrue(phone.app.vault.real().panel(phone.today).home.offers.isEmpty())
    }

    @Test
    fun theWayBackAndTheMonthBeforeAreFarApart() {
        phone.launch()
        phone.go("Days")
        phone.see("December 2026")
        val back = node(hasContentDescription("Back")).boundsInRoot
        val earlier = node(hasContentDescription("Previous month")).boundsInRoot
        assertTrue(earlier.top >= back.bottom)
    }

    @Test
    fun aNoticeCoversNothing() {
        phone.has("Buy bread", "Buy milk")
        phone.launch()
        phone.tapNamed("Done: Buy bread")
        phone.see("Finished: Buy bread")
        val notice = node(hasText("Finished: Buy bread")).boundsInRoot
        val covered = nodes(hasClickAction()).filter { it.boundsInRoot.overlaps(notice) && it.boundsInRoot.height > 0 }
        assertEquals(emptyList<String>(), covered.map { it.config.toString() })
    }

    @Test
    fun aNoticeNeverHidesTheLastRowOfAPageThatWasAtItsEnd() {
        phone.has("Buy bread", "Buy milk", "Buy tea")
        phone.launch()
        phone.see("Buy tea")
        repeat(3) { phone.compose.onAllNodes(hasScrollAction()).onFirst().performTouchInput { swipeUp() } }
        phone.tap("Write")
        phone.type("Buy ham tomorrow")
        phone.tap("Save")
        phone.see("Added task: Buy ham")
        phone.compose.waitForIdle()
        val notice = node(hasText("Added task: Buy ham", substring = true)).boundsInRoot
        val last = nodes(hasText("Choose")).maxBy { it.positionInRoot.y }
        assertTrue("the last row is under the notice", last.positionInRoot.y + last.size.height <= notice.top)
        assertTrue("the last row is in sight", last.boundsInRoot.height >= last.size.height - 1)
    }

    @Test
    fun enterOfAHardwareKeyboardSavesTheLine() {
        phone.launch()
        phone.tap("Write")
        phone.type("Buy milk")
        phone.see("task, Today")
        phone.compose.onAllNodes(hasSetTextAction()).onFirst().performKeyInput { pressKey(Key.Enter) }
        phone.see("Added task: Buy milk, today")
        val offers = phone.app.vault.real().panel(phone.today).home.offers
        assertEquals(listOf("Buy milk"), offers.map { it.text })
    }

    private fun seeTheMainButtonOverTheKeyboard() {
        phone.see("A task, Today")
        phone.wait("the keyboard") { topOfTheKeyboard() != null }
        phone.wait("the button over the keyboard") {
            val button = nodes(hasText("Save")).singleOrNull()
            button != null && button.size.height > 0 && button.positionOnScreen.y + button.size.height <= topOfTheKeyboard()!!
        }
        val field = node(hasSetTextAction())
        val inSight = with(field.layoutInfo.density) { field.boundsInRoot.height.toDp() }
        assertTrue("only $inSight of the field is in sight", inSight >= 40.dp)
    }

    private fun writeALongLine() {
        phone.launch()
        phone.tap("Write")
        phone.type("Ask Anna and Marta about the flat, the keys and the small garden behind the house")
        seeTheMainButtonOverTheKeyboard()
    }

    @Test
    fun theMainButtonOfALineStaysOverTheKeyboard() = writeALongLine()

    @Test
    fun theMainButtonOfALineStaysOverTheKeyboardWhenThePhoneLies() {
        val hand = InstrumentationRegistry.getInstrumentation().uiAutomation
        hand.setRotation(UiAutomation.ROTATION_FREEZE_90)
        try {
            writeALongLine()
            assertTrue("the phone stands", nodes(isRoot()).first().size.run { width > height })
        } finally {
            hand.setRotation(UiAutomation.ROTATION_FREEZE_0)
            hand.setRotation(UiAutomation.ROTATION_UNFREEZE)
        }
    }

    @Test
    fun noSumOfTheRiverIsCut() {
        phone.showSamples()
        phone.go("Money")
        phone.see(" over")
        assertEquals(emptyList<String>(), cutTexts())
        phone.tap("Eating out")
        phone.see(" of ")
        assertEquals(emptyList<String>(), cutTexts())
    }

    private fun cutTexts(): List<String> {
        val cut = nodes(SemanticsMatcher.keyIsDefined(SemanticsActions.GetTextLayoutResult)).filter { node ->
            val layouts = mutableListOf<TextLayoutResult>()
            node.config[SemanticsActions.GetTextLayoutResult].action?.invoke(layouts)
            layouts.any { it.isLineEllipsized(it.lineCount - 1) }
        }
        return cut.map { it.config[SemanticsProperties.Text].joinToString() }
    }
}
