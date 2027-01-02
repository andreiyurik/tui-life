package app.life.panel.data

import android.content.Context
import app.life.core.Assistant
import app.life.core.Life
import app.life.core.Link
import java.io.File
import java.security.SecureRandom
import java.time.LocalDate

private const val DEVICE_LETTERS = "abcdefghjkmnpqrstvwxyz0123456789"
private const val DEVICE_LETTER_COUNT = 6
private const val SAMPLE = "sample"

class Vault(private val context: Context) {
    private val realFolder = File(context.filesDir, "life")
    private val sampleFolder = File(context.noBackupFilesDir, "sample")
    private val realState = File(context.noBackupFilesDir, "state")
    private val sampleState = File(context.noBackupFilesDir, "sample-state")
    private val deviceFile = File(context.noBackupFilesDir, "device")
    private val assets = context.assets
    private val zones by lazy { textOf("zone1970.tab") }
    private val oldZones by lazy { textOf("old_zones.txt") }

    private var real: Life? = null
    private var sample: Life? = null
    private var link: Link? = null
    private var assistant: Assistant? = null
    private var sampleAssistant: Assistant? = null

    @Synchronized
    fun real(): Life = real ?: open(realFolder, deviceName(), realState).also { real = it }

    @Synchronized
    fun link(): Link = link ?: openLink().also { link = it }

    @Synchronized
    fun assistant(): Assistant = assistant ?: Assistant.of(real(), link()).also { assistant = it }

    @Synchronized
    fun sampleAssistant(today: LocalDate): Assistant = sampleAssistant
        ?: Assistant.of(sample(today), Link.of(sampleFolder.path, SAMPLE, sampleState.path)).also { sampleAssistant = it }

    @Synchronized
    fun sample(today: LocalDate): Life = sample ?: openSample(today).also { sample = it }

    @Synchronized
    fun forgetSample() {
        sampleAssistant?.close()
        sampleAssistant = null
        sample?.close()
        sample = null
        sampleFolder.deleteRecursively()
        sampleState.deleteRecursively()
    }

    private fun open(folder: File, device: String, state: File): Life =
        Life.open(folder.path, device).also { it.keepStateIn(state.path, zones, oldZones) }

    private fun openLink(): Link {
        real()
        Network.lend(context)
        return Link.of(realFolder.path, deviceName(), realState.path)
    }

    private fun textOf(asset: String): String = assets.open(asset).bufferedReader().use { it.readText() }

    private fun openSample(today: LocalDate): Life {
        val life = open(sampleFolder, SAMPLE, sampleState)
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
