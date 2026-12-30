package app.life.panel.ui

import android.Manifest
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.provider.Settings
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.consumeWindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.material3.FloatingActionButton
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.NavigationRail
import androidx.compose.material3.NavigationRailItem
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarDuration
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.SnackbarResult
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.LifecycleResumeEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import app.life.core.Care
import app.life.core.DayPage
import app.life.core.EntryLine
import app.life.core.HabitLine
import app.life.core.Panel as LifePanel
import app.life.core.Shelf
import app.life.panel.LifeModel
import app.life.panel.R
import app.life.panel.Screen
import app.life.panel.StepBack
import app.life.panel.data.ReminderChoice
import app.life.panel.reminder.Reminders
import app.life.panel.ui.pages.CalendarPage
import app.life.panel.ui.pages.HealthPage
import app.life.panel.ui.pages.LibraryPage
import app.life.panel.ui.pages.MoneyPage
import app.life.panel.ui.pages.TodayActions
import app.life.panel.ui.pages.TodayPage
import app.life.panel.ui.parts.ActionText
import app.life.panel.ui.parts.Hint
import app.life.panel.ui.parts.LocalPageEnd
import app.life.panel.ui.parts.PageList
import app.life.panel.ui.parts.Panel
import app.life.panel.ui.parts.TouchHeight
import app.life.panel.ui.sheets.AddSheet
import app.life.panel.ui.sheets.BottomSheet
import app.life.panel.ui.sheets.EntrySheet
import app.life.panel.ui.sheets.ItemSheet
import app.life.panel.ui.sheets.MeasureSheet
import app.life.panel.ui.sheets.MoreSheet
import app.life.panel.ui.sheets.MoveSheet
import app.life.panel.ui.sheets.ReviewSheet
import app.life.panel.ui.theme.LifeTheme
import java.time.LocalDate
import kotlinx.coroutines.flow.collectLatest

private val RailFrom = 600.dp
private val PageEnd = 16.dp
private val SpaceUnderButton = 96.dp
private const val LARGEST_LABEL_FONT = 1.15f

@Composable
fun LifeScreen(model: LifeModel = viewModel()) {
    val screen by model.screen.collectAsStateWithLifecycle()
    var page by rememberSaveable { mutableStateOf(Page.Today) }
    var sheet by rememberSaveable { mutableStateOf<Sheet?>(null) }
    val remind = rememberReminderSwitch(model)
    val messages = remember { SnackbarHostState() }
    KeepCurrent(model::refresh)
    TellNotices(model, messages)
    BackHandler(enabled = page != Page.Today) { page = Page.Today }

    BoxWithConstraints(Modifier.fillMaxSize().background(LifeTheme.palette.base)) {
        val isWide = maxWidth >= RailFrom
        val canAdd = screen.panel != null
        val add = { sheet = Sheet.Add(day = dayToAdd(page, screen)) }
        Scaffold(
            containerColor = LifeTheme.palette.base,
            contentWindowInsets = WindowInsets.safeDrawing,
            snackbarHost = { SnackbarHost(messages) },
            bottomBar = {
                if (!isWide) {
                    Column(Modifier.background(LifeTheme.palette.raised)) {
                        if (canAdd) AddLine(add)
                        PageBar(page) { page = it }
                    }
                }
            },
            floatingActionButton = { if (isWide && canAdd) AddButton(add) },
        ) { edges ->
            Row(Modifier.fillMaxSize().padding(edges).consumeWindowInsets(edges)) {
                if (isWide) PageRail(page) { page = it }
                Column(Modifier.weight(1f)) {
                    if (screen.showsSamples) SampleBanner { model.showSamples(false) }
                    val panel = screen.panel
                    val day = screen.day
                    screen.failure?.let { FailurePage(it) }
                    if (panel != null && day != null) {
                        CompositionLocalProvider(LocalPageEnd provides if (isWide) SpaceUnderButton else PageEnd) {
                            Pages(page, screen, panel, day, model, remind, { page = it }, { sheet = it })
                        }
                    }
                }
            }
        }
    }
    screen.panel?.let { panel ->
        sheet?.let { open ->
            OpenSheet(open, panel, screen, model, remind, onOpen = { sheet = it }, onClose = { sheet = null })
        }
    }
}

private fun dayToAdd(page: Page, screen: Screen): LocalDate? =
    if (page == Page.Calendar) screen.day?.day else null

@Composable
private fun Pages(
    page: Page,
    screen: Screen,
    panel: LifePanel,
    day: DayPage,
    model: LifeModel,
    remind: (Boolean) -> Unit,
    onGo: (Page) -> Unit,
    onOpen: (Sheet) -> Unit,
) {
    val type = { words: String -> onOpen(Sheet.Add(words)) }
    rememberSaveableStateHolder().SaveableStateProvider(page) {
        when (page) {
            Page.Today -> TodayPage(
                panel,
                screen.reminder,
                screen.showsSamples,
                todayActions(model, remind, onGo, onOpen),
            )
            Page.Calendar -> CalendarPage(
                panel,
                day,
                onChoose = model::openDay,
                onFinish = { entry -> model.act { life, today -> life.finishOrReopen(entry.reference, today) } },
                onMore = { onOpen(Sheet.Entry(it.reference)) },
                onAdd = { onOpen(Sheet.Add(day = day.day)) },
            )
            Page.Money -> MoneyPage(
                panel.money,
                panel.today,
                onType = type,
                onPay = { bill -> model.act { life, today -> life.pay(bill.reference, bill.next, today) } },
            )
            Page.Health -> HealthPage(
                panel.health,
                panel.today,
                onType = type,
                onMeasure = { onOpen(Sheet.Measure) },
            )
            Page.Library -> LibraryPage(
                panel.library,
                onType = type,
                onPut = { item, shelf -> model.act { life, today -> life.putItem(item.reference, shelf, today) } },
                onOpen = { onOpen(Sheet.Item(it.reference)) },
            )
        }
    }
}

private fun todayActions(
    model: LifeModel,
    remind: (Boolean) -> Unit,
    onGo: (Page) -> Unit,
    onOpen: (Sheet) -> Unit,
) = object : TodayActions {
    override fun finish(entry: EntryLine) =
        model.act { life, today -> life.finishOrReopen(entry.reference, today) }

    override fun finishLeftover(entry: EntryLine) =
        model.act { life, today -> life.finishLeftover(entry.reference, today) }

    override fun check(habit: HabitLine) =
        model.act { life, today -> life.checkOrUncheck(habit.reference, today) }

    override fun more(entry: EntryLine) = onOpen(Sheet.Entry(entry.reference))

    override fun take(care: Care) = when (care) {
        is Care.Pay -> model.act { life, today -> life.pay(care.bill, care.due, today) }
        is Care.Reached -> model.act { life, today -> life.reachGoal(care.goal, today) }
        is Care.Type -> onOpen(Sheet.Add(care.words))
        is Care.Measure -> onOpen(Sheet.Measure)
        Care.Review -> onOpen(Sheet.Review)
        Care.Money -> onGo(Page.Money)
    }

    override fun type(words: String) = onOpen(Sheet.Add(words))
    override fun showSamples() = model.showSamples(true)
    override fun openMore() = onOpen(Sheet.More)
    override fun chooseReminder(choice: ReminderChoice) = remind(choice == ReminderChoice.On)
}

@Composable
private fun OpenSheet(
    sheet: Sheet,
    panel: LifePanel,
    screen: Screen,
    model: LifeModel,
    remind: (Boolean) -> Unit,
    onOpen: (Sheet) -> Unit,
    onClose: () -> Unit,
) {
    val today = panel.today
    val context = LocalContext.current
    fun entry(reference: String): EntryLine? =
        (screen.day?.entries.orEmpty() + panel.home.entries + panel.home.leftovers)
            .find { it.reference == reference }
    BottomSheet(onClose) {
        when (sheet) {
            is Sheet.Add -> {
                val planned = sheet.day ?: today
                AddSheet(sheet.words, planned, today, { model.understand(it, planned) }) { text, onRefused ->
                    model.act(onClose, onRefused) { life, now -> life.add(text, planned, now) }
                }
            }
            is Sheet.Entry -> entry(sheet.reference)?.let { entry ->
                val isLeftover = panel.home.leftovers.any { it.reference == entry.reference }
                EntrySheet(
                    entry,
                    onFinish = {
                        model.act(onClose) { life, now ->
                            if (isLeftover) life.finishLeftover(entry.reference, now)
                            else life.finishOrReopen(entry.reference, now)
                        }
                    },
                    onMove = { onOpen(Sheet.Move(entry.reference)) },
                    onRename = { text, onRefused ->
                        model.act(onClose, onRefused) { life, _ -> life.renameEntry(entry.reference, text) }
                    },
                    onDrop = { model.act(onClose) { life, _ -> life.dropEntry(entry.reference) } },
                )
            }
            is Sheet.Move -> entry(sheet.reference)?.let { entry ->
                MoveSheet(entry, remember(panel.marks) { panel.marks.associateBy { it.day } }, today) { day ->
                    model.act(onClose) { life, now -> life.moveEntry(entry.reference, day, now) }
                }
            }
            is Sheet.Item -> panel.library.items.find { it.reference == sheet.reference }?.let { item ->
                ItemSheet(item) { shelf: Shelf ->
                    model.act(onClose) { life, now -> life.putItem(item.reference, shelf, now) }
                }
            }
            Sheet.Measure -> MeasureSheet(panel.health.fields) { values, onRefused ->
                model.act(onClose, onRefused) { life, now -> life.measure(values, now) }
            }
            Sheet.Review -> ReviewSheet(panel.review, today) { (wentWell, change, focus), onRefused ->
                model.act(onClose, onRefused) { life, _ ->
                    life.writeReview(panel.review.week, wentWell, change, focus)
                }
            }
            Sheet.More -> MoreSheet(
                showsSamples = screen.showsSamples,
                isReminded = screen.reminder == ReminderChoice.On,
                version = remember { context.packageManager.getPackageInfo(context.packageName, 0).versionName.orEmpty() },
                onUndo = {
                    model.undo()
                    onClose()
                },
                onRemind = remind,
                onSamples = {
                    model.showSamples(it)
                    onClose()
                },
            )
        }
    }
}

@Composable
private fun PageBar(chosen: Page, onChoose: (Page) -> Unit) {
    NavigationBar(containerColor = LifeTheme.palette.raised) {
        Page.entries.forEach { page ->
            NavigationBarItem(
                selected = page == chosen,
                onClick = { onChoose(page) },
                icon = { Icon(painterResource(page.icon), contentDescription = null) },
                label = { PageLabel(page) },
            )
        }
    }
}

@Composable
private fun PageRail(chosen: Page, onChoose: (Page) -> Unit) {
    NavigationRail(containerColor = LifeTheme.palette.base, windowInsets = WindowInsets(0, 0, 0, 0)) {
        Page.entries.forEach { page ->
            NavigationRailItem(
                selected = page == chosen,
                onClick = { onChoose(page) },
                icon = { Icon(painterResource(page.icon), contentDescription = null) },
                label = { PageLabel(page) },
            )
        }
    }
}

@Composable
private fun PageLabel(page: Page) {
    val density = LocalDensity.current
    val calmFont = Density(density.density, density.fontScale.coerceAtMost(LARGEST_LABEL_FONT))
    CompositionLocalProvider(LocalDensity provides calmFont) {
        Text(page.name, style = LifeTheme.type.labelMedium, maxLines = 1, softWrap = false)
    }
}

@Composable
private fun AddLine(onClick: () -> Unit) {
    val palette = LifeTheme.palette
    Row(
        Modifier
            .fillMaxWidth()
            .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal))
            .padding(start = 12.dp, end = 12.dp, top = 8.dp)
            .clip(MaterialTheme.shapes.small)
            .background(palette.base)
            .clickable(role = Role.Button, onClick = onClick)
            .heightIn(min = TouchHeight)
            .padding(horizontal = 14.dp)
            .semantics { contentDescription = "Add" },
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            "+ ",
            Modifier.clearAndSetSemantics {},
            style = LifeTheme.type.titleLarge,
            color = palette.accent,
        )
        Text(
            "Add anything",
            Modifier.clearAndSetSemantics {},
            style = LifeTheme.type.bodyLarge,
            color = palette.muted,
        )
    }
}

@Composable
private fun AddButton(onClick: () -> Unit) {
    FloatingActionButton(
        onClick,
        containerColor = LifeTheme.palette.accent,
        contentColor = if (LifeTheme.palette.isDark) LifeTheme.palette.base else LifeTheme.palette.raised,
    ) {
        Icon(painterResource(R.drawable.ic_add), contentDescription = "Add")
    }
}

@Composable
private fun SampleBanner(onLeave: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().background(LifeTheme.palette.selection).padding(start = 16.dp, end = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            "Sample data, not yours",
            Modifier.weight(1f),
            style = LifeTheme.type.bodyMedium,
            color = LifeTheme.palette.bright,
        )
        ActionText("Leave", onClick = onLeave)
    }
}

@Composable
private fun FailurePage(reason: String) {
    PageList {
        item {
            Panel("Life could not open your data") {
                Hint(reason)
                Hint("Nothing was changed.")
            }
        }
    }
}

@Composable
private fun TellNotices(model: LifeModel, messages: SnackbarHostState) {
    LaunchedEffect(model) {
        model.notices.collectLatest { notice ->
            val action = notice.stepBack.takeIf { it != StepBack.None }?.name
            val duration = if (action == null) SnackbarDuration.Short else SnackbarDuration.Long
            val result = messages.showSnackbar(notice.text, action, withDismissAction = false, duration = duration)
            if (result == SnackbarResult.ActionPerformed) {
                if (notice.stepBack == StepBack.Undo) model.undo() else model.redo()
            }
        }
    }
}

@Composable
private fun KeepCurrent(onRefresh: () -> Unit) {
    val context = LocalContext.current
    LifecycleResumeEffect(Unit) {
        onRefresh()
        onPauseOrDispose {}
    }
    DisposableEffect(context) {
        val receiver = object : BroadcastReceiver() {
            override fun onReceive(context: Context, intent: Intent) = onRefresh()
        }
        val filter = IntentFilter().apply {
            addAction(Intent.ACTION_DATE_CHANGED)
            addAction(Intent.ACTION_TIME_CHANGED)
            addAction(Intent.ACTION_TIMEZONE_CHANGED)
        }
        ContextCompat.registerReceiver(context, receiver, filter, ContextCompat.RECEIVER_NOT_EXPORTED)
        onDispose { context.unregisterReceiver(receiver) }
    }
}

@Composable
private fun rememberReminderSwitch(model: LifeModel): (Boolean) -> Unit {
    val context = LocalContext.current
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { isGranted ->
        if (isGranted) {
            model.chooseReminder(ReminderChoice.On)
        } else {
            model.chooseReminder(ReminderChoice.Off)
            model.tell("Notifications are off for Life. You can allow them in the phone's settings")
        }
    }
    return remember(context, model) {
        { isOn ->
            val reminders = Reminders(context)
            when {
                !isOn -> model.chooseReminder(ReminderChoice.Off)
                reminders.needPermission -> ask.launch(Manifest.permission.POST_NOTIFICATIONS)
                reminders.areAllowed -> model.chooseReminder(ReminderChoice.On)
                else -> context.startActivity(
                    Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS)
                        .putExtra(Settings.EXTRA_APP_PACKAGE, context.packageName),
                )
            }
        }
    }
}
