package app.life.panel.sync

import android.content.Context
import androidx.work.CoroutineWorker
import androidx.work.ListenableWorker.Result
import androidx.work.WorkerParameters
import app.life.panel.LifeApp

class LaptopWorker(context: Context, parameters: WorkerParameters) : CoroutineWorker(context, parameters) {
    override suspend fun doWork(): Result {
        val laptops = (applicationContext as LifeApp).desk.laptops
        return if (laptops.meet() || !laptops.partner.value.hasWaiting) Result.success() else Result.retry()
    }
}
