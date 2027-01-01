use crate::{date::JalaliDate,money::{Currency,Money,MoneyError}};
#[derive(Debug,Clone,Copy,PartialEq,Eq)]pub enum JournalStatus{Draft,Posted}
#[derive(Debug,Clone,PartialEq,Eq)]pub struct JournalLine{
 pub account_code:String,pub description:String,pub debit:Money,pub credit:Money,
 pub party_id:Option<String>,pub cost_center_id:Option<String>,pub project_id:Option<String>
}
#[derive(Debug,Clone,PartialEq,Eq)]pub struct JournalEntry{
 pub id:String,pub document_number:String,pub date:JalaliDate,pub description:String,pub status:JournalStatus,pub lines:Vec<JournalLine>
}
impl JournalEntry{
 pub fn totals(&self)->Result<(Money,Money),MoneyError>{
  let currency=self.lines.first().map(|l|l.debit.currency()).unwrap_or(Currency::Irr);
  let mut debit=Money::zero(currency);let mut credit=Money::zero(currency);
  for l in &self.lines{debit=debit.checked_add(l.debit)?;credit=credit.checked_add(l.credit)?;}Ok((debit,credit))
 }
}
