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
import java.io.Serializable
import java.time.LocalDate

data class Answers(
    val week: LocalDate,
    val lastDay: LocalDate,
    val wentWell: String,
    val change: String,
    val focus: String,
) : Serializable

@Composable
fun ColumnScope.ReviewPage(review: ReviewPage, today: LocalDate, actions: LifeActions) {
    var typed by actions.unsavedAnswers
    val openedIn = rememberSaveable { review.week }
    var problem by remember { mutableStateOf<String?>(null) }
    val answers = typed?.takeUnless { it.week < openedIn }
        ?: Answers(review.week, review.lastDay, review.wentWell, review.change, review.focus)
    PageHead(
        "The week",
        actions::back,
        under = "${answers.week.dayAndMonth(today)} to ${answers.lastDay.dayAndMonth(today)}",
    )
    PageBody {
        Column(
            Modifier.padding(horizontal = Space.side, vertical = Space.small),
            verticalArrangement = Arrangement.spacedBy(Space.card),
        ) {
            Question("What went well?", answers.wentWell) { typed = answers.copy(wentWell = it) }
            Question("What will you change?", answers.change) { typed = answers.copy(change = it) }
            Question("What matters next week?", answers.focus) { typed = answers.copy(focus = it) }
        }
    }
    Problem(problem, Modifier.padding(horizontal = Space.side))
    LifeButton(
        "Save",
        { actions.review(answers) { problem = it } },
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
