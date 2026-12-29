//! The incidents of the free play as the window lists them, and the services that vehicles belong to.
use serde::{Deserialize,Serialize};

/// A word of the program itself, such as the name of an action or of an incident.
pub type Word=&'static str;
/// Reads such a word from a saved game. There are few of them and a game is loaded once, so each may stay for good.
pub fn word<'de,D:serde::Deserializer<'de>>(from:D)->Result<Word,D::Error>{String::deserialize(from).map(|word|&*word.leak())}

/// How close a vehicle has to stand to an incident to be there, about nine metres.
pub const WORK_RADIUS:f32=350.0;
/// The services an incident may need and a vehicle may belong to, one bit each.
pub const FIRE:u8=1;
pub const RESCUE:u8=2;
pub const POLICE:u8=4;
pub const TECHNICAL:u8=8;
pub const SERVICES:[(u8,&str);4]=[(FIRE,"Feuerwehr"),(RESCUE,"Rettungsdienst"),(POLICE,"Polizei"),(TECHNICAL,"Technik")];

/// The services a vehicle belongs to, told by the abbreviations German services use in its name.
// shortcut: the name is a convention, not data; read the vehicle type from the prototype once its layout is known.
pub fn services(name:&str)->u8{
 name.split(|c:char|!c.is_ascii_alphanumeric()).map(|part|match part.to_ascii_uppercase().as_str() {
  "RTW"|"NEF"|"ITW"|"KTW"|"NAW"|"RHF"|"RHC"|"RTH"|"GWSAN"=>RESCUE,
  "HLF"=>FIRE|TECHNICAL,
  "TLF"|"LF"|"GTF"|"DLK"|"LPF"|"FLB"|"TFMB"|"FMB"|"VLF"|"KLAF"|"LHF"=>FIRE,
  "RW"|"ASF"|"KRAN"|"WLF"|"FGRI"|"FGR"|"FGRR"|"FGRB"|"FGRT"=>TECHNICAL,
  "STW"|"FUSTW"|"MTW"|"SW"|"WAW"|"GTW"|"PHC"=>POLICE,
  _=>0,
 }).fold(0,|all,service|all|service)
}

#[derive(Clone,Default,Serialize,Deserialize)]
pub struct Incident {#[serde(deserialize_with="word")] pub kind:Word,
 /// Where it began, and where what is still to be dealt with is now.
 pub position:[f32;2],pub at:[f32;2],
 /// The share of it that is dealt with, from 0 to 1.
 pub progress:f32,
 /// The services it takes for the rest, and those of them that are not there.
 pub needs:u8,pub missing:u8,
 /// The things of the game it is about, those of them that are wrecks to be taken away, and what else shows where it was.
 pub things:Vec<u64>,pub wrecks:Vec<u64>,pub scene:Vec<u64>,
 /// Whether anybody of the player's was ever there.
 pub helped:bool}

/// Says which services each incident still waits for, by the places and services of the vehicles that stand.
pub fn attend(incidents:&mut [Incident],parked:&[([f32;2],u8)]){
 for incident in incidents{incident.missing=incident.needs&!parked.iter().filter(|(p,_)|near(*p,incident.position)||near(*p,incident.at)).fold(0,|all,there|all|there.1);}
}

fn near(a:[f32;2],b:[f32;2])->bool{(a[0]-b[0]).hypot(a[1]-b[1])<=WORK_RADIUS}

/// The radio status of a vehicle as German emergency services number it: 1 free on the radio, 2 free at its
/// station, 3 on the way to an incident, 4 at the incident.
pub fn status(position:[f32;2],destination:Option<[f32;2]>,home:[f32;2],incidents:&[Incident])->u8{
 match destination {
  Some(goal)=>if incidents.iter().any(|i|near(goal,i.position)||near(goal,i.at)){3}else{1},
  None if incidents.iter().any(|i|near(position,i.position)||near(position,i.at))=>4,
  None if near(position,home)=>2,
  None=>1,
 }
}

#[cfg(test)]
mod tests {
 use super::*;
 #[test] fn status_follows_where_a_vehicle_is_and_where_it_goes(){
  let incidents=[Incident{position:[1000.0,0.0],at:[1000.0,0.0],..Default::default()}];
  let home=[0.0,0.0];
  assert_eq!(status([10.0,0.0],None,home,&incidents),2);
  assert_eq!(status([500.0,0.0],None,home,&incidents),1);
  assert_eq!(status([10.0,0.0],Some([900.0,50.0]),home,&incidents),3);
  assert_eq!(status([10.0,0.0],Some([5000.0,0.0]),home,&incidents),1);
  assert_eq!(status([950.0,0.0],None,home,&incidents),4);
  // The incident counts even when it is next to the station.
  assert_eq!(status([10.0,0.0],None,home,&[Incident{position:[100.0,0.0],at:[100.0,0.0],..Default::default()}]),4);
 }
 #[test] fn an_incident_waits_for_the_services_that_are_not_there(){
  let mut incidents=[Incident{needs:FIRE|RESCUE,at:[5000.0,0.0],..Default::default()}];
  attend(&mut incidents,&[([100.0,0.0],FIRE|TECHNICAL),([2000.0,0.0],RESCUE)]);
  assert_eq!(incidents[0].missing,RESCUE);
  // Who follows it to where it went is there too.
  attend(&mut incidents,&[([5100.0,0.0],RESCUE)]);
  assert_eq!(incidents[0].missing,FIRE);
 }
 #[test] fn names_tell_the_services_of_a_vehicle(){
  assert_eq!(services("RTW"),RESCUE);
  assert_eq!(services("01_Feuerwehr_Auenburg_11_HLF_1"),FIRE|TECHNICAL);
  assert_eq!(services("03_Polizei_Auenburg_FuSTW_1"),POLICE);
  assert_eq!(services("fgri"),TECHNICAL);
  // Letters inside a longer word are not an abbreviation.
  assert_eq!(services("Bestatter_3"),0);
 }
}
