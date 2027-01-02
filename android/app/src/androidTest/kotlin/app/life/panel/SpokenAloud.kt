package app.life.panel

import app.life.panel.speech.Heard
import app.life.panel.speech.Listening
import app.life.panel.speech.Speech
import app.life.panel.speech.Way

class SpokenAloud(
    override val ways: List<Way> = listOf(Way.OnThisPhone),
    override val languages: List<String> = listOf("en-GB"),
) : Speech {
    private var tell: ((Heard) -> Unit)? = null
    val asked = mutableListOf<Pair<Way, String>>()
    val isListening get() = tell != null

    override fun listen(way: Way, language: String, tell: (Heard) -> Unit): Listening {
        asked += way to language
        this.tell = tell
        return object : Listening {
            override fun finish() = Unit
            override fun cancel() {
                this@SpokenAloud.tell = null
            }
        }
    }

    fun hear(heard: Heard) = tell?.invoke(heard)

    fun say(words: String) = hear(Heard.Words(words, areAll = true))
}
