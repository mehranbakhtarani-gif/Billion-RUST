use crate::{account::ChartOfAccounts,date::FiscalPeriod,journal::{JournalEntry,JournalStatus}};
#[derive(Debug,Clone,PartialEq,Eq)]pub enum ValidationError{
 EmptyJournal,EmptyAccountCode{line:usize},UnknownOrInactiveAccount{line:usize,code:String},
 NegativeAmount{line:usize},BothSidesPopulated{line:usize},ZeroLine{line:usize},
 CurrencyOrScaleMismatch{line:usize},Unbalanced{debit_units:i128,credit_units:i128},
 MissingParty{line:usize,code:String},DateOutsideFiscalYear,LockedPeriod,DraftCannotBePosted,ArithmeticOverflow
}
#[derive(Debug,Clone,Copy)]pub struct PostingPolicy{pub require_party_dimensions:bool,pub drafts_may_be_posted:bool}
impl Default for PostingPolicy{fn default()->Self{Self{require_party_dimensions:false,drafts_may_be_posted:true}}}
pub fn validate_for_posting(entry:&JournalEntry,chart:&ChartOfAccounts,period:&FiscalPeriod,policy:PostingPolicy)->Vec<ValidationError>{
 let mut errors=Vec::new();if entry.lines.is_empty(){errors.push(ValidationError::EmptyJournal)}
 if entry.status==JournalStatus::Draft&&!policy.drafts_may_be_posted{errors.push(ValidationError::DraftCannotBePosted)}
 if !period.contains(entry.date){errors.push(ValidationError::DateOutsideFiscalYear)}
 if period.is_locked(entry.date){errors.push(ValidationError::LockedPeriod)}
 let(mut debit_total,mut credit_total):(Option<i128>,Option<i128>)=(None,None);
 let(mut currency,mut scale)=(None,None);
 for(i,l)in entry.lines.iter().enumerate(){let n=i+1;let code=l.account_code.trim();
  if code.is_empty(){errors.push(ValidationError::EmptyAccountCode{line:n})}
  match chart.get(code){Some(a)if a.active=>{if policy.require_party_dimensions&&a.requires_party&&l.party_id.as_deref().unwrap_or("").trim().is_empty(){errors.push(ValidationError::MissingParty{line:n,code:code.into()})}},_=>errors.push(ValidationError::UnknownOrInactiveAccount{line:n,code:code.into()})}
  if l.debit.is_negative()||l.credit.is_negative(){errors.push(ValidationError::NegativeAmount{line:n})}
  if !l.debit.is_zero()&&!l.credit.is_zero(){errors.push(ValidationError::BothSidesPopulated{line:n})}
  if l.debit.is_zero()&&l.credit.is_zero(){errors.push(ValidationError::ZeroLine{line:n})}
  let sig=(l.debit.currency(),l.debit.scale());
  if currency.is_none(){currency=Some(sig.0);scale=Some(sig.1)}
  if l.credit.currency()!=sig.0||l.credit.scale()!=sig.1||currency!=Some(sig.0)||scale!=Some(sig.1){errors.push(ValidationError::CurrencyOrScaleMismatch{line:n});continue}
  debit_total=Some(match debit_total{None=>l.debit.units(),Some(v)=>match v.checked_add(l.debit.units()){Some(x)=>x,None=>{errors.push(ValidationError::ArithmeticOverflow);v}}});
  credit_total=Some(match credit_total{None=>l.credit.units(),Some(v)=>match v.checked_add(l.credit.units()){Some(x)=>x,None=>{errors.push(ValidationError::ArithmeticOverflow);v}}});
 }
 if let(Some(d),Some(c))=(debit_total,credit_total){if d<=0||d!=c{errors.push(ValidationError::Unbalanced{debit_units:d,credit_units:c})}}
 errors
}
#[cfg(test)]mod tests{use super::*;use crate::{account::{Account,AccountGroup,AccountLevel,AccountNormalSide},date::JalaliDate,journal::{JournalLine,JournalStatus},money::{Currency,Money}};
 fn chart()->ChartOfAccounts{ChartOfAccounts::new(vec![
 Account{code:"1".into(),title:"Assets".into(),level:AccountLevel::Group,parent_code:None,group:AccountGroup::Asset,normal_side:AccountNormalSide::Debit,requires_party:false,active:true},
 Account{code:"11".into(),title:"Receivable".into(),level:AccountLevel::General,parent_code:Some("1".into()),group:AccountGroup::Asset,normal_side:AccountNormalSide::Debit,requires_party:true,active:true},
 Account{code:"2".into(),title:"Revenue".into(),level:AccountLevel::Group,parent_code:None,group:AccountGroup::Revenue,normal_side:AccountNormalSide::Credit,requires_party:false,active:true}]).unwrap()}
 fn line(code:&str,d:&str,c:&str,party:Option<&str>)->JournalLine{JournalLine{account_code:code.into(),description:String::new(),debit:Money::parse(d,Currency::Irr,0).unwrap(),credit:Money::parse(c,Currency::Irr,0).unwrap(),party_id:party.map(str::to_owned),cost_center_id:None,project_id:None}}
 fn entry(lines:Vec<JournalLine>)->JournalEntry{JournalEntry{id:"j1".into(),document_number:"D1".into(),date:JalaliDate::new(1404,9,15).unwrap(),description:"test".into(),status:JournalStatus::Draft,lines}}
 #[test]fn accepts_balanced_known_accounts(){let e=entry(vec![line("11","1000","0",Some("p1")),line("2","0","1000",None)]);assert!(validate_for_posting(&e,&chart(),&FiscalPeriod::new(1404,None),PostingPolicy::default()).is_empty())}
 #[test]fn rejects_unknown_party_and_imbalance(){let e=entry(vec![line("11","1000","0",None),line("999","0","0",None),line("2","0","900",None)]);let es=validate_for_posting(&e,&chart(),&FiscalPeriod::new(1404,None),PostingPolicy{require_party_dimensions:true,drafts_may_be_posted:true});assert!(es.iter().any(|e|matches!(e,ValidationError::UnknownOrInactiveAccount{..})));assert!(es.iter().any(|e|matches!(e,ValidationError::MissingParty{..})));assert!(es.iter().any(|e|matches!(e,ValidationError::Unbalanced{..})))}
 #[test]fn rejects_lock_zero_and_dual_side(){let d=JalaliDate::new(1404,9,15).unwrap();let e=entry(vec![line("11","10","10",Some("p")),line("2","0","0",None)]);let es=validate_for_posting(&e,&chart(),&FiscalPeriod::new(1404,Some(d)),PostingPolicy::default());assert!(es.contains(&ValidationError::LockedPeriod));assert!(es.iter().any(|e|matches!(e,ValidationError::BothSidesPopulated{..})));assert!(es.iter().any(|e|matches!(e,ValidationError::ZeroLine{..})))}
 #[test]fn rejects_mixed_currency_and_disallowed_drafts(){
  let mut e=entry(vec![line("11","10","0",Some("p")),line("2","0","10",None)]);
  e.lines[1].credit=Money::parse("10.00",Currency::Usd,2).unwrap();
  let errors=validate_for_posting(&e,&chart(),&FiscalPeriod::new(1404,None),
   PostingPolicy{require_party_dimensions:false,drafts_may_be_posted:false});
  assert!(errors.contains(&ValidationError::DraftCannotBePosted));
  assert!(errors.iter().any(|e|matches!(e,ValidationError::CurrencyOrScaleMismatch{line:2})));
 }

}
