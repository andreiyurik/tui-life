package app.life.panel.ui

import app.life.core.BigGoalLine
import app.life.core.Care
import app.life.core.HabitLine
import app.life.core.ItemLine
import app.life.core.Measured
import app.life.core.MilestoneLine
import app.life.core.Shelf
import app.life.core.StepLine
import app.life.panel.data.LifeDesk
import app.life.panel.ui.pages.Answers
import java.time.LocalDate

private const val THE_ONE_THING = "the one thing"

class LifeActions(val desk: LifeDesk, val route: Route, val remind: (Boolean) -> Unit) {
    fun finish(reference: String) = finish(reference, reference)

    fun finishTheOneThing(reference: String) = finish(THE_ONE_THING, reference)

    fun finishStep(step: StepLine, goal: BigGoalLine) = finish(goal.reference, step.reference)

    private fun finish(what: String, reference: String) =
        desk.act(what) { life, today -> life.finishOrReopen(reference, today) }

    fun press(habit: HabitLine) {
        val isAPortion = habit.progress != null
        desk.act(if (isAPortion) Any() else habit.reference) { life, today -> life.pressHabit(habit.reference, today) }
    }

    fun pay(bill: String, due: LocalDate) = desk.act(Care.Pay::class) { life, today -> life.pay(bill, due, today) }

    fun move(reference: String, day: LocalDate) =
        desk.act(reference, route::close) { life, today -> life.moveEntry(reference, day, today) }

    fun putOff(reference: String) =
        desk.act(THE_ONE_THING) { life, today -> life.moveEntry(reference, today.plusDays(1), today) }

    fun chooseOne(reference: String) =
        desk.act(THE_ONE_THING, route::close) { life, today -> life.chooseOneThing(reference, today) }

    fun rename(reference: String, text: String, onRefused: (String) -> Unit) =
        desk.act(reference, route::close, onRefused) { life, _ -> life.renameEntry(reference, text) }

    fun drop(reference: String) =
        desk.act(reference, route::close) { life, _ -> life.dropEntry(reference) }

    fun finish(milestone: MilestoneLine, goal: BigGoalLine) = desk.act(milestone.reference) { life, today ->
        life.finishMilestone(goal.reference, milestone.reference, today)
    }

    fun put(item: ItemLine, shelf: Shelf) =
        desk.act(Shelf::class, route::close) { life, today -> life.putItem(item.reference, shelf, today) }

    fun add(text: String, planned: LocalDate, onRefused: (String) -> Unit) =
        desk.act(Sheet.Write::class, route::close, onRefused) { life, today -> life.add(text, planned, today) }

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
        desk.act(Stop.Review, route::back, onRefused) { life, _ ->
            life.writeReview(answers.week, answers.wentWell, answers.change, answers.focus)
        }

    fun openEntry(reference: String) = route.open(Sheet.Entry(reference))

    fun take(care: Care) = when (care) {
        is Care.Pay -> pay(care.bill, care.due)
        is Care.Reached -> desk.act(care.goal) { life, today -> life.reachGoal(care.goal, today) }
        is Care.Type -> route.open(Sheet.Write(care.words))
        is Care.Measure -> route.open(Sheet.Measure(care.name))
        Care.Review -> route.go(Stop.Review)
        Care.Money -> route.go(Stop.Money)
    }
}

val Care.verb: String
    get() = when (this) {
        is Care.Pay -> "Paid"
        is Care.Reached -> "Mark as reached"
        is Care.Measure -> "Measure"
        is Care.Type, Care.Review -> "Write"
        Care.Money -> "Look"
    }
