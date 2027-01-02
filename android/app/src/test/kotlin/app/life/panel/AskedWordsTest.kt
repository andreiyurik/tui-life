package app.life.panel

import app.life.core.AskedLine
import app.life.core.Destination
import app.life.core.LinkException
import app.life.core.RequestState
import app.life.core.UndoState
import app.life.panel.data.Conversation
import app.life.panel.ui.parts.OPEN_LIFE
import app.life.panel.ui.parts.STAY_IN_SYNC
import app.life.panel.ui.parts.missing
import app.life.panel.ui.parts.whoAnswers
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class AskedWordsTest {
    private val open = Destination("desktop", true, "Claude Code", "goes to Anthropic", true, 3, 20)

    @Test
    fun whatIsMissingIsNamedWithTheStepThatHelps() {
        assertNull(Conversation(destination = open, hasTalked = true).missing("desktop"))
        assertNull(Conversation(destination = open.copy(isOpen = false)).missing("desktop"))
        val closed = Conversation(destination = open.copy(isOpen = false), hasTalked = true).missing("desktop")!!
        assertEquals("Life is closed on desktop" to OPEN_LIFE, closed.title to closed.command)
        val away = Conversation(destination = open, trouble = LinkException.NotReachable(), hasTalked = true).missing("desktop")!!
        assertEquals("desktop is not reachable" to STAY_IN_SYNC, away.title to away.command)
        val old = Conversation(trouble = LinkException.OtherVersion(), hasTalked = true).missing("desktop")!!
        assertEquals("Another version of Life", old.title)
    }

    @Test
    fun theWordsAreSaidToWaitOnlyWhileSomeDo() {
        val closed = Conversation(destination = open.copy(isOpen = false), hasTalked = true)
        fun next(lines: List<AskedLine>) = closed.copy(lines = lines).missing("desktop")!!.next
        assertFalse(next(emptyList()).contains("Your words wait"))
        assertFalse(next(listOf(line(mayTakeBack = false))).contains("Your words wait"))
        assertTrue(next(listOf(line(mayTakeBack = true))).contains("Your words wait"))
    }

    private fun line(mayTakeBack: Boolean) = AskedLine(
        id = "one",
        words = "Move the dentist",
        saidAt = "2026-12-27T14:20",
        planned = null,
        state = RequestState.WaitsForLifeToOpen,
        answer = "",
        looked = 0,
        saved = emptyList(),
        facts = emptyList(),
        cards = emptyList(),
        problem = "",
        undo = UndoState.NOTHING,
        isUndoOnItsWay = false,
        becomesATask = false,
        mayHide = false,
        mayTakeBack = mayTakeBack,
        mayAskAgain = false,
        mayKeepAsTask = false,
    )

    @Test
    fun whoAnswersAndWhereTheWordsGoIsSaidBeforeTheyGo() {
        val told = whoAnswers(open, "desktop")
        assertEquals("Claude Code on desktop", told.title)
        assertEquals("What you ask goes to Anthropic, with your note about you.", told.next)
        assertTrue(whoAnswers(null, "desktop").next.contains("You are asked before"))
        assertTrue(whoAnswers(open.copy(who = null, goes = ""), "desktop").title.startsWith("Nobody is chosen"))
    }
}
