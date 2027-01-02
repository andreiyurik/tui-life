package app.life.panel.ui

import android.Manifest
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.provider.Settings
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.material3.SnackbarDuration
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.SnackbarResult
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.platform.LocalContext
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.LifecycleStartEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.life.core.StepBack
import app.life.panel.data.LifeDesk
import app.life.panel.data.ReminderChoice
import app.life.panel.reminder.Reminders

private val TimeSignals = listOf(
    Intent.ACTION_TIME_TICK,
    Intent.ACTION_DATE_CHANGED,
    Intent.ACTION_TIME_CHANGED,
    Intent.ACTION_TIMEZONE_CHANGED,
)

@Composable
fun KeepCurrent(desk: LifeDesk) {
    val context = LocalContext.current
    LifecycleStartEffect(desk) {
        desk.comeToTheFront()
        val receiver = object : BroadcastReceiver() {
            override fun onReceive(context: Context, intent: Intent) = desk.refresh()
        }
        val filter = IntentFilter().apply { TimeSignals.forEach(::addAction) }
        ContextCompat.registerReceiver(context, receiver, filter, ContextCompat.RECEIVER_NOT_EXPORTED)
        onStopOrDispose {
            context.unregisterReceiver(receiver)
            desk.leave()
        }
    }
}

private val StepBack.verb: String?
    get() = when (this) {
        is StepBack.Undo -> "Undo"
        is StepBack.Redo -> "Redo"
        StepBack.Nothing -> null
    }

@Composable
fun TellNotices(desk: LifeDesk, route: Route, messages: SnackbarHostState) {
    val notice by desk.notice.collectAsStateWithLifecycle()
    LaunchedEffect(route.stop) { if (route.stop.isWholeScreen) desk.forget(desk.notice.value) }
    LaunchedEffect(notice) {
        val told = notice ?: return@LaunchedEffect
        do {
            val verb = if (told.bringBack != null) "Undo" else told.back.verb
            val stays = if (verb == null) SnackbarDuration.Short else SnackbarDuration.Long
            val result = messages.showSnackbar(told.text, verb, duration = stays)
            val goBack = told.bringBack ?: { desk.step(told.back) }
            val isTooEarly = result == SnackbarResult.ActionPerformed && !goBack()
        } while (isTooEarly)
        desk.forget(told)
    }
}

@Composable
fun rememberReminderSwitch(desk: LifeDesk, route: Route): (Boolean) -> Unit {
    val context = LocalContext.current
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { isGranted ->
        desk.chooseReminder(if (isGranted) ReminderChoice.On else ReminderChoice.Off)
        if (!isGranted) {
            route.close()
            desk.tell("Notifications are off for Life. You can allow them in the phone's settings")
        }
    }
    return remember(context, desk) {
        { isOn ->
            val reminders = Reminders(context)
            when {
                !isOn -> desk.chooseReminder(ReminderChoice.Off)
                reminders.needPermission -> ask.launch(Manifest.permission.POST_NOTIFICATIONS)
                reminders.areAllowed -> desk.chooseReminder(ReminderChoice.On)
                else -> context.startActivity(
                    Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS)
                        .putExtra(Settings.EXTRA_APP_PACKAGE, context.packageName),
                )
            }
        }
    }
}
