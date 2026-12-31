package app.life.panel.ui.pages

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.min
import androidx.lifecycle.compose.LifecycleStartEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import app.life.core.BigGoalLine
import app.life.core.Birth
import app.life.core.BirthQuestion
import app.life.core.DayOffer
import app.life.panel.ui.LifeActions
import app.life.panel.ui.Stop
import app.life.panel.ui.draw.BirthScene
import app.life.panel.ui.draw.BornScene
import app.life.panel.ui.draw.Pictures
import app.life.panel.ui.draw.SignMark
import app.life.panel.ui.parts.AroundTheMountain
import app.life.panel.ui.parts.IconButton
import app.life.panel.ui.parts.Icons
import app.life.panel.ui.parts.LifeButton
import app.life.panel.ui.parts.LifeField
import app.life.panel.ui.parts.LinkButton
import app.life.panel.ui.parts.PageHead
import app.life.panel.ui.parts.Problem
import app.life.panel.ui.theme.LifeTheme
import app.life.panel.ui.theme.Shape
import app.life.panel.ui.theme.Space
import app.life.panel.ui.theme.Type
import kotlin.math.max

const val SCENE_OF_A_NEW_GOAL = "scene"
private const val SIGNS_IN_A_ROW = 5
private val LeastScene = 72.dp
private val LeastSceneWithWords = 160.dp
private val MostScene = 400.dp

private fun BirthQuestion.asked(): String = when (this) {
    BirthQuestion.WHAT -> "What do you want?"
    BirthQuestion.BY_WHEN -> "By when?"
    BirthQuestion.WHY -> "Why does it matter to you?"
    BirthQuestion.FIRST_STEP -> "What is the smallest first step?"
}

private fun BirthQuestion.example(): String = when (this) {
    BirthQuestion.WHAT -> "Open a bakery"
    BirthQuestion.BY_WHEN -> "Dec 2029"
    BirthQuestion.WHY -> "In your own words"
    BirthQuestion.FIRST_STEP -> "Write to three owners about rent"
}

@Composable
private fun birthModel(actions: LifeActions): BirthModel =
    viewModel(key = "birth ${actions.desk.visit.number}") { BirthModel(actions.desk) }

@Composable
fun NewGoalPage(actions: LifeActions) {
    val route = actions.route
    val model = birthModel(actions)
    val state by model.state.collectAsStateWithLifecycle()
    LifecycleStartEffect(model) {
        model.load()
        onStopOrDispose { model.keep() }
    }
    val back = { actions.back { model.goBack(route::back) } }
    BackHandler(onBack = back)
    val birth = state.birth ?: return
    val begin = { model.begin { born -> route.toGoals(Stop.Born(born.goal, born.change)) } }
    BirthHead(birth, onBack = back, onSave = begin)
    BoxWithConstraints(Modifier.fillMaxSize()) {
        SceneAboveQuestion(
            maxHeight,
            Modifier.fillMaxSize().verticalScroll(rememberScrollState()),
            scene = { Scene(birth) },
        ) {
            Column(
                Modifier.padding(horizontal = Space.side, vertical = Space.gap),
                verticalArrangement = Arrangement.spacedBy(Space.close),
            ) {
                Text(birth.at.asked(), style = Type.title, color = LifeTheme.palette.bright)
                key(birth.at) {
                    Answer(birth, state.typed, model::answer, onDone = if (birth.isLast) begin else model::goOn)
                }
                Problem(state.problem)
                if (birth.at == BirthQuestion.WHAT) ChangeSign(birth) { route.go(Stop.Signs) }
                LifeButton(
                    if (birth.isLast) "Begin" else "Next",
                    if (birth.isLast) begin else model::goOn,
                    Modifier.fillMaxWidth(),
                    isEnabled = birth.hasAName,
                )
            }
        }
    }
}

@Composable
private fun SceneAboveQuestion(
    room: Dp,
    modifier: Modifier,
    scene: @Composable () -> Unit,
    question: @Composable () -> Unit,
) {
    Layout(listOf(scene, question), modifier) { (scenes, questions), limits ->
        val loose = limits.copy(minHeight = 0, maxHeight = Constraints.Infinity)
        val asked = questions.single().measure(loose)
        val left = room.roundToPx() - asked.height
        val height = left.coerceAtMost(MostScene.roundToPx()).takeIf { left >= LeastScene.roundToPx() }
        val drawn = height?.let { scenes.single().measure(Constraints.fixed(limits.maxWidth, it)) }
        val whole = max(room.roundToPx(), asked.height)
        layout(limits.maxWidth, whole) {
            drawn?.place(0, 0)
            asked.place(0, if (drawn == null) 0 else whole - asked.height)
        }
    }
}

@Composable
private fun BirthHead(birth: Birth, onBack: () -> Unit, onSave: () -> Unit) {
    val palette = LifeTheme.palette
    Box(Modifier.fillMaxWidth().padding(horizontal = Space.tiny).heightIn(min = Space.shortRow)) {
        IconButton(
            if (birth.isFirst) Icons.Close else Icons.Back,
            if (birth.isFirst) "Close" else "Back",
            onBack,
            Modifier.align(Alignment.CenterStart),
        )
        Row(
            Modifier.align(Alignment.Center).semantics(mergeDescendants = true) {
                contentDescription = "Question ${birth.number + 1} of ${birth.questions}"
            },
            horizontalArrangement = Arrangement.spacedBy(Space.tight),
        ) {
            repeat(birth.questions) { index ->
                Box(
                    Modifier
                        .size(width = if (index == birth.number) 24.dp else 8.dp, height = 8.dp)
                        .background(if (index <= birth.number) palette.accent else palette.faint, Shape.round),
                )
            }
        }
        if (!birth.isFirst && !birth.isLast) LinkButton("Save now", onSave, Modifier.align(Alignment.CenterEnd))
    }
}

@Composable
private fun Scene(birth: Birth) {
    BoxWithConstraints(Modifier.fillMaxSize().testTag(SCENE_OF_A_NEW_GOAL)) {
        BirthScene(birth, Modifier.fillMaxSize())
        if (maxHeight >= LeastSceneWithWords) AroundTheMountain(birth.why.takeIf(String::isNotBlank), birth.by)
    }
}

@Composable
private fun Answer(birth: Birth, typed: String, onType: (String) -> Unit, onDone: () -> Unit) {
    val isAboutTheDay = birth.at == BirthQuestion.BY_WHEN
    if (isAboutTheDay) DayOffers(birth.dayOffers, typed, onType)
    LifeField(
        typed,
        onType,
        label = birth.at.asked(),
        placeholder = birth.at.example(),
        focusKey = birth.at.takeIf { !isAboutTheDay },
        onDone = onDone,
    )
}

@Composable
private fun DayOffers(offers: List<DayOffer>, chosen: String, onChoose: (String) -> Unit) {
    val palette = LifeTheme.palette
    FlowRow(
        horizontalArrangement = Arrangement.spacedBy(Space.close),
        verticalArrangement = Arrangement.spacedBy(Space.close),
    ) {
        offers.forEach { offer ->
            val isChosen = offer.answer == chosen
            Box(
                Modifier
                    .clip(Shape.round)
                    .background(if (isChosen) palette.accent else palette.selection)
                    .selectable(isChosen, role = Role.RadioButton) { onChoose(offer.answer) }
                    .heightIn(min = Space.touch)
                    .padding(horizontal = Space.card),
                contentAlignment = Alignment.Center,
            ) {
                Text(offer.title, style = Type.button, color = if (isChosen) palette.onAccent else palette.bright)
            }
        }
    }
}

@Composable
private fun ChangeSign(birth: Birth, onChange: () -> Unit) {
    val palette = LifeTheme.palette
    Row(
        Modifier
            .clip(Shape.field)
            .clickable(role = Role.Button, onClick = onChange)
            .heightIn(min = Space.shortRow)
            .padding(end = Space.gap),
        horizontalArrangement = Arrangement.spacedBy(Space.close),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.width(40.dp), contentAlignment = Alignment.Center) {
            SignMark(birth.sign, palette.hue(birth.hue))
        }
        Text("Change the sign", style = Type.link, color = palette.accent)
    }
}

@Composable
fun SignsPage(actions: LifeActions) {
    val palette = LifeTheme.palette
    val back: () -> Unit = actions::back
    val model = birthModel(actions)
    val state by model.state.collectAsStateWithLifecycle()
    LaunchedEffect(model) { model.load() }
    PageHead("Choose a sign", back)
    val birth = state.birth ?: return
    LazyVerticalGrid(GridCells.Fixed(SIGNS_IN_A_ROW), Modifier.fillMaxSize().padding(horizontal = Space.gap)) {
        items(Pictures.signs, key = { it.name }) { sign ->
            val isChosen = sign.name == birth.sign
            Box(
                Modifier
                    .clip(Shape.box)
                    .background(if (isChosen) palette.selection else Color.Transparent)
                    .selectable(isChosen, role = Role.RadioButton) {
                        model.chooseSign(sign.name)
                        back()
                    }
                    .height(96.dp)
                    .semantics { contentDescription = sign.spoken },
                contentAlignment = Alignment.Center,
            ) {
                SignMark(sign.name, if (isChosen) palette.hue(birth.hue) else palette.text, pixel = 2.7.dp)
            }
        }
    }
}

@Composable
fun ColumnScope.BornPage(goal: BigGoalLine?, change: String?, actions: LifeActions) {
    val palette = LifeTheme.palette
    val route = actions.route
    if (goal == null) {
        LaunchedEffect(Unit) { route.toGoals() }
        return
    }
    BackHandler { actions.back { route.toGoals() } }
    Column(Modifier.weight(1f).fillMaxWidth().verticalScroll(rememberScrollState())) {
        Box(Modifier.padding(top = Space.side)) {
            BornScene(goal, Modifier.fillMaxWidth().height(MostScene))
            AroundTheMountain(goal.why, goal.by)
        }
        Column(Modifier.padding(Space.side), verticalArrangement = Arrangement.spacedBy(Space.tight)) {
            Text(goal.title, style = Type.large, color = palette.bright)
            goal.step?.let { Text("First step: ${it.text}", style = Type.body, color = palette.text) }
        }
    }
    Column(
        Modifier.padding(horizontal = Space.wide, vertical = Space.gap),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        LifeButton("To the mountains", { route.toGoals() }, Modifier.fillMaxWidth())
        change?.let { LinkButton("Undo", { actions.desk.undo(it) { route.toGoals() } }) }
    }
}
