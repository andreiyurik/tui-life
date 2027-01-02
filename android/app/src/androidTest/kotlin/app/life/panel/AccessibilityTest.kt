package app.life.panel

import org.junit.Rule
import org.junit.Test

class AccessibilityTest {
    private val phone = Phone()

    @get:Rule
    val rules = phone.rules

    @Test
    fun everyActionIsLargeEnoughAndHasALabel() {
        phone.showSamples()
        phone.see("Needs you")
        phone.checkActions("Today")
        phone.tap("Another one")
        phone.see("What is the one thing now?")
        phone.checkActions("Choose")
        phone.closeSheet()
        phone.tapNamed("More")
        phone.see("Sun times for")
        phone.checkActions("Menu")
        phone.tap("Sun times for")
        phone.see("Where are you?")
        phone.checkActions("Place")
        phone.closeSheet()
        mapOf("Days" to "Add on this day", "Money" to "All you own", "Health" to "Add weight").forEach { (page, sign) ->
            phone.goTab("Today")
            phone.go(page)
            phone.see(sign)
            phone.checkActions(page)
        }
        phone.tap("Add weight")
        phone.see("Save")
        phone.checkActions("Measure")
        phone.closeSheet()
        phone.goTab("Today")
        phone.go("Books and films")
        phone.tap("Dune")
        phone.see("Book by")
        phone.checkActions("Item")
        phone.closeSheet()
        phone.goTab("Today")
        phone.tap("Back up the photos")
        phone.see("Drop")
        phone.checkActions("Entry")
        phone.tap("Move")
        phone.see("Next Monday")
        phone.checkActions("Move")
        phone.closeSheet()
        phone.goTab("Goals")
        phone.see("Ride across all Japan")
        phone.checkActions("Goals")
        phone.tap("Live from my own product")
        phone.see("Milestones")
        phone.checkActions("Goal")
        phone.tapNamed("Back")
        phone.tap("Ride across all Japan")
        phone.tap("I am at the top")
        phone.see("Reached on")
        phone.checkActions("Victory")
        phone.tap("To the mountains")
        phone.tap("New goal")
        phone.see("What do you want?")
        phone.checkActions("New goal")
        phone.tap("Change the sign")
        phone.see("Choose a sign")
        phone.checkActions("Signs")
    }

    @Test
    fun theWayToTheLaptopIsLargeEnoughAndHasLabels() {
        phone.launch()
        phone.checkActions("Empty Today")
        phone.tap("Join the laptop")
        phone.see("Have the same data on both")
        phone.checkActions("Laptop")
        phone.tap("Type the code")
        phone.see("The long code is under the picture")
        phone.checkActions("Type the code")
    }
}
