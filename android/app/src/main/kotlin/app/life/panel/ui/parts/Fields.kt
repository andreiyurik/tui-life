package app.life.panel.ui.parts

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import app.life.panel.ui.theme.LifeTheme
import app.life.panel.ui.theme.Shape
import app.life.panel.ui.theme.Space
import app.life.panel.ui.theme.Type

@Composable
fun LifeField(
    text: String,
    onChange: (String) -> Unit,
    label: String,
    modifier: Modifier = Modifier,
    placeholder: String = "",
    minHeight: Dp = 58.dp,
    isFocusedAtOnce: Boolean = true,
    onDone: (() -> Unit)? = null,
) {
    val palette = LifeTheme.palette
    val focus = remember { FocusRequester() }
    var isFocused by remember { mutableStateOf(false) }
    var kept by rememberSaveable(stateSaver = TextFieldValue.Saver) {
        mutableStateOf(TextFieldValue(text, TextRange(text.length)))
    }
    val shown = if (kept.text == text) kept else TextFieldValue(text, TextRange(text.length))
    LaunchedEffect(isFocusedAtOnce) { if (isFocusedAtOnce) focus.requestFocus() }
    BasicTextField(
        value = shown,
        onValueChange = {
            kept = it
            if (it.text != text) onChange(it.text)
        },
        modifier = modifier
            .fillMaxWidth()
            .focusRequester(focus)
            .onFocusChanged { isFocused = it.isFocused }
            .semantics { contentDescription = label },
        textStyle = Type.strong.copy(color = palette.bright),
        cursorBrush = SolidColor(palette.accent),
        keyboardOptions = KeyboardOptions(
            KeyboardCapitalization.Sentences,
            imeAction = if (onDone == null) ImeAction.Default else ImeAction.Done,
        ),
        keyboardActions = KeyboardActions(onDone = { onDone?.invoke() }),
        maxLines = 6,
        decorationBox = { field ->
            Box(
                Modifier
                    .background(palette.base, Shape.field)
                    .border(2.dp, if (isFocused) palette.accent else palette.faint, Shape.field)
                    .heightIn(min = minHeight)
                    .padding(Space.wide),
                contentAlignment = if (minHeight > 58.dp) Alignment.TopStart else Alignment.CenterStart,
            ) {
                if (text.isEmpty()) Text(placeholder, style = Type.strong, color = palette.muted)
                field()
            }
        },
    )
}

@Composable
fun Problem(text: String?, modifier: Modifier = Modifier) {
    if (text != null) Text(text, modifier, style = Type.note, color = LifeTheme.palette.warn)
}
