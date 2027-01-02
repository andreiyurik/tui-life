package app.life.panel.ui.sheets

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.selection.toggleable
import androidx.compose.material3.Switch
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
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.life.core.LinkException
import app.life.core.PlaceFound
import app.life.core.PlaceLine
import app.life.panel.data.Conversation
import app.life.panel.data.Partner
import app.life.panel.data.ReminderChoice
import app.life.panel.data.Settings
import app.life.panel.data.Shown
import app.life.panel.ui.LifeActions
import app.life.panel.ui.Sheet
import app.life.panel.ui.Stop
import app.life.panel.ui.parts.Icons
import app.life.panel.ui.parts.LifeField
import app.life.panel.ui.parts.Picture
import app.life.panel.ui.parts.Rule
import app.life.panel.ui.parts.SheetTitle
import app.life.panel.ui.parts.changesWait
import app.life.panel.ui.parts.needsThePerson
import app.life.panel.ui.parts.told
import app.life.panel.ui.theme.LifeTheme
import app.life.panel.ui.theme.Space
import app.life.panel.ui.theme.Type

@Composable
fun MenuSheet(shown: Shown, actions: LifeActions) {
    val palette = LifeTheme.palette
    val (desk, route) = actions.desk to actions.route
    val context = LocalContext.current
    val version = remember { context.packageManager.getPackageInfo(context.packageName, 0).versionName.orEmpty() }
    val partner by desk.laptops.partner.collectAsStateWithLifecycle()
    val conversation by desk.asked.conversation.collectAsStateWithLifecycle()
    val isReminded = shown.reminder == ReminderChoice.On
    Column {
        MenuRow(Icons.Days, "Days") { route.go(Stop.Days) }
        MenuRow(Icons.Money, "Money") { route.go(Stop.Money) }
        MenuRow(Icons.Body, "Health") { route.go(Stop.Health) }
        MenuRow(Icons.Books, "Books and films") { route.go(Stop.Library) }
        MenuRow(Icons.Note, "The week") { route.go(Stop.Review) }
        if (!shown.showsSamples) {
            MenuRowFrame(
                Icons.Mic,
                "Asked",
                Modifier.clickable(role = Role.Button) { route.go(Stop.Asked) },
            ) { conversation.inAWord?.let { Text(it, style = Type.note, color = palette.muted) } }
        }
        Rule(Modifier.padding(vertical = Space.tiny))
        shown.now?.place?.let { place ->
            MenuRow(Icons.Sun, "Sun times for ${place.name}") { route.open(Sheet.Place) }
        }
        MenuRowFrame(
            Icons.Bell,
            "Remind me at 9:00",
            Modifier.toggleable(isReminded, role = Role.Switch, onValueChange = actions.remind),
        ) { Switch(checked = isReminded, onCheckedChange = null) }
        if (remember { desk.settings.allowsASpeechService }) SpeechServiceRow(desk.settings)
        if (!shown.showsSamples) {
            MenuRowFrame(
                Icons.Laptop,
                "Laptop",
                Modifier.clickable(role = Role.Button) { route.go(Stop.Laptop) },
            ) {
                val color = if (partner.trouble == null) palette.muted else palette.warn
                Text(partner.inAWord, style = Type.note, color = color)
            }
        }
        MenuRow(Icons.Undo, "Undo") {
            route.close()
            desk.undo()
        }
        MenuRow(Icons.Samples, if (shown.showsSamples) "Leave sample data" else "Look around with sample data") {
            route.close()
            desk.showSamples(!shown.showsSamples)
        }
    }
    shown.panel?.healthOfData?.told?.forEach { Text(it, style = Type.note, color = palette.warn) }
    val places = partner.laptop?.takeIf { !shown.showsSamples }?.let { "is on this phone and on ${it.name}" }
    Text("Life $version. Your data ${places ?: "stays on this phone"}.", style = Type.note, color = palette.muted)
}

private val Conversation.inAWord: String?
    get() = when {
        lines.any { it.state.needsThePerson } -> "needs you"
        lines.any { it.mayTakeBack } -> "waiting"
        else -> null
    }

private val Partner.inAWord: String
    get() = when {
        laptop == null -> "join"
        isInSync -> "in sync"
        trouble == null && hasWaiting -> changesWait(waiting.size)
        trouble == null -> "looking for it"
        trouble is LinkException.NotReachable -> "not reachable"
        else -> "needs you"
    }

@Composable
private fun SpeechServiceRow(settings: Settings) {
    var isAllowed by remember { mutableStateOf(settings.allowsASpeechService) }
    val allow = { yes: Boolean ->
        settings.allowsASpeechService = yes
        isAllowed = yes
    }
    MenuRowFrame(
        Icons.Mic,
        "Speech service may hear me",
        Modifier.toggleable(isAllowed, role = Role.Switch, onValueChange = allow),
    ) { Switch(checked = isAllowed, onCheckedChange = null) }
}

@Composable
private fun MenuRow(icon: ImageVector, title: String, onOpen: () -> Unit) =
    MenuRowFrame(icon, title, Modifier.clickable(role = Role.Button, onClick = onOpen))

@Composable
private fun MenuRowFrame(
    icon: ImageVector,
    title: String,
    modifier: Modifier,
    trailing: @Composable RowScope.() -> Unit = {},
) {
    val palette = LifeTheme.palette
    Row(
        modifier.fillMaxWidth().heightIn(min = Space.shortRow),
        horizontalArrangement = Arrangement.spacedBy(Space.card),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Picture(icon, palette.accent)
        Text(title, Modifier.weight(1f), style = Type.strong, color = palette.bright)
        trailing()
    }
}

@Composable
fun PlaceSheet(place: PlaceLine?, actions: LifeActions) {
    val palette = LifeTheme.palette
    var typed by rememberSaveable { mutableStateOf("") }
    var found by remember { mutableStateOf(emptyList<PlaceFound>()) }
    LaunchedEffect(typed) {
        found = if (typed.isBlank()) emptyList() else actions.desk.ask { life, _ -> life.findPlaces(typed) }
    }
    SheetTitle(
        "Where are you?",
        place?.let { if (it.isAGuess) "Sun times are for ${it.name}, guessed from the time zone" else "Now: ${it.name}" },
    )
    LifeField(typed, { typed = it }, "City", placeholder = "London", onDone = { actions.choosePlace(typed) })
    Column {
        found.forEachIndexed { index, city ->
            if (index > 0) Rule()
            Row(
                Modifier
                    .fillMaxWidth()
                    .clickable(role = Role.Button) { actions.choosePlace(city.name) }
                    .heightIn(min = Space.shortRow),
                horizontalArrangement = Arrangement.spacedBy(Space.small),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(city.name, Modifier.weight(1f), style = Type.strong, color = palette.bright)
                Text(city.aside, style = Type.note, color = palette.muted)
            }
        }
    }
    if (typed.isNotBlank() && found.isEmpty()) {
        Text("Try the largest city near you", style = Type.note, color = palette.muted)
    }
}
