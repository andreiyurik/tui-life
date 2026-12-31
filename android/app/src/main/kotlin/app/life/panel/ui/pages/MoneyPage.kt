package app.life.panel.ui.pages

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import app.life.core.AccountLine
import app.life.core.BillLine
import app.life.core.MoneyPage
import app.life.panel.ui.LifeActions
import app.life.panel.ui.draw.River
import app.life.panel.ui.parts.ActionRow
import app.life.panel.ui.parts.AskToWrite
import app.life.panel.ui.parts.FactRow
import app.life.panel.ui.parts.Icons
import app.life.panel.ui.parts.LinesOf
import app.life.panel.ui.parts.PageBody
import app.life.panel.ui.parts.PageHead
import app.life.panel.ui.parts.Picture
import app.life.panel.ui.parts.Rule
import app.life.panel.ui.parts.SectionHead
import app.life.panel.ui.parts.ahead
import app.life.panel.ui.theme.LifeTheme
import app.life.panel.ui.theme.Size
import app.life.panel.ui.theme.Space
import app.life.panel.ui.theme.TextNoLargerThan
import app.life.panel.ui.theme.Type
import java.time.LocalDate

private const val LARGEST_TOTAL = 1.2f
private const val DAYS_TO_WARN = 1L

@Composable
fun ColumnScope.MoneyPage(money: MoneyPage, today: LocalDate, actions: LifeActions) {
    val palette = LifeTheme.palette
    PageHead("Money", actions::back) {
        Text(money.month, Modifier.padding(end = Space.gap), style = Type.strong, color = palette.muted)
    }
    PageBody {
        if (money.hasMoved) {
            Total(money)
            if (money.branches.isNotEmpty()) River(money.sources, money.branches)
            money.withoutRate?.let {
                Text(it, Modifier.padding(horizontal = Space.side), style = Type.note, color = palette.warn)
            }
        } else {
            AskToWrite("What did you spend last?", actions)
        }
        if (money.bills.isNotEmpty()) {
            SectionHead("Coming payments")
            LinesOf(money.bills) { BillRow(it, today, actions) }
        }
        if (money.accounts.isNotEmpty()) AllYouOwn(money.netWorth, money.accounts)
    }
}

@Composable
private fun Total(money: MoneyPage) {
    val palette = LifeTheme.palette
    Column(Modifier.padding(horizontal = Space.side).padding(bottom = Space.gap)) {
        TextNoLargerThan(LARGEST_TOTAL) { Text(money.figure.value, style = Type.total, color = palette.bright) }
        Text(money.figure.told, style = Type.body, color = palette.text)
    }
}

@Composable
private fun BillRow(bill: BillLine, today: LocalDate, actions: LifeActions) {
    ActionRow(
        bill.title,
        "Paid",
        { actions.pay(bill.reference, bill.next) },
        note = bill.next.ahead(today),
        isUrgent = bill.daysLeft <= DAYS_TO_WARN,
        amount = bill.amount,
        reference = bill.reference,
    )
}

@Composable
private fun AllYouOwn(netWorth: String, accounts: List<AccountLine>) {
    val palette = LifeTheme.palette
    var isOpen by rememberSaveable { mutableStateOf(false) }
    Rule(Modifier.padding(top = Space.small))
    Row(
        Modifier
            .fillMaxWidth()
            .clickable(role = Role.Button) { isOpen = !isOpen }
            .semantics { stateDescription = if (isOpen) "open" else "closed" }
            .heightIn(min = Space.row)
            .padding(horizontal = Space.side),
        horizontalArrangement = Arrangement.spacedBy(Space.small),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text("All you own", Modifier.weight(1f), style = Type.strong, color = palette.bright)
        Text(netWorth, style = Type.sum, color = palette.bright)
        Picture(if (isOpen) Icons.Down else Icons.Next, palette.muted, size = Size.smallIcon)
    }
    if (isOpen) LinesOf(accounts) { FactRow(it.title, it.balance) }
}
