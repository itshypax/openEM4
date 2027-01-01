//! The money for vehicles, and the points and the vehicles the player owns in the free play.
use serde::{Deserialize,Serialize};
use std::collections::HashMap;
use crate::assets::{self,UnitSpec};

#[derive(Clone,Default,Serialize,Deserialize)]
pub struct Funds {pub budget:i64,pub points:i64,
 /// The most money there can be, and what comes in each midnight.
 most:i64,
 earnings:i64,
 /// The price of a vehicle as a multiple of what it costs to send it, and the share of that one gets for it.
 buying:f64,
 selling:f64,
 /// How many vehicles there is room for.
 room:usize,
 /// The money for everybody hurt who is taken away, and the points for each event, by names such as `heartattack`.
 reward:i64,
 worth:HashMap<String,i64>,
 /// How many of each vehicle the player owns, by its prototype in small letters, and which of them are on the map.
 /// In a mission there are as many as the money is for, and none are bought.
 owned:Option<HashMap<String,usize>>,
 pub out:HashMap<u64,String>,
 /// The units that have to be bought before they can be called.
 #[serde(default)]
 locked:Vec<String>,
 hour:f64}

/// What calling a vehicle comes to: how many wait at the station, what one with its usual crew costs to send,
/// what another one costs and what one brings.
#[derive(Clone,Copy,Debug,PartialEq)]
pub struct Offer {pub ready:usize,pub sending:i64,pub price:i64,pub value:i64}

impl Funds {
 /// Reads the file of this kind of game, the one with what it leaves out, and the vehicles there are at the start.
 pub fn read(own:&str,common:&str,base:&str)->Option<Funds>{
  let value=|name:&str|[own,common].into_iter().find_map(|text|assets::attribute(text,text.find(&format!("<{name} "))?,name,"value")?.trim().parse::<f64>().ok());
  let budget=value("StartBudget")? as i64;
  let worth=common.match_indices("<Score").filter_map(|(at,_)|{
   let name=common[at+1..].split(|c:char|!c.is_ascii_alphanumeric()).next()?;
   Some((plain(&name[5..]),assets::attribute(common,at,name,"value")?.trim().parse().ok()?))
  }).collect();
  let owned=base.match_indices("<vehicle ").filter_map(|(at,_)|Some((assets::attribute(base,at,"vehicle","prototype")?.to_lowercase(),assets::attribute(base,at,"vehicle","count")?.trim().parse().ok()?))).collect();
  let whole=|name:&str|value(name).map(|value|value as i64);
  Some(Funds{budget,points:0,most:whole("MaxBudget").unwrap_or(i64::MAX).max(budget),earnings:whole("Earnings").unwrap_or(0),buying:value("BuyFactor").unwrap_or(1.0),selling:value("SellFactor").unwrap_or(1.0),
   room:whole("MaxParkingSpace").map_or(usize::MAX,|room|room.max(0) as usize),reward:whole("InjuredSavedReward").unwrap_or(0),worth,owned:Some(owned),out:HashMap::new(),locked:Vec::new(),hour:0.0})
 }
 pub fn mission(budget:u32)->Funds{Funds{budget:i64::from(budget),most:i64::from(budget),..Default::default()}}
 /// In the city of the campaign there are as many as in a mission of those kinds that were bought, and money comes in.
 pub fn city(budget:i64,reward:i64,locked:Vec<String>)->Funds{Funds{budget,most:i64::MAX,reward,locked,..Default::default()}}
 pub fn has(&self,unit:&UnitSpec)->bool{!self.locked.contains(&unit.name)}
 pub fn unlock(&mut self,unit:&str){self.locked.retain(|locked|locked!=unit);}
 pub fn pay(&mut self,price:i64)->bool{
  let can=price<=self.budget;
  if can{self.budget-=price;}
  can
 }
 /// On the easy level a mission has more to spend.
 // shortcut: the handbook only says that it is more, half as much again is a guess; compare it with the game.
 pub fn ease(&mut self){let more=self.budget/2;self.budget+=more;self.most+=more;}
 /// What a mission has cost so far.
 pub fn spent(&self)->i64{self.most-self.budget}
 pub fn trades(&self)->bool{self.owned.is_some()}
 fn count(&self,prototype:&str)->usize{self.owned.as_ref().map_or(usize::MAX,|owned|owned.get(prototype).copied().unwrap_or(0))}
 /// How many of a vehicle are on the map, and how many more vehicles of any kind there is room for.
 pub fn active(&self,unit:&UnitSpec)->usize{let prototype=unit.prototype.to_lowercase();self.out.values().filter(|out|**out==prototype).count()}
 pub fn space(&self)->usize{self.room.saturating_sub(self.owned.iter().flat_map(HashMap::values).sum())}
 pub fn offer(&self,unit:&UnitSpec)->Offer{
  let price=(unit.price as f64*self.buying) as i64;
  Offer{ready:self.count(&unit.prototype.to_lowercase()).saturating_sub(self.active(unit)),sending:unit.sending(&unit.crew),price,value:(price as f64*self.selling) as i64}
 }
 /// Whether a vehicle can go out with this crew, or why not.
 pub fn sends(&self,unit:&UnitSpec,crew:&[String])->Result<(),String>{
  if !self.has(unit){return Err(format!("{} muss erst gekauft werden.",unit.label));}
  if self.offer(unit).ready==0{return Err(format!("{} steht keins mehr auf der Wache.",unit.label));}
  let cost=unit.sending(crew);
  if cost>self.budget{return Err(format!("{} kostet {cost} Credits, das Budget reicht nicht.",unit.label));}
  Ok(())
 }
 pub fn sent(&mut self,id:u64,unit:&UnitSpec,crew:&[String]){self.budget-=unit.sending(crew);self.out.insert(id,unit.prototype.to_lowercase());}
 pub fn buy(&mut self,unit:&UnitSpec)->Result<(),String>{
  let price=self.offer(unit).price;
  if price>self.budget{return Err(format!("{} kostet {price} Credits, das Budget reicht nicht.",unit.label));}
  let Some(owned)=&mut self.owned else{return Ok(())};
  if owned.values().sum::<usize>()>=self.room{return Err(format!("Die Wache hat nur {} Stellplätze.",self.room));}
  self.budget-=price;
  *owned.entry(unit.prototype.to_lowercase()).or_default()+=1;
  Ok(())
 }
 /// Sells one that waits at the station.
 pub fn sell(&mut self,unit:&UnitSpec){
  let offer=self.offer(unit);
  let Some(count)=self.owned.as_mut().and_then(|owned|owned.get_mut(&unit.prototype.to_lowercase())).filter(|_|offer.ready>0) else{return};
  *count-=1;
  self.earn(offer.value);
 }
 pub fn earn(&mut self,money:i64){self.budget=self.budget.saturating_add(money).min(self.most);}
 /// Somebody hurt was taken away.
 pub fn saved(&mut self){self.earn(self.reward);}
 /// Counts the points for an event by its name in the file.
 pub fn solved(&mut self,event:&str)->i64{
  let points=self.worth.get(&plain(event.trim_start_matches("EFP"))).copied().unwrap_or(0);
  self.points+=points;
  points
 }
 /// Follows the clock and gives what came in when a new day began.
 // shortcut: nothing says when the money for the running costs comes, once a day is a guess; watch the game for it.
 pub fn tick(&mut self,hour:f64)->Option<i64>{
  let new=hour<std::mem::replace(&mut self.hour,hour);
  (new&&self.earnings>0).then(||{self.earn(self.earnings);self.earnings})
 }
}
/// The files call the same event `EFPEventFall` and `ScoreFall`, and another `EFPMassCarambolage` and `ScoreEventMassCarambolage`.
fn plain(event:&str)->String{event.trim_start_matches("Event").to_lowercase()}

#[cfg(test)]
mod tests {
 use super::*;
 #[test] fn vehicles_are_bought_sent_and_sold_within_the_budget(){
  let own="<StartBudget value=\"6000\"/><MaxBudget value=\"6500\"/><BuyFactor value=\"10.0\"/><Earnings value=\"400\"/><MaxParkingSpace value=\"2\" />";
  let common="<StartBudget value=\"1\"/><SellFactor value=\"0.5\"/><InjuredSavedReward value=\"100\"/><ScoreFall value=\"250\"/><ScoreEventRiot value=\"5000\"/>";
  let mut funds=Funds::read(own,common,"<vehicle prototype=\"mod:a/RTW.e4p\" count=\"1\" />\t<vehicle prototype=\"mod:a/itw.e4p\" count=\"0\" />").unwrap();
  let rtw=UnitSpec{label:"RTW".into(),prototype:"mod:a/rtw.e4p".into(),price:500,crew:vec!["doc".into()],choices:vec![("Arzt".into(),"doc".into(),25)],..Default::default()};
  assert_eq!(funds.offer(&rtw),Offer{ready:1,sending:525,price:5000,value:2500});
  funds.sends(&rtw,&rtw.crew).unwrap();
  funds.sent(7,&rtw,&rtw.crew);
  assert_eq!((funds.budget,funds.offer(&rtw).ready),(5475,0));
  assert!(funds.sends(&rtw,&[]).is_err());
  funds.buy(&rtw).unwrap();
  assert_eq!((funds.budget,funds.offer(&rtw).ready),(475,1));
  // It could go out empty, but not with a doctor.
  assert!(funds.sends(&rtw,&rtw.crew).is_err()&&funds.buy(&rtw).is_err());
  funds.sell(&rtw);
  assert_eq!(funds.budget,2975);
  // The one on the map cannot be sold.
  funds.sell(&rtw);
  assert_eq!(funds.budget,2975);
  funds.out.clear();
  assert_eq!(funds.offer(&rtw).ready,1);
  funds.saved();
  assert_eq!((funds.budget,funds.solved("EFPEventFall"),funds.solved("EFPRiot"),funds.solved("EFPOther"),funds.points),(3075,250,5000,0,5250));
  assert_eq!([30000.0,86000.0,10.0,20.0].map(|hour|funds.tick(hour)),[None,None,Some(400),None]);
  funds.earn(9999);
  assert_eq!(funds.budget,6500);
  assert!(Funds::read("","","").is_none());
  // A mission has money, and what one can pay for.
  let mut funds=Funds::mission(1100);
  for id in 0..2{funds.sends(&rtw,&rtw.crew).unwrap();funds.sent(id,&rtw,&rtw.crew);}
  assert!(funds.sends(&rtw,&rtw.crew).is_err()&&funds.budget==50&&funds.spent()==1050);
 }
}
