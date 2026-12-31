package app.life.panel.data

import app.life.core.Laptop
import app.life.core.Life
import app.life.core.LinkInterface
import app.life.core.LinkException
import app.life.panel.sync.Rounds
import java.time.LocalDate
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Deferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

sealed interface Joining {
    data object NotYet : Joining
    data object Trying : Joining
    data object Done : Joining
    data class Refused(val why: LinkException) : Joining
}

data class Partner(
    val laptop: Laptop? = null,
    val waiting: List<String> = emptyList(),
    val trouble: LinkException? = null,
    val isLookedFor: Boolean = false,
    val joining: Joining = Joining.NotYet,
) {
    val hasWaiting get() = laptop != null && waiting.isNotEmpty()
}

class LaptopDesk(
    private val scope: CoroutineScope,
    private val rounds: Rounds,
    private val link: () -> LinkInterface,
    private val showWhatCame: suspend () -> Unit,
) {
    private val partnerNow = MutableStateFlow(Partner())
    private var meeting: Deferred<Boolean>? = null
    private var isWantedAgain = false

    val partner: StateFlow<Partner> = partnerNow.asStateFlow()

    fun look(life: Life, today: LocalDate) {
        val before = partnerNow.value.laptop
        try {
            val laptop = link().laptop()
            val waiting = laptop?.let { life.waiting(it, today) }.orEmpty()
            if (laptop != null && before == null) rounds.begin()
            partnerNow.update {
                it.copy(laptop = laptop, waiting = waiting, trouble = it.trouble.takeIf { laptop != null })
            }
        } catch (error: LinkException) {
            partnerNow.update { it.copy(trouble = error) }
        }
    }

    suspend fun meet(): Boolean = withContext(Dispatchers.Main.immediate) {
        val running = meeting?.takeIf { it.isActive }
        if (running != null) isWantedAgain = true
        (running ?: scope.async { meetWhileWanted() }.also { meeting = it }).await()
    }

    fun lookForIt() {
        if (partnerNow.value.isLookedFor) return
        partnerNow.update { it.copy(isLookedFor = true) }
        scope.launch {
            meet()
            partnerNow.update { it.copy(isLookedFor = false) }
        }
    }

    fun beginJoining() = partnerNow.update {
        if (it.joining == Joining.Trying) it else it.copy(joining = Joining.NotYet)
    }

    fun join(code: String) {
        val before = partnerNow.value
        if (before.joining == Joining.Trying) return
        partnerNow.update { it.copy(joining = Joining.Trying) }
        scope.launch {
            val refusal = troubleOf { it.join(code) }
            showWhatCame()
            partnerNow.update {
                val isJoined = refusal == null || (before.laptop == null && it.laptop != null)
                if (isJoined) it.copy(joining = Joining.Done, trouble = refusal)
                else it.copy(joining = Joining.Refused(refusal))
            }
        }
    }

    fun forget() {
        scope.launch {
            val trouble = troubleOf(LinkInterface::forget)
            if (trouble == null) rounds.end()
            partnerNow.value = Partner(trouble = trouble)
            showWhatCame()
        }
    }

    fun leave() {
        if (partnerNow.value.hasWaiting) rounds.soon()
    }

    private suspend fun meetWhileWanted(): Boolean {
        do {
            isWantedAgain = false
            val trouble = troubleOf(LinkInterface::sync)
            partnerNow.update { it.copy(trouble = trouble) }
            showWhatCame()
        } while (isWantedAgain)
        return partnerNow.value.trouble == null
    }

    private suspend fun troubleOf(talk: (LinkInterface) -> Unit): LinkException? = withContext(Dispatchers.IO) {
        try {
            talk(link())
            null
        } catch (error: LinkException) {
            error
        }
    }
}
