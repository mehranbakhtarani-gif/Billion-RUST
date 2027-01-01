use std::collections::BTreeMap;
#[derive(Debug,Clone,Copy,PartialEq,Eq)] pub enum AccountLevel{Group,General,Subsidiary,Detail}
#[derive(Debug,Clone,Copy,PartialEq,Eq)] pub enum AccountGroup{Asset,Liability,Equity,Revenue,Expense}
#[derive(Debug,Clone,Copy,PartialEq,Eq)] pub enum AccountNormalSide{Debit,Credit}
#[derive(Debug,Clone,PartialEq,Eq)] pub struct Account{
 pub code:String,pub title:String,pub level:AccountLevel,pub parent_code:Option<String>,
 pub group:AccountGroup,pub normal_side:AccountNormalSide,pub requires_party:bool,pub active:bool
}
#[derive(Debug,Clone,PartialEq,Eq)] pub enum ChartError{EmptyCode,DuplicateCode(String),MissingParent{code:String,parent:String},InvalidParentLevel{code:String,parent:String},InactiveParent(String)}
#[derive(Debug,Clone,Default)] pub struct ChartOfAccounts{accounts:BTreeMap<String,Account>}
impl ChartOfAccounts{
 pub fn new(items:Vec<Account>)->Result<Self,ChartError>{
  let mut map=BTreeMap::new();
  for mut a in items{
   let code=a.code.trim().to_owned();
   if code.is_empty(){return Err(ChartError::EmptyCode)}
   a.code=code.clone();
   if let Some(parent)=a.parent_code.as_mut(){*parent=parent.trim().to_owned();}
   if map.insert(code.clone(),a).is_some(){return Err(ChartError::DuplicateCode(code))}
  }
  for a in map.values(){match &a.parent_code{
   Some(p)=>{let parent=map.get(p).ok_or_else(||ChartError::MissingParent{code:a.code.clone(),parent:p.clone()})?;
    if !parent.active{return Err(ChartError::InactiveParent(parent.code.clone()))}
    let expected=match a.level{AccountLevel::Group=>None,AccountLevel::General=>Some(AccountLevel::Group),AccountLevel::Subsidiary=>Some(AccountLevel::General),AccountLevel::Detail=>Some(AccountLevel::Subsidiary)};
    if expected!=Some(parent.level){return Err(ChartError::InvalidParentLevel{code:a.code.clone(),parent:p.clone()})}
   },
   None if a.level!=AccountLevel::Group=>return Err(ChartError::MissingParent{code:a.code.clone(),parent:"<root>".into()}),
   _=>{}
  }}
  Ok(Self{accounts:map})
 }
 pub fn get(&self,code:&str)->Option<&Account>{self.accounts.get(code.trim())}
 pub fn contains_active(&self,code:&str)->bool{self.get(code).map(|a|a.active).unwrap_or(false)}
 pub fn iter(&self)->impl Iterator<Item=&Account>{self.accounts.values()}
}
#[cfg(test)]mod tests{use super::*;fn a(c:&str,l:AccountLevel,p:Option<&str>)->Account{Account{code:c.into(),title:c.into(),level:l,parent_code:p.map(str::to_owned),group:AccountGroup::Asset,normal_side:AccountNormalSide::Debit,requires_party:false,active:true}}
 #[test]fn hierarchy(){let c=ChartOfAccounts::new(vec![a("1",AccountLevel::Group,None),a("11",AccountLevel::General,Some("1")),a("1101",AccountLevel::Subsidiary,Some("11")),a("110101",AccountLevel::Detail,Some("1101"))]).unwrap();assert!(c.contains_active("110101"));}
 #[test]fn rejects_bad_parent_and_duplicate(){assert!(matches!(ChartOfAccounts::new(vec![a("11",AccountLevel::General,Some("1"))]),Err(ChartError::MissingParent{..})));assert!(matches!(ChartOfAccounts::new(vec![a("1",AccountLevel::Group,None),a("1",AccountLevel::Group,None)]),Err(ChartError::DuplicateCode(_))));}
 #[test]fn trims_codes_and_parent_references_consistently(){let c=ChartOfAccounts::new(vec![a(" 1 ",AccountLevel::Group,None),a(" 11 ",AccountLevel::General,Some(" 1 "))]).unwrap();assert_eq!(c.get("11").unwrap().code,"11");assert_eq!(c.get("11").unwrap().parent_code.as_deref(),Some("1"));}
}
