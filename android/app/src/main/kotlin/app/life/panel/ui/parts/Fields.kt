package app.life.panel.ui.parts

import android.content.res.Configuration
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
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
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

private val Enters = setOf(Key.Enter, Key.NumPadEnter)

private fun Modifier.onEnter(onDone: (() -> Unit)?) = if (onDone == null) this else onPreviewKeyEvent { event ->
    val isEnter = event.key in Enters
    if (isEnter && event.type == KeyEventType.KeyDown && event.nativeKeyEvent.repeatCount == 0) onDone()
    isEnter
}

private fun TextFieldValue.inOneLine() = if ('\n' in text) copy(text = text.replace('\n', ' ')) else this

@Composable
fun LifeField(
    text: String,
    onChange: (String) -> Unit,
    label: String,
    modifier: Modifier = Modifier,
    placeholder: String = "",
    minHeight: Dp = 58.dp,
    focusKey: Any? = Unit,
    opensKeyboard: Boolean = true,
    isExact: Boolean = false,
    onDone: (() -> Unit)? = null,
) {
    val palette = LifeTheme.palette
    val focus = remember { FocusRequester() }
    var isFocused by remember { mutableStateOf(false) }
    var kept by rememberSaveable(stateSaver = TextFieldValue.Saver) {
        mutableStateOf(TextFieldValue(text, TextRange(text.length)))
    }
    val shown = if (kept.text == text) kept else TextFieldValue(text, TextRange(text.length))
    val keyboard = LocalSoftwareKeyboardController.current
    val hasKeys = LocalConfiguration.current.keyboard != Configuration.KEYBOARD_NOKEYS
    LaunchedEffect(focusKey) {
        if (focusKey == null || !(opensKeyboard || hasKeys)) return@LaunchedEffect
        focus.requestFocus()
        if (!opensKeyboard) {
            withFrameNanos {}
            keyboard?.hide()
        }
    }
    BasicTextField(
        value = shown,
        onValueChange = {
            kept = if (onDone == null) it else it.inOneLine()
            if (kept.text != text) onChange(kept.text)
        },
        modifier = modifier
            .fillMaxWidth()
            .onEnter(onDone)
            .focusRequester(focus)
            .onFocusChanged { isFocused = it.isFocused }
            .semantics { contentDescription = label },
        textStyle = (if (isExact) Type.amount else Type.strong).copy(color = palette.bright),
        cursorBrush = SolidColor(palette.accent),
        keyboardOptions = KeyboardOptions(
            if (isExact) KeyboardCapitalization.None else KeyboardCapitalization.Sentences,
            autoCorrectEnabled = !isExact,
            imeAction = if (onDone == null) ImeAction.Default else ImeAction.Done,
        ),
        keyboardActions = KeyboardActions(onDone = { onDone?.invoke() }),
        maxLines = 6,
        decorationBox = { field ->
            Box(
                Modifier
                    .background(palette.base, Shape.field)
                    .border(Space.border, if (isFocused) palette.accent else palette.faint, Shape.field)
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
