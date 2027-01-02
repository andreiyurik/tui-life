package app.life.panel

import androidx.compose.ui.geometry.Size
import app.life.panel.ui.parts.SeenSoFar
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class SeenSoFarTest {
    private val card = Size(300f, 1000f)

    private fun after(vararg looks: Pair<Float, Float>) =
        SeenSoFar().apply { looks.forEach { (from, to) -> see(card, from, to) } }

    @Test
    fun aCardThatFitsIsSeenAtOnce() = assertTrue(after(0f to 1000f).isWhole)

    @Test
    fun aLongCardIsSeenOnlyWhenNothingWasJumpedOver() {
        assertFalse(after(0f to 400f).isWhole)
        assertFalse(after(0f to 400f, 600f to 1000f).isWhole)
        assertFalse(after(600f to 1000f).isWhole)
        assertTrue(after(0f to 400f, 300f to 700f, 600f to 1000f).isWhole)
        assertTrue(after(0f to 400f, 600f to 1000f, 300f to 700f, 600f to 1000f).isWhole)
    }

    @Test
    fun aCardThatGrewOrWasOutOfSightCountsAnew() {
        val seen = after(0f to 1000f)
        seen.see(Size(200f, 1500f), 0f, 1000f)
        assertFalse(seen.isWhole)
        assertFalse(after(0f to 0f, -50f to -50f).isWhole)
    }
}
