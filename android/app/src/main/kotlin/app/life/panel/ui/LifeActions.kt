package app.life.panel.ui

import app.life.core.BigGoalLine
import app.life.core.Care
import app.life.core.HabitLine
import app.life.core.ItemLine
import app.life.core.MilestoneLine
import app.life.core.Shelf
import app.life.panel.data.LifeDesk
import java.time.LocalDate

class LifeActions(val desk: LifeDesk, val route: Route, val remind: (Boolean) -> Unit) {
    fun finish(reference: String) = desk.act { life, today -> life.finishOrReopen(reference, today) }

    fun press(habit: HabitLine) = desk.act { life, today -> life.pressHabit(habit.reference, today) }

    fun pay(bill: String, due: LocalDate) = desk.act { life, today -> life.pay(bill, due, today) }

    fun move(reference: String, day: LocalDate) =
        desk.act(route::close) { life, today -> life.moveEntry(reference, day, today) }

    fun putOff(reference: String) =
        desk.act { life, today -> life.moveEntry(reference, today.plusDays(1), today) }

    fun chooseOne(reference: String) =
        desk.act(route::close) { life, today -> life.chooseOneThing(reference, today) }

    fun finish(milestone: MilestoneLine, goal: BigGoalLine) =
        desk.act { life, today -> life.finishMilestone(goal.reference, milestone.reference, today) }

    fun put(item: ItemLine, shelf: Shelf) =
        desk.act(route::close) { life, today -> life.putItem(item.reference, shelf, today) }

    fun openEntry(reference: String) = route.open(Sheet.Entry(reference))

    fun take(care: Care) = when (care) {
        is Care.Pay -> pay(care.bill, care.due)
        is Care.Reached -> desk.act { life, today -> life.reachGoal(care.goal, today) }
        is Care.Type -> route.open(Sheet.Write(care.words))
        is Care.Measure -> route.open(Sheet.Measure(care.name))
        Care.Review -> route.go(Stop.Review)
        Care.Money -> route.go(Stop.Money)
    }
}

val Care.verb: String
    get() = when (this) {
        is Care.Pay -> "Paid"
        is Care.Reached -> "Reached"
        is Care.Measure -> "Measure"
        is Care.Type, Care.Review -> "Write"
        Care.Money -> "Look"
    }
