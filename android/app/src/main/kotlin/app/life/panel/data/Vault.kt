package app.life.panel.data

import android.content.Context
import app.life.core.Life
import java.io.File
import java.security.SecureRandom
import java.time.LocalDate

private const val DEVICE_LETTERS = "abcdefghjkmnpqrstvwxyz0123456789"
private const val DEVICE_LETTER_COUNT = 6

class Vault(context: Context) {
    private val realFolder = File(context.filesDir, "life")
    private val sampleFolder = File(context.noBackupFilesDir, "sample")
    private val deviceFile = File(context.noBackupFilesDir, "device")

    private var real: Life? = null
    private var sample: Life? = null

    @Synchronized
    fun real(): Life = real ?: Life.open(realFolder.path, deviceName()).also { real = it }

    @Synchronized
    fun sample(today: LocalDate): Life = sample ?: openSample(today).also { sample = it }

    @Synchronized
    fun forgetSample() {
        sample?.close()
        sample = null
        sampleFolder.deleteRecursively()
    }

    private fun openSample(today: LocalDate): Life {
        val life = Life.open(sampleFolder.path, "sample")
        if (life.panel(today).isEmpty) {
            life.fillWithSamples(today)
        }
        return life
    }

    private fun deviceName(): String {
        if (!deviceFile.exists()) {
            val random = SecureRandom()
            val letters = List(DEVICE_LETTER_COUNT) { DEVICE_LETTERS[random.nextInt(DEVICE_LETTERS.length)] }
            deviceFile.writeText("phone-" + letters.joinToString(""))
        }
        return deviceFile.readText()
    }
}
