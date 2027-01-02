package app.life.panel.ui

import androidx.compose.runtime.Composable
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import java.io.Serializable
import java.time.LocalDate

sealed interface Stop : Serializable {
    data object Today : Stop
    data object Goals : Stop
    data class Goal(val reference: String) : Stop
    data object NewGoal : Stop
    data object Signs : Stop
    data class Born(val reference: String, val change: String?) : Stop
    data class Victory(val reference: String, val change: String?) : Stop
    data object Days : Stop
    data object Money : Stop
    data object Health : Stop
    data object Library : Stop
    data object Review : Stop
    data object Asked : Stop
    data object Laptop : Stop
    data object Scan : Stop
    data class TypeCode(val isWithoutCamera: Boolean = false) : Stop
    data object Joined : Stop
}

val Stop.isWholeScreen: Boolean
    get() = when (this) {
        Stop.NewGoal, Stop.Signs, Stop.Review, is Stop.Born, is Stop.Victory -> true
        Stop.Laptop, Stop.Scan, is Stop.TypeCode, Stop.Joined -> true
        else -> false
    }

data class Correction(val request: String, val card: String) : Serializable

sealed interface Sheet : Serializable {
    data class Write(val words: String = "", val day: LocalDate? = null, val goal: String? = null) : Sheet
    data class Speak(val words: String = "", val corrects: Correction? = null) : Sheet
    data class Measure(val name: String) : Sheet
    data class Entry(val reference: String) : Sheet
    data class Move(val reference: String) : Sheet
    data class Item(val reference: String) : Sheet
    data object Choose : Sheet
    data object Menu : Sheet
    data object Place : Sheet
    data object ForgetLaptop : Sheet
}

data class Place(val depth: Int, val stop: Stop)

class Route(stops: MutableState<List<Stop>>, sheet: MutableState<Sheet?>) {
    private var stops by stops
    var sheet by sheet
        private set

    val stop: Stop get() = stops.last()
    val places: List<Place> get() = stops.mapIndexed(::Place)
    val isInGoals: Boolean get() = Stop.Goals in stops
    val canGoBack: Boolean get() = stops.size > 1

    fun go(next: Stop) {
        close()
        if (next != stop) stops = stops + next
    }

    fun back() {
        if (canGoBack) stops = stops.dropLast(1)
    }

    fun toToday() {
        close()
        stops = listOf(Stop.Today)
    }

    fun toLaptop(isJustJoined: Boolean) {
        close()
        stops = listOf(Stop.Today, if (isJustJoined) Stop.Joined else Stop.Laptop)
    }

    fun toGoals(then: Stop? = null) {
        close()
        stops = listOfNotNull(Stop.Today, Stop.Goals, then)
    }

    fun open(next: Sheet) {
        sheet = next
    }

    fun close() {
        sheet = null
    }
}

@Composable
fun rememberRoute(): Route {
    val stops = rememberSaveable { mutableStateOf(listOf<Stop>(Stop.Today)) }
    val sheet = rememberSaveable { mutableStateOf<Sheet?>(null) }
    return remember(stops, sheet) { Route(stops, sheet) }
}
