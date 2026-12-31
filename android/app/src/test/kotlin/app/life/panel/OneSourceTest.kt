package app.life.panel

import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

private val ColorOrTextSize = Regex("""Color\(0x|[0-9]\.sp\b""")
private val Spacing = Regex("""(padding|spacedBy|PaddingValues)\([^)]*[0-9]\.dp""")

class OneSourceTest {
    private fun straysOf(pattern: Regex): List<File> {
        val sources = File("src/main/kotlin").walk().filter { it.extension == "kt" }.toList()
        assertTrue(sources.size > 20)
        return sources.filter { "/theme/" !in it.path && pattern.containsMatchIn(it.readText()) }
    }

    @Test
    fun coloursAndTextSizesLiveOnlyInTheTheme() = assertEquals(emptyList<File>(), straysOf(ColorOrTextSize))

    @Test
    fun paddingsAndGapsLiveOnlyInTheTheme() = assertEquals(emptyList<File>(), straysOf(Spacing))
}
