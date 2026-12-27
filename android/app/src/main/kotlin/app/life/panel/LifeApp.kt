package app.life.panel

import android.app.Application
import app.life.panel.data.Settings
import app.life.panel.data.Vault
import java.time.LocalDate

class LifeApp : Application() {
    lateinit var vault: Vault
    lateinit var settings: Settings
    var today: () -> LocalDate = LocalDate::now

    override fun onCreate() {
        super.onCreate()
        begin()
    }

    fun begin() {
        vault = Vault(this)
        settings = Settings(this)
    }
}
