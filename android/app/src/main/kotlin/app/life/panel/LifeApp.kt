package app.life.panel

import android.app.Application
import app.life.panel.data.LifeDesk
import app.life.panel.data.Settings
import app.life.panel.data.Vault
import app.life.panel.reminder.Reminders
import java.time.LocalDate
import java.time.ZonedDateTime

class LifeApp : Application() {
    lateinit var vault: Vault
    lateinit var settings: Settings
    lateinit var desk: LifeDesk
    var now: () -> ZonedDateTime = ZonedDateTime::now

    override fun onCreate() {
        super.onCreate()
        begin()
    }

    fun begin() {
        vault = Vault(this)
        settings = Settings(this)
        desk = LifeDesk(vault, settings, Reminders(this)) { now() }
    }

    fun today(): LocalDate = now().toLocalDate()
}
