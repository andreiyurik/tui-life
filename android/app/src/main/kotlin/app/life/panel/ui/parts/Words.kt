package app.life.panel.ui.parts

import app.life.core.DataHealth
import app.life.core.ItemKind
import app.life.core.LineKind
import app.life.core.LinkException
import app.life.core.Shelf
import app.life.core.firstLines

val LinesToStartWith: List<String> by lazy { firstLines() }

val Shelf.title: String
    get() = when (this) {
        Shelf.NOW -> "Now"
        Shelf.WANT -> "Want"
        Shelf.DONE -> "Done"
    }

val ItemKind.title: String
    get() = when (this) {
        ItemKind.BOOK -> "Book"
        ItemKind.FILM -> "Film"
        ItemKind.ARTICLE -> "Article"
    }

val LineKind.title: String
    get() = when (this) {
        LineKind.TASK -> "Task"
        LineKind.EVENT -> "Event"
        LineKind.NOTE -> "Note"
    }

const val SHOW_A_CODE = "life devices add"
const val STAY_IN_SYNC = "life sync"
const val SEE_DEVICES = "life devices"

fun forgetOnTheLaptop(phone: String) = "life devices forget $phone"

class Told(val title: String, val next: String, val command: String? = null)

private const val NOTHING_IS_LOST = "Nothing is lost, your changes wait here."

fun LinkException.told(laptop: String?): Told {
    val name = laptop ?: "The laptop"
    return when (this) {
        is LinkException.NotACode ->
            Told("Not a code of Life", "On the laptop, type this and use the code it shows:", SHOW_A_CODE)
        is LinkException.OldCode ->
            Told(
                "This code no longer works",
                "It works once, for 10 minutes, while its window is open. If somebody else used it, " +
                    "$SEE_DEVICES on the laptop shows who. For a new code, type this there:",
                SHOW_A_CODE,
            )
        is LinkException.SameName ->
            Told("The laptop has the same name", "Every device needs its own name. On the laptop, see the names:", SEE_DEVICES)
        is LinkException.Forgotten ->
            Told("$name no longer knows this phone", "$NOTHING_IS_LOST To join again, type this on the laptop:", SHOW_A_CODE)
        is LinkException.NotReachable ->
            Told("Laptop not reachable", "Both have to be online. On the laptop, this has to be running:", STAY_IN_SYNC)
        is LinkException.OtherVersion ->
            Told("Another version of Life", "Update Life on the phone and on the laptop. $NOTHING_IS_LOST")
        is LinkException.LaptopCannotSave ->
            Told("$name cannot save", "Its disk may be full: make room there. $NOTHING_IS_LOST")
        is LinkException.WrongDates ->
            Told("A clock is wrong", "Changes of $devices are dated in the future. Set the date right. $NOTHING_IS_LOST")
        is LinkException.TwoOfOneName -> Told(
            "Two devices have one name",
            "${counted(leftOut, "change was", "changes were")} left out. Every device needs its own name. " +
                "On the laptop, see the names:",
            SEE_DEVICES,
        )
        is LinkException.Left -> Told("The laptop is forgotten", "To share again, type this on the laptop:", SHOW_A_CODE)
        is LinkException.Broken -> Told("The sync stopped", "$NOTHING_IS_LOST Try again. Life said: $reason")
    }
}

fun counted(count: Int, one: String, many: String): String? = when (count) {
    0 -> null
    1 -> "1 $one"
    else -> "$count $many"
}

fun changesWait(count: Int): String = counted(count, "change waits", "changes wait") ?: "Nothing waits"

val DataHealth.told: List<String>
    get() = listOfNotNull(
        counted(unreadableLines, "line", "lines")?.let { "$it of the data could not be read" },
        counted(linesOfANewerLife, "change", "changes")?.let {
            "$it came from a newer Life and will show after you update this app"
        },
    ) + clocksAhead.map { "The clock of $it was ahead. Set it right, or its changes win over later ones" }
