package app.life.panel.ui.parts

import app.life.core.AskedLine
import app.life.core.Destination
import app.life.core.LinkException
import app.life.core.RequestState
import app.life.core.RowShown
import app.life.panel.data.Conversation
import app.life.panel.speech.WhyNothing

const val OPEN_LIFE = "life"

private const val WAITS_HERE = "Your words wait on this phone. "
private const val CHOOSE_THERE = "Open Life there and press c: it asks who should answer."

val RequestState.told: String
    get() = when (this) {
        RequestState.WaitsForTheLaptop -> "Waiting for the laptop"
        RequestState.WaitsForLifeToOpen -> "Waiting for Life to open on the laptop"
        RequestState.WaitsForItsTurn -> "Next in line"
        RequestState.NobodyIsChosen -> "Nobody is chosen to answer"
        is RequestState.LimitOfTheDay -> "Waiting for tomorrow"
        is RequestState.GoesElsewhere -> "May it be sent on?"
        RequestState.WaitsForSomethingNew -> "Waiting for something this app does not know"
        RequestState.Working -> "Working on it"
        RequestState.WaitsForYourYes -> "Needs your answer"
        RequestState.Stopping -> "Stopping"
        RequestState.Done -> "Done"
        RequestState.Failed -> "Not done"
        RequestState.Stopped -> "Stopped"
        RequestState.CutOff -> "Cut off"
        RequestState.TooOld -> "No answer within a week"
        RequestState.LeftWithAnotherLaptop -> "Left with the laptop you had before"
        RequestState.Lost -> "The laptop does not know it any more"
    }

val RequestState.next: String?
    get() = when (this) {
        RequestState.NobodyIsChosen -> "On the laptop: $CHOOSE_THERE"
        is RequestState.LimitOfTheDay ->
            "The laptop takes ${most ?: "only so many"} requests a day from the phone. " +
                "For more, open Settings there: Requests from your phone."
        is RequestState.GoesElsewhere -> "What you ask $goes."
        RequestState.WaitsForSomethingNew -> "Update this app to see it."
        RequestState.LeftWithAnotherLaptop -> "It may still be done there."
        RequestState.Lost -> "It may have been done. Look before you ask again."
        else -> null
    }

val RequestState.needsThePerson: Boolean
    get() = when (this) {
        RequestState.WaitsForYourYes, is RequestState.GoesElsewhere, RequestState.NobodyIsChosen -> true
        RequestState.Failed, RequestState.CutOff, RequestState.TooOld -> true
        RequestState.Lost, RequestState.LeftWithAnotherLaptop -> true
        else -> false
    }

fun Conversation.missing(laptop: String): Told? {
    val trouble = trouble
    val waits = if (lines.any(AskedLine::mayTakeBack)) WAITS_HERE else ""
    return when {
        trouble is LinkException.NotReachable -> Told(
            "$laptop is not reachable",
            waits + "It is off or away, or this is not running on it:",
            STAY_IN_SYNC,
        )
        trouble != null -> trouble.told(laptop)
        hasTalked && destination?.isOpen == false -> Told(
            "Life is closed on $laptop",
            "The laptop is connected, but only an open Life answers. ${waits}Open it there:",
            OPEN_LIFE,
        )
        else -> null
    }
}

fun whoAnswers(destination: Destination?, laptop: String): Told {
    val who = destination?.who
    return when {
        who != null -> Told("$who on $laptop", destination.whereWordsGo)
        destination?.isOpen == true -> Told("Nobody is chosen on $laptop yet", "$CHOOSE_THERE Until then your words wait on this phone.")
        else -> Told(
            "The assistant on $laptop",
            "Where your words go from there is not known yet. You are asked before they go further.",
        )
    }
}

private val Destination.whereWordsGo: String
    get() = "What you ask $goes" + if (hasNote) ", with your note about you." else "."

val RowShown.inOneLine: String
    get() = listOf(quiet.trim(), told).filter(String::isNotBlank).joinToString(" ")

val Destination.requestsToday: String?
    get() = mostADay?.let { "$usedToday of $it requests from this phone today" }

fun WhyNothing.told(language: String): String = when (this) {
    WhyNothing.Silence -> "Nothing was heard. Say it again, or write it."
    WhyNothing.NotAllowed -> "Life may not use the microphone. Allow it in the phone's settings, or write here."
    WhyNothing.NotThisLanguage -> "This phone cannot hear $language yet. Add it in the phone's speech settings, or write here."
    WhyNothing.NoNetwork -> "The speech service of this phone needs the internet. You can write here."
    WhyNothing.Busy -> "The speech service is busy. Say it again, or write it."
    WhyNothing.Other -> "The speech service stopped. Say it again, or write it."
}
