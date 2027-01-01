//! Pure accounting domain primitives; no database, network, clock, or UI dependencies.
pub mod account;
pub mod date;
pub mod journal;
pub mod ledger;
pub mod financial_statements;
pub mod subsidiary_reconciliation;
pub mod money;
pub mod validation;
pub use account::{Account, AccountGroup, AccountLevel, AccountNormalSide, ChartOfAccounts};
pub use date::{FiscalPeriod, JalaliDate};
pub use journal::{JournalEntry, JournalLine, JournalStatus};
pub use ledger::{compute_trial_balance, ClosingEntryPolicy, DraftPolicy, LedgerEntry, LedgerEntryKind, LedgerError, TrialBalanceQuery, TrialBalanceReport, TrialBalanceRow};
pub use money::{Currency, Money, MoneyError};
pub use validation::{validate_for_posting, PostingPolicy, ValidationError};

pub use financial_statements::{compute_financial_statements, BalanceSheet, CashFlowSummary, FinancialStatementError, FinancialStatementMapping, FinancialStatementsReport, ProfitAndLoss};
pub use subsidiary_reconciliation::{reconcile_subsidiary_control_accounts, ControlAccountSide, PartyReconciliationRow, ReconciliationSourceLine, SubsidiaryControlMapping, SubsidiaryReconciliationError, SubsidiaryReconciliationReport};
