//! A game in the middle, written to a file and taken up again. The map and the scripts are loaded as ever; what has
//! changed since is put over them, and the window hears of it like of anything else scripts do.
use super::*;
use em4_script::interp::Saved;

/// A car of the traffic: the number of its lane, its prototype, where it is and where it heads.
pub type OnRoad=(usize,String,[f32;3],f32);

#[derive(Serialize,Deserialize)]
struct Kept {
 scripts:Saved,
 stage:Stage,
 outcome:Option<Outcome>,
 next:(f64,f64),
 /// The vehicles the window drives without an action of theirs, and where to.
 driving:Vec<(u64,[f64;3])>,
 /// The traffic, which games saved before this was known do not have.
 #[serde(default)]
 cars:Option<Vec<OnRoad>>,
}

impl Stage {
 /// Takes over what the stage before had read from files, or was told by the constructors of scripts.
 pub(super) fn keep_read(&mut self,before:&mut Stage){
  macro_rules! stays{($($field:ident)*)=>{$(std::mem::swap(&mut self.$field,&mut before.$field);)*}}
  stays!(strings labels named icons pointers tops rules priorities targets root prototypes lengths materials extents shapes floors ground triggers liquids landings gates stops halts lines paths courses besides);
 }
}
impl Scripts {
 /// The game as it stands, for `restore`. Without `cars` the traffic starts anew.
 pub fn save(&self,driving:Vec<(u64,[f64;3])>,cars:Option<Vec<OnRoad>>)->Result<Vec<u8>,String>{
  // Borrowed, unlike `Kept`, but with the same names.
  #[derive(Serialize)]
  struct Keeps<'a> {scripts:Saved,stage:&'a Stage,outcome:&'a Option<Outcome>,next:(f64,f64),driving:Vec<(u64,[f64;3])>,cars:Option<Vec<OnRoad>>}
  let keeps=Keeps{scripts:self.interp.save()?,stage:&self.interp.host,outcome:&self.outcome,next:self.next,driving,cars};
  rmp_serde::to_vec_named(&keeps).map_err(|error|error.to_string())
 }
 /// Takes a saved game up again on its map, in place of `start`. After an error the map has to be loaded anew.
 // shortcut: a game that an openEM4 with other fields saved is turned away; give new fields a default once old games are to live on.
 pub fn restore(&mut self,saved:&[u8])->Result<(),String>{
  let kept:Kept=rmp_serde::from_slice(saved).map_err(|error|error.to_string())?;
  self.interp.restore(&kept.scripts)?;
  let mut fresh=std::mem::replace(&mut self.interp.host,kept.stage);
  let stage=&mut self.interp.host;
  stage.keep_read(&mut fresh);
  // The traffic is the window's own, which puts the cars back where they were. If nothing is known of them, those the map
  // began with set off from their places again.
  let mut anew=BTreeSet::new();
  for car in std::mem::take(&mut stage.traffic) {
   stage.drive_out(car);
   if let Some(thing)=kept.cars.is_none().then(||fresh.drive_out(car)).flatten(){stage.by_id.insert(car,stage.things.len());stage.things.push(thing);anew.insert(car);}
  }
  for thing in &mut stage.things {
   for action in &mut thing.actions{if let Action::Move{going,..}=action{*going=false;}}
  }
  for (id,to) in kept.driving{stage.push(id,NEW_LIST,Action::Move{to,going:false});}
  // When it last called out is nothing to see.
  let written=|thing:&mut Thing|{let heard=thing.heard.take();let bytes=rmp_serde::to_vec(thing).ok();thing.heard=heard;bytes};
  let mut changes:Vec<Change>=stage.things.iter_mut().filter(|thing|!anew.contains(&thing.id)).filter_map(|thing|match fresh.thing_mut(thing.id) {
   Some(before)=>(written(before)!=written(thing)).then_some(Change::Moved(thing.id)),
   None=>(!thing.gone).then_some(Change::Created(thing.id)),
  }).collect();
  // Cars the map began with that have left it.
  changes.extend(fresh.things.iter().filter(|thing|stage.thing(thing.id).is_none()).map(|thing|Change::Deleted(thing.id)));
  changes.extend(stage.areas.iter().zip(&fresh.areas).filter(|(now,before)|now!=before&&(stage.grounds.bars(before)||stage.grounds.bars(now)||floods(now))).map(|(area,_)|Change::Ground(area.id.into())));
  stage.changes=changes;
  (self.outcome,self.next,self.on_road)=(kept.outcome,kept.next,kept.cars.unwrap_or_default());
  Ok(())
 }
}

#[cfg(test)]
mod tests {
 use super::*;
 const SCRIPT:&str="object Counter : CommandScript { int uses; public: Counter() { uses=0; } int Use() { return ++uses; } };";
 fn game()->Scripts{
  let mut stage=Stage::default();
  stage.add(Thing::new(1,"house","house",HOUSE,[0.0;3]));
  stage.add(Thing::new(2,"walker","walker",PERSON,[10.0,0.0,0.0]));
  for id in [4,5]{stage.add(Thing::new(id,"lane","car",VEHICLE,[id as f64,0.0,0.0]));}
  stage.areas.push(Area{name:"road".into(),id:3,min:[0.0;3],max:[1.0;3],terrain:"Road".into(),points:Vec::new()});
  let mut scripts=Scripts::new(stage);
  scripts.add(SCRIPT).unwrap();
  scripts
 }
 fn uses(scripts:&mut Scripts)->i64{
  let counter=scripts.interp.instances[0].clone();
  scripts.interp.call(&counter,"Use",Vec::new()).unwrap().int()
 }
 #[test] fn a_game_goes_on_where_it_was_saved(){
  let mut played=game();
  uses(&mut played);
  let stage=played.stage();
  let car=stage.drive_in("lane","car",[5.0;3]);
  // Two cars the map began with drove, one of them off the map.
  for id in [4,5]{assert!(stage.join_traffic(id));}
  stage.place(4,[800.0,0.0,0.0],[1.0,0.0,0.0,0.0,1.0,0.0,0.0,0.0,1.0]);
  stage.drive_out(5);
  let id=stage.next_id;
  stage.add(Thing::new(id,"RTW","rtw",VEHICLE,[70.0,0.0,0.0]));
  stage.push(2,NEW_LIST,Action::Move{to:[900.0,0.0,0.0],going:true});
  stage.push(2,APPEND,Action::Work{name:"EActionHeal",target:1,left:2.0});
  stage.thing_mut(1).unwrap().heard=Some((State::Hurt,3.0));
  stage.areas[0].terrain="Barricade".into();
  // A loop has no end, which not every format can say.
  stage.play("mod:a.wav".into(),None,true);
  let saved=played.save(vec![(id,[300.0,0.0,0.0])],None).unwrap();
  // With the traffic in it, no car of the map comes back but by the window.
  let mut other=game();
  let cars=vec![(0,"car".to_string(),[800.0,0.0,0.0],0.5)];
  other.restore(&played.save(Vec::new(),Some(cars.clone())).unwrap()).unwrap();
  assert_eq!(other.on_road,cars);
  assert!([4,5].iter().all(|car|other.stage().thing(*car).is_none()&&other.stage().changes.contains(&Change::Deleted(*car))));
  let mut again=game();
  again.stage().changes.clear();
  again.restore(&saved).unwrap();
  assert_eq!(uses(&mut again),2);
  let stage=again.stage();
  assert_eq!(stage.changes,[Change::Moved(2),Change::Created(id),Change::Deleted(5),Change::Ground(3)]);
  assert_eq!((stage.thing(4).unwrap().position,stage.thing(5).is_none()),([4.0,0.0,0.0],true));
  assert!(stage.thing(car).is_none());
  assert_eq!(stage.sounds().count(),1);
  assert!(matches!(stage.thing(2).unwrap().actions.back(),Some(Action::Work{name:"EActionHeal",..})));
  // Both set off again, the one by its action and the other where the window drove it.
  stage.changes.clear();
  again.step(0.1);
  assert_eq!(again.stage().changes,[Change::Sent(2),Change::Sent(id)]);
  assert_eq!(again.stage().goal(id),Some([300.0,0.0,0.0]));
  assert!(again.restore(&saved[..saved.len()/2]).is_err());
 }
}
