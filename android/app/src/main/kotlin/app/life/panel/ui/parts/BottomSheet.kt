package app.life.panel.ui.parts

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.SheetValue
import androidx.compose.material3.Text
import androidx.compose.material3.rememberBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import app.life.panel.ui.theme.LifeTheme
import app.life.panel.ui.theme.Shape
import app.life.panel.ui.theme.Space
import app.life.panel.ui.theme.Type
import app.life.panel.ui.theme.isWindowLow

private const val SHARE_OF_A_FOOTER_ASIDE = 0.35f

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun BottomSheet(onClose: () -> Unit, content: @Composable ColumnScope.() -> Unit) {
    val palette = LifeTheme.palette
    ModalBottomSheet(
        onDismissRequest = onClose,
        sheetState = rememberBottomSheetState(SheetValue.Hidden, setOf(SheetValue.Hidden, SheetValue.Expanded)),
        shape = Shape.sheet,
        containerColor = palette.raised,
        contentColor = palette.text,
        dragHandle = null,
    ) {
        Box(
            Modifier
                .align(Alignment.CenterHorizontally)
                .padding(top = Space.gap, bottom = Space.small)
                .size(width = 32.dp, height = 4.dp)
                .background(palette.faint, Shape.round),
        )
        content()
    }
}

@Composable
fun SheetBody(content: @Composable ColumnScope.() -> Unit) = Column(
    Modifier
        .verticalScroll(rememberScrollState())
        .imePadding()
        .padding(start = Space.side, end = Space.side, bottom = Space.wide),
    verticalArrangement = Arrangement.spacedBy(Space.gap),
    content = content,
)

@Composable
fun SheetBodyBy(footer: @Composable ColumnScope.(hasMoreBelow: Boolean) -> Unit, body: @Composable ColumnScope.() -> Unit) {
    val scroll = rememberScrollState()
    val around = Modifier.imePadding().padding(start = Space.side, end = Space.side, bottom = Space.wide)
    val between = Arrangement.spacedBy(Space.gap)
    if (isWindowLow()) {
        Row(around, horizontalArrangement = between) {
            Column(Modifier.weight(1f).verticalScroll(scroll), verticalArrangement = between, content = body)
            Column(Modifier.fillMaxWidth(SHARE_OF_A_FOOTER_ASIDE)) { footer(false) }
        }
    } else {
        Column(around) {
            Column(Modifier.weight(1f, fill = false).verticalScroll(scroll), verticalArrangement = between, content = body)
            HorizontalDivider(color = if (scroll.canScrollForward) LifeTheme.palette.line else Color.Transparent)
            Column(Modifier.padding(top = Space.gap)) { footer(scroll.canScrollForward) }
        }
    }
}

@Composable
fun SheetTitle(text: String, under: String? = null) {
    Column {
        Text(text, Modifier.semantics { heading() }, style = Type.title, color = LifeTheme.palette.bright)
        under?.let { Text(it, style = Type.note, color = LifeTheme.palette.muted) }
    }
}
