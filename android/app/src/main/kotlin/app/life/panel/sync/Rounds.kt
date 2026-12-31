package app.life.panel.sync

import android.content.Context
import androidx.work.Constraints
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.ExistingWorkPolicy
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import java.util.concurrent.TimeUnit

const val HOURLY_ROUND = "laptop-hourly"
const val NEXT_ROUND = "laptop-next"

private val Online = Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build()

class Rounds(private val context: Context) {
    private val work get() = WorkManager.getInstance(context)

    fun begin() {
        val hourly = PeriodicWorkRequestBuilder<LaptopWorker>(1, TimeUnit.HOURS)
            .setInitialDelay(1, TimeUnit.HOURS)
            .setConstraints(Online)
            .build()
        work.enqueueUniquePeriodicWork(HOURLY_ROUND, ExistingPeriodicWorkPolicy.KEEP, hourly)
    }

    fun soon() {
        val next = OneTimeWorkRequestBuilder<LaptopWorker>().setConstraints(Online).build()
        work.enqueueUniqueWork(NEXT_ROUND, ExistingWorkPolicy.REPLACE, next)
    }

    fun end() {
        work.cancelUniqueWork(HOURLY_ROUND)
        work.cancelUniqueWork(NEXT_ROUND)
    }
}
