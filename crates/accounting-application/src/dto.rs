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
