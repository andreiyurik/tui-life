package app.life.panel.ui.parts

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import app.life.panel.ui.theme.LifeTheme
import app.life.panel.ui.theme.Shape
import app.life.panel.ui.theme.Size
import app.life.panel.ui.theme.Space
import app.life.panel.ui.theme.Type
import app.life.panel.ui.theme.isTextLarge
import app.life.panel.ui.theme.mix

enum class ButtonLook { Main, Soft, Line }

private data class Ink(val ground: Color, val text: Color, val border: Color?)

@Composable
private fun inkOf(look: ButtonLook, isEnabled: Boolean): Ink {
    val palette = LifeTheme.palette
    return when {
        !isEnabled -> Ink(palette.line, palette.muted, null)
        look == ButtonLook.Main -> Ink(palette.accent, palette.onAccent, null)
        look == ButtonLook.Soft -> Ink(palette.selection, palette.bright, null)
        else -> Ink(Color.Transparent, palette.accent, mix(palette.base, palette.accent, 0.45f))
    }
}

@Composable
fun LifeButton(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    look: ButtonLook = ButtonLook.Main,
    icon: ImageVector? = null,
    isEnabled: Boolean = true,
    inside: Dp = Space.card,
) {
    val ink = inkOf(look, isEnabled)
    Row(
        modifier
            .clip(Shape.card)
            .background(ink.ground)
            .then(ink.border?.let { Modifier.border(BorderStroke(Space.border, it), Shape.card) } ?: Modifier)
            .clickable(isEnabled, role = Role.Button, onClick = onClick)
            .heightIn(min = Space.button)
            .padding(horizontal = inside, vertical = Space.tight),
        horizontalArrangement = Arrangement.spacedBy(Space.tight, Alignment.CenterHorizontally),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        icon?.let { Picture(it, ink.text, size = Size.icon) }
        Text(text, style = Type.button, color = ink.text, textAlign = TextAlign.Center)
    }
}

@Composable
fun LinkButton(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    spoken: String? = null,
    color: Color = LifeTheme.palette.accent,
) {
    Box(
        modifier
            .clip(Shape.round)
            .clickable(role = Role.Button, onClick = onClick)
            .heightIn(min = Space.touch)
            .widthIn(min = Space.touch)
            .then(spoken?.let { Modifier.semantics { contentDescription = it } } ?: Modifier)
            .padding(horizontal = Space.insideLink),
        contentAlignment = Alignment.Center,
    ) {
        Text(text, style = Type.link, color = color)
    }
}

@Composable
fun IconButton(
    icon: ImageVector,
    spoken: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    tint: Color = LifeTheme.palette.text,
) {
    Box(
        modifier
            .clip(Shape.round)
            .clickable(role = Role.Button, onClick = onClick)
            .size(Space.touch)
            .semantics { contentDescription = spoken },
        contentAlignment = Alignment.Center,
    ) {
        Picture(icon, tint)
    }
}

@Composable
fun Buttons(modifier: Modifier = Modifier, buttons: @Composable (each: Modifier) -> Unit) {
    if (isTextLarge()) {
        Column(modifier, verticalArrangement = Arrangement.spacedBy(Space.small)) { buttons(Modifier.fillMaxWidth()) }
    } else {
        Row(modifier, horizontalArrangement = Arrangement.spacedBy(Space.small)) { buttons(Modifier.weight(1f)) }
    }
}
