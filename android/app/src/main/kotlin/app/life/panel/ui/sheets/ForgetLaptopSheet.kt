package app.life.panel.ui.sheets

import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.life.panel.ui.LifeActions
import app.life.panel.ui.parts.Command
import app.life.panel.ui.parts.LifeButton
import app.life.panel.ui.parts.LinkButton
import app.life.panel.ui.parts.SheetTitle
import app.life.panel.ui.parts.forgetOnTheLaptop
import app.life.panel.ui.theme.LifeTheme
import app.life.panel.ui.theme.Type

@Composable
fun ForgetLaptopSheet(actions: LifeActions) {
    val palette = LifeTheme.palette
    val partner by actions.desk.laptops.partner.collectAsStateWithLifecycle()
    SheetTitle("Forget ${partner.laptop?.name ?: "the laptop"}?")
    Text("They stop sharing. All data stays on both.", style = Type.body, color = palette.text)
    partner.laptop?.let {
        Text("Then type this on ${it.name}, so it forgets this phone too:", style = Type.body, color = palette.text)
        Command(forgetOnTheLaptop(it.nameOfThisPhone))
    }
    LifeButton("Keep it", actions.route::close, Modifier.fillMaxWidth())
    LinkButton("Forget it", actions::forgetLaptop, Modifier.fillMaxWidth(), color = palette.bad)
}
