package app.life.panel.ui.pages

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.layout.layout
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.dp
import app.life.core.ItemKind
import app.life.core.ItemLine
import app.life.core.LibraryPage
import app.life.core.Shelf
import app.life.panel.ui.LifeActions
import app.life.panel.ui.Sheet
import app.life.panel.ui.parts.AskToWrite
import app.life.panel.ui.parts.Icons
import app.life.panel.ui.parts.LinkButton
import app.life.panel.ui.parts.PageHead
import app.life.panel.ui.parts.Picture
import app.life.panel.ui.parts.Rule
import app.life.panel.ui.parts.SectionHead
import app.life.panel.ui.parts.StayAtTheEnd
import app.life.panel.ui.parts.fadedWhileLeaving
import app.life.panel.ui.parts.title
import app.life.panel.ui.theme.LifeTheme
import app.life.panel.ui.theme.Shape
import app.life.panel.ui.theme.Space
import app.life.panel.ui.theme.TextNoLargerThan
import app.life.panel.ui.theme.Type
import app.life.panel.ui.theme.mix

private val SpineHeights = listOf(168, 140, 150, 160, 134, 156, 126)
private const val SHELF_HEIGHT = 168
private const val SPINE_PALENESS = 0.3f

@Composable
fun ColumnScope.LibraryPage(library: LibraryPage, actions: LifeActions) {
    val shelves = library.items.groupBy { it.shelf }
    PageHead("Books and films", actions::back)
    val scroll = rememberLazyListState()
    StayAtTheEnd(scroll) { scroll.layoutInfo.viewportSize.height }
    LazyColumn(Modifier.weight(1f).fillMaxWidth(), scroll, contentPadding = PaddingValues(bottom = Space.side)) {
        if (library.items.isEmpty()) {
            item { AskToWrite("What do you want to read or watch?", actions, "book ") }
        }
        shelf(Shelf.NOW.title, "Finish", shelves[Shelf.NOW].orEmpty(), actions) { actions.put(it, Shelf.DONE) }
        shelf(Shelf.WANT.title, "Start", shelves[Shelf.WANT].orEmpty(), actions) { actions.put(it, Shelf.NOW) }
        val done = shelves[Shelf.DONE].orEmpty()
        if (done.isNotEmpty()) item(key = "done") { DoneShelf(done, library.finishedThisYear, actions) }
    }
}

private fun LazyListScope.shelf(
    title: String,
    verb: String,
    items: List<ItemLine>,
    actions: LifeActions,
    onPut: (ItemLine) -> Unit,
) {
    if (items.isEmpty()) return
    item(key = title) { SectionHead(title) }
    itemsIndexed(items, key = { _, item -> item.reference }) { index, item ->
        Column(Modifier.padding(horizontal = Space.side)) {
            if (index > 0) Rule()
            ItemRow(item, verb, { actions.route.open(Sheet.Item(item.reference)) }) { onPut(item) }
        }
    }
}

@Composable
private fun ItemRow(item: ItemLine, verb: String, onOpen: () -> Unit, onPut: () -> Unit) {
    val palette = LifeTheme.palette
    Row(Modifier.fadedWhileLeaving(item.reference), verticalAlignment = Alignment.CenterVertically) {
        Row(
            Modifier
                .weight(1f)
                .clip(Shape.field)
                .clickable(role = Role.Button, onClick = onOpen)
                .heightIn(min = Space.tallRow),
            horizontalArrangement = Arrangement.spacedBy(Space.apart),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            when (item.kind) {
                ItemKind.FILM -> Picture(Icons.Film, palette.hue(0), size = 30.dp)
                ItemKind.BOOK -> Picture(Icons.Book, palette.hue(1), size = 30.dp)
                ItemKind.ARTICLE -> Picture(Icons.Article, palette.hue(2), size = 30.dp)
            }
            Column(Modifier.weight(1f).padding(vertical = Space.small)) {
                Text(item.title, style = Type.strong, color = palette.bright)
                item.by?.let { Text(it, style = Type.note, color = palette.muted) }
            }
        }
        LinkButton(verb, onPut, Modifier.offset(x = Space.insideLink), spoken = "$verb: ${item.title}")
    }
}

@Composable
private fun DoneShelf(items: List<ItemLine>, finishedThisYear: Int, actions: LifeActions) {
    val palette = LifeTheme.palette
    SectionHead(Shelf.DONE.title) {
        if (finishedThisYear > 0) Text("$finishedThisYear this year", style = Type.note, color = palette.muted)
    }
    LazyRow(
        Modifier.fillMaxWidth().padding(top = Space.small).height(SHELF_HEIGHT.dp),
        contentPadding = PaddingValues(horizontal = Space.side),
        horizontalArrangement = Arrangement.spacedBy(Space.hair),
        verticalAlignment = Alignment.Bottom,
    ) {
        itemsIndexed(items, key = { _, item -> item.reference }) { index, item ->
            Spine(item, index) { actions.route.open(Sheet.Item(item.reference)) }
        }
    }
    Box(Modifier.padding(horizontal = Space.gap).fillMaxWidth().height(6.dp).background(palette.scene.shelf))
}

@Composable
private fun Spine(item: ItemLine, index: Int, onOpen: () -> Unit) {
    val palette = LifeTheme.palette
    val ground = mix(palette.hue(index), palette.base, SPINE_PALENESS)
    Box(
        Modifier
            .width(Space.touch)
            .height(SpineHeights[index % SpineHeights.size].dp)
            .clip(RoundedCornerShape(topStart = 3.dp, topEnd = 3.dp))
            .background(ground)
            .clickable(role = Role.Button, onClick = onOpen),
        contentAlignment = Alignment.Center,
    ) {
        TextNoLargerThan(1f) {
            Text(
                item.title,
                Modifier.upright().padding(horizontal = Space.small),
                style = Type.tab,
                color = if (palette.isDark) palette.base else palette.bright,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

private fun Modifier.upright() = layout { measurable, constraints ->
    val turned = Constraints(maxWidth = constraints.maxHeight, maxHeight = constraints.maxWidth)
    val shown = measurable.measure(turned)
    layout(shown.height, shown.width) {
        shown.place((shown.height - shown.width) / 2, (shown.width - shown.height) / 2)
    }
}.rotate(-90f)
