package app.life.panel

import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

private val ColorOrTextSize = Regex("""Color\(0x|[0-9]\.sp\b""")

class OneSourceTest {
    @Test
    fun coloursAndTextSizesLiveOnlyInTheTheme() {
        val sources = File("src/main/kotlin").walk().filter { it.extension == "kt" }.toList()
        assertTrue(sources.size > 20)
        val strays = sources.filter { "/theme/" !in it.path && ColorOrTextSize.containsMatchIn(it.readText()) }
        assertEquals(emptyList<File>(), strays)
    }
}
