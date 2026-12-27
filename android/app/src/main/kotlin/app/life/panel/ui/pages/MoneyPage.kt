package app.life.panel.ui.pages

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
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
import androidx.compose.ui.unit.dp
import app.life.core.AccountLine
import app.life.core.BillLine
import app.life.core.BudgetLine
import app.life.core.MoneyFlow
import app.life.core.MoneyPage
import app.life.core.TransactionLine
import app.life.panel.ui.parts.ActionText
import app.life.panel.ui.parts.Bar
import app.life.panel.ui.parts.ExampleRow
import app.life.panel.ui.parts.Hint
import app.life.panel.ui.parts.LineChart
import app.life.panel.ui.parts.PageList
import app.life.panel.ui.parts.PageTitle
import app.life.panel.ui.parts.Panel
import app.life.panel.ui.parts.SidePadding
import app.life.panel.ui.parts.Spread
import app.life.panel.ui.parts.TouchHeight
import app.life.panel.ui.parts.ahead
import app.life.panel.ui.parts.monthName
import app.life.panel.ui.parts.shortDay
import app.life.panel.ui.theme.LifeTheme
import java.time.LocalDate

private const val FIRST_SHOWN = 8
private const val SOON_DAYS = 3
private const val LEAST_CHART_POINTS = 2

@Composable
fun MoneyPage(money: MoneyPage, today: LocalDate, onType: (String) -> Unit, onPay: (BillLine) -> Unit) {
    PageList {
        item(key = "title") { PageTitle("Money") }
        if (money.accounts.isNotEmpty()) item(key = "worth") { WorthPanel(money) }
        item(key = "accounts") { AccountsPanel(money.accounts, onType) }
        item(key = "budgets") { BudgetsPanel(money, today, onType) }
        item(key = "bills") { BillsPanel(money.bills, today, onType, onPay) }
        item(key = "recent") { RecentPanel(money.recent, onType) }
    }
}

@Composable
private fun WorthPanel(money: MoneyPage) {
    val palette = LifeTheme.palette
    val color = if (money.isGrowing) palette.good else palette.warn
    Panel("Net worth", aside = money.monthChange?.let { "$it this month" }, asideColor = color) {
        Column(Modifier.padding(horizontal = SidePadding), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(
                "${money.netWorth} ${money.currency}",
                style = LifeTheme.type.displaySmall,
                color = palette.bright,
            )
            if (money.history.size >= LEAST_CHART_POINTS) {
                LineChart(money.history, palette.cool, "Net worth over time, now ${money.netWorth}")
                val first = money.history.first().day
                Spread(
                    start = { Small(first.shortDay()) },
                    end = { Small("today") },
                )
            }
            Spread(
                start = { Text("in ${money.income}", style = LifeTheme.type.bodyMedium, color = palette.good) },
                end = { Text("out ${money.spent}", style = LifeTheme.type.bodyMedium, color = palette.text) },
            )
        }
    }
}

@Composable
private fun Small(text: String) = Text(text, style = LifeTheme.type.bodySmall, color = LifeTheme.palette.muted)

@Composable
private fun AccountsPanel(accounts: List<AccountLine>, onType: (String) -> Unit) {
    val palette = LifeTheme.palette
    Panel("Accounts", aside = if (accounts.isEmpty()) null else "tap to update") {
        if (accounts.isEmpty()) {
            ExampleRow("balance bank 900 usd", "adds an account and what is on it") { onType("balance bank 900 usd") }
        }
        accounts.forEach { account ->
            Spread(
                Modifier
                    .clickable(onClickLabel = "update the balance", role = Role.Button) {
                        onType("balance ${account.name} ")
                    }
                    .heightIn(min = TouchHeight)
                    .padding(horizontal = SidePadding, vertical = 6.dp),
                start = {
                    Column {
                        Text(account.title, style = LifeTheme.type.bodyLarge, color = palette.text)
                        Small(account.kind)
                    }
                },
                end = {
                    Text(
                        account.balance,
                        style = LifeTheme.type.bodyLarge,
                        color = if (account.isDebt) palette.warn else palette.bright,
                    )
                },
            )
        }
    }
}

@Composable
private fun BudgetsPanel(money: MoneyPage, today: LocalDate, onType: (String) -> Unit) {
    Panel("Spent in ${today.monthName()}", aside = money.leftPerDay?.let { "$it a day left" }) {
        if (money.budgets.isEmpty()) {
            ExampleRow("budget food 400 usd", "a monthly limit") { onType("budget food 400 usd") }
        }
        money.budgets.forEach { BudgetRow(it, money.monthPassed) }
        money.untracked?.let { Hint("$it not written down") }
    }
}

@Composable
private fun BudgetRow(budget: BudgetLine, monthPassed: Double) {
    val palette = LifeTheme.palette
    val share = budget.share
    val color = when {
        budget.isOver -> palette.warn
        else -> palette.good
    }
    Column(
        Modifier
            .fillMaxWidth()
            .semantics(mergeDescendants = true) {}
            .padding(horizontal = SidePadding, vertical = 8.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Spread(
            start = { Text(budget.title, style = LifeTheme.type.bodyLarge, color = palette.text) },
            end = {
                Text(
                    listOfNotNull(budget.spent, budget.budget).joinToString(" of "),
                    style = LifeTheme.type.bodyMedium,
                    color = if (budget.isOver) palette.warn else palette.text,
                )
            },
        )
        if (share != null) Bar(share, color, expected = monthPassed)
    }
}

@Composable
private fun BillsPanel(
    bills: List<BillLine>,
    today: LocalDate,
    onType: (String) -> Unit,
    onPay: (BillLine) -> Unit,
) {
    Panel("Coming payments") {
        if (bills.isEmpty()) {
            ExampleRow("bill Rent 800 usd monthly @01-05", "a payment that repeats") {
                onType("bill Rent 800 usd monthly @01-05")
            }
        }
        bills.forEach { bill -> BillRow(bill, today) { onPay(bill) } }
    }
}

@Composable
private fun BillRow(bill: BillLine, today: LocalDate, onPay: () -> Unit) {
    val palette = LifeTheme.palette
    Row(
        Modifier.fillMaxWidth().padding(start = SidePadding, end = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Spread(
            Modifier.weight(1f).padding(vertical = 6.dp).semantics(mergeDescendants = true) {},
            start = {
                Column {
                    Text(bill.title, style = LifeTheme.type.bodyLarge, color = palette.text)
                    Text(
                        "${bill.next.shortDay()}, ${bill.next.ahead(today)}",
                        style = LifeTheme.type.bodySmall,
                        color = if (bill.daysLeft <= SOON_DAYS) palette.warn else palette.muted,
                    )
                }
            },
            end = {
                Column(horizontalAlignment = Alignment.End) {
                    Text(bill.amount, style = LifeTheme.type.bodyLarge, color = palette.text)
                    Small(bill.often)
                }
            },
        )
        ActionText("Paid", Modifier.semantics(mergeDescendants = true) {}, onClick = onPay)
    }
}

@Composable
private fun RecentPanel(recent: List<TransactionLine>, onType: (String) -> Unit) {
    var showsAll by rememberSaveable { mutableStateOf(false) }
    Panel("Latest") {
        if (recent.isEmpty()) {
            ExampleRow("coffee 4 usd #food", "an expense") { onType("coffee 4 usd #food") }
        }
        recent.take(if (showsAll) recent.size else FIRST_SHOWN).forEach { TransactionRow(it) }
        if (recent.size > FIRST_SHOWN) {
            ActionText(if (showsAll) "Show less" else "Show more", Modifier.padding(horizontal = 4.dp)) {
                showsAll = !showsAll
            }
        }
    }
}

@Composable
private fun TransactionRow(transaction: TransactionLine) {
    val palette = LifeTheme.palette
    Spread(
        Modifier
            .semantics(mergeDescendants = true) {}
            .padding(horizontal = SidePadding, vertical = 6.dp),
        start = {
            Column {
                Text(transaction.text, style = LifeTheme.type.bodyLarge, color = palette.text)
                Small(listOfNotNull(transaction.day.shortDay(), transaction.category).joinToString(" · "))
            }
        },
        end = {
            Text(
                transaction.amount,
                style = LifeTheme.type.bodyLarge,
                color = when (transaction.flow) {
                    MoneyFlow.INCOME -> palette.good
                    MoneyFlow.EXPENSE -> palette.text
                    MoneyFlow.TRANSFER -> palette.muted
                },
            )
        },
    )
}
