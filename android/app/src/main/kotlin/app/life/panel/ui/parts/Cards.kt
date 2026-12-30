package app.life.panel.ui.parts

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.unit.dp
import app.life.panel.ui.theme.LifeTheme
import app.life.panel.ui.theme.Shape
import app.life.panel.ui.theme.Space

@Composable
fun DecisionCard(
    modifier: Modifier = Modifier,
    inside: PaddingValues = PaddingValues(horizontal = Space.side, vertical = 18.dp),
    content: @Composable ColumnScope.() -> Unit,
) {
    val palette = LifeTheme.palette
    Column(
        modifier
            .fillMaxWidth()
            .padding(horizontal = Space.gap)
            .shadow(if (palette.isDark) 0.dp else 1.dp, Shape.card)
            .background(palette.raised, Shape.card)
            .padding(inside),
        verticalArrangement = Arrangement.spacedBy(Space.tiny),
        content = content,
    )
}
