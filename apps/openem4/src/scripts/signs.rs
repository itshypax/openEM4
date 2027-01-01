//! What the overview map shows: the vehicles and persons of the services, the hurt, gangsters on the run, and where boats land
//! and bridges can be laid. Each sign goes by the name of its picture under `UI/Game/radar`.
use super::*;

/// The services: how their vehicle types begin, how the game and AUBPlus call the folders of their prototypes, and the pictures
/// of a vehicle and a person.
const SIGNS:[(&str,[&str;2],[&str;2]);4]=[("VT_FIREFIGHTERS_",["/fire department/","feuerwehr"],["fir_v","fir_p"]),("VT_AMBULANCE_",["/ambulance/","rettungsdienst"],["amb_v","amb_p"]),
 ("VT_POLICE_",["/police/","polizei"],["pol_v","pol_p"]),("VT_THW_",["/tec/","technische dienste"],["tec_v","tec_p"])];

/// The types of the vehicles that bring boats, and of the boats, and that of the bridge layer.
const BOATS:[i64;3]=[10,12,13];
const BRIDGE_LAYER:i64=2;

impl Stage {
 /// Those for boats and bridges are there while a vehicle that needs them is among the `chosen`, and `theirs` is what the
 /// other players of a shared game have.
 pub fn signs(&mut self,chosen:&[u64],theirs:&BTreeMap<u64,String>)->Vec<(&'static str,[f32;2])>{
  let flat=|at:[f64;3]|[at[0] as f32,at[1] as f32];
  let kinds:Vec<i64>=chosen.iter().filter_map(|&id|{let thing=self.thing(id).filter(|thing|thing.kind==VEHICLE)?;let (service,prototype)=(thing.service,thing.prototype.clone());Some(service.unwrap_or_else(||self.prototype(&prototype).kind))}).collect();
  let mut signs:Vec<_>=self.stages().filter(|_|kinds.iter().any(|kind|BOATS.contains(kind))).map(|landing|("tfmbpoint",[landing.position[0],landing.position[1]])).collect();
  signs.extend(self.things().filter(|thing|!thing.hidden&&thing.burning()).map(|thing|("fire",flat(thing.position))));
  signs.extend(self.spans.iter().filter(|span|span.by.is_none()&&kinds.contains(&BRIDGE_LAYER)).map(|span|("frgrbpoint",[span.place.position[0],span.place.position[1]])));
  let shown:Vec<_>=self.things().filter(|thing|!thing.hidden&&thing.inside.is_none()&&(thing.kind==VEHICLE&&thing.commandable||thing.kind==PERSON&&(thing.role==SQUAD||thing.hurt.is_some()&&!thing.dead&&thing.role!=ANIMAL||thing.role==GANGSTER&&thing.fleeing&&!thing.unmarked)))
   .map(|thing|{
    // Who is carried stays in the list where it was taken up.
    let at=thing.carrier.and_then(|carrier|self.thing(carrier)).unwrap_or(thing).position;
    (thing.id,thing.kind,thing.hurt.is_some(),thing.role==SQUAD,thing.service,thing.prototype.clone(),flat(at))
   }).collect();
  for (id,kind,hurt,squad,service,prototype,at) in shown {
   if kind==PERSON&&(hurt||!squad){signs.push((if hurt{"injured"}else{"fleeing"},at));continue;}
   if theirs.contains_key(&id){signs.push((if kind==PERSON{"teammate_person"}else{"teammate_vehicle"},at));continue;}
   let number=if kind==VEHICLE{service.unwrap_or_else(||self.prototype(&prototype).kind)}else{0};
   let name=VEHICLE_TYPES.iter().find(|kind|kind.1==number).map_or("",|kind|kind.0);
   let folder=prototype.replace('\\',"/").to_lowercase();
   let of=SIGNS.iter().find(|sign|name.starts_with(sign.0)).or_else(||SIGNS.iter().find(|sign|sign.1.iter().any(|word|folder.contains(word))));
   if let Some(of)=of{signs.push((of.2[usize::from(kind==PERSON)],at));}
  }
  signs
 }
}

#[cfg(test)]
mod tests {
 use super::*;
 #[test] fn the_overview_map_shows_services_and_hurt_but_nobody_on_board(){
  let person=|id,folder:&str,role|{let mut one=Thing::new(id,"p",&format!("mod:Prototypes/Persons/{folder}/p.e4p"),PERSON,[id as f64,0.0,0.0]);one.role=role;one};
  let mut engine=Thing::new(1,"lf","mod:Prototypes/Vehicles/Dummy/lf.e4p",VEHICLE,[1.0,0.0,0.0]);
  (engine.service,engine.commandable)=(Some(9),true);
  let car=Thing::new(2,"car","mod:Prototypes/Vehicles/Civil - Cars/car.e4p",VEHICLE,[2.0,0.0,0.0]);
  let (mut victim,mut aboard,mut thief)=(person(3,"Civil",1),person(4,"Police",SQUAD),person(5,"Civil",GANGSTER));
  (victim.hurt,victim.carrier,aboard.inside,thief.fleeing)=(Some(0),Some(6),Some(1),true);
  let mut stage=Stage::default();
  for thing in [engine,car,victim,aboard,thief,person(6,"03 Polizei Auenburg",SQUAD),person(7,"Civil",1)]{stage.add(thing);}
  assert_eq!(stage.signs(&[1],&BTreeMap::new()),[("fir_v",[1.0,0.0]),("injured",[6.0,0.0]),("fleeing",[5.0,0.0]),("pol_p",[6.0,0.0])]);
  let theirs=BTreeMap::from([(1,"Kim".to_string()),(6,"Kim".to_string())]);
  assert_eq!(stage.signs(&[],&theirs)[0].0,"teammate_vehicle");
  assert!(stage.signs(&[],&theirs).contains(&("teammate_person",[6.0,0.0])));
  stage.method(5,"SetDisableGangsterSymbol",&[Value::Int(1)]);
  assert!(!stage.signs(&[],&BTreeMap::new()).iter().any(|sign|sign.0=="fleeing"));
  // Where a boat goes into the water shows while the vehicle that brings one is selected.
  stage.landings=vec![Landing{name:"slip".into(),position:[9.0,0.0,0.0],id:1,truck:true,towards:[1.0,0.0,0.0],radius:100.0}];
  assert!(!stage.signs(&[1],&BTreeMap::new()).iter().any(|sign|sign.0=="tfmbpoint"));
  stage.thing_mut(1).unwrap().service=Some(13);
  assert!(stage.signs(&[1],&BTreeMap::new()).contains(&("tfmbpoint",[9.0,0.0])));
 }
}
