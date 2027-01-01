use accounting_domain::{account::AccountGroup, ledger::{TrialBalanceReport, TrialBalanceRow}, money::Money};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountGroupDto { Asset, Liability, Equity, Revenue, Expense }
impl From<AccountGroup> for AccountGroupDto {
    fn from(value: AccountGroup) -> Self { match value {
        AccountGroup::Asset => Self::Asset, AccountGroup::Liability => Self::Liability,
        AccountGroup::Equity => Self::Equity, AccountGroup::Revenue => Self::Revenue,
        AccountGroup::Expense => Self::Expense,
    }}
}

/// Exact, transport-neutral amount; never represented as a floating-point value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoneyDto { pub minor_units: i128, pub currency: String, pub scale: u8 }
impl From<Money> for MoneyDto {
    fn from(value: Money) -> Self { Self { minor_units: value.units(), currency: value.currency().code().to_owned(), scale: value.scale() } }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrialBalanceRowDto {
    pub account_code: String, pub account_title: String, pub account_group: AccountGroupDto,
    pub opening_debit: MoneyDto, pub opening_credit: MoneyDto,
    pub turnover_debit: MoneyDto, pub turnover_credit: MoneyDto,
    pub closing_debit: MoneyDto, pub closing_credit: MoneyDto,
}
impl From<TrialBalanceRow> for TrialBalanceRowDto {
    fn from(row: TrialBalanceRow) -> Self { Self {
        account_code: row.account_code, account_title: row.account_title, account_group: row.account_group.into(),
        opening_debit: row.opening_debit.into(), opening_credit: row.opening_credit.into(),
        turnover_debit: row.turnover_debit.into(), turnover_credit: row.turnover_credit.into(),
        closing_debit: row.closing_debit.into(), closing_credit: row.closing_credit.into(),
    }}
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrialBalanceReportDto {
    pub date_from: String, pub date_to: String, pub currency: String, pub scale: u8,
    pub rows: Vec<TrialBalanceRowDto>,
    pub total_opening_debit: MoneyDto, pub total_opening_credit: MoneyDto,
    pub total_turnover_debit: MoneyDto, pub total_turnover_credit: MoneyDto,
    pub total_closing_debit: MoneyDto, pub total_closing_credit: MoneyDto,
}
impl From<TrialBalanceReport> for TrialBalanceReportDto {
    fn from(report: TrialBalanceReport) -> Self { Self {
        date_from: report.date_from.format(), date_to: report.date_to.format(),
        currency: report.currency.code().to_owned(), scale: report.scale,
        rows: report.rows.into_iter().map(Into::into).collect(),
        total_opening_debit: report.total_opening_debit.into(), total_opening_credit: report.total_opening_credit.into(),
        total_turnover_debit: report.total_turnover_debit.into(), total_turnover_credit: report.total_turnover_credit.into(),
        total_closing_debit: report.total_closing_debit.into(), total_closing_credit: report.total_closing_credit.into(),
    }}
}


use accounting_domain::{
    financial_statements::FinancialStatementsReport,
    subsidiary_reconciliation::{ControlAccountSide, PartyReconciliationRow, ReconciliationSourceLine, SubsidiaryReconciliationReport},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BalanceSheetDto {
    pub current_assets: MoneyDto, pub non_current_assets: MoneyDto, pub total_assets: MoneyDto,
    pub current_liabilities: MoneyDto, pub non_current_liabilities: MoneyDto, pub total_liabilities: MoneyDto,
    pub equity_before_income: MoneyDto, pub current_period_income: MoneyDto, pub total_equity: MoneyDto,
    pub difference: MoneyDto, pub is_balanced: bool,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfitAndLossDto {
    pub gross_revenue: MoneyDto, pub sales_returns: MoneyDto, pub net_revenue: MoneyDto,
    pub cost_of_goods_sold: MoneyDto, pub gross_profit: MoneyDto,
    pub operating_expenses: MoneyDto, pub net_income: MoneyDto,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CashFlowSummaryDto {
    pub opening_cash_and_bank: MoneyDto, pub total_inflow: MoneyDto, pub total_outflow: MoneyDto,
    pub net_change: MoneyDto, pub closing_cash_and_bank: MoneyDto,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FinancialStatementsReportDto {
    pub date_from: String, pub date_to: String, pub currency: String,
    pub balance_sheet: BalanceSheetDto, pub profit_and_loss: ProfitAndLossDto,
    pub cash_flow: CashFlowSummaryDto,
}
impl From<FinancialStatementsReport> for FinancialStatementsReportDto {
    fn from(r: FinancialStatementsReport) -> Self {
        Self {
            date_from: r.date_from.format(), date_to: r.date_to.format(), currency: r.currency.code().to_owned(),
            balance_sheet: BalanceSheetDto {
                current_assets:r.balance_sheet.current_assets.into(), non_current_assets:r.balance_sheet.non_current_assets.into(),
                total_assets:r.balance_sheet.total_assets.into(), current_liabilities:r.balance_sheet.current_liabilities.into(),
                non_current_liabilities:r.balance_sheet.non_current_liabilities.into(), total_liabilities:r.balance_sheet.total_liabilities.into(),
                equity_before_income:r.balance_sheet.equity_before_income.into(), current_period_income:r.balance_sheet.current_period_income.into(),
                total_equity:r.balance_sheet.total_equity.into(), difference:r.balance_sheet.difference.into(),
                is_balanced:r.balance_sheet.is_balanced,
            },
            profit_and_loss: ProfitAndLossDto {
                gross_revenue:r.profit_and_loss.gross_revenue.into(), sales_returns:r.profit_and_loss.sales_returns.into(),
                net_revenue:r.profit_and_loss.net_revenue.into(), cost_of_goods_sold:r.profit_and_loss.cost_of_goods_sold.into(),
                gross_profit:r.profit_and_loss.gross_profit.into(), operating_expenses:r.profit_and_loss.operating_expenses.into(),
                net_income:r.profit_and_loss.net_income.into(),
            },
            cash_flow: CashFlowSummaryDto {
                opening_cash_and_bank:r.cash_flow.opening_cash_and_bank.into(), total_inflow:r.cash_flow.total_inflow.into(),
                total_outflow:r.cash_flow.total_outflow.into(), net_change:r.cash_flow.net_change.into(),
                closing_cash_and_bank:r.cash_flow.closing_cash_and_bank.into(),
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlAccountSideDto { Receivables, Payables }
impl From<ControlAccountSide> for ControlAccountSideDto {
    fn from(v: ControlAccountSide) -> Self { match v { ControlAccountSide::Receivables=>Self::Receivables, ControlAccountSide::Payables=>Self::Payables } }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartyBalanceDto {
    pub party_id: String, pub receivables_balance: MoneyDto, pub payables_balance: MoneyDto,
    pub net_debit_balance: MoneyDto, pub line_count: usize,
}
impl From<PartyReconciliationRow> for PartyBalanceDto {
    fn from(v: PartyReconciliationRow) -> Self {
        Self { party_id:v.party_id, receivables_balance:v.receivables_balance.into(),
            payables_balance:v.payables_balance.into(), net_debit_balance:v.net_debit_balance.into(), line_count:v.line_count }
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReconciliationSourceLineDto {
    pub journal_id: String, pub document_number: String, pub party_id: Option<String>,
    pub account_code: String, pub side: ControlAccountSideDto, pub debit: MoneyDto, pub credit: MoneyDto,
}
impl From<ReconciliationSourceLine> for ReconciliationSourceLineDto {
    fn from(v: ReconciliationSourceLine) -> Self {
        Self { journal_id:v.journal_id, document_number:v.document_number, party_id:v.party_id,
            account_code:v.account_code, side:v.side.into(), debit:v.debit.into(), credit:v.credit.into() }
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartyAttributionReportDto {
    pub receivables_control_code: String, pub payables_control_code: String,
    pub receivables_control_balance: MoneyDto, pub payables_control_balance: MoneyDto,
    pub parties: Vec<PartyBalanceDto>, pub unassigned_receivables: MoneyDto, pub unassigned_payables: MoneyDto,
    pub unknown_party_receivables: MoneyDto, pub unknown_party_payables: MoneyDto,
    pub unknown_parties: Vec<PartyBalanceDto>, pub source_lines: Vec<ReconciliationSourceLineDto>,
    pub expected_net_debit: MoneyDto, pub attributed_net_debit: MoneyDto,
    pub difference: MoneyDto, pub gl_attribution_matches_control_balance: bool,
}
impl From<SubsidiaryReconciliationReport> for PartyAttributionReportDto {
    fn from(v: SubsidiaryReconciliationReport) -> Self {
        Self {
            receivables_control_code:v.receivables_control_code, payables_control_code:v.payables_control_code,
            receivables_control_balance:v.receivables_control_balance.into(), payables_control_balance:v.payables_control_balance.into(),
            parties:v.parties.into_iter().map(Into::into).collect(),
            unassigned_receivables:v.unassigned_receivables.into(), unassigned_payables:v.unassigned_payables.into(),
            unknown_party_receivables:v.unknown_party_receivables.into(), unknown_party_payables:v.unknown_party_payables.into(),
            unknown_parties:v.unknown_parties.into_iter().map(Into::into).collect(),
            source_lines:v.source_lines.into_iter().map(Into::into).collect(),
            expected_net_debit:v.expected_net_debit.into(), attributed_net_debit:v.subsidiary_net_debit.into(),
            difference:v.difference.into(), gl_attribution_matches_control_balance:v.is_reconciled,
        }
    }
}


#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct JournalPostingResultDto {
    pub journal_id: String,
    pub document_number: String,
    pub date: String,
    pub status: String,
    pub line_count: usize,
}
