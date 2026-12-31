package app.life.panel.data

import android.content.Context

object Network {
    init {
        System.loadLibrary("life_mobile")
    }

    external fun lend(context: Context)
}
