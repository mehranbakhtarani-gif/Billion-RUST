use std::collections::BTreeSet;

use crate::{
    account::{AccountGroup, ChartOfAccounts},
    journal::JournalStatus,
    ledger::{DraftPolicy, LedgerEntry, LedgerEntryKind, TrialBalanceReport, TrialBalanceRow},
    money::{Currency, Money, MoneyError},
};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FinancialStatementMapping {
    /// Account roots whose descendants represent cash, bank, petty-cash or POS balances.
    pub cash_and_bank_roots: BTreeSet<String>,
    /// Account roots classified as non-current assets (including contra-asset accounts).
    pub non_current_asset_roots: BTreeSet<String>,
    /// Account roots classified as non-current liabilities.
    pub non_current_liability_roots: BTreeSet<String>,
    /// Expense account roots classified as cost of goods sold.
    pub cost_of_goods_sold_roots: BTreeSet<String>,
    /// Revenue account roots classified as sales returns and allowances.
    pub sales_return_roots: BTreeSet<String>,
}

impl FinancialStatementMapping {
    pub fn add_cash_and_bank_root(&mut self, code: impl Into<String>) { self.cash_and_bank_roots.insert(code.into()); }
    pub fn add_non_current_asset_root(&mut self, code: impl Into<String>) { self.non_current_asset_roots.insert(code.into()); }
    pub fn add_non_current_liability_root(&mut self, code: impl Into<String>) { self.non_current_liability_roots.insert(code.into()); }
    pub fn add_cost_of_goods_sold_root(&mut self, code: impl Into<String>) { self.cost_of_goods_sold_roots.insert(code.into()); }
    pub fn add_sales_return_root(&mut self, code: impl Into<String>) { self.sales_return_roots.insert(code.into()); }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FinancialStatementError {
    Money(MoneyError),
    MissingOrInactiveMappingAccount { code: String },
    MappingGroupMismatch { code: String, expected: AccountGroup, actual: AccountGroup },
    UnknownTrialBalanceAccount { code: String },
    TrialBalanceGroupMismatch { code: String },
    CurrencyOrScaleMismatch,
    DateRangeMismatch,
}

impl From<MoneyError> for FinancialStatementError {
    fn from(value: MoneyError) -> Self { Self::Money(value) }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BalanceSheet {
    pub current_assets: Money,
    pub non_current_assets: Money,
    pub total_assets: Money,
    pub current_liabilities: Money,
    pub non_current_liabilities: Money,
    pub total_liabilities: Money,
    pub equity_before_income: Money,
    pub current_period_income: Money,
    pub total_equity: Money,
    /// Assets minus liabilities and equity. A balanced statement is exactly zero.
    pub difference: Money,
    pub is_balanced: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfitAndLoss {
    pub gross_revenue: Money,
    pub sales_returns: Money,
    pub net_revenue: Money,
    pub cost_of_goods_sold: Money,
    pub gross_profit: Money,
    pub operating_expenses: Money,
    pub net_income: Money,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CashFlowSummary {
    pub opening_cash_and_bank: Money,
    pub total_inflow: Money,
    pub total_outflow: Money,
    pub net_change: Money,
    pub closing_cash_and_bank: Money,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FinancialStatementsReport {
    pub date_from: crate::date::JalaliDate,
    pub date_to: crate::date::JalaliDate,
    pub currency: Currency,
    pub balance_sheet: BalanceSheet,
    pub profit_and_loss: ProfitAndLoss,
    pub cash_flow: CashFlowSummary,
}

fn zero(currency: Currency, scale: u8) -> Result<Money, FinancialStatementError> {
    Ok(Money::new(0, currency, scale)?)
}

fn add(target: &mut Money, value: Money) -> Result<(), FinancialStatementError> {
    *target = target.checked_add(value)?;
    Ok(())
}

fn net_debit(row: &TrialBalanceRow) -> Result<Money, FinancialStatementError> {
    Ok(row.closing_debit.checked_sub(row.closing_credit)?)
}

fn net_credit(row: &TrialBalanceRow) -> Result<Money, FinancialStatementError> {
    Ok(row.closing_credit.checked_sub(row.closing_debit)?)
}

fn is_under_root(code: &str, roots: &BTreeSet<String>, chart: &ChartOfAccounts) -> bool {
    let mut current = Some(code);
    while let Some(candidate) = current {
        if roots.contains(candidate) { return true; }
        current = chart.get(candidate).and_then(|account| account.parent_code.as_deref());
    }
    false
}

fn validate_roots(
    roots: &BTreeSet<String>,
    expected: AccountGroup,
    chart: &ChartOfAccounts,
) -> Result<(), FinancialStatementError> {
    for raw in roots {
        let code = raw.trim();
        let account = chart.get(code).filter(|account| account.active)
            .ok_or_else(|| FinancialStatementError::MissingOrInactiveMappingAccount { code: code.to_owned() })?;
        if account.group != expected {
            return Err(FinancialStatementError::MappingGroupMismatch {
                code: code.to_owned(), expected, actual: account.group,
            });
        }
    }
    Ok(())
}

/// Computes Balance Sheet, Profit & Loss and cash/bank movement from the GL only.
/// Classification is driven by the typed chart of accounts and explicit mapping roots;
/// account-code prefixes and account-title heuristics are deliberately not used.
pub fn compute_financial_statements(
    trial_balance: &TrialBalanceReport,
    performance_trial_balance: Option<&TrialBalanceReport>,
    entries: &[LedgerEntry<'_>],
    chart: &ChartOfAccounts,
    mapping: &FinancialStatementMapping,
    drafts: DraftPolicy,
) -> Result<FinancialStatementsReport, FinancialStatementError> {
    if let Some(performance) = performance_trial_balance {
        if performance.currency != trial_balance.currency || performance.scale != trial_balance.scale {
            return Err(FinancialStatementError::CurrencyOrScaleMismatch);
        }
        if performance.date_from != trial_balance.date_from || performance.date_to != trial_balance.date_to {
            return Err(FinancialStatementError::DateRangeMismatch);
        }
    }

    validate_roots(&mapping.cash_and_bank_roots, AccountGroup::Asset, chart)?;
    validate_roots(&mapping.non_current_asset_roots, AccountGroup::Asset, chart)?;
    validate_roots(&mapping.non_current_liability_roots, AccountGroup::Liability, chart)?;
    validate_roots(&mapping.cost_of_goods_sold_roots, AccountGroup::Expense, chart)?;
    validate_roots(&mapping.sales_return_roots, AccountGroup::Revenue, chart)?;

    let currency = trial_balance.currency;
    let scale = trial_balance.scale;
    let mut current_assets = zero(currency, scale)?;
    let mut non_current_assets = zero(currency, scale)?;
    let mut current_liabilities = zero(currency, scale)?;
    let mut non_current_liabilities = zero(currency, scale)?;
    let mut equity_before_income = zero(currency, scale)?;
    let mut balance_sheet_income = zero(currency, scale)?;
    let mut opening_cash_and_bank = zero(currency, scale)?;
    let mut closing_cash_and_bank = zero(currency, scale)?;

    for row in &trial_balance.rows {
        let account = chart.get(&row.account_code)
            .filter(|account| account.active)
            .ok_or_else(|| FinancialStatementError::UnknownTrialBalanceAccount { code: row.account_code.clone() })?;
        if account.group != row.account_group {
            return Err(FinancialStatementError::TrialBalanceGroupMismatch { code: row.account_code.clone() });
        }
        let debit = net_debit(row)?;
        let credit = net_credit(row)?;
        match account.group {
            AccountGroup::Asset => {
                if is_under_root(&row.account_code, &mapping.non_current_asset_roots, chart) {
                    add(&mut non_current_assets, debit)?;
                } else {
                    add(&mut current_assets, debit)?;
                }
                if is_under_root(&row.account_code, &mapping.cash_and_bank_roots, chart) {
                    add(&mut opening_cash_and_bank, row.opening_debit.checked_sub(row.opening_credit)?)?;
                    add(&mut closing_cash_and_bank, debit)?;
                }
            }
            AccountGroup::Liability => {
                if is_under_root(&row.account_code, &mapping.non_current_liability_roots, chart) {
                    add(&mut non_current_liabilities, credit)?;
                } else {
                    add(&mut current_liabilities, credit)?;
                }
            }
            AccountGroup::Equity => add(&mut equity_before_income, credit)?,
            AccountGroup::Revenue => {
                if is_under_root(&row.account_code, &mapping.sales_return_roots, chart) {
                    balance_sheet_income = balance_sheet_income.checked_sub(debit)?;
                } else {
                    add(&mut balance_sheet_income, credit)?;
                }
            }
            AccountGroup::Expense => balance_sheet_income = balance_sheet_income.checked_sub(debit)?,
        }
    }

    let pnl_rows = performance_trial_balance.unwrap_or(trial_balance);
    let mut gross_revenue = zero(currency, scale)?;
    let mut sales_returns = zero(currency, scale)?;
    let mut cost_of_goods_sold = zero(currency, scale)?;
    let mut operating_expenses = zero(currency, scale)?;
    for row in &pnl_rows.rows {
        let account = chart.get(&row.account_code)
            .filter(|account| account.active)
            .ok_or_else(|| FinancialStatementError::UnknownTrialBalanceAccount { code: row.account_code.clone() })?;
        if account.group != row.account_group {
            return Err(FinancialStatementError::TrialBalanceGroupMismatch { code: row.account_code.clone() });
        }
        match account.group {
            AccountGroup::Revenue => {
                if is_under_root(&row.account_code, &mapping.sales_return_roots, chart) {
                    add(&mut sales_returns, net_debit(row)?)?;
                } else {
                    add(&mut gross_revenue, net_credit(row)?)?;
                }
            }
            AccountGroup::Expense => {
                if is_under_root(&row.account_code, &mapping.cost_of_goods_sold_roots, chart) {
                    add(&mut cost_of_goods_sold, net_debit(row)?)?;
                } else {
                    add(&mut operating_expenses, net_debit(row)?)?;
                }
            }
            _ => {}
        }
    }

    let net_revenue = gross_revenue.checked_sub(sales_returns)?;
    let gross_profit = net_revenue.checked_sub(cost_of_goods_sold)?;
    let net_income = gross_profit.checked_sub(operating_expenses)?;
    let total_assets = current_assets.checked_add(non_current_assets)?;
    let total_liabilities = current_liabilities.checked_add(non_current_liabilities)?;
    let total_equity = equity_before_income.checked_add(balance_sheet_income)?;
    let difference = total_assets.checked_sub(total_liabilities)?.checked_sub(total_equity)?;

    let mut total_inflow = zero(currency, scale)?;
    let mut total_outflow = zero(currency, scale)?;
    for entry in entries {
        let journal = entry.journal;
        if (drafts == DraftPolicy::Exclude && journal.status == JournalStatus::Draft)
            || entry.kind != LedgerEntryKind::Regular
            || journal.date < trial_balance.date_from
            || journal.date > trial_balance.date_to
        { continue; }
        for line in &journal.lines {
            if is_under_root(line.account_code.trim(), &mapping.cash_and_bank_roots, chart) {
                add(&mut total_inflow, line.debit)?;
                add(&mut total_outflow, line.credit)?;
            }
        }
    }
    let net_change = total_inflow.checked_sub(total_outflow)?;

    Ok(FinancialStatementsReport {
        date_from: trial_balance.date_from,
        date_to: trial_balance.date_to,
        currency,
        balance_sheet: BalanceSheet {
            current_assets, non_current_assets, total_assets, current_liabilities,
            non_current_liabilities, total_liabilities, equity_before_income,
            current_period_income: balance_sheet_income, total_equity, difference,
            is_balanced: difference.is_zero(),
        },
        profit_and_loss: ProfitAndLoss {
            gross_revenue, sales_returns, net_revenue, cost_of_goods_sold,
            gross_profit, operating_expenses, net_income,
        },
        cash_flow: CashFlowSummary {
            opening_cash_and_bank, total_inflow, total_outflow, net_change, closing_cash_and_bank,
        },
    })
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        account::{Account, AccountLevel, AccountNormalSide},
        date::JalaliDate,
        journal::{JournalEntry, JournalLine},
        ledger::{TrialBalanceRow},
    };

    fn m(units: i128) -> Money { Money::new(units, Currency::Irr, 0).unwrap() }
    fn account(code: &str, parent: Option<&str>, group: AccountGroup) -> Account {
        Account {
            code: code.into(), title: code.into(),
            level: if parent.is_some() { AccountLevel::General } else { AccountLevel::Group },
            parent_code: parent.map(str::to_owned), group,
            normal_side: if matches!(group, AccountGroup::Asset | AccountGroup::Expense) {
                AccountNormalSide::Debit
            } else { AccountNormalSide::Credit },
            requires_party: false, active: true,
        }
    }
    fn chart() -> ChartOfAccounts {
        ChartOfAccounts::new(vec![
            account("1", None, AccountGroup::Asset),
            account("11", Some("1"), AccountGroup::Asset),
            account("12", Some("1"), AccountGroup::Asset),
            account("13", Some("1"), AccountGroup::Asset),
            account("2", None, AccountGroup::Liability),
            account("21", Some("2"), AccountGroup::Liability),
            account("22", Some("2"), AccountGroup::Liability),
            account("3", None, AccountGroup::Equity),
            account("31", Some("3"), AccountGroup::Equity),
            account("4", None, AccountGroup::Revenue),
            account("41", Some("4"), AccountGroup::Revenue),
            account("42", Some("4"), AccountGroup::Revenue),
            account("5", None, AccountGroup::Expense),
            account("51", Some("5"), AccountGroup::Expense),
            account("52", Some("5"), AccountGroup::Expense),
        ]).unwrap()
    }
    fn row(code: &str, group: AccountGroup, od: i128, oc: i128, td: i128, tc: i128) -> TrialBalanceRow {
        let opening_net = od - oc;
        let closing_net = opening_net + td - tc;
        TrialBalanceRow {
            account_code: code.into(), account_title: code.into(), account_group: group,
            opening_debit: m(opening_net.max(0)), opening_credit: m((-opening_net).max(0)),
            turnover_debit: m(td), turnover_credit: m(tc),
            closing_debit: m(closing_net.max(0)), closing_credit: m((-closing_net).max(0)),
        }
    }
    fn report(rows: Vec<TrialBalanceRow>) -> TrialBalanceReport {
        TrialBalanceReport {
            date_from: JalaliDate::parse("1404/09/01").unwrap(),
            date_to: JalaliDate::parse("1404/09/30").unwrap(),
            currency: Currency::Irr, scale: 0, rows,
            total_opening_debit: m(0), total_opening_credit: m(0),
            total_turnover_debit: m(0), total_turnover_credit: m(0),
            total_closing_debit: m(0), total_closing_credit: m(0),
        }
    }
    fn mapping() -> FinancialStatementMapping {
        let mut m = FinancialStatementMapping::default();
        m.add_cash_and_bank_root("11");
        m.add_non_current_asset_root("13");
        m.add_non_current_liability_root("22");
        m.add_cost_of_goods_sold_root("51");
        m.add_sales_return_root("42");
        m
    }
    fn journal() -> JournalEntry {
        JournalEntry {
            id: "cash-movement".into(), document_number: "C-1".into(),
            date: JalaliDate::parse("1404/09/10").unwrap(), description: String::new(),
            status: JournalStatus::Posted,
            lines: vec![
                JournalLine { account_code: "11".into(), description: String::new(),
                    debit: m(200), credit: m(0), party_id: None, cost_center_id: None, project_id: None },
                JournalLine { account_code: "12".into(), description: String::new(),
                    debit: m(0), credit: m(200), party_id: None, cost_center_id: None, project_id: None },
                JournalLine { account_code: "11".into(), description: String::new(),
                    debit: m(0), credit: m(50), party_id: None, cost_center_id: None, project_id: None },
                JournalLine { account_code: "21".into(), description: String::new(),
                    debit: m(50), credit: m(0), party_id: None, cost_center_id: None, project_id: None },
            ],
        }
    }

    #[test]
    fn computes_balanced_statements_from_typed_chart_and_gl() {
        let tb = report(vec![
            row("11", AccountGroup::Asset, 350, 0, 200, 50),
            row("12", AccountGroup::Asset, 0, 0, 600, 0),
            row("13", AccountGroup::Asset, 0, 0, 500, 0),
            row("21", AccountGroup::Liability, 0, 0, 0, 200),
            row("22", AccountGroup::Liability, 0, 0, 0, 100),
            row("31", AccountGroup::Equity, 0, 0, 0, 300),
            row("41", AccountGroup::Revenue, 0, 0, 0, 1200),
            row("42", AccountGroup::Revenue, 0, 0, 100, 0),
            row("51", AccountGroup::Expense, 0, 0, 50, 0),
            row("52", AccountGroup::Expense, 0, 0, 50, 0),
        ]);
        let j = journal();
        let entries = [LedgerEntry { journal: &j, kind: LedgerEntryKind::Regular }];
        let result = compute_financial_statements(&tb, None, &entries, &chart(), &mapping(), DraftPolicy::Exclude).unwrap();
        assert!(result.balance_sheet.is_balanced);
        assert_eq!(result.balance_sheet.total_assets.units(), 1600);
        assert_eq!(result.balance_sheet.total_liabilities.units(), 300);
        assert_eq!(result.balance_sheet.total_equity.units(), 1300);
        assert_eq!(result.profit_and_loss.net_revenue.units(), 1100);
        assert_eq!(result.profit_and_loss.net_income.units(), 1000);
        assert_eq!(result.cash_flow.opening_cash_and_bank.units(), 350);
        assert_eq!(result.cash_flow.total_inflow.units(), 200);
        assert_eq!(result.cash_flow.total_outflow.units(), 50);
        assert_eq!(result.cash_flow.closing_cash_and_bank.units(), 500);
    }

    #[test]
    fn rejects_mapping_roots_with_wrong_account_group() {
        let mut invalid = mapping();
        invalid.add_cost_of_goods_sold_root("41");
        let tb = report(vec![]);
        assert!(matches!(
            compute_financial_statements(&tb, None, &[], &chart(), &invalid, DraftPolicy::Exclude),
            Err(FinancialStatementError::MappingGroupMismatch { .. })
        ));
    }
}
