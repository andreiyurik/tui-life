package app.life.panel

import app.life.panel.scan.CodeReader
import com.google.zxing.BarcodeFormat
import com.google.zxing.qrcode.QRCodeWriter
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

private const val WIDTH = 1280
private const val HEIGHT = 720
private const val ROW = 1344
private const val SIDE = 360
private const val DARK: Byte = 30
private const val BRIGHT: Byte = 110

class CodeReaderTest {
    private val code = "LIFE:" + "YBNDRFG8EJKMCPQXOT1UWISZA345H769".repeat(2) + "/" + "0123456789ABCDEF".repeat(2) +
        "/192.168.1.5:41234/10.0.0.2:41234"

    private fun picture(isOnItsSide: Boolean): ByteArray {
        val dots = QRCodeWriter().encode(code, BarcodeFormat.QR_CODE, SIDE, SIDE)
        val seen = ByteArray(ROW * HEIGHT) { BRIGHT }
        for (y in 0 until SIDE) for (x in 0 until SIDE) {
            val isDot = if (isOnItsSide) dots[y, SIDE - 1 - x] else dots[x, y]
            if (isDot) seen[(y + 180) * ROW + x + 460] = DARK
        }
        return seen
    }

    @Test
    fun theCodeOfTheLaptopIsReadHoweverThePhoneIsHeld() = listOf(false, true).forEach { isOnItsSide ->
        assertEquals(code, CodeReader().read(picture(isOnItsSide), ROW, WIDTH, HEIGHT))
    }

    @Test
    fun aPictureWithoutACodeIsNothing() =
        assertNull(CodeReader().read(ByteArray(ROW * HEIGHT) { BRIGHT }, ROW, WIDTH, HEIGHT))
}
