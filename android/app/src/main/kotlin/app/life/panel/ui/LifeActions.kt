package app.life.panel.ui

import androidx.compose.runtime.MutableState
import app.life.core.BigGoalLine
import app.life.core.Care
import app.life.core.HabitLine
import app.life.core.ItemLine
import app.life.core.Measured
import app.life.core.MilestoneLine
import app.life.core.Shelf
import app.life.core.StepBack
import app.life.panel.data.LifeDesk
import app.life.panel.ui.pages.Answers
import java.time.LocalDate

class LifeActions(
    val desk: LifeDesk,
    val route: Route,
    val unsavedAnswers: MutableState<Answers?>,
    val remind: (Boolean) -> Unit,
) {
    fun back(step: () -> Unit = route::back) {
        desk.once(Route::class) { step() }
    }

    fun finish(reference: String, isDone: Boolean) =
        desk.letGo(reference, route::close) { life, today -> life.markEntry(reference, isDone, today) }

    fun press(habit: HabitLine) {
        val isAPortion = habit.progress != null
        desk.act(if (isAPortion) Any() else habit.reference) { life, today ->
            life.pressHabit(habit.reference, habit.doneToday, today)
        }
    }

    fun pay(bill: String, due: LocalDate) = desk.letGo(bill) { life, today -> life.pay(bill, due, today) }

    fun move(reference: String, day: LocalDate) =
        desk.act(reference, route::close) { life, today -> life.moveEntry(reference, day, today) }

    fun putOff(reference: String) =
        desk.letGo(reference) { life, today -> life.moveEntry(reference, today.plusDays(1), today) }

    fun chooseOne(reference: String) =
        desk.letGo(reference, route::close) { life, today -> life.chooseOneThing(reference, today) }

    fun rename(reference: String, text: String, onRefused: (String) -> Unit) =
        desk.act(reference, route::close, onRefused) { life, _ -> life.renameEntry(reference, text) }

    fun drop(reference: String) =
        desk.act(reference, route::close) { life, _ -> life.dropEntry(reference) }

    fun finish(milestone: MilestoneLine, goal: BigGoalLine) = desk.act(milestone.reference) { life, today ->
        life.markMilestone(goal.reference, milestone.reference, !milestone.isDone, today)
    }

    fun reachTheTop(goal: BigGoalLine) = desk.carryOut(
        Stop.Victory::class,
        { life, today -> life.reachBigGoal(goal.reference, today) },
        onRefused = desk::tell,
    ) { said ->
        route.toGoals(Stop.Victory(goal.reference, (said.back as? StepBack.Undo)?.change))
    }

    fun put(item: ItemLine, shelf: Shelf) =
        desk.letGo(item.reference, route::close) { life, today -> life.putItem(item.reference, shelf, today) }

    fun add(text: String, planned: LocalDate, onAdded: () -> Unit = {}, onRefused: (String) -> Unit) =
        desk.act(Sheet.Write::class, { onAdded(); route.close() }, onRefused) { life, today -> life.add(text, planned, today) }

    fun addStep(goal: BigGoalLine, text: String, onRefused: (String) -> Unit) =
        desk.act(Sheet.Write::class, route::close, onRefused) { life, today ->
            life.addStep(goal.reference, text, today)
        }

    fun measure(measured: Measured, onRefused: (String) -> Unit) =
        desk.act(Sheet.Measure::class, route::close, onRefused) { life, today ->
            life.measure(listOf(measured), today)
        }

    fun choosePlace(name: String) = desk.act(Sheet.Place, route::close) { life, _ -> life.choosePlace(name) }

    fun review(answers: Answers, onRefused: (String) -> Unit) =
        desk.act(Stop.Review, ::leaveReview, onRefused) { life, _ ->
            life.writeReview(answers.week, answers.wentWell, answers.change, answers.focus)
        }

    private fun leaveReview() {
        unsavedAnswers.value = null
        route.back()
    }

    fun joinByCamera() = goToTheCode(Stop.Scan)

    fun joinByTyping(isWithoutCamera: Boolean = false) = goToTheCode(Stop.TypeCode(isWithoutCamera))

    private fun goToTheCode(way: Stop) {
        desk.laptops.beginJoining()
        route.go(way)
    }

    fun forgetLaptop() {
        route.close()
        desk.laptops.forget()
    }

    fun openEntry(reference: String) = route.open(Sheet.Entry(reference))

    fun take(care: Care) = when (care) {
        is Care.Pay -> pay(care.bill, care.due)
        is Care.Reached -> desk.letGo(care.goal) { life, today -> life.reachGoal(care.goal, today) }
        is Care.Type -> route.open(Sheet.Write(care.words))
        is Care.Measure -> route.open(Sheet.Measure(care.name))
        Care.Review -> route.go(Stop.Review)
        Care.Money -> route.go(Stop.Money)
    }
}

val Care.subject: String?
    get() = when (this) {
        is Care.Pay -> bill
        is Care.Reached -> goal
        else -> null
    }

val Care.verb: String
    get() = when (this) {
        is Care.Pay -> "Paid"
        is Care.Reached -> "Mark as reached"
        is Care.Measure -> "Measure"
        is Care.Type, Care.Review -> "Write"
        Care.Money -> "Look"
    }
