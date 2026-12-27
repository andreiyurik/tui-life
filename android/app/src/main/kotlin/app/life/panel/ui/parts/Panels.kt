package app.life.panel.ui.parts

import androidx.annotation.DrawableRes
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import app.life.panel.ui.theme.LifeTheme

val SidePadding = 16.dp
val TouchHeight = 48.dp
private val WidestPage = 640.dp
val LocalPageEnd = compositionLocalOf { 16.dp }
private const val LEAST_START_SHARE = 0.42f

@Composable
fun PageList(content: LazyListScope.() -> Unit) {
    Column(Modifier.fillMaxSize(), horizontalAlignment = Alignment.CenterHorizontally) {
        LazyColumn(
            modifier = Modifier.widthIn(max = WidestPage).fillMaxSize(),
            contentPadding = PaddingValues(start = 12.dp, end = 12.dp, top = 8.dp, bottom = LocalPageEnd.current),
            verticalArrangement = Arrangement.spacedBy(12.dp),
            content = content,
        )
    }
}

@Composable
fun PageTitle(title: String, aside: String? = null, actions: @Composable RowScope.() -> Unit = {}) {
    Row(
        Modifier.fillMaxWidth().padding(start = 4.dp).heightIn(min = 56.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f).semantics(mergeDescendants = true) { heading() }) {
            Text(title, style = LifeTheme.type.headlineMedium, color = LifeTheme.palette.bright)
            if (aside != null) {
                Text(aside, style = LifeTheme.type.bodyMedium, color = LifeTheme.palette.muted)
            }
        }
        actions()
    }
}

@Composable
fun Panel(
    title: String,
    modifier: Modifier = Modifier,
    aside: String? = null,
    asideColor: Color = LifeTheme.palette.muted,
    content: @Composable ColumnScope.() -> Unit,
) {
    Column(
        modifier
            .fillMaxWidth()
            .clip(MaterialTheme.shapes.medium)
            .background(LifeTheme.palette.raised)
            .padding(vertical = 14.dp),
    ) {
        Spread(
            Modifier.padding(horizontal = SidePadding).padding(bottom = 6.dp),
            start = {
                Text(
                    title,
                    Modifier.semantics { heading() },
                    style = LifeTheme.type.titleMedium,
                    color = LifeTheme.palette.accent,
                )
            },
            end = { if (aside != null) Text(aside, style = LifeTheme.type.bodySmall, color = asideColor) },
        )
        content()
    }
}

@Composable
fun Hint(text: String, modifier: Modifier = Modifier) {
    Text(
        text,
        modifier.padding(horizontal = SidePadding, vertical = 6.dp),
        style = LifeTheme.type.bodyMedium,
        color = LifeTheme.palette.muted,
    )
}

@Composable
fun ExampleRow(line: String, about: String, onClick: () -> Unit) {
    Row(
        Modifier
            .fillMaxWidth()
            .clickable(onClickLabel = "use this example", role = Role.Button, onClick = onClick)
            .heightIn(min = TouchHeight)
            .padding(horizontal = SidePadding, vertical = 6.dp),
    ) {
        Text(
            "› ",
            Modifier.clearAndSetSemantics {},
            style = LifeTheme.type.bodyLarge,
            color = LifeTheme.palette.accent,
        )
        Column {
            Text(line, style = LifeTheme.type.bodyLarge, color = LifeTheme.palette.text)
            Text(about, style = LifeTheme.type.bodySmall, color = LifeTheme.palette.muted)
        }
    }
}

@Composable
fun ActionText(text: String, modifier: Modifier = Modifier, isEnabled: Boolean = true, onClick: () -> Unit) {
    TextButton(
        onClick,
        modifier.heightIn(min = TouchHeight),
        enabled = isEnabled,
        shape = MaterialTheme.shapes.small,
        contentPadding = PaddingValues(horizontal = 12.dp),
    ) {
        Text(text, style = LifeTheme.type.labelLarge, fontWeight = FontWeight.Bold)
    }
}

@Composable
fun IconAction(@DrawableRes icon: Int, label: String, modifier: Modifier = Modifier, onClick: () -> Unit) {
    IconButton(onClick, modifier) {
        Icon(painterResource(icon), contentDescription = label, tint = LifeTheme.palette.muted)
    }
}

@Composable
fun Spread(
    modifier: Modifier = Modifier,
    start: @Composable () -> Unit,
    end: @Composable () -> Unit,
) {
    Layout(contents = listOf(start, end), modifier = modifier.fillMaxWidth()) { (starts, ends), limits ->
        val free = limits.copy(minWidth = 0, minHeight = 0)
        val gap = 12.dp.roundToPx()
        val right = ends.map { it.measure(free) }
        val rightWidth = right.maxOfOrNull { it.width } ?: 0
        val rest = limits.maxWidth - if (rightWidth > 0) rightWidth + gap else 0
        val wanted = starts.maxOfOrNull { it.maxIntrinsicWidth(limits.maxHeight) } ?: 0
        val isBeside = wanted <= rest || rest >= limits.maxWidth * LEAST_START_SHARE
        val left = starts.map { it.measure(if (isBeside) free.copy(maxWidth = rest) else free) }
        val leftHeight = left.maxOfOrNull { it.height } ?: 0
        val rightHeight = right.maxOfOrNull { it.height } ?: 0
        val height = if (isBeside) maxOf(leftHeight, rightHeight) else leftHeight + rightHeight
        layout(limits.maxWidth, height) {
            left.forEach { it.place(0, if (isBeside) (height - it.height) / 2 else 0) }
            right.forEach {
                it.place(limits.maxWidth - it.width, if (isBeside) (height - it.height) / 2 else leftHeight)
            }
        }
    }
}

@Composable
fun Card(content: @Composable ColumnScope.() -> Unit) {
    Column(
        Modifier
            .fillMaxWidth()
            .clip(MaterialTheme.shapes.medium)
            .background(LifeTheme.palette.raised)
            .padding(vertical = 8.dp),
        content = content,
    )
}
