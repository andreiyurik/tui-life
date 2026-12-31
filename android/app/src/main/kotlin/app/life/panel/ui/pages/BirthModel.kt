package app.life.panel.ui.pages

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.life.core.Birth
import app.life.core.BirthQuestion
import app.life.core.Born
import app.life.core.Life
import app.life.core.LifeException
import app.life.panel.data.LifeDesk
import java.time.LocalDate
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

data class BirthState(val birth: Birth? = null, val typed: String = "", val problem: String? = null)

private val Birth.answer: String
    get() = when (at) {
        BirthQuestion.WHAT -> what
        BirthQuestion.BY_WHEN -> byWhen
        BirthQuestion.WHY -> why
        BirthQuestion.FIRST_STEP -> firstStep
    }

val Birth.isFirst: Boolean get() = number == 0

val Birth.isLast: Boolean get() = number == questions - 1

class BirthModel(private val desk: LifeDesk) : ViewModel() {
    private val states = MutableStateFlow(BirthState())
    private var typings = 0
    val state: StateFlow<BirthState> = states.asStateFlow()

    fun load() = turn { life, today -> life.birth(today) }

    fun answer(text: String) {
        val question = states.value.birth?.at ?: return
        val before = typings++
        states.update { it.copy(typed = text) }
        turn(typedBefore = before) { life, today -> life.answerBirth(question, text, today) }
    }

    fun chooseSign(sign: String) = turn { life, today -> life.chooseSign(sign, today) }

    fun goOn() {
        desk.once(BirthQuestion::class) { ask { life, today -> life.goOnWithBirth(today) } }
    }

    fun goBack(onLeft: () -> Unit) {
        if (states.value.birth?.isFirst == false) turn { life, today -> life.goBackInBirth(today) } else onLeft()
    }

    fun keep() {
        viewModelScope.launch {
            try {
                desk.ask { life, _ -> life.keepBirth() }
            } catch (error: LifeException.Refused) {
                desk.tell(error.reason)
            }
        }
    }

    fun begin(onBorn: (Born) -> Unit) {
        desk.carryOut(BirthModel::class, { life, today -> life.beginBigGoal(today) }, ::refuse, onBorn)
    }

    private fun refuse(reason: String) = turn(problem = reason) { life, today -> life.birth(today) }

    private fun turn(
        typedBefore: Int = typings,
        problem: String? = null,
        work: (Life, LocalDate) -> Birth,
    ) {
        viewModelScope.launch { ask(typedBefore, problem, work) }
    }

    private suspend fun ask(
        typedBefore: Int = typings,
        problem: String? = null,
        work: (Life, LocalDate) -> Birth,
    ) {
        try {
            val birth = desk.ask { life, moment -> work(life, moment.day) }
            states.update { shown ->
                val isStillTyped = shown.birth?.at == birth.at && typings != typedBefore
                BirthState(birth, if (isStillTyped) shown.typed else birth.answer, problem)
            }
        } catch (error: LifeException.Refused) {
            states.update { it.copy(problem = error.reason) }
        }
    }
}
