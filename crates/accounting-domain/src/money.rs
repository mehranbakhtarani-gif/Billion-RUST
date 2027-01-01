use std::{fmt, str::FromStr};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Currency { Irr, Irt, Usd, Eur, Aed, Cny, Try, Usdt }
impl Currency {
    pub const fn code(self)->&'static str { match self { Self::Irr=>"IRR",Self::Irt=>"IRT",Self::Usd=>"USD",Self::Eur=>"EUR",Self::Aed=>"AED",Self::Cny=>"CNY",Self::Try=>"TRY",Self::Usdt=>"USDT" } }
    pub const fn default_scale(self)->u8 { match self { Self::Irr|Self::Irt=>0,Self::Usdt=>6,_=>2 } }
}
impl FromStr for Currency {
    type Err=MoneyError;
    fn from_str(s:&str)->Result<Self,Self::Err>{ match s.trim().to_ascii_uppercase().as_str() {
        "IRR"=>Ok(Self::Irr),"IRT"=>Ok(Self::Irt),"USD"=>Ok(Self::Usd),"EUR"=>Ok(Self::Eur),
        "AED"=>Ok(Self::Aed),"CNY"=>Ok(Self::Cny),"TRY"=>Ok(Self::Try),"USDT"=>Ok(Self::Usdt),
        _=>Err(MoneyError::UnknownCurrency(s.into()))
    }}
}
#[derive(Debug,Clone,PartialEq,Eq)]
pub enum MoneyError { InvalidAmount(String), ExcessPrecision{ supplied:usize, scale:u8 }, ScaleTooLarge(u8), CurrencyMismatch, Overflow, UnknownCurrency(String) }
impl fmt::Display for MoneyError { fn fmt(&self,f:&mut fmt::Formatter<'_>)->fmt::Result { write!(f,"{self:?}") } }
impl std::error::Error for MoneyError {}

/// Exact fixed-scale amount represented as integer minor units; never uses binary floats.
#[derive(Debug,Clone,Copy,PartialEq,Eq,Hash)]
pub struct Money { units:i128, currency:Currency, scale:u8 }
impl Money {
    pub const MAX_SCALE:u8=9;
    pub fn zero(currency:Currency)->Self { Self{units:0,currency,scale:currency.default_scale()} }
    pub fn new(units:i128,currency:Currency,scale:u8)->Result<Self,MoneyError>{
        if scale>Self::MAX_SCALE{return Err(MoneyError::ScaleTooLarge(scale))}
        Ok(Self{units,currency,scale})
    }
    pub fn parse(raw:&str,currency:Currency,scale:u8)->Result<Self,MoneyError>{
        if scale>Self::MAX_SCALE{return Err(MoneyError::ScaleTooLarge(scale))}
        let s=raw.trim(); if s.is_empty(){return Err(MoneyError::InvalidAmount(s.into()))}
        let (negative,body)=if let Some(v)=s.strip_prefix('-'){(true,v)}else if let Some(v)=s.strip_prefix('+'){(false,v)}else{(false,s)};
        let mut p=body.split('.'); let whole=p.next().unwrap_or(""); let frac=p.next().unwrap_or("");
        if p.next().is_some()||whole.is_empty()||!whole.bytes().all(|b|b.is_ascii_digit())||!frac.bytes().all(|b|b.is_ascii_digit()){return Err(MoneyError::InvalidAmount(s.into()))}
        if frac.len()>scale as usize{return Err(MoneyError::ExcessPrecision{supplied:frac.len(),scale})}
        let factor=10_i128.checked_pow(scale as u32).ok_or(MoneyError::Overflow)?;
        let w=whole.parse::<i128>().map_err(|_|MoneyError::Overflow)?;
        let padded=format!("{:0<width$}",frac,width=scale as usize);
        let f=if padded.is_empty(){0}else{padded.parse::<i128>().map_err(|_|MoneyError::Overflow)?};
        let magnitude=w.checked_mul(factor).and_then(|v|v.checked_add(f)).ok_or(MoneyError::Overflow)?;
        let units=if negative{magnitude.checked_neg().ok_or(MoneyError::Overflow)?}else{magnitude};
        Ok(Self{units,currency,scale})
    }
    pub const fn units(self)->i128{self.units}
    pub const fn currency(self)->Currency{self.currency}
    pub const fn scale(self)->u8{self.scale}
    pub const fn is_zero(self)->bool{self.units==0}
    pub const fn is_negative(self)->bool{self.units<0}
    pub fn checked_add(self,rhs:Self)->Result<Self,MoneyError>{self.compatible(rhs)?;Ok(Self{units:self.units.checked_add(rhs.units).ok_or(MoneyError::Overflow)?,..self})}
    pub fn checked_sub(self,rhs:Self)->Result<Self,MoneyError>{self.compatible(rhs)?;Ok(Self{units:self.units.checked_sub(rhs.units).ok_or(MoneyError::Overflow)?,..self})}
    fn compatible(self,rhs:Self)->Result<(),MoneyError>{if self.currency!=rhs.currency||self.scale!=rhs.scale{Err(MoneyError::CurrencyMismatch)}else{Ok(())}}
}
impl fmt::Display for Money {
    fn fmt(&self,f:&mut fmt::Formatter<'_>)->fmt::Result{
        let factor=10_u128.pow(self.scale as u32);
        let magnitude=self.units.unsigned_abs();
        let sign=if self.units<0{"-"}else{""};
        if self.scale==0{write!(f,"{}{} {}",sign,magnitude,self.currency.code())}
        else{write!(f,"{}{}.{:0width$} {}",sign,magnitude/factor,magnitude%factor,self.currency.code(),width=self.scale as usize)}
    }
}
#[cfg(test)] mod tests{
 use super::*;
 #[test]fn exact_decimal(){let m=Money::parse("1234.56",Currency::Usd,2).unwrap();assert_eq!(m.units(),123456);assert_eq!(m.to_string(),"1234.56 USD");}
 #[test]fn rejects_float_and_excess_scale(){assert!(Money::parse("NaN",Currency::Usd,2).is_err());assert!(matches!(Money::parse("1.234",Currency::Usd,2),Err(MoneyError::ExcessPrecision{..})));}
 #[test]fn checked_arithmetic_and_currency(){let a=Money::parse("10.00",Currency::Usd,2).unwrap();let b=Money::parse("2.50",Currency::Usd,2).unwrap();assert_eq!(a.checked_sub(b).unwrap().units(),750);assert_eq!(a.checked_add(Money::zero(Currency::Eur)).unwrap_err(),MoneyError::CurrencyMismatch);}
 #[test]fn displays_minimum_i128_without_overflow(){let m=Money::new(i128::MIN,Currency::Irr,0).unwrap();assert_eq!(m.to_string(),"-170141183460469231731687303715884105728 IRR");}
}
