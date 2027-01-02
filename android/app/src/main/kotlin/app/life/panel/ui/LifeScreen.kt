package app.life.panel.ui

import androidx.activity.compose.BackHandler
import androidx.activity.compose.LocalActivity
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.material3.Snackbar
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalView
import androidx.core.view.WindowCompat
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.life.core.NowPage
import app.life.core.Panel
import app.life.panel.data.LifeDesk
import app.life.panel.data.Shown
import app.life.panel.ui.pages.Answers
import app.life.panel.ui.pages.AskedPage
import app.life.panel.ui.pages.BornPage
import app.life.panel.ui.pages.DaysPage
import app.life.panel.ui.pages.GoalPage
import app.life.panel.ui.pages.GoalsPage
import app.life.panel.ui.pages.HealthPage
import app.life.panel.ui.pages.JoinedPage
import app.life.panel.ui.pages.LaptopPage
import app.life.panel.ui.pages.LibraryPage
import app.life.panel.ui.pages.MoneyPage
import app.life.panel.ui.pages.NewGoalPage
import app.life.panel.ui.pages.ReviewPage
import app.life.panel.ui.pages.ScanPage
import app.life.panel.ui.pages.SignsPage
import app.life.panel.ui.pages.TodayPage
import app.life.panel.ui.pages.TypeCodePage
import app.life.panel.ui.pages.VictoryPage
import app.life.panel.ui.parts.DecisionCard
import app.life.panel.ui.parts.LifeBar
import app.life.panel.ui.parts.LinkButton
import app.life.panel.ui.parts.LocalLeaving
import app.life.panel.ui.sheets.OpenSheet
import app.life.panel.ui.theme.LifeTheme
import app.life.panel.ui.theme.Shape
import app.life.panel.ui.theme.Space
import app.life.panel.ui.theme.Type

private const val TURN = 160

@Composable
fun LifeScreen(desk: LifeDesk) {
    val shown by desk.shown.collectAsStateWithLifecycle()
    KeepCurrent(desk)
    val unsavedOwn = rememberSaveable { mutableStateOf<Answers?>(null) }
    key(shown.showsSamples) {
        val unsavedSamples = rememberSaveable { mutableStateOf<Answers?>(null) }
        DataSetScreen(desk, shown, if (shown.showsSamples) unsavedSamples else unsavedOwn)
    }
}

@Composable
private fun DataSetScreen(desk: LifeDesk, shown: Shown, unsavedAnswers: MutableState<Answers?>) {
    val route = rememberRoute()
    val remind = rememberReminderSwitch(desk, route)
    val actions = remember(desk, route, unsavedAnswers, remind) { LifeActions(desk, route, unsavedAnswers, remind) }
    val leaving by desk.leaving.collectAsStateWithLifecycle()
    val messages = remember { SnackbarHostState() }
    TellNotices(desk, route, messages)
    BackHandler(route.canGoBack) { actions.back() }

    val isWholeScreen = route.stop.isWholeScreen
    val edges = WindowInsets.safeDrawing
    val sides = if (isWholeScreen) edges else edges.only(WindowInsetsSides.Horizontal + WindowInsetsSides.Top)
    DarkWhile(route.stop == Stop.Scan) {
        Column(
            Modifier.fillMaxSize().background(LifeTheme.palette.base).windowInsetsPadding(sides),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            if (shown.showsSamples) SampleBanner { desk.showSamples(false) }
            Box(Modifier.weight(1f).widthIn(max = Space.widest)) {
                val (panel, now) = shown.panel to shown.now
                shown.failure?.let { FailurePage(it) }
                if (panel != null && now != null) {
                    CompositionLocalProvider(LocalLeaving provides leaving) { Pages(shown, panel, now, actions) }
                }
            }
            SnackbarHost(messages, Modifier.widthIn(max = Space.widest)) { message -> Snackbar(message, shape = Shape.field) }
            if (shown.panel != null && !isWholeScreen) LifeBar(route)
        }
    }
    shown.panel?.let { panel -> route.sheet?.let { OpenSheet(it, panel, shown, actions) } }
}

@Composable
private fun DarkWhile(isDarkPage: Boolean, content: @Composable () -> Unit) {
    val isDarkPhone = isSystemInDarkTheme()
    val window = LocalActivity.current?.window
    val view = LocalView.current
    LaunchedEffect(isDarkPage, isDarkPhone) {
        val bars = window?.let { WindowCompat.getInsetsController(it, view) } ?: return@LaunchedEffect
        bars.isAppearanceLightStatusBars = !isDarkPage && !isDarkPhone
        bars.isAppearanceLightNavigationBars = !isDarkPage && !isDarkPhone
    }
    LifeTheme(isDarkPage || isDarkPhone, content)
}

@Composable
private fun Pages(shown: Shown, panel: Panel, now: NowPage, actions: LifeActions) {
    val route = actions.route
    val states = rememberSaveableStateHolder()
    var opened by rememberSaveable { mutableStateOf(route.places.map(Place::toString)) }
    LaunchedEffect(route.places) {
        val open = route.places.map(Place::toString)
        (opened - open.toSet()).forEach(states::removeState)
        opened = open
    }
    AnimatedContent(
        route.places.last(),
        Modifier.ignoringASecondTapOnTheNextPage(route),
        transitionSpec = { fadeIn(tween(TURN)) togetherWith fadeOut(tween(TURN)) },
        label = "page",
    ) { place ->
        states.SaveableStateProvider(place.toString()) {
            Column(Modifier.fillMaxSize()) { PageAt(place.stop, shown, panel, now, actions) }
        }
    }
}

@Composable
private fun ColumnScope.PageAt(stop: Stop, shown: Shown, panel: Panel, now: NowPage, actions: LifeActions) {
    when (stop) {
        Stop.Today -> TodayPage(shown, panel, now, actions)
        Stop.Goals -> GoalsPage(panel.goals, actions)
        is Stop.Goal -> GoalPage(panel.goals.big.find { it.reference == stop.reference }, actions)
        Stop.NewGoal -> NewGoalPage(actions)
        Stop.Signs -> SignsPage(actions)
        is Stop.Born -> BornPage(panel.goals.big.find { it.reference == stop.reference }, stop.change, actions)
        is Stop.Victory -> VictoryPage(panel.goals, stop, actions)
        Stop.Days -> DaysPage(panel, actions)
        Stop.Money -> MoneyPage(panel.money, panel.today, actions)
        Stop.Health -> HealthPage(panel.health, actions)
        Stop.Library -> LibraryPage(panel.library, actions)
        Stop.Review -> ReviewPage(panel.review, panel.today, actions)
        Stop.Asked -> AskedPage(panel.today, actions)
        Stop.Laptop -> LaptopPage(panel.healthOfData, actions)
        Stop.Scan -> ScanPage(actions)
        is Stop.TypeCode -> TypeCodePage(stop.isWithoutCamera, actions)
        Stop.Joined -> JoinedPage(actions)
    }
}

@Composable
private fun SampleBanner(onLeave: () -> Unit) {
    val palette = LifeTheme.palette
    Row(
        Modifier.fillMaxWidth().background(palette.selection).padding(start = Space.side, end = Space.small),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text("Sample data, not yours", Modifier.weight(1f), style = Type.name, color = palette.bright)
        LinkButton("Leave", onLeave)
    }
}

@Composable
private fun FailurePage(reason: String) {
    DecisionCard(Modifier.padding(top = Space.side)) {
        Text("Life could not open your data", style = Type.question, color = LifeTheme.palette.bright)
        Text(reason, style = Type.body, color = LifeTheme.palette.text)
        Text("Nothing was changed.", style = Type.note, color = LifeTheme.palette.muted)
    }
}
