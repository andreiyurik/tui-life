package app.life.panel.ui.sheets

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.LifecycleStartEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.life.core.ChangeShown
import app.life.core.LifeException
import app.life.panel.LifeApp
import app.life.panel.data.Conversation
import app.life.panel.data.Settings
import app.life.panel.speech.Heard
import app.life.panel.speech.Listening
import app.life.panel.speech.Speech
import app.life.panel.speech.Way
import app.life.panel.speech.WhyNothing
import app.life.panel.speech.nameOfLanguage
import app.life.panel.ui.LifeActions
import app.life.panel.ui.Sheet
import app.life.panel.ui.Stop
import app.life.panel.ui.parts.ButtonLook
import app.life.panel.ui.parts.Buttons
import app.life.panel.ui.parts.Icons
import app.life.panel.ui.parts.LifeButton
import app.life.panel.ui.parts.LifeField
import app.life.panel.ui.parts.LinkButton
import app.life.panel.ui.parts.Picture
import app.life.panel.ui.parts.Problem
import app.life.panel.ui.parts.SheetTitle
import app.life.panel.ui.parts.inOneLine
import app.life.panel.ui.parts.missing
import app.life.panel.ui.parts.told
import app.life.panel.ui.parts.whoAnswers
import app.life.panel.ui.rememberMicrophoneQuestion
import app.life.panel.ui.theme.LifeTheme
import app.life.panel.ui.theme.Shape
import app.life.panel.ui.theme.Type
import java.time.LocalDate

private const val BARS = 33
private const val LOWEST_BAR = 0.12f
private const val NO_SPEECH = "This phone has no speech recognition. Write here."

private enum class Step { Listening, Consent, Words }

private class Hearing(private val speech: Speech, private val settings: Settings) {
    private var listening: Listening? = null
    private var knowsLanguage = true

    var step by mutableStateOf(Step.Words)
    var words by mutableStateOf("")
        private set
    var problem by mutableStateOf<String?>(null)
    var language by mutableStateOf(chosenLanguage())
        private set
    val levels = mutableStateListOf<Float>()
    val languages = speech.languages
    val canHear get() = speech.ways.isNotEmpty()
    val isOnThisPhone get() = way == Way.OnThisPhone

    private val way: Way?
        get() = speech.ways.firstOrNull { it != Way.OnThisPhone || knowsLanguage }

    private fun chosenLanguage(): String =
        speech.languages.run { find { it == settings.spokenLanguage } ?: firstOrNull() }.orEmpty()

    fun begin(askMicrophone: () -> Unit) {
        problem = null
        when {
            way == null -> {
                step = Step.Words
                problem = NO_SPEECH
            }
            way == Way.ThroughAService && !settings.allowsASpeechService -> step = Step.Consent
            else -> askMicrophone()
        }
    }

    fun listen(land: (String) -> Unit, goOn: () -> Unit) {
        val by = way ?: return
        cancel()
        words = ""
        levels.clear()
        step = Step.Listening
        listening = speech.listen(by, language) { heard ->
            when (heard) {
                is Heard.Loud -> {
                    levels.add(heard.level)
                    if (levels.size > BARS) levels.removeAt(0)
                }
                is Heard.Words -> {
                    words = heard.text
                    if (heard.areAll) end(land)
                }
                is Heard.Nothing -> {
                    val canTryTheService = heard.why == WhyNothing.NotThisLanguage && by == Way.OnThisPhone &&
                        Way.ThroughAService in speech.ways
                    if (words.isBlank()) problem = heard.why.told(nameOfLanguage(language))
                    end(land)
                    if (canTryTheService) {
                        knowsLanguage = false
                        goOn()
                    }
                }
            }
        }
    }

    fun finish() = listening?.finish()

    fun end(land: (String) -> Unit) {
        cancel()
        step = Step.Words
        if (words.isNotBlank()) land(words)
        words = ""
    }

    fun cancel() {
        listening?.cancel()
        listening = null
    }

    fun takeTheNextLanguage(goOn: () -> Unit) {
        language = languages[(languages.indexOf(language) + 1) % languages.size]
        settings.spokenLanguage = language
        knowsLanguage = true
        cancel()
        goOn()
    }

    fun allowTheService(goOn: () -> Unit) {
        settings.allowsASpeechService = true
        goOn()
    }
}

@Composable
fun SpeakSheet(sheet: Sheet.Speak, today: LocalDate, actions: LifeActions) {
    val desk = actions.desk
    val app = LocalContext.current.applicationContext as LifeApp
    val hearing = remember { Hearing(app.speech, desk.settings) }
    val corrected = sheet.corrects?.card
    val isTheDraft = rememberSaveable {
        corrected == null && (sheet.words.isEmpty() || desk.draft.isBlank() || desk.draft == sheet.words)
    }
    var typed by rememberSaveable {
        mutableStateOf(corrected?.let(desk::correctionOf) ?: sheet.words.ifEmpty { desk.draft })
    }
    var isSpoken by rememberSaveable { mutableStateOf(false) }
    var hasBegun by rememberSaveable { mutableStateOf(typed.isNotBlank()) }
    fun write(text: String) {
        typed = text
        if (isTheDraft) desk.draft = text
        corrected?.let { desk.keepCorrection(it, text) }
    }
    val land = { heard: String ->
        write(listOf(typed.trim(), heard).filter(String::isNotBlank).joinToString(" "))
        isSpoken = true
    }
    lateinit var begin: () -> Unit
    val askMicrophone = rememberMicrophoneQuestion { isAllowed ->
        if (isAllowed) hearing.listen(land) { begin() } else {
            hearing.step = Step.Words
            hearing.problem = WhyNothing.NotAllowed.told("")
        }
    }
    begin = { hearing.begin(askMicrophone) }
    LaunchedEffect(Unit) {
        if (!hasBegun) begin()
        hasBegun = true
    }
    LifecycleStartEffect(hearing) {
        onStopOrDispose { if (hearing.step == Step.Listening) hearing.end(land) }
    }
    when (hearing.step) {
        Step.Listening -> ListeningNow(hearing, typed, begin)
        Step.Consent -> AboutTheService(hearing, begin)
        Step.Words -> YourWords(sheet, typed, isSpoken, hearing, today, actions, ::write, begin)
    }
}

@Composable
private fun ListeningNow(hearing: Hearing, before: String, begin: () -> Unit) {
    val palette = LifeTheme.palette
    Row(verticalAlignment = Alignment.CenterVertically) {
        Text("Listening", Modifier.weight(1f).semantics { heading() }, style = Type.title, color = palette.bright)
        if (hearing.languages.size > 1) {
            val name = nameOfLanguage(hearing.language)
            LinkButton(name, { hearing.takeTheNextLanguage(begin) }, spoken = "Language: $name. Change")
        }
    }
    val words = listOf(before, hearing.words).filter(String::isNotBlank).joinToString(" ")
    Text(
        words.ifEmpty { "Say what to do" },
        Modifier.semantics { liveRegion = LiveRegionMode.Polite },
        style = Type.question,
        color = if (words.isEmpty()) palette.muted else palette.bright,
    )
    Loudness(hearing.levels)
    Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
        Box(
            Modifier
                .clip(Shape.round)
                .background(palette.accent)
                .clickable(role = Role.Button) { hearing.finish() }
                .size(88.dp)
                .semantics { contentDescription = "I have said it" },
            contentAlignment = Alignment.Center,
        ) { Picture(Icons.Stop, palette.onAccent, size = 36.dp) }
    }
    Text(
        if (hearing.isOnThisPhone) "The sound stays on this phone and is not kept."
        else "The speech service of this phone may send the sound out. Life keeps none of it.",
        style = Type.note,
        color = palette.muted,
    )
    LinkButton("Cancel", { hearing.cancel(); hearing.step = Step.Words }, Modifier.fillMaxWidth())
}

@Composable
private fun Loudness(levels: List<Float>) {
    val color = LifeTheme.palette.accent
    Canvas(Modifier.fillMaxWidth().height(56.dp)) {
        val step = size.width / BARS
        repeat(BARS) { place ->
            val level = levels.getOrElse(levels.size - BARS + place) { 0f }.coerceAtLeast(LOWEST_BAR)
            val bar = Size(step / 2, size.height * level)
            val corner = CornerRadius(step / 4)
            drawRoundRect(color, Offset(step * place + step / 4, (size.height - bar.height) / 2), bar, corner)
        }
    }
}

@Composable
private fun AboutTheService(hearing: Hearing, begin: () -> Unit) {
    val palette = LifeTheme.palette
    SheetTitle("Your voice may leave this phone")
    Text(
        "This phone cannot turn ${nameOfLanguage(hearing.language)} speech into words by itself. " +
            "Its speech service can, and it may send the sound to its maker. Life keeps no sound.",
        style = Type.body,
        color = palette.text,
    )
    LifeButton("Use the speech service", { hearing.allowTheService(begin) }, Modifier.fillMaxWidth(), icon = Icons.Mic)
    LifeButton("Write instead", { hearing.step = Step.Words }, Modifier.fillMaxWidth(), ButtonLook.Line, Icons.Pen)
}

private data class Read(val words: String, val alone: List<ChangeShown>?)

@Composable
private fun YourWords(
    sheet: Sheet.Speak,
    typed: String,
    isSpoken: Boolean,
    hearing: Hearing,
    today: LocalDate,
    actions: LifeActions,
    onWrite: (String) -> Unit,
    onSpeak: () -> Unit,
) {
    val desk = actions.desk
    val conversation by desk.asked.conversation.collectAsStateWithLifecycle()
    val partner by desk.laptops.partner.collectAsStateWithLifecycle()
    val laptop = partner.laptop?.name?.takeIf { !desk.visit.isInSamples }
    var read by remember { mutableStateOf(Read("", null)) }
    LaunchedEffect(typed, isSpoken) {
        val alone = try {
            if (typed.isBlank()) null else desk.askTheAssistant { it, moment -> it.understand(typed, isSpoken, moment) }
        } catch (_: LifeException.Refused) {
            null
        }
        read = Read(typed, alone)
    }
    val refuse = { reason: String -> hearing.problem = reason }
    fun leaveTheWords() {
        onWrite("")
        sheet.corrects?.let { old ->
            desk.asked.act(old) { answerCard(old.request, old.card, isYes = false, sawWhole = true) }
        }
    }
    fun save(seen: List<ChangeShown>) = desk.letTheAssistant(
        Sheet.Speak::class,
        { leaveTheWords(); actions.route.close() },
        refuse,
    ) { it, moment -> it.saveAsUnderstood(typed, isSpoken, seen, moment) }
    fun send() = desk.asked.send(typed, { leaveTheWords(); actions.route.go(Stop.Asked) }, refuse)
    fun keep() = actions.add(typed.lines().joinToString(" ") { it.trim() }.trim(), today, ::leaveTheWords, refuse)

    val alone = read.alone
    val isReady = typed.isNotBlank() && read.words == typed
    SheetTitle(if (sheet.corrects != null) "Say it better" else if (isSpoken) "You said" else "Ask")
    LifeField(
        typed,
        { hearing.problem = null; onWrite(it) },
        label = "Your words",
        placeholder = "Move the dentist to Friday",
        minHeight = 96.dp,
        opensKeyboard = !isSpoken,
    )
    Problem(hearing.problem)
    if (typed.isNotBlank()) {
        when {
            alone != null -> alone.forEach { change ->
                PreviewCard(Icons.Check, change.name, change.rows.joinToString(", ") { it.inOneLine })
            }
            laptop != null -> Receiver(conversation, laptop)
            else -> PreviewCard(Icons.Check, "A task for today", whyATask(desk.visit.isInSamples))
        }
    }
    Buttons { each ->
        if (hearing.canHear) {
            val verb = if (typed.isBlank()) "Speak" else "Say more"
            LifeButton(verb, onSpeak, each, ButtonLook.Line, Icons.Mic)
        }
        val (name, icon) = when {
            alone != null -> "Save" to Icons.Check
            laptop != null -> "Send" to Icons.Laptop
            else -> "Keep as a task" to Icons.Check
        }
        val goOn: () -> Unit = {
            when {
                !isReady -> Unit
                alone != null -> save(alone)
                laptop != null -> send()
                else -> keep()
            }
        }
        LifeButton(name, goOn, each, icon = icon, isEnabled = typed.isNotBlank())
    }
    if (laptop != null && alone == null && typed.isNotBlank() && sheet.corrects == null) {
        LinkButton("Keep as a task instead", { if (isReady) keep() }, Modifier.fillMaxWidth())
    }
}

private fun whyATask(isInSamples: Boolean) =
    if (isInSamples) "The assistant does not work with sample data" else "To ask an assistant, join your laptop in the menu"

@Composable
private fun Receiver(conversation: Conversation, laptop: String) {
    val who = whoAnswers(conversation.destination, laptop)
    PreviewCard(Icons.Laptop, who.title, who.next)
    conversation.missing(laptop)?.let { missing ->
        val next = missing.command?.let { "Your words wait. Run \u201C$it\u201D there." } ?: missing.next
        Text("${missing.title}. $next", style = Type.note, color = LifeTheme.palette.warn)
    }
}
