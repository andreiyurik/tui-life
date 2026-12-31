package app.life.panel.ui.parts

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import app.life.panel.ui.theme.LifeTheme
import app.life.panel.ui.theme.Night
import app.life.panel.ui.theme.Shape
import app.life.panel.ui.theme.Space
import app.life.panel.ui.theme.Type

@Composable
fun Command(words: String, modifier: Modifier = Modifier) = Text(
    words,
    modifier
        .fillMaxWidth()
        .background(LifeTheme.palette.terminal, Shape.field)
        .padding(horizontal = Space.wide, vertical = Space.apart),
    style = Type.command,
    color = Night.bright,
)
