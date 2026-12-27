package app.life.panel.ui.pages

import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import app.life.core.ItemKind
import app.life.core.ItemLine
import app.life.core.LibraryPage
import app.life.core.Shelf
import app.life.panel.ui.parts.ActionText
import app.life.panel.ui.parts.ExampleRow
import app.life.panel.ui.parts.Hint
import app.life.panel.ui.parts.PageList
import app.life.panel.ui.parts.PageTitle
import app.life.panel.ui.parts.Panel
import app.life.panel.ui.parts.SidePadding
import app.life.panel.ui.parts.TouchHeight
import app.life.panel.ui.parts.shortDay
import app.life.panel.ui.theme.LifeTheme

private const val MOST_STARS = 5

val ItemKind.title: String
    get() = when (this) {
        ItemKind.BOOK -> "Book"
        ItemKind.FILM -> "Film"
        ItemKind.ARTICLE -> "Article"
    }

val Shelf.title: String
    get() = when (this) {
        Shelf.NOW -> "Now"
        Shelf.WANT -> "Want"
        Shelf.DONE -> "Done"
    }

@Composable
fun LibraryPage(
    library: LibraryPage,
    onType: (String) -> Unit,
    onPut: (ItemLine, Shelf) -> Unit,
    onOpen: (ItemLine) -> Unit,
) {
    var kind by rememberSaveable { mutableStateOf<ItemKind?>(null) }
    val items = library.items.filter { kind == null || it.kind == kind }
    PageList {
        item(key = "title") {
            val finished = library.finishedThisYear
            PageTitle("Library", if (finished > 0) "$finished finished this year" else null)
        }
        if (library.items.isEmpty()) {
            item(key = "start") { StartLibraryPanel(onType) }
            return@PageList
        }
        item(key = "kinds") { KindChips(kind) { kind = it } }
        Shelf.entries.forEach { shelf ->
            item(key = shelf.name) {
                val onShelf = items.filter { it.shelf == shelf }
                Panel(shelf.title, aside = onShelf.size.toString()) {
                    if (onShelf.isEmpty()) Hint("Nothing here.")
                    onShelf.forEach { ItemRow(it, onPut) { onOpen(it) } }
                }
            }
        }
    }
}

@Composable
private fun StartLibraryPanel(onType: (String) -> Unit) {
    Panel("What do you want to read or watch?") {
        ExampleRow("book Dune by Frank Herbert", "a book") { onType("book Dune by Frank Herbert") }
        ExampleRow("film Arrival", "a film") { onType("film Arrival") }
        ExampleRow("article https://", "an article, paste its address") { onType("article https://") }
    }
}

@Composable
private fun KindChips(chosen: ItemKind?, onChoose: (ItemKind?) -> Unit) {
    Row(
        Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = 4.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        (listOf(null) + ItemKind.entries).forEach { kind ->
            FilterChip(
                selected = chosen == kind,
                onClick = { onChoose(kind) },
                label = { Text(kind?.let { "${it.title}s" } ?: "All", style = LifeTheme.type.labelLarge) },
            )
        }
    }
}

@Composable
private fun ItemRow(item: ItemLine, onPut: (ItemLine, Shelf) -> Unit, onOpen: () -> Unit) {
    val palette = LifeTheme.palette
    Row(verticalAlignment = Alignment.CenterVertically) {
        Column(
            Modifier
                .weight(1f)
                .clickable(onClickLabel = "open", role = Role.Button, onClick = onOpen)
                .heightIn(min = TouchHeight)
                .fillMaxWidth()
                .padding(start = SidePadding, end = 8.dp, top = 8.dp, bottom = 8.dp),
            verticalArrangement = Arrangement.Center,
        ) {
            Text(
                item.title,
                style = LifeTheme.type.bodyLarge,
                color = if (item.shelf == Shelf.DONE) palette.muted else palette.text,
            )
            Text(
                listOfNotNull(item.kind.title.lowercase(), item.by, item.finished?.shortDay()).joinToString(" · "),
                style = LifeTheme.type.bodySmall,
                color = palette.muted,
            )
            item.rating?.let { Stars(it) }
        }
        when (item.shelf) {
            Shelf.WANT -> ActionText("Start") { onPut(item, Shelf.NOW) }
            Shelf.NOW -> ActionText("Finish") { onPut(item, Shelf.DONE) }
            Shelf.DONE -> Unit
        }
    }
}

@Composable
private fun Stars(rating: Int) {
    Text(
        "★".repeat(rating) + "☆".repeat(MOST_STARS - rating),
        Modifier.semantics { contentDescription = "$rating of $MOST_STARS stars" },
        style = LifeTheme.type.bodySmall,
        color = LifeTheme.palette.warn,
    )
}
