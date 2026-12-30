package app.life.panel.ui.theme

import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.ui.unit.dp

object Space {
    val tiny = 4.dp
    val small = 8.dp
    val gap = 12.dp
    val wide = 16.dp
    val side = 20.dp
    val touch = 48.dp
    val row = 58.dp
    val underNotice = 88.dp
    val button = 56.dp
    val line = 1.dp
    val widest = 600.dp
}

object Shape {
    val card = RoundedCornerShape(28.dp)
    val sheet = RoundedCornerShape(topStart = 28.dp, topEnd = 28.dp)
    val box = RoundedCornerShape(18.dp)
    val field = RoundedCornerShape(16.dp)
    val round = CircleShape
}
