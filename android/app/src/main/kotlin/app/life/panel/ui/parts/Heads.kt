package app.life.panel.ui.parts

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import app.life.panel.ui.theme.LifeTheme
import app.life.panel.ui.theme.Space
import app.life.panel.ui.theme.TextNoLargerThan
import app.life.panel.ui.theme.Type

private const val LARGEST_QUOTE = 1.15f

@Composable
fun PageHead(
    title: String,
    onBack: () -> Unit,
    under: String? = null,
    trailing: @Composable RowScope.() -> Unit = {},
) {
    Row(
        Modifier.fillMaxWidth().heightIn(min = 60.dp).padding(start = Space.tiny, end = Space.small),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        IconButton(Icons.Back, "Back", onBack)
        Column(Modifier.weight(1f)) {
            Text(title, Modifier.semantics { heading() }, style = Type.title, color = LifeTheme.palette.bright)
            under?.let { Text(it, style = Type.note, color = LifeTheme.palette.muted) }
        }
        trailing()
    }
}

@Composable
fun SectionHead(text: String, trailing: @Composable RowScope.() -> Unit = {}) {
    Row(
        Modifier
            .fillMaxWidth()
            .heightIn(min = 46.dp)
            .padding(start = Space.side, end = Space.side, top = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            text,
            Modifier.weight(1f).semantics { heading() },
            style = Type.head,
            color = LifeTheme.palette.bright,
        )
        trailing()
    }
}

@Composable
fun Quote(text: String, modifier: Modifier = Modifier) = TextNoLargerThan(LARGEST_QUOTE) {
    Text("\u201C$text\u201D", modifier, style = Type.quote, color = LifeTheme.palette.text)
}
