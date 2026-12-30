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
import androidx.compose.runtime.remember
import androidx.compose.ui.platform.LocalContext
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.LifecycleStartEffect
import app.life.panel.data.LifeDesk
import app.life.panel.data.ReminderChoice
import app.life.panel.data.StepBack
import app.life.panel.reminder.Reminders
import kotlinx.coroutines.flow.collectLatest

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
        desk.refresh()
        val receiver = object : BroadcastReceiver() {
            override fun onReceive(context: Context, intent: Intent) = desk.refresh()
        }
        val filter = IntentFilter().apply { TimeSignals.forEach(::addAction) }
        ContextCompat.registerReceiver(context, receiver, filter, ContextCompat.RECEIVER_NOT_EXPORTED)
        onStopOrDispose { context.unregisterReceiver(receiver) }
    }
}

@Composable
fun TellNotices(desk: LifeDesk, messages: SnackbarHostState) {
    LaunchedEffect(desk) {
        desk.notices.collectLatest { notice ->
            val action = notice.stepBack.takeIf { it != StepBack.None }?.name
            val duration = if (action == null) SnackbarDuration.Short else SnackbarDuration.Long
            val result = messages.showSnackbar(notice.text, action, duration = duration)
            if (result == SnackbarResult.ActionPerformed) {
                if (notice.stepBack == StepBack.Undo) desk.undo() else desk.redo()
            }
        }
    }
}

@Composable
fun rememberReminderSwitch(desk: LifeDesk): (Boolean) -> Unit {
    val context = LocalContext.current
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { isGranted ->
        desk.chooseReminder(if (isGranted) ReminderChoice.On else ReminderChoice.Off)
        if (!isGranted) desk.tell("Notifications are off for Life. You can allow them in the phone's settings")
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
