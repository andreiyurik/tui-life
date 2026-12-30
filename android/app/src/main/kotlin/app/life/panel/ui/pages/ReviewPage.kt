package app.life.panel.ui.pages

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import app.life.core.ReviewPage
import app.life.panel.ui.LifeActions
import app.life.panel.ui.parts.Icons
import app.life.panel.ui.parts.LifeButton
import app.life.panel.ui.parts.LifeField
import app.life.panel.ui.parts.PageBody
import app.life.panel.ui.parts.PageHead
import app.life.panel.ui.parts.Problem
import app.life.panel.ui.parts.dayAndMonth
import app.life.panel.ui.theme.LifeTheme
import app.life.panel.ui.theme.Space
import app.life.panel.ui.theme.Type
import java.time.LocalDate

@Composable
fun ColumnScope.ReviewPage(review: ReviewPage, today: LocalDate, actions: LifeActions) {
    var wentWell by rememberSaveable { mutableStateOf(review.wentWell) }
    var change by rememberSaveable { mutableStateOf(review.change) }
    var focus by rememberSaveable { mutableStateOf(review.focus) }
    var problem by remember { mutableStateOf<String?>(null) }
    val route = actions.route
    PageHead(
        "The week",
        route::back,
        under = "${review.week.dayAndMonth(today)} to ${review.lastDay.dayAndMonth(today)}",
    )
    PageBody {
        Column(
            Modifier.padding(horizontal = Space.side, vertical = Space.small),
            verticalArrangement = Arrangement.spacedBy(18.dp),
        ) {
            Question("What went well?", wentWell) { wentWell = it }
            Question("What will you change?", change) { change = it }
            Question("What matters next week?", focus) { focus = it }
        }
    }
    Problem(problem, Modifier.padding(horizontal = Space.side))
    LifeButton(
        "Save",
        {
            actions.desk.act(route::back, { problem = it }) { life, _ ->
                life.writeReview(review.week, wentWell, change, focus)
            }
        },
        Modifier.fillMaxWidth().padding(horizontal = Space.side, vertical = Space.small),
        icon = Icons.Check,
    )
}

@Composable
private fun Question(question: String, answer: String, onType: (String) -> Unit) {
    Column(verticalArrangement = Arrangement.spacedBy(Space.small)) {
        Text(question, style = Type.head, color = LifeTheme.palette.bright)
        LifeField(answer, onType, question, minHeight = 84.dp, focusKey = null)
    }
}
