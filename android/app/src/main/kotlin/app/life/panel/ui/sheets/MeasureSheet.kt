package app.life.panel.ui.sheets

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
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
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import app.life.core.MeasureField
import app.life.core.Measured
import app.life.panel.ui.LifeActions
import app.life.panel.ui.Stop
import app.life.panel.ui.draw.Ruler
import app.life.panel.ui.parts.Icons
import app.life.panel.ui.parts.LifeButton
import app.life.panel.ui.parts.LinkButton
import app.life.panel.ui.parts.Problem
import app.life.panel.ui.parts.SheetTitle
import app.life.panel.ui.theme.LifeTheme
import app.life.panel.ui.theme.Shape
import app.life.panel.ui.theme.Space
import app.life.panel.ui.theme.TextNoLargerThan
import app.life.panel.ui.theme.Type
import kotlin.math.roundToInt

private const val TICKS_IN_ONE = 10
private const val LARGEST_FIGURE = 1.2f

private fun ticksOf(typed: String): Int? =
    typed.trim().replace(',', '.').toDoubleOrNull()?.let { (it * TICKS_IN_ONE).roundToInt() }

private fun told(ticks: Int): String = "${ticks / TICKS_IN_ONE}.${ticks % TICKS_IN_ONE}"

@Composable
fun MeasureSheet(field: MeasureField, actions: LifeActions) {
    val palette = LifeTheme.palette
    val range = (field.least * TICKS_IN_ONE).roundToInt()..(field.most * TICKS_IN_ONE).roundToInt()
    var typed by rememberSaveable(field.name) {
        mutableStateOf(field.lastValue?.let { told((it * TICKS_IN_ONE).roundToInt()) }.orEmpty())
    }
    var problem by remember { mutableStateOf<String?>(null) }
    var isSaving by remember { mutableStateOf(false) }
    val ticks = ticksOf(typed)?.takeIf(range::contains)
    fun save() {
        if (isSaving || ticks == null) return
        isSaving = true
        val refuse = { reason: String ->
            problem = reason
            isSaving = false
        }
        actions.desk.act(actions.route::close, refuse) { life, today ->
            life.measure(listOf(Measured(field.name, typed)), today)
        }
    }
    fun turnTo(next: Int) {
        typed = told(next.coerceIn(range))
    }

    SheetTitle(field.title)
    Row(verticalAlignment = Alignment.CenterVertically) {
        Nudge("-0.1", "Less", ticks) { turnTo(it - 1) }
        Figure(typed, field, Modifier.weight(1f), onType = { typed = it }, onDone = ::save)
        Nudge("+0.1", "More", ticks) { turnTo(it + 1) }
    }
    if (ticks != null) {
        Box(Modifier.background(palette.base, Shape.box).padding(vertical = Space.gap)) {
            Ruler(ticks, range, field.title, ::turnTo)
        }
    }
    Problem(problem)
    LifeButton("Save", ::save, Modifier.fillMaxWidth(), icon = Icons.Check, isEnabled = ticks != null && !isSaving)
    if (actions.route.stop != Stop.Health) {
        Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
            LinkButton("All of Health", { actions.route.go(Stop.Health) })
        }
    }
}

@Composable
private fun Nudge(shown: String, spoken: String, ticks: Int?, onNudge: (Int) -> Unit) {
    val palette = LifeTheme.palette
    Box(
        Modifier
            .clip(Shape.round)
            .background(if (ticks == null) palette.line else palette.selection)
            .clickable(enabled = ticks != null, role = Role.Button) { ticks?.let(onNudge) }
            .size(width = 76.dp, height = 60.dp)
            .semantics { contentDescription = spoken },
        contentAlignment = Alignment.Center,
    ) {
        TextNoLargerThan(LARGEST_FIGURE) {
            Text(shown, style = Type.sum, color = if (ticks == null) palette.muted else palette.bright)
        }
    }
}

@Composable
private fun Figure(
    typed: String,
    field: MeasureField,
    modifier: Modifier,
    onType: (String) -> Unit,
    onDone: () -> Unit,
) = TextNoLargerThan(LARGEST_FIGURE) {
    val palette = LifeTheme.palette
    val focus = remember { FocusRequester() }
    LaunchedEffect(field.name) { if (field.lastValue == null) focus.requestFocus() }
    Row(
        modifier.clickable(onClickLabel = "Type a number") { focus.requestFocus() }.padding(horizontal = Space.tiny),
        horizontalArrangement = Arrangement.spacedBy(Space.small, Alignment.CenterHorizontally),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        BasicTextField(
            typed,
            onType,
            Modifier
                .width(IntrinsicSize.Min)
                .widthIn(min = 48.dp)
                .focusRequester(focus)
                .semantics { contentDescription = "${field.title}, ${field.unit}" },
            textStyle = Type.figure.copy(color = palette.bright, textAlign = TextAlign.Center),
            singleLine = true,
            cursorBrush = SolidColor(palette.accent),
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Decimal, imeAction = ImeAction.Done),
            keyboardActions = KeyboardActions(onDone = { onDone() }),
        )
        Text(field.unit, style = Type.body, color = palette.muted)
    }
}
