package app.life.panel.ui.pages

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.life.core.Birth
import app.life.core.BirthQuestion
import app.life.core.Life
import app.life.core.LifeException
import app.life.panel.data.LifeDesk
import java.time.LocalDate
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

data class BirthState(val birth: Birth? = null, val problem: String? = null)

val Birth.answer: String
    get() = when (at) {
        BirthQuestion.WHAT -> what
        BirthQuestion.BY_WHEN -> byWhen
        BirthQuestion.WHY -> why
        BirthQuestion.FIRST_STEP -> firstStep
    }

val Birth.isLast: Boolean get() = number == questions - 1

class BirthModel(private val desk: LifeDesk) : ViewModel() {
    private val states = MutableStateFlow(BirthState())
    val state: StateFlow<BirthState> = states.asStateFlow()

    fun load() = change { life, today -> life.birth(today) }

    fun answer(question: BirthQuestion, text: String) =
        change { life, today -> life.answerBirth(question, text, today) }

    fun chooseSign(sign: String) = change { life, today -> life.chooseSign(sign, today) }

    fun goOn() = change { life, today -> life.goOnWithBirth(today) }

    fun goBack(onLeft: () -> Unit) {
        viewModelScope.launch {
            val before = desk.ask { life, moment -> life.goBackInBirth(moment.day) }
            if (before == null) onLeft() else states.value = BirthState(before)
        }
    }

    fun keep() {
        viewModelScope.launch { desk.ask { life, _ -> life.keepBirth() } }
    }

    fun begin(onBorn: (String) -> Unit) {
        var goal = ""
        desk.act(onDone = { onBorn(goal) }, onRefused = ::refuse, isQuiet = true) { life, today ->
            val born = life.beginBigGoal(today)
            goal = born.goal
            born.said
        }
    }

    private fun refuse(reason: String) {
        viewModelScope.launch {
            val birth = desk.ask { life, moment -> life.birth(moment.day) }
            states.value = BirthState(birth, reason)
        }
    }

    private fun change(work: (Life, LocalDate) -> Birth) {
        viewModelScope.launch {
            try {
                states.value = BirthState(desk.ask { life, moment -> work(life, moment.day) })
            } catch (error: LifeException.Refused) {
                states.update { it.copy(problem = error.reason) }
            }
        }
    }
}
