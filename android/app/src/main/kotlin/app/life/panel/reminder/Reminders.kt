package app.life.panel.reminder

import android.Manifest
import android.annotation.SuppressLint
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.ContextCompat
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import app.life.core.Reminder
import app.life.panel.MainActivity
import app.life.panel.R
import app.life.panel.data.ReminderChoice
import java.time.Duration
import java.time.LocalDate
import java.time.LocalTime
import java.time.ZonedDateTime
import java.util.concurrent.TimeUnit

const val REMINDER_WORK = "daily-reminder"
const val REMINDER_NOTIFICATION = 1
private const val CHANNEL = "due"
private const val TITLE = "Life needs you"
private val REMINDER_TIME = LocalTime.of(9, 0)

fun isTimeToRemind(
    choice: ReminderChoice,
    remindedOn: LocalDate?,
    today: LocalDate,
    reminder: Reminder?,
): Boolean = choice == ReminderChoice.On && remindedOn != today && reminder != null

fun nextReminder(now: ZonedDateTime): ZonedDateTime {
    val sameDay = now.with(REMINDER_TIME)
    return if (sameDay.isAfter(now)) sameDay else now.plusDays(1).with(REMINDER_TIME)
}

class Reminders(private val context: Context) {
    val areAllowed: Boolean
        get() = NotificationManagerCompat.from(context).areNotificationsEnabled()

    val needPermission: Boolean
        get() = Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
            ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) !=
            PackageManager.PERMISSION_GRANTED

    fun schedule(now: ZonedDateTime = ZonedDateTime.now()) {
        val next = nextReminder(now)
        val request = PeriodicWorkRequestBuilder<ReminderWorker>(1, TimeUnit.DAYS)
            .setInitialDelay(Duration.between(now, next))
            .setNextScheduleTimeOverride(next.toInstant().toEpochMilli())
            .build()
        WorkManager.getInstance(context)
            .enqueueUniquePeriodicWork(REMINDER_WORK, ExistingPeriodicWorkPolicy.UPDATE, request)
    }

    fun cancel() {
        WorkManager.getInstance(context).cancelUniqueWork(REMINDER_WORK)
        NotificationManagerCompat.from(context).cancel(REMINDER_NOTIFICATION)
    }

    @SuppressLint("MissingPermission")
    fun show(reminder: Reminder): Boolean {
        if (needPermission || !areAllowed) return false
        val manager = NotificationManagerCompat.from(context)
        val channel = NotificationChannel(CHANNEL, "Things that are due", NotificationManager.IMPORTANCE_DEFAULT)
        manager.createNotificationChannel(channel)
        manager.notify(REMINDER_NOTIFICATION, notification(reminder))
        return true
    }

    private fun notification(reminder: Reminder): Notification {
        val open = Intent(context, MainActivity::class.java)
        val tap = PendingIntent.getActivity(context, 0, open, PendingIntent.FLAG_IMMUTABLE)
        val style = NotificationCompat.InboxStyle()
        reminder.lines.forEach(style::addLine)
        val hidden = builder().setContentTitle(TITLE).build()
        return builder()
            .setContentTitle(TITLE)
            .setContentText(reminder.lines.joinToString(" · "))
            .setStyle(style)
            .setContentIntent(tap)
            .setAutoCancel(true)
            .setVisibility(NotificationCompat.VISIBILITY_PRIVATE)
            .setPublicVersion(hidden)
            .build()
    }

    private fun builder() = NotificationCompat.Builder(context, CHANNEL).setSmallIcon(R.drawable.ic_notification)
}
