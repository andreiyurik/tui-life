package app.life.panel.ui.pages

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.life.core.LinkException
import app.life.core.isACode
import app.life.panel.data.Joining
import app.life.panel.scan.CodeCamera
import app.life.panel.ui.LifeActions
import app.life.panel.ui.mustAskAboutDevicesNearby
import app.life.panel.ui.parts.ButtonLook
import app.life.panel.ui.parts.Command
import app.life.panel.ui.parts.IconButton
import app.life.panel.ui.parts.Icons
import app.life.panel.ui.parts.LifeButton
import app.life.panel.ui.parts.LifeField
import app.life.panel.ui.parts.PageBody
import app.life.panel.ui.parts.PageHead
import app.life.panel.ui.parts.Problem
import app.life.panel.ui.parts.SHOW_A_CODE
import app.life.panel.ui.parts.Told
import app.life.panel.ui.parts.told
import app.life.panel.ui.rememberDevicesNearbyQuestion
import app.life.panel.ui.theme.LifeTheme
import app.life.panel.ui.theme.Shape
import app.life.panel.ui.theme.Space
import app.life.panel.ui.theme.Type

private const val FRAME_SHARE = 0.76f
private const val CORNERS = 4
private const val QUARTER = 90f

@Composable
private fun rememberJoin(actions: LifeActions): Pair<Joining, (String) -> Unit> {
    val laptops = actions.desk.laptops
    val partner by laptops.partner.collectAsStateWithLifecycle()
    var asked by rememberSaveable { mutableStateOf("") }
    val ask = rememberDevicesNearbyQuestion { laptops.join(asked) }
    LaunchedEffect(partner.joining) {
        if (partner.joining == Joining.Done) actions.route.toLaptop(isJustJoined = partner.trouble == null)
    }
    return partner.joining to { code ->
        asked = code
        ask()
    }
}

@Composable
private fun WhyDevicesNearby() {
    if (LocalContext.current.mustAskAboutDevicesNearby()) {
        Text(
            "Android asks about devices nearby: Life looks only for your laptop.",
            style = Type.note,
            color = LifeTheme.palette.text,
        )
    }
}

@Composable
private fun WhatIsLeft(actions: LifeActions) {
    val partner by actions.desk.laptops.partner.collectAsStateWithLifecycle()
    partner.laptop?.let {
        Text(
            "If the code is of another laptop, this phone will leave ${it.name}.",
            style = Type.note,
            color = LifeTheme.palette.warn,
        )
    }
}

@Composable
fun ColumnScope.ScanPage(actions: LifeActions) {
    val palette = LifeTheme.palette
    val (joining, join) = rememberJoin(actions)
    var lastRead by rememberSaveable { mutableStateOf<String?>(null) }
    var isRead by remember { mutableStateOf(false) }
    var tooOld by rememberSaveable { mutableStateOf<String?>(null) }
    var isAnotherCode by rememberSaveable { mutableStateOf(false) }
    val refusal = (joining as? Joining.Refused)?.why
    val isFound = isRead || joining == Joining.Trying

    fun read(text: String) {
        if (isFound || refusal != null || text == tooOld) return
        isAnotherCode = !isACode(text)
        if (isAnotherCode) return
        isRead = true
        lastRead = text
        join(text)
    }

    fun scanAgain() {
        tooOld = lastRead.takeIf { refusal is LinkException.OldCode }
        isRead = false
        isAnotherCode = false
        actions.desk.laptops.beginJoining()
    }

    val frame = when {
        refusal != null -> palette.bad
        isFound -> palette.good
        else -> palette.bright
    }
    Box(Modifier.weight(1f).fillMaxWidth().clipToBounds()) {
        if (!isFound && refusal == null) {
            CodeCamera(::read, { actions.back { actions.joinByTyping(isWithoutCamera = true) } }, Modifier.fillMaxSize())
        }
        Frame(frame)
        IconButton(Icons.Close, "Close", actions::back, Modifier.background(palette.base, Shape.round), palette.bright)
    }
    Column(
        Modifier
            .fillMaxWidth()
            .background(palette.raised, Shape.sheet)
            .verticalScroll(rememberScrollState())
            .padding(Space.side),
        verticalArrangement = Arrangement.spacedBy(Space.close),
    ) {
        when {
            refusal != null -> {
                Say(refusal.told(null))
                val again = if (refusal is LinkException.OldCode) "Scan the new code" else "Try again"
                LifeButton(again, ::scanAgain, Modifier.fillMaxWidth())
            }
            isFound -> {
                Say(Told("Found it", "Joining the laptop"))
                WhyDevicesNearby()
            }
            isAnotherCode -> Say(LinkException.NotACode().told(null))
            else -> {
                Say(Told("Point at the laptop", "The code is on its screen"))
                WhatIsLeft(actions)
            }
        }
        if (!isFound || refusal != null) {
            LifeButton("Type the code", { actions.joinByTyping() }, Modifier.fillMaxWidth(), ButtonLook.Line)
        }
    }
}

@Composable
private fun Say(told: Told) = Column(
    Modifier.semantics { liveRegion = LiveRegionMode.Polite },
    verticalArrangement = Arrangement.spacedBy(Space.small),
) {
    Text(told.title, Modifier.semantics { heading() }, style = Type.title, color = LifeTheme.palette.bright)
    Text(told.next, style = Type.body, color = LifeTheme.palette.text)
    told.command?.let { Command(it) }
}

@Composable
private fun Frame(color: Color) = Canvas(Modifier.fillMaxSize()) {
    val side = size.minDimension * FRAME_SHARE
    val corner = Offset((size.width - side) / 2, (size.height - side) / 2)
    val (long, round) = 38.dp.toPx() to 10.dp.toPx()
    val path = Path().apply {
        moveTo(corner.x + long, corner.y)
        lineTo(corner.x + round, corner.y)
        quadraticTo(corner.x, corner.y, corner.x, corner.y + round)
        lineTo(corner.x, corner.y + long)
    }
    repeat(CORNERS) { turn ->
        rotate(turn * QUARTER) { drawPath(path, color, style = Stroke(5.dp.toPx(), cap = StrokeCap.Round)) }
    }
}

@Composable
fun ColumnScope.TypeCodePage(isWithoutCamera: Boolean, actions: LifeActions) {
    val palette = LifeTheme.palette
    val (joining, join) = rememberJoin(actions)
    var typed by rememberSaveable { mutableStateOf("") }
    val isWhole = remember(typed) { isACode(typed) }
    val isTrying = joining == Joining.Trying
    val refusal = (joining as? Joining.Refused)?.why
    PageHead("Type the code", actions::back)
    PageBody(Modifier.imePadding()) {
        Column(
            Modifier.fillMaxWidth().padding(horizontal = Space.side),
            verticalArrangement = Arrangement.spacedBy(Space.gap),
        ) {
            if (isWithoutCamera) {
                Text(
                    "Life has no camera. You can allow it in the phone's settings, or paste the code here.",
                    style = Type.body,
                    color = palette.warn,
                )
            }
            Text("On the laptop, type this. The long code is under the picture:", style = Type.body, color = palette.text)
            Command(SHOW_A_CODE)
            LifeField(
                typed,
                {
                    typed = it
                    actions.desk.laptops.beginJoining()
                },
                "The code",
                placeholder = "LIFE:",
                isExact = true,
                onDone = { if (isWhole && !isTrying) join(typed) },
            )
            when {
                refusal != null -> Say(refusal.told(null))
                typed.isNotBlank() && !isWhole -> Problem("This is not the whole code yet")
            }
            LifeButton(
                if (isTrying) "Joining the laptop" else "Join",
                { join(typed) },
                Modifier.fillMaxWidth(),
                isEnabled = isWhole && !isTrying,
            )
            if (isWhole) WhyDevicesNearby()
            WhatIsLeft(actions)
        }
    }
}
