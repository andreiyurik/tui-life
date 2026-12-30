package app.life.panel

import app.life.panel.ui.theme.Day
import app.life.panel.ui.theme.Night
import app.life.panel.ui.theme.Palette
import app.life.panel.ui.theme.contrast
import org.junit.Assert.assertTrue
import org.junit.Test

private const val READABLE = 4.5f
private const val VISIBLE = 3f

class PaletteTest {
    private fun checkEveryTextIsReadable(palette: Palette) {
        val texts = with(palette) {
            mapOf(
                "text" to text, "bright" to bright, "muted" to muted, "accent" to accent,
                "good" to good, "warn" to warn, "cool" to cool, "bad" to bad, "gold" to goldText,
            )
        }
        texts.forEach { (name, color) ->
            listOf(palette.base, palette.raised).forEach { ground ->
                assertTrue("$name has ${color.contrast(ground)}", color.contrast(ground) >= READABLE)
            }
        }
        listOf(palette.bright, palette.text).forEach {
            assertTrue(it.contrast(palette.selection) >= READABLE)
        }
        assertTrue("accent on selection", palette.accent.contrast(palette.selection) >= VISIBLE)
        assertTrue("text on accent", palette.onAccent.contrast(palette.accent) >= READABLE)
        palette.hues.forEachIndexed { number, hue ->
            assertTrue("sign $number", hue.contrast(palette.base) >= VISIBLE)
        }
    }

    @Test
    fun everyTextIsReadableAtNight() = checkEveryTextIsReadable(Night)

    @Test
    fun everyTextIsReadableByDay() = checkEveryTextIsReadable(Day)
}
