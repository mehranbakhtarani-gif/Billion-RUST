use std::collections::{BTreeMap, BTreeSet};

use crate::{
    account::{AccountGroup, ChartOfAccounts},
    journal::JournalStatus,
    ledger::{
        compute_trial_balance, ClosingEntryPolicy, DraftPolicy, LedgerEntry, LedgerEntryKind,
        LedgerError, TrialBalanceQuery,
    },
    money::{Money, MoneyError},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubsidiaryControlMapping {
    pub receivables_account_code: String,
    pub payables_account_code: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SubsidiaryReconciliationError {
    Ledger(LedgerError),
    Money(MoneyError),
    EmptyControlAccountCode,
    SameControlAccount,
    UnknownOrInactiveControlAccount { code: String },
    WrongControlAccountGroup { code: String, expected: AccountGroup },
    EmptyPartyId,
    DuplicatePartyId(String),
}

impl From<LedgerError> for SubsidiaryReconciliationError {
    fn from(value: LedgerError) -> Self { Self::Ledger(value) }
}
impl From<MoneyError> for SubsidiaryReconciliationError {
    fn from(value: MoneyError) -> Self { Self::Money(value) }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartyReconciliationRow {
    pub party_id: String,
    /// Signed debit-normal receivable balance (debit minus credit).
    pub receivables_balance: Money,
    /// Signed credit-normal payable balance (credit minus debit).
    pub payables_balance: Money,
    /// Receivables less payables, expressed as a debit-positive net balance.
    pub net_debit_balance: Money,
    pub line_count: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlAccountSide { Receivables, Payables }

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReconciliationSourceLine {
    pub journal_id: String,
    pub document_number: String,
    pub party_id: Option<String>,
    pub account_code: String,
    pub side: ControlAccountSide,
    pub debit: Money,
    pub credit: Money,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubsidiaryReconciliationReport {
    pub receivables_control_code: String,
    pub payables_control_code: String,
    /// Signed debit-normal balance of the GL receivables control account.
    pub receivables_control_balance: Money,
    /// Signed credit-normal balance of the GL payables control account.
    pub payables_control_balance: Money,
    pub parties: Vec<PartyReconciliationRow>,
    pub unassigned_receivables: Money,
    pub unassigned_payables: Money,
    pub unknown_party_receivables: Money,
    pub unknown_party_payables: Money,
    pub unknown_parties: Vec<PartyReconciliationRow>,
    /// Auditable source journal lines contributing to the reconciliation.
    pub source_lines: Vec<ReconciliationSourceLine>,
    pub expected_net_debit: Money,
    pub subsidiary_net_debit: Money,
    /// Expected GL net debit less the total identified/unassigned subsidiary balance.
    pub difference: Money,
    pub is_reconciled: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BalanceBucket { Opening, Period }

#[derive(Debug, Clone)]
struct PartyAccumulator {
    receivables: Money,
    payables: Money,
    line_count: usize,
}
impl PartyAccumulator {
    fn new(zero: Money) -> Self {
        Self { receivables: zero, payables: zero, line_count: 0 }
    }
    fn add_line(&mut self, is_receivable: bool, debit: Money, credit: Money) -> Result<(), MoneyError> {
        if is_receivable {
            self.receivables = self.receivables.checked_add(debit.checked_sub(credit)?)?;
        } else {
            self.payables = self.payables.checked_add(credit.checked_sub(debit)?)?;
        }
        self.line_count += 1;
        Ok(())
    }
}

fn account_balance(
    report: &crate::ledger::TrialBalanceReport,
    code: &str,
    receivables: bool,
    zero: Money,
) -> Result<Money, MoneyError> {
    let Some(row) = report.rows.iter().find(|row| row.account_code == code) else {
        return Ok(zero);
    };
    if receivables {
        row.closing_debit.checked_sub(row.closing_credit)
    } else {
        row.closing_credit.checked_sub(row.closing_debit)
    }
}

/// Reconciles AR/AP control accounts against stable party IDs in the journal subledger.
///
/// The supplied party IDs are the authoritative party catalogue for this calculation.
/// Lines with no party ID are reported as unassigned; non-empty IDs absent from that
/// catalogue are reported separately as unknown-party balances. Draft and closing-entry
/// behavior follows the same explicit policies as the trial-balance query.
pub fn reconcile_subsidiary_control_accounts(
    entries: &[LedgerEntry<'_>],
    chart: &ChartOfAccounts,
    known_party_ids: &[String],
    query: TrialBalanceQuery,
    mapping: &SubsidiaryControlMapping,
) -> Result<SubsidiaryReconciliationReport, SubsidiaryReconciliationError> {
    let ar_code = mapping.receivables_account_code.trim().to_owned();
    let ap_code = mapping.payables_account_code.trim().to_owned();
    if ar_code.is_empty() || ap_code.is_empty() {
        return Err(SubsidiaryReconciliationError::EmptyControlAccountCode);
    }
    if ar_code == ap_code {
        return Err(SubsidiaryReconciliationError::SameControlAccount);
    }
    for (code, expected) in [
        (ar_code.as_str(), AccountGroup::Asset),
        (ap_code.as_str(), AccountGroup::Liability),
    ] {
        let account = chart.get(code).filter(|account| account.active)
            .ok_or_else(|| SubsidiaryReconciliationError::UnknownOrInactiveControlAccount { code: code.into() })?;
        if account.group != expected {
            return Err(SubsidiaryReconciliationError::WrongControlAccountGroup {
                code: code.into(), expected,
            });
        }
    }

    let mut known = BTreeSet::new();
    for raw_id in known_party_ids {
        let id = raw_id.trim().to_owned();
        if id.is_empty() { return Err(SubsidiaryReconciliationError::EmptyPartyId); }
        if !known.insert(id.clone()) {
            return Err(SubsidiaryReconciliationError::DuplicatePartyId(id));
        }
    }

    // Reuse the canonical GL computation for validation, date range, draft policy,
    // opening-snapshot selection and the control-account closing balances.
    let trial_balance = compute_trial_balance(entries, chart, query)?;
    let zero = Money::new(0, query.currency, query.scale)?;
    let ar_control = account_balance(&trial_balance, &ar_code, true, zero)?;
    let ap_control = account_balance(&trial_balance, &ap_code, false, zero)?;

    // Match the ledger's opening-snapshot semantics when selecting source journal lines.
    let mut opening_anchor = None;
    for entry in entries.iter().filter(|entry| {
        (query.drafts == DraftPolicy::IncludeForPreview || entry.journal.status == JournalStatus::Posted)
            && entry.journal.date <= query.date_from
            && entry.journal.date <= query.date_to
            && entry.kind == LedgerEntryKind::Opening
    }) {
        if opening_anchor.map(|date| entry.journal.date > date).unwrap_or(true) {
            opening_anchor = Some(entry.journal.date);
        }
    }

    let mut party_totals: BTreeMap<String, PartyAccumulator> = BTreeMap::new();
    let mut unassigned = PartyAccumulator::new(zero);
    let mut unknown: BTreeMap<String, PartyAccumulator> = BTreeMap::new();
    let mut source_lines = Vec::new();

    for entry in entries {
        let journal = entry.journal;
        if query.drafts == DraftPolicy::Exclude && journal.status != JournalStatus::Posted {
            continue;
        }
        if journal.date > query.date_to { continue; }

        let bucket = match entry.kind {
            LedgerEntryKind::Opening if Some(journal.date) == opening_anchor => BalanceBucket::Opening,
            LedgerEntryKind::Opening => continue,
            LedgerEntryKind::Closing if query.closing_entries == ClosingEntryPolicy::Exclude => continue,
            LedgerEntryKind::Regular | LedgerEntryKind::Closing => {
                if opening_anchor.map(|date| journal.date <= date).unwrap_or(false) {
                    continue;
                }
                if journal.date < query.date_from { BalanceBucket::Opening } else { BalanceBucket::Period }
            }
        };
        let _ = bucket; // Both opening and period movements contribute to the closing subledger balance.

        for line in &journal.lines {
            let code = line.account_code.trim();
            let is_receivable = code == ar_code;
            if !is_receivable && code != ap_code { continue; }
            let party_id = line.party_id.as_deref().map(str::trim).filter(|id| !id.is_empty());
            source_lines.push(ReconciliationSourceLine {
                journal_id: journal.id.clone(),
                document_number: journal.document_number.clone(),
                party_id: party_id.map(str::to_owned),
                account_code: code.to_owned(),
                side: if is_receivable { ControlAccountSide::Receivables } else { ControlAccountSide::Payables },
                debit: line.debit,
                credit: line.credit,
            });
            let target = match party_id {
                None => &mut unassigned,
                Some(id) if known.contains(id) => {
                    party_totals.entry(id.to_owned()).or_insert_with(|| PartyAccumulator::new(zero))
                }
                Some(id) => unknown.entry(id.to_owned()).or_insert_with(|| PartyAccumulator::new(zero)),
            };
            target.add_line(is_receivable, line.debit, line.credit)?;
        }
    }

    let mut parties = Vec::with_capacity(party_totals.len());
    let mut known_ar = zero;
    let mut known_ap = zero;
    for (party_id, totals) in party_totals {
        known_ar = known_ar.checked_add(totals.receivables)?;
        known_ap = known_ap.checked_add(totals.payables)?;
        parties.push(PartyReconciliationRow {
            party_id,
            receivables_balance: totals.receivables,
            payables_balance: totals.payables,
            net_debit_balance: totals.receivables.checked_sub(totals.payables)?,
            line_count: totals.line_count,
        });
    }

    let mut unknown_ar = zero;
    let mut unknown_ap = zero;
    let mut unknown_parties = Vec::with_capacity(unknown.len());
    for (party_id, totals) in unknown {
        unknown_ar = unknown_ar.checked_add(totals.receivables)?;
        unknown_ap = unknown_ap.checked_add(totals.payables)?;
        unknown_parties.push(PartyReconciliationRow {
            party_id,
            receivables_balance: totals.receivables,
            payables_balance: totals.payables,
            net_debit_balance: totals.receivables.checked_sub(totals.payables)?,
            line_count: totals.line_count,
        });
    }

    let expected_net_debit = ar_control.checked_sub(ap_control)?;
    let subsidiary_net_debit = known_ar
        .checked_sub(known_ap)?
        .checked_add(unassigned.receivables)?
        .checked_sub(unassigned.payables)?
        .checked_add(unknown_ar)?
        .checked_sub(unknown_ap)?;
    let difference = expected_net_debit.checked_sub(subsidiary_net_debit)?;

    Ok(SubsidiaryReconciliationReport {
        receivables_control_code: ar_code,
        payables_control_code: ap_code,
        receivables_control_balance: ar_control,
        payables_control_balance: ap_control,
        parties,
        unassigned_receivables: unassigned.receivables,
        unassigned_payables: unassigned.payables,
        unknown_party_receivables: unknown_ar,
        unknown_party_payables: unknown_ap,
        unknown_parties,
        source_lines,
        expected_net_debit,
        subsidiary_net_debit,
        difference,
        is_reconciled: difference.is_zero(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        account::{Account, AccountLevel, AccountNormalSide},
        date::JalaliDate,
        journal::{JournalEntry, JournalLine},
        ledger::{LedgerEntryKind, TrialBalanceQuery},
        money::Currency,
    };

    fn date(value: &str) -> JalaliDate { JalaliDate::parse(value).unwrap() }
    fn chart() -> ChartOfAccounts {
        ChartOfAccounts::new(vec![
            Account { code: "1".into(), title: "Assets".into(), level: AccountLevel::Group, parent_code: None, group: AccountGroup::Asset, normal_side: AccountNormalSide::Debit, requires_party: false, active: true },
            Account { code: "10401".into(), title: "Receivables".into(), level: AccountLevel::General, parent_code: Some("1".into()), group: AccountGroup::Asset, normal_side: AccountNormalSide::Debit, requires_party: true, active: true },
            Account { code: "2".into(), title: "Liabilities".into(), level: AccountLevel::Group, parent_code: None, group: AccountGroup::Liability, normal_side: AccountNormalSide::Credit, requires_party: false, active: true },
            Account { code: "30101".into(), title: "Payables".into(), level: AccountLevel::General, parent_code: Some("2".into()), group: AccountGroup::Liability, normal_side: AccountNormalSide::Credit, requires_party: true, active: true },
            Account { code: "5".into(), title: "Revenue".into(), level: AccountLevel::Group, parent_code: None, group: AccountGroup::Revenue, normal_side: AccountNormalSide::Credit, requires_party: false, active: true },
        ]).unwrap()
    }
    fn line(code: &str, debit: i128, credit: i128, party_id: Option<&str>) -> JournalLine {
        JournalLine {
            account_code: code.into(), description: String::new(),
            debit: Money::new(debit, Currency::Irr, 0).unwrap(),
            credit: Money::new(credit, Currency::Irr, 0).unwrap(),
            party_id: party_id.map(str::to_owned), cost_center_id: None, project_id: None,
        }
    }
    fn journal(id: &str, status: JournalStatus, lines: Vec<JournalLine>) -> JournalEntry {
        JournalEntry {
            id: id.into(), document_number: id.into(), date: date("1404/09/10"),
            description: String::new(), status, lines,
        }
    }
    fn entry(journal: &JournalEntry) -> LedgerEntry<'_> {
        LedgerEntry { journal, kind: LedgerEntryKind::Regular }
    }
    fn query() -> TrialBalanceQuery {
        TrialBalanceQuery::new(date("1404/09/01"), date("1404/09/30"), Currency::Irr, 0).unwrap()
    }
    fn mapping() -> SubsidiaryControlMapping {
        SubsidiaryControlMapping { receivables_account_code: "10401".into(), payables_account_code: "30101".into() }
    }

    #[test]
    fn reconciles_known_customer_and_vendor_balances_exactly() {
        let j = journal("j1", JournalStatus::Posted, vec![
            line("10401", 500, 0, Some("customer-1")),
            line("30101", 0, 200, Some("vendor-1")),
            line("5", 0, 300, None),
        ]);
        let report = reconcile_subsidiary_control_accounts(
            &[entry(&j)], &chart(), &["customer-1".into(), "vendor-1".into()], query(), &mapping(),
        ).unwrap();
        assert!(report.is_reconciled);
        assert_eq!(report.expected_net_debit.units(), 300);
        assert_eq!(report.subsidiary_net_debit.units(), 300);
        assert_eq!(report.parties.len(), 2);
    }

    #[test]
    fn reports_missing_party_ids_as_unassigned() {
        let j = journal("j1", JournalStatus::Posted, vec![
            line("10401", 500, 0, None), line("5", 0, 500, None),
        ]);
        let report = reconcile_subsidiary_control_accounts(&[entry(&j)], &chart(), &[], query(), &mapping()).unwrap();
        assert!(report.is_reconciled);
        assert_eq!(report.unassigned_receivables.units(), 500);
        assert_eq!(report.unknown_party_receivables.units(), 0);
    }

    #[test]
    fn reports_unknown_party_ids_separately() {
        let j = journal("j1", JournalStatus::Posted, vec![
            line("10401", 500, 0, Some("stale-party")), line("5", 0, 500, None),
        ]);
        let report = reconcile_subsidiary_control_accounts(
            &[entry(&j)], &chart(), &["current-party".into()], query(), &mapping(),
        ).unwrap();
        assert!(report.is_reconciled);
        assert_eq!(report.unknown_party_receivables.units(), 500);
        assert_eq!(report.unknown_parties[0].party_id, "stale-party");
        assert_eq!(report.source_lines[0].document_number, "j1");
        assert!(report.parties.is_empty());
    }

    #[test]
    fn excludes_drafts_by_default() {
        let posted = journal("posted", JournalStatus::Posted, vec![
            line("10401", 100, 0, Some("p1")), line("5", 0, 100, None),
        ]);
        let draft = journal("draft", JournalStatus::Draft, vec![
            line("10401", 50, 0, Some("p1")), line("5", 0, 50, None),
        ]);
        let report = reconcile_subsidiary_control_accounts(
            &[entry(&posted), entry(&draft)], &chart(), &["p1".into()], query(), &mapping(),
        ).unwrap();
        assert_eq!(report.parties[0].receivables_balance.units(), 100);
    }

    #[test]
    fn rejects_wrong_control_account_group_and_duplicate_party_ids() {
        let wrong = SubsidiaryControlMapping {
            receivables_account_code: "30101".into(), payables_account_code: "10401".into(),
        };
        let error = reconcile_subsidiary_control_accounts(&[], &chart(), &[], query(), &wrong).unwrap_err();
        assert!(matches!(error, SubsidiaryReconciliationError::WrongControlAccountGroup { .. }));
        let error = reconcile_subsidiary_control_accounts(
            &[], &chart(), &["p1".into(), "p1".into()], query(), &mapping(),
        ).unwrap_err();
        assert!(matches!(error, SubsidiaryReconciliationError::DuplicatePartyId(_)));
    }

    #[test]
    fn exposes_exact_difference_without_rounding_tolerance() {
        let j = journal("j1", JournalStatus::Posted, vec![
            line("10401", 500, 0, Some("p1")), line("5", 0, 500, None),
        ]);
        // An additional GL-only control-account line has no party ID and is therefore
        // visible in the unassigned bucket rather than silently repaired or rounded.
        let mut extra = journal("j2", JournalStatus::Posted, vec![
            line("10401", 1, 0, None), line("5", 0, 1, None),
        ]);
        extra.date = date("1404/09/11");
        let report = reconcile_subsidiary_control_accounts(
            &[entry(&j), entry(&extra)], &chart(), &["p1".into()], query(), &mapping(),
        ).unwrap();
        assert!(report.is_reconciled);
        assert_eq!(report.unassigned_receivables.units(), 1);
        assert_eq!(report.difference.units(), 0);
    }
}
