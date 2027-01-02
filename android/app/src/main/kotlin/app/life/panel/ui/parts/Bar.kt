package app.life.panel.ui.parts

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.selection.selectable
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import app.life.panel.ui.Route
import app.life.panel.ui.Sheet
import app.life.panel.ui.theme.LifeTheme
import app.life.panel.ui.theme.Shape
import app.life.panel.ui.theme.Space
import app.life.panel.ui.theme.TextNoLargerThan
import app.life.panel.ui.theme.Type
import app.life.panel.ui.theme.isTextLarge

private const val LARGEST_LABEL = 1.15f

@Composable
fun LifeBar(route: Route) {
    val hasRoomForIcons = !isTextLarge()
    TextNoLargerThan(LARGEST_LABEL) { Bar(route, hasRoomForIcons) }
}

@Composable
private fun Bar(route: Route, hasRoomForIcons: Boolean) {
    Column(
        Modifier
            .fillMaxWidth()
            .background(LifeTheme.palette.raised)
            .windowInsetsPadding(WindowInsets.navigationBars.only(WindowInsetsSides.Bottom)),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Row(
            Modifier.widthIn(max = Space.widest).fillMaxWidth().padding(horizontal = Space.gap, vertical = Space.small),
            horizontalArrangement = Arrangement.spacedBy(Space.small),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Tab("Today", Icons.Today, !route.isInGoals, route::toToday)
            LifeButton(
                "Write",
                { route.open(Sheet.Write()) },
                Modifier.weight(1f),
                ButtonLook.Soft,
                Icons.Pen.takeIf { hasRoomForIcons },
                inside = Space.small,
            )
            LifeButton(
                "Speak",
                { route.open(Sheet.Speak()) },
                Modifier.weight(1f),
                icon = Icons.Mic.takeIf { hasRoomForIcons },
                inside = Space.small,
            )
            Tab("Goals", Icons.Goals, route.isInGoals) { route.toGoals() }
        }
    }
}

@Composable
private fun Tab(name: String, icon: ImageVector, isChosen: Boolean, onChoose: () -> Unit) {
    val palette = LifeTheme.palette
    val ink = if (isChosen) palette.bright else palette.muted
    Column(
        Modifier
            .clip(Shape.box)
            .selectable(isChosen, role = Role.Tab, onClick = onChoose)
            .widthIn(min = 56.dp)
            .heightIn(min = Space.button),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        Box(
            Modifier
                .size(width = 56.dp, height = 32.dp)
                .background(if (isChosen) palette.selection else Color.Transparent, Shape.round),
            contentAlignment = Alignment.Center,
        ) {
            Picture(icon, ink)
        }
        Text(name, style = Type.tab, color = ink)
    }
}
