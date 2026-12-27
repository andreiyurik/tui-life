package app.life.panel.ui

import androidx.annotation.DrawableRes
import app.life.panel.R
import java.io.Serializable
import java.time.LocalDate

enum class Page(@param:DrawableRes val icon: Int) {
    Today(R.drawable.ic_today),
    Calendar(R.drawable.ic_calendar),
    Money(R.drawable.ic_money),
    Health(R.drawable.ic_health),
    Library(R.drawable.ic_library),
}

sealed interface Sheet : Serializable {
    data class Add(val words: String = "", val day: LocalDate? = null) : Sheet
    data class Entry(val reference: String) : Sheet
    data class Move(val reference: String) : Sheet
    data class Item(val reference: String) : Sheet
    data object Measure : Sheet {
        private fun readResolve(): Any = Measure
    }
    data object Review : Sheet {
        private fun readResolve(): Any = Review
    }
    data object More : Sheet {
        private fun readResolve(): Any = More
    }
}
