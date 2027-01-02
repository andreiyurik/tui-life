package app.life.panel.ui.sheets

import androidx.compose.runtime.Composable
import app.life.core.Panel
import app.life.panel.data.Shown
import app.life.panel.ui.LifeActions
import app.life.panel.ui.Sheet
import app.life.panel.ui.parts.BottomSheet
import app.life.panel.ui.parts.SheetBody

@Composable
fun OpenSheet(sheet: Sheet, panel: Panel, shown: Shown, actions: LifeActions) {
    BottomSheet(actions.route::close) {
        when (sheet) {
            is Sheet.Write -> {
                val goal = sheet.goal?.let { wanted -> panel.goals.big.find { it.reference == wanted } }
                if (goal == null) WriteSheet(sheet, panel.today, actions) else SheetBody { NextStep(goal, actions) }
            }
            is Sheet.Speak -> SpeakSheet(sheet, panel.today, actions)
            else -> SheetBody { Other(sheet, panel, shown, actions) }
        }
    }
}

@Composable
private fun Other(sheet: Sheet, panel: Panel, shown: Shown, actions: LifeActions) {
    when (sheet) {
        is Sheet.Write, is Sheet.Speak -> Unit
        is Sheet.Measure -> panel.health.fields.find { it.name == sheet.name }?.let { MeasureSheet(it, actions) }
        is Sheet.Entry -> EntrySheet(sheet.reference, panel, actions)
        is Sheet.Move -> MoveSheet(sheet.reference, panel, actions)
        is Sheet.Item ->
            panel.library.items.find { it.reference == sheet.reference }?.let { ItemSheet(it, actions) }
        Sheet.Choose -> ChooseSheet(panel.home, shown.now?.question.orEmpty(), actions)
        Sheet.Menu -> MenuSheet(shown, actions)
        Sheet.ForgetLaptop -> ForgetLaptopSheet(actions)
        Sheet.Place -> PlaceSheet(shown.now?.place, actions)
    }
}
