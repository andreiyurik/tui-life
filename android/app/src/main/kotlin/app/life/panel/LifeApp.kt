package app.life.panel

import android.app.Application
import app.life.panel.data.LifeDesk
import app.life.panel.data.Settings
import app.life.panel.data.Vault
import app.life.panel.reminder.Reminders
import app.life.panel.speech.PhoneSpeech
import app.life.panel.speech.Speech
import app.life.panel.sync.Rounds
import app.life.panel.ui.draw.Pictures
import app.life.panel.ui.parts.LinesToStartWith
import java.time.LocalDate
import java.time.ZonedDateTime
import kotlin.concurrent.thread

class LifeApp : Application() {
    lateinit var vault: Vault
    lateinit var settings: Settings
    lateinit var desk: LifeDesk
    var speech: Speech = PhoneSpeech(this)
    var now: () -> ZonedDateTime = ZonedDateTime::now

    override fun onCreate() {
        super.onCreate()
        begin()
        thread {
            LinesToStartWith
            Pictures.signs
        }
    }

    fun begin() {
        vault = Vault(this)
        settings = Settings(this)
        desk = LifeDesk(vault, settings, Reminders(this), Rounds(this)) { now() }
    }

    fun today(): LocalDate = now().toLocalDate()
}
