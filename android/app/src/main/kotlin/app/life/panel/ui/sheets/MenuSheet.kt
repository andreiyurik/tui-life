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
import androidx.compose.ui.unit.dp
import app.life.core.PlaceFound
import app.life.core.PlaceLine
import app.life.panel.data.ReminderChoice
import app.life.panel.data.Shown
import app.life.panel.ui.LifeActions
import app.life.panel.ui.Sheet
import app.life.panel.ui.Stop
import app.life.panel.ui.parts.Icons
import app.life.panel.ui.parts.LifeField
import app.life.panel.ui.parts.Picture
import app.life.panel.ui.parts.Rule
import app.life.panel.ui.parts.SheetTitle
import app.life.panel.ui.theme.LifeTheme
import app.life.panel.ui.theme.Space
import app.life.panel.ui.theme.Type

@Composable
fun MenuSheet(shown: Shown, actions: LifeActions) {
    val palette = LifeTheme.palette
    val (desk, route) = actions.desk to actions.route
    val context = LocalContext.current
    val version = remember { context.packageManager.getPackageInfo(context.packageName, 0).versionName.orEmpty() }
    val isReminded = shown.reminder == ReminderChoice.On
    Column {
        MenuRow(Icons.Days, "Days") { route.go(Stop.Days) }
        MenuRow(Icons.Money, "Money") { route.go(Stop.Money) }
        MenuRow(Icons.Body, "Health") { route.go(Stop.Health) }
        MenuRow(Icons.Books, "Books and films") { route.go(Stop.Library) }
        MenuRow(Icons.Note, "The week") { route.go(Stop.Review) }
        Rule(Modifier.padding(vertical = Space.tiny))
        shown.now?.place?.let { place ->
            MenuRow(Icons.Sun, "Sun times for ${place.name}") { route.open(Sheet.Place) }
        }
        MenuRowFrame(
            Icons.Bell,
            "Remind me at 9:00",
            Modifier.toggleable(isReminded, role = Role.Switch, onValueChange = actions.remind),
        ) { Switch(checked = isReminded, onCheckedChange = null) }
        MenuRow(Icons.Undo, "Undo") {
            route.close()
            desk.undo()
        }
        MenuRow(Icons.Samples, if (shown.showsSamples) "Leave sample data" else "Look around with sample data") {
            route.toToday()
            desk.showSamples(!shown.showsSamples)
        }
    }
    val unreadable = shown.panel?.unreadableLines ?: 0
    if (unreadable > 0) {
        val lines = if (unreadable == 1) "1 line" else "$unreadable lines"
        Text("$lines of the data could not be read", style = Type.note, color = palette.warn)
    }
    Text("Life $version. Your data stays on this phone.", style = Type.note, color = palette.muted)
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
        modifier.fillMaxWidth().heightIn(min = 54.dp),
        horizontalArrangement = Arrangement.spacedBy(18.dp),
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
    val choose = { name: String ->
        actions.desk.act(actions.route::close) { life, _ -> life.choosePlace(name) }
    }
    SheetTitle(
        "Where are you?",
        place?.let { if (it.isAGuess) "Sun times are for ${it.name}, guessed from the time zone" else "Now: ${it.name}" },
    )
    LifeField(typed, { typed = it }, "City", placeholder = "London", onDone = { choose(typed) })
    Column {
        found.forEachIndexed { index, city ->
            if (index > 0) Rule()
            Row(
                Modifier
                    .fillMaxWidth()
                    .clickable(role = Role.Button) { choose(city.name) }
                    .heightIn(min = 52.dp),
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
