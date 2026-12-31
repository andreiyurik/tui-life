package app.life.panel

import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isDialog
import app.life.core.Shelf
import java.time.LocalDate
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

class SecondTapTest {
    private val phone = Phone()

    @get:Rule
    val rules = phone.rules

    private fun panel() = phone.app.vault.real().panel(phone.today)

    private fun openMoneyWithThreeBills() {
        phone.has("balance bank 900 usd", "bill Rent 800 usd monthly @12-29", "bill Hosting 20 usd monthly @12-30", "bill Phone 9 usd monthly @12-31")
        phone.launch()
        phone.go("Money")
        phone.see("Phone")
    }

    private fun unpaid() = panel().money.bills.filter { it.next.isBefore(LocalDate.of(2027, 1, 1)) }.map { it.title }

    @Test
    fun twoBillsTappedQuicklyAreBothPaid() {
        openMoneyWithThreeBills()
        phone.tapQuickly("Paid: Rent", "Paid: Hosting")
        assertEquals(listOf("Phone"), unpaid())
    }

    @Test
    fun aSecondTapInPlaceDoesNotPayTheNextBill() {
        openMoneyWithThreeBills()
        phone.tapTwiceInPlace("Paid: Rent")
        assertEquals(listOf("Hosting", "Phone"), unpaid())
    }

    @Test
    fun aSecondTapInPlaceDoesNotFinishTheNextCandidate() {
        phone.has("Buy bread", "Buy milk")
        phone.launch()
        phone.see("Choose")
        val first = panel().home.offers.first().text
        phone.tapTwiceInPlace("Done: $first")
        assertEquals(1, panel().home.offers.size)
    }

    @Test
    fun twoCandidatesTickedQuicklyAreBothFinished() {
        phone.has("Buy bread", "Buy milk", "Call Anna")
        phone.launch()
        phone.see("Choose")
        val (first, second, third) = panel().home.offers.map { it.text }
        phone.tapQuickly("Done: $first", "Done: $second")
        assertEquals(listOf(third), panel().home.offers.map { it.text })
    }

    @Test
    fun aSecondTapInPlaceDoesNotFinishTheNextLateTask() {
        listOf("One", "Two", "Three", "Four", "Five").forEach {
            phone.app.vault.real().add("$it late", phone.today.minusDays(2), phone.today)
        }
        phone.launch()
        phone.see("Also today")
        val listed = panel().home.others.first().text
        phone.tapTwiceInPlace(listed)
        val open = panel().home.run { offers.size + others.count { !it.isDone } }
        assertEquals(4, open)
    }

    @Test
    fun twoBooksStartedQuicklyAreBothStartedAndASecondTapStartsOne() {
        phone.has("book Dune", "book Emma", "book Ulysses")
        phone.launch()
        phone.go("Books and films")
        phone.see("Ulysses")
        fun started() = panel().library.items.count { it.shelf == Shelf.NOW }
        val first = panel().library.items.first { it.shelf == Shelf.WANT }.title
        phone.tapTwiceInPlace("Start: $first")
        assertEquals(1, started())
        val others = panel().library.items.filter { it.shelf == Shelf.WANT }.map { "Start: ${it.title}" }
        phone.tapQuickly(*others.toTypedArray())
        assertEquals(3, started())
    }

    @Test
    fun aTickInTheChooseSheetClosesItAndCanBeUndone() {
        phone.has("Buy bread", "Buy milk", "Call Anna")
        phone.launch()
        phone.tap("Buy bread")
        phone.see("The one thing")
        phone.tap("Another one")
        phone.tapNamed("Done: Buy milk")
        phone.wait("the sheet to close") { !phone.shows(isDialog()) }
        phone.see("Finished: Buy milk")
        phone.tap("Undo")
        phone.wait("the task again") { panel().home.offers.any { it.text == "Buy milk" } }
    }

    @Test
    fun aSecondTapOnUndoNeitherRedoesNorLosesRedo() {
        phone.has("Buy bread")
        phone.launch()
        phone.tapNamed("Done")
        phone.see("Finished: Buy bread")
        phone.tapTwiceInPlace(hasText("Undo"))
        phone.see("Undone: Buy bread")
        assertEquals(1, panel().home.offers.size + listOfNotNull(panel().home.one?.takeUnless { it.isDone }).size)
        phone.tap("Redo")
        phone.wait("done again") { panel().home.offers.isEmpty() && panel().home.one?.isDone != false }
    }

    @Test
    fun answersLeftUnsavedDoNotGoToTheNextWeek() {
        phone.has("Buy bread")
        phone.launch()
        phone.go("The week")
        phone.type("Three calm mornings")
        phone.tapNamed("Back")
        val weekLater = phone.app.now().plusWeeks(1)
        phone.app.now = { weekLater }
        phone.app.desk.refresh()
        phone.go("The week")
        phone.see("What went well?")
        assertTrue(!phone.shows(hasText("Three calm mornings")))
    }

    @Test
    fun twoStepsTickedQuicklyAreBothFinished() {
        phone.showSamples()
        phone.goTab("Goals")
        val steps = phone.app.desk.shown.value.panel!!.goals.big.mapNotNull { it.step?.text }.take(2)
        phone.tapQuickly(*steps.map { "Done: $it" }.toTypedArray())
        val left = phone.app.desk.shown.value.panel!!.goals.big.mapNotNull { it.step?.text }
        assertEquals(emptyList<String>(), left.filter { it in steps })
    }

    @Test
    fun theSecondTapOnBackDoesNotPressWhatIsUnderIt() {
        phone.has("Buy bread")
        phone.launch()
        phone.go("Money")
        phone.tapTwiceInPlace("Back")
        phone.see("Buy bread")
        assertTrue(!phone.shows(hasText("Add on this day")))
    }

    @Test
    fun backTappedTwiceClosesOnePage() {
        phone.launch()
        phone.goTab("Goals")
        phone.tap("New goal")
        phone.type("Open a bakery")
        phone.tap("Change the sign")
        phone.see("Choose a sign")
        phone.tapTwiceInPlace("Back")
        assertTrue(phone.shows(hasText("What do you want?")))
    }

    @Test
    fun backTappedTwiceGoesBackByOneQuestion() {
        phone.launch()
        phone.goTab("Goals")
        phone.tap("New goal")
        phone.type("Open a bakery")
        phone.tap("Next")
        phone.see("By when?")
        phone.tapTwiceInPlace("Back")
        assertTrue(phone.shows(hasText("What do you want?")))
    }

    @Test
    fun typedAnswersOfTheWeekWaitForTheReturn() {
        phone.has("Buy bread")
        phone.launch()
        phone.go("The week")
        phone.type("Three calm mornings")
        phone.see("Three calm mornings")
        phone.tapNamed("Back")
        phone.go("The week")
        phone.see("Three calm mornings")
        phone.scenario.recreate()
        phone.see("Three calm mornings")
        phone.tapNamed("Back")
        phone.tapNamed("More")
        phone.tap("Look around with sample data")
        phone.see("Sample data, not yours")
        phone.go("The week")
        phone.see("What went well?")
        assertTrue(!phone.shows(hasText("Three calm mornings")))
        phone.tap("Leave")
        phone.see("Buy bread")
        phone.go("The week")
        phone.see("Three calm mornings")
        phone.tap("Save")
        phone.see("Saved your week")
        assertEquals("Three calm mornings", panel().review.wentWell)
    }
}
