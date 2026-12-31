package app.life.panel.ui.parts

import app.life.core.ItemKind
import app.life.core.LineKind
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
