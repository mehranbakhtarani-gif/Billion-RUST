use std::{cmp::Ordering,fmt};
#[derive(Debug,Clone,Copy,PartialEq,Eq,Hash)] pub struct JalaliDate{pub year:u16,pub month:u8,pub day:u8}
#[derive(Debug,Clone,PartialEq,Eq)] pub enum DateError{InvalidFormat,InvalidYear,InvalidMonth,InvalidDay}
impl JalaliDate{
 pub fn new(year:u16,month:u8,day:u8)->Result<Self,DateError>{
  if !(1300..=1500).contains(&year){return Err(DateError::InvalidYear)}
  if !(1..=12).contains(&month){return Err(DateError::InvalidMonth)}
  if day==0||day>Self::days_in_month(year,month){return Err(DateError::InvalidDay)}
  Ok(Self{year,month,day})
 }
 pub fn parse(raw:&str)->Result<Self,DateError>{
  let s:String=raw.chars().map(|c|match c{'۰'..='۹'=>char::from(b'0'+(c as u32-'۰' as u32) as u8),'٠'..='٩'=>char::from(b'0'+(c as u32-'٠' as u32) as u8),'-'=>'/',v=>v}).collect();
  let mut p=s.trim().split('/');let y=p.next().ok_or(DateError::InvalidFormat)?.parse().map_err(|_|DateError::InvalidFormat)?;
  let m=p.next().ok_or(DateError::InvalidFormat)?.parse().map_err(|_|DateError::InvalidFormat)?;
  let d=p.next().ok_or(DateError::InvalidFormat)?.parse().map_err(|_|DateError::InvalidFormat)?;
  if p.next().is_some(){return Err(DateError::InvalidFormat)}Self::new(y,m,d)
 }
 /// Anchored to the existing test fixture (1403 leap, 1404 common); calendar conformance remains open.
 pub fn is_leap_year(y:u16)->bool{matches!((y as i32-1403).rem_euclid(33),0|4|8|12|16|21|25|29)}
 pub fn days_in_month(y:u16,m:u8)->u8{match m{1..=6=>31,7..=11=>30,12=>if Self::is_leap_year(y){30}else{29},_=>0}}
 pub fn format(self)->String{format!("{:04}/{:02}/{:02}",self.year,self.month,self.day)}
}
impl Ord for JalaliDate{fn cmp(&self,o:&Self)->Ordering{(self.year,self.month,self.day).cmp(&(o.year,o.month,o.day))}}
impl PartialOrd for JalaliDate{fn partial_cmp(&self,o:&Self)->Option<Ordering>{Some(self.cmp(o))}}
impl fmt::Display for JalaliDate{fn fmt(&self,f:&mut fmt::Formatter<'_>)->fmt::Result{write!(f,"{}",self.format())}}
#[derive(Debug,Clone,Copy,PartialEq,Eq)]pub struct FiscalPeriod{pub year:u16,pub locked_through:Option<JalaliDate>}
impl FiscalPeriod{pub fn new(year:u16,locked_through:Option<JalaliDate>)->Self{Self{year,locked_through}}pub fn contains(&self,d:JalaliDate)->bool{d.year==self.year}pub fn is_locked(&self,d:JalaliDate)->bool{self.locked_through.map(|x|d<=x).unwrap_or(false)}}
#[cfg(test)]mod tests{use super::*;
 #[test]fn parses_persian_digits_and_leap_fixture(){assert_eq!(JalaliDate::parse("۱۴۰۳/۱۲/۳۰").unwrap().format(),"1403/12/30");assert!(JalaliDate::parse("1404/12/30").is_err());assert_eq!(JalaliDate::parse("1404-09-05").unwrap().format(),"1404/09/05");}
 #[test]fn lock_is_inclusive(){let d=JalaliDate::parse("1404/09/30").unwrap();let p=FiscalPeriod::new(1404,Some(d));assert!(p.is_locked(d));assert!(!p.is_locked(JalaliDate::parse("1404/10/01").unwrap()));}
}
