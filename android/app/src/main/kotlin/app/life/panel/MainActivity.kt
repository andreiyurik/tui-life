package app.life.panel

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import app.life.panel.ui.LifeScreen
import app.life.panel.ui.theme.LifeTheme

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        val desk = (application as LifeApp).desk
        setContent {
            LifeTheme { LifeScreen(desk) }
        }
    }
}
