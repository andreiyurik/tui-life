package app.life.panel

import java.io.IOException
import java.net.InetSocketAddress
import java.net.Socket
import java.time.LocalDate

private const val HOST_OF_THE_EMULATOR = "10.0.2.2"
private const val PORT = 8790
const val ANSWERS_WITHIN = 40_000L

object SampleLaptop {
    fun ask(vararg words: String): String = Socket().use { socket ->
        socket.connect(InetSocketAddress(HOST_OF_THE_EMULATOR, PORT), 2_000)
        socket.getOutputStream().write((words.joinToString("\t") + "\n").toByteArray())
        socket.getInputStream().bufferedReader().readLine()
    }

    fun isThere(): Boolean = try {
        ask("fresh") == "fresh"
    } catch (_: IOException) {
        false
    }

    fun add(text: String, day: LocalDate) = ask("run", "add", "$text @$day")

    fun has(text: String) = ask("has", text) == "yes"
}
