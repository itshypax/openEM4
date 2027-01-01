//! Whether there is anything on the map a command could be aimed at. The game shows a command only while there is.
use super::*;

/// What `SetPossibleExists` asks for, each a bit in this order. The names are the game's own, one of them misspelt.
const ASKED:[&str;17]=["CPE_ACCESSIBLE_HOUSE","CPE_ASKABLE_PERSON","CPE_CAR_W_ENCLOSED_PERSON","CPE_COOLABLE_OBJECTS","CPE_CUTABLE_OBJECTS","CPE_LOCKED_HOUSE",
 "CPE_DROWNING_PERSONS","CPE_INJURED_PERSON","CPE_WOUNDED_SQUAD","CPE_EXTINGUISHABLE_OBJECTS","CPE_FREE_DLK","CPE_FREE_HOSE_CONNECTION","CPE_HOUSE_FOR_JUMPPAD",
 "CPE_NONIJURED_PERSON","CPE_USABLE_WM_OBJECTS","CPE_OBJECTS_PULLABLE","CPE_REPAIRABLE_CAR"];
const TURNTABLE_LADDER:i64=6;
const TANKER:i64=200;

/// The same asked by a script with a method of `Game`.
const QUESTIONS:[(&str,&str);13]=[("ExistsAccessibleHouse","CPE_ACCESSIBLE_HOUSE"),("ExistsAskablePerson","CPE_ASKABLE_PERSON"),("ExistsCoolableobject","CPE_COOLABLE_OBJECTS"),
 ("ExistsCutableObject","CPE_CUTABLE_OBJECTS"),("ExistsLockedHouse","CPE_LOCKED_HOUSE"),("ExistsInjuredPerson","CPE_INJURED_PERSON"),("ExistsWoundedSquad","CPE_WOUNDED_SQUAD"),
 ("ExistsExtinguishableObject","CPE_EXTINGUISHABLE_OBJECTS"),("ExistsFreeHoseConnection","CPE_FREE_HOSE_CONNECTION"),("ExistsHouseForJumpad","CPE_HOUSE_FOR_JUMPPAD"),
 ("ExistsNonInjuredPerson","CPE_NONIJURED_PERSON"),("ExistsRepairableCar","CPE_REPAIRABLE_CAR"),("ExistsFreeDLK","CPE_FREE_DLK")];
pub(super) fn question(name:&str)->Option<i64>{bit(QUESTIONS.iter().find(|known|known.0==name)?.1)}

pub(super) fn bit(name:&str)->Option<i64>{ASKED.iter().position(|known|*known==name).map(|at|1<<at)}

impl Stage {
 /// Whether one of the things asked for is there. What has a name nobody here knows counts as there.
 pub(super) fn exists(&mut self,what:i64)->bool{
  if what==0||what>>ASKED.len()!=0{return true;}
  let ids:Vec<u64>=self.things().filter(|thing|!thing.hidden&&thing.kind!=LOOSE_FIRE).map(|thing|thing.id).collect();
  (0..ASKED.len()).filter(|at|what>>at&1==1).any(|at|ids.iter().any(|&id|self.is_one(id,ASKED[at])))
 }
 fn is_one(&mut self,id:u64,what:&str)->bool{
  let Some(thing)=self.thing(id) else{return false};
  let (kind,person)=(thing.kind,thing.kind==PERSON&&!thing.dead);
  let flag=match what {
   "CPE_ASKABLE_PERSON"=>return person&&thing.role!=GANGSTER&&!self.answers(thing).is_empty(),
   "CPE_CAR_W_ENCLOSED_PERSON"=>return kind==VEHICLE&&self.trapped(id).is_some(),
   "CPE_DROWNING_PERSONS"=>return self.count("drowning")>0,
   "CPE_INJURED_PERSON"=>return kind==PERSON&&thing.hurt.is_some()&&thing.role!=SQUAD,
   "CPE_WOUNDED_SQUAD"=>return person&&thing.hurt.is_some()&&thing.role==SQUAD,
   "CPE_NONIJURED_PERSON"=>return person&&thing.hurt.is_none()&&thing.role!=SQUAD&&thing.role!=ANIMAL,
   "CPE_EXTINGUISHABLE_OBJECTS"=>return thing.burning(),
   "CPE_COOLABLE_OBJECTS"=>return kind!=PERSON&&!thing.burning()&&!self.fire_places(id).is_empty(),
   "CPE_HOUSE_FOR_JUMPPAD"=>return kind==OPEN_HOUSE&&self.cushion_place(id).is_some(),
   "CPE_REPAIRABLE_CAR"=>return kind==VEHICLE&&thing.health<thing.strength&&self.unit(id),
   "CPE_FREE_DLK"|"CPE_FREE_HOSE_CONNECTION" if kind==VEHICLE=>{
    let wanted=if what=="CPE_FREE_DLK"{TURNTABLE_LADDER}else{TANKER};
    let prototype=thing.prototype.clone();
    return self.prototype(&prototype).kind==wanted;
   },
   "CPE_FREE_HOSE_CONNECTION"=>return thing.hydrant()&&!self.things().any(|other|other.hose==Some(id)),
   "CPE_FREE_DLK"=>return false,
   "CPE_ACCESSIBLE_HOUSE" if kind!=OPEN_HOUSE=>return false,
   "CPE_LOCKED_HOUSE" if kind!=OPEN_HOUSE=>return false,
   "CPE_ACCESSIBLE_HOUSE"=>ACCESSIBLE,
   "CPE_LOCKED_HOUSE"=>LOCKED,
   "CPE_CUTABLE_OBJECTS"=>CUTTABLE,
   "CPE_USABLE_WM_OBJECTS"=>TALKABLE,
   "CPE_OBJECTS_PULLABLE"=>PULLABLE,
   _=>return false,
  };
  self.marked(id,flag)
 }
}
#[cfg(test)]
mod tests {
 use super::*;
 #[test] fn a_command_shows_only_while_there_is_something_for_it(){
  let mut stage=Stage::default();
  let mut person=|id,role|{let mut person=Thing::new(id,"","",PERSON,[0.0;3]);person.role=role;stage.add(person);};
  person(1,SQUAD);person(2,CIVILIAN);
  let [hurt,squad,well,house]=["CPE_INJURED_PERSON","CPE_WOUNDED_SQUAD","CPE_NONIJURED_PERSON","CPE_LOCKED_HOUSE"].map(|name|bit(name).unwrap());
  assert_eq!([0,hurt,squad,well,house,hurt|well].map(|what|stage.exists(what)),[true,false,false,true,false,true]);
  stage.thing_mut(2).unwrap().hurt=Some(1);
  assert_eq!([hurt,squad,well].map(|what|stage.exists(what)),[true,false,false]);
  stage.add(Thing::new(3,"","",OPEN_HOUSE,[0.0;3]));
  stage.thing_mut(3).unwrap().flags.insert(LOCKED,true);
  assert!(stage.exists(house)&&stage.exists(1<<60));
  assert!(QUESTIONS.iter().all(|(name,_)|question(name).is_some()));
 }
}
