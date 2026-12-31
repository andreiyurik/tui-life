package app.life.panel.reminder

import android.content.Context
import androidx.work.CoroutineWorker
import androidx.work.ListenableWorker.Result
import androidx.work.WorkerParameters
import app.life.core.LifeException
import app.life.panel.LifeApp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

class ReminderWorker(context: Context, parameters: WorkerParameters) : CoroutineWorker(context, parameters) {
    override suspend fun doWork(): Result = withContext(Dispatchers.IO) {
        val app = applicationContext as LifeApp
        val today = app.today()
        val reminder = try {
            app.vault.real().reminder(today)
        } catch (_: LifeException) {
            return@withContext Result.retry()
        }
        val settings = app.settings
        val isTime = isTimeToRemind(settings.reminder, settings.remindedOn, today, reminder)
        if (isTime && reminder != null && Reminders(app).show(reminder)) {
            settings.remindedOn = today
        }
        Result.success()
    }
}
