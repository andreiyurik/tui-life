package app.life.panel.sync

import android.content.Context
import androidx.work.CoroutineWorker
import androidx.work.ListenableWorker.Result
import androidx.work.WorkerParameters
import app.life.panel.LifeApp

class LaptopWorker(context: Context, parameters: WorkerParameters) : CoroutineWorker(context, parameters) {
    override suspend fun doWork(): Result {
        val desk = (applicationContext as LifeApp).desk
        val laptops = desk.laptops
        desk.asked.passOnWhatWaits()
        val hasMet = laptops.meet()
        val partner = laptops.partner.value
        if (partner.isKnownToBeAlone) Rounds(applicationContext).end()
        return if (hasMet || !partner.isWorthAnotherTry) Result.success() else Result.retry()
    }
}
