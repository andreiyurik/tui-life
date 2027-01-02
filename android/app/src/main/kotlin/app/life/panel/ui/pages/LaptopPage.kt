package app.life.panel.ui.pages

import android.Manifest
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.wrapContentHeight
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.life.core.DataHealth
import app.life.core.Laptop
import app.life.core.LinkException
import app.life.panel.data.Partner
import app.life.panel.ui.LifeActions
import app.life.panel.ui.Sheet
import app.life.panel.ui.draw.Tie
import app.life.panel.ui.draw.TwoScreens
import app.life.panel.ui.mayUse
import app.life.panel.ui.mustAskAboutDevicesNearby
import app.life.panel.ui.parts.ButtonLook
import app.life.panel.ui.parts.Command
import app.life.panel.ui.parts.Icons
import app.life.panel.ui.parts.LifeButton
import app.life.panel.ui.parts.LinesOf
import app.life.panel.ui.parts.LinkButton
import app.life.panel.ui.parts.OPEN_LIFE
import app.life.panel.ui.parts.PageBody
import app.life.panel.ui.parts.PageHead
import app.life.panel.ui.parts.SHOW_A_CODE
import app.life.panel.ui.parts.STAY_IN_SYNC
import app.life.panel.ui.parts.SectionHead
import app.life.panel.ui.parts.changesWait
import app.life.panel.ui.parts.counted
import app.life.panel.ui.parts.told
import app.life.panel.ui.rememberCameraQuestion
import app.life.panel.ui.theme.LifeTheme
import app.life.panel.ui.theme.Space
import app.life.panel.ui.theme.Type

private const val MOST_SHOWN = 5

@Composable
fun ColumnScope.LaptopPage(health: DataHealth, actions: LifeActions) {
    val partner by actions.desk.laptops.partner.collectAsStateWithLifecycle()
    val laptop = partner.laptop
    PageHead("Laptop", actions::back)
    PageBody {
        if (laptop == null) NotJoined(partner.trouble, actions) else Together(laptop, partner, health, actions)
    }
}

@Composable
private fun Texts(content: @Composable ColumnScope.() -> Unit) = Column(
    Modifier.fillMaxWidth().padding(horizontal = Space.side),
    verticalArrangement = Arrangement.spacedBy(Space.small),
    content = content,
)

@Composable
private fun Title(text: String) = Text(
    text,
    Modifier.semantics {
        heading()
        liveRegion = LiveRegionMode.Polite
    },
    style = Type.large,
    color = LifeTheme.palette.bright,
)

@Composable
private fun Words(text: String) = Text(text, style = Type.body, color = LifeTheme.palette.text)

@Composable
private fun ScanButton(actions: LifeActions) {
    val scan = rememberCameraQuestion { isAllowed ->
        if (isAllowed) actions.joinByCamera() else actions.joinByTyping(isWithoutCamera = true)
    }
    LifeButton("Scan the code", scan, Modifier.fillMaxWidth().padding(top = Space.small), icon = Icons.Scan)
    val context = LocalContext.current
    val reasons = listOfNotNull(
        "The camera only reads the code, no picture is kept.".takeUnless { context.mayUse(Manifest.permission.CAMERA) },
        "Android also asks about devices nearby: that is how Life finds your laptop at home."
            .takeIf { context.mustAskAboutDevicesNearby() },
    )
    if (reasons.isNotEmpty()) {
        Text(reasons.joinToString(" "), style = Type.note, color = LifeTheme.palette.muted)
    }
    LinkButton("Type the code", { actions.joinByTyping() }, Modifier.fillMaxWidth())
}

@Composable
private fun NotJoined(trouble: LinkException?, actions: LifeActions) {
    TwoScreens(Tie.NotYet)
    Texts {
        Title("Have the same data on both")
        if (trouble is LinkException.Broken) Words(trouble.told(null).next)
        Words("On the laptop, type this:")
        Command(SHOW_A_CODE)
        ScanButton(actions)
    }
}

@Composable
private fun Together(laptop: Laptop, partner: Partner, health: DataHealth, actions: LifeActions) {
    val trouble = partner.trouble
    TwoScreens(if (partner.isInSync) Tie.Joined else if (trouble == null) Tie.NotYet else Tie.Away)
    when (trouble) {
        null -> if (partner.isInSync) InSync(laptop, health) else OnTheWay(laptop, partner)
        is LinkException.NotReachable -> Texts {
            Title(trouble.told(laptop.name).title)
            Words(
                if (partner.hasWaiting) "What you add waits here and goes over by itself."
                else "You can go on. All goes over by itself later.",
            )
        }
        else -> Troubled(laptop, trouble)
    }
    if (partner.hasWaiting) {
        SectionHead(changesWait(partner.waiting.size))
        LinesOf(partner.waiting.takeLast(MOST_SHOWN)) { change ->
            Text(
                change,
                Modifier.fillMaxWidth().heightIn(min = Space.touch).wrapContentHeight(Alignment.CenterVertically),
                style = Type.strong,
                color = LifeTheme.palette.bright,
            )
        }
    }
    Texts {
        if (trouble is LinkException.Forgotten) ScanButton(actions) else LookForIt(partner, actions)
        if (trouble is LinkException.NotReachable) {
            trouble.told(laptop.name).run {
                Words(next)
                command?.let { Command(it) }
            }
        }
        LinkButton(
            "Forget this laptop",
            { actions.route.open(Sheet.ForgetLaptop) },
            Modifier.fillMaxWidth(),
            color = LifeTheme.palette.bad,
        )
    }
}

@Composable
private fun InSync(laptop: Laptop, health: DataHealth) = Texts {
    Title("In sync")
    Words("with ${laptop.name}" + laptop.seen?.let { ", $it" }.orEmpty())
    val unreadThere = counted(laptop.linesItCannotRead, "change", "changes")?.let {
        "$it will show on ${laptop.name} after you update Life there. Nothing is lost."
    }
    (listOfNotNull(unreadThere) + health.told).forEach {
        Text(it, style = Type.note, color = LifeTheme.palette.warn)
    }
}

@Composable
private fun OnTheWay(laptop: Laptop, partner: Partner) = Texts {
    Title(if (partner.hasWaiting) "Not on ${laptop.name} yet" else "Looking for ${laptop.name}")
    Words(laptop.seen?.let { "Last in sync $it" } ?: "Not in sync yet")
}

@Composable
private fun Troubled(laptop: Laptop, trouble: LinkException) = Texts {
    val told = trouble.told(laptop.name)
    Title(told.title)
    Words(told.next)
    told.command?.let { Command(it) }
}

@Composable
private fun LookForIt(partner: Partner, actions: LifeActions) = LifeButton(
    when {
        partner.isLookedFor -> "Looking for it"
        partner.isInSync -> "Sync now"
        else -> "Try now"
    },
    actions.desk.laptops::lookForIt,
    Modifier.fillMaxWidth().padding(top = Space.gap),
    ButtonLook.Soft,
    isEnabled = !partner.isLookedFor,
)

@Composable
fun ColumnScope.JoinedPage(actions: LifeActions) {
    val partner by actions.desk.laptops.partner.collectAsStateWithLifecycle()
    PageHead("Laptop", actions::back)
    PageBody {
        TwoScreens(Tie.Joined)
        Texts {
            Title("Joined")
            Words("The phone and ${partner.laptop?.name ?: "the laptop"} now have the same data.")
            LifeButton(
                "Open today",
                { actions.back(actions.route::toToday) },
                Modifier.fillMaxWidth().padding(vertical = Space.small),
            )
            Words("To stay in sync, keep this running on the laptop:")
            Command(STAY_IN_SYNC)
            Words("For its assistant to answer what you ask here, keep Life open there too:")
            Command(OPEN_LIFE)
        }
    }
}
