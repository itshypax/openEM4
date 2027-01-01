//! The public: who walks the paths of the map, what they answer, and how the police stops them or sends them away.
use super::*;

/// Most persons of one spawn point that are on their way at a time.
const PASSERS:usize=16;
/// How far off somebody notices that a policeman wants to ask them something, and waits.
const HAILED:f64=400.0;
/// How far a policeman turns cars round, as scripts give no distance for that, unlike for stopping them.
const TURNS:f64=250.0;
/// How long the animations `sitdown` and `standup2` of the game take.
const SITS_DOWN:f32=1.667;
/// The name missions hear it by when somebody is asked.
pub(super) const ANSWERS:&str="EActionAskPerson";

/// What a policeman has the public do for as long as he stands there.
#[derive(Debug,Clone,Copy,PartialEq,Serialize,Deserialize)]
pub enum Direct {StopPersons,StopCars,TurnCars}
impl Direct {
 pub(super) fn animation(self)->&'static str{match self{Direct::StopPersons=>"stopperson",Direct::StopCars=>"stopvehicle",Direct::TurnCars=>"sendvehicle"}}
 pub(super) fn event(self)->&'static str{if self==Direct::TurnCars{"EActionRedirect"}else{"EActionHalt"}}
}
/// A place where persons appear one after the other to walk a path.
#[derive(Debug,Clone,Serialize,Deserialize)]
pub(super) struct Source {name:String,prototypes:Vec<String>,#[serde(default)] chances:Vec<f32>,path:usize,position:[f64;3],every:f64,due:f64,pick:u32,taxi:Option<bool>,#[serde(default)] number:usize}

/// Those of the map for persons.
// shortcut: the ones without a path, 25 named `firecheck` in dfreeplay, are left out; add them once it is known what calls people there.
pub(super) fn sources(map:&Map)->Vec<Source>{
 map.spawn_points.iter().enumerate().filter(|(_,point)|!point.vehicles&&!point.prototypes.is_empty()&&point.interval>0.0).filter_map(|(number,point)|{
  let path=map.paths.iter().position(|path|path.name.eq_ignore_ascii_case(&point.path)&&path.speed>0.0)?;
  Some(Source{name:point.name.clone(),prototypes:point.prototypes.clone(),chances:point.chances.clone(),path,position:point.position.map(f64::from),every:point.interval.into(),due:0.0,pick:point.id,taxi:point.taxi,number})
 }).collect()
}
/// The path of a vehicle of the map that spawn points send others down too, so that it is one car of the traffic.
pub fn lane_of<'a>(map:&Map,object:&'a e4m::Placement)->Option<&'a str>{
 let path=&object.condition.path;
 (i64::from(object.kind)==VEHICLE&&!path.is_empty()&&map.spawn_points.iter().any(|point|point.vehicles&&point.path.eq_ignore_ascii_case(path))).then_some(path)
}
impl Stage {
 /// Takes a vehicle of the map in as a car of the traffic, which the world drives. `false` for one that is no longer there to be driven.
 pub fn join_traffic(&mut self,id:u64)->bool{
  let there=self.thing(id).is_some_and(|car|!car.hidden&&car.actions.is_empty());
  if there{self.traffic.insert(id);}
  there
 }
 /// Puts somebody or something on a path of the map by its name.
 pub(super) fn set_out(&mut self,id:u64,name:&str){
  let Some(path)=self.paths.iter().position(|path|path.0.eq_ignore_ascii_case(name)).filter(|_|!name.is_empty()) else{return};
  let forward=self.course(path)!=Course::Backward;
  if let Some(thing)=self.thing_mut(id){thing.path=Some((path,forward));}
 }
 pub(super) fn course(&self,path:usize)->Course{self.courses.get(path).map_or(Course::Forward,|course|course.0)}
 /// The waiting points beside a path for somebody who walks it, each with the point of the path it belongs to.
 pub(super) fn stops_on(&self,id:u64,path:usize)->Vec<([f64;3],Stop)>{
  let Some(role)=self.thing(id).filter(|thing|thing.kind==PERSON&&!thing.fleeing).map(|thing|thing.role) else{return Vec::new()};
  let points=&self.paths[path].1;
  self.stops.iter().filter(|stop|!self.closed.contains(&stop.name.to_lowercase())&&match stop.waits{Waits::Gangsters=>role==GANGSTER_ROLE,Waits::Anybody|Waits::Sitting=>role==CIVILIAN,Waits::Truck|Waits::Boat=>false}).filter_map(|stop|{
   let at=stop.position.map(f64::from);
   if distance(nearest(points,at)?.1,at)>f64::from(stop.reach){return None;}
   Some((*points.iter().min_by(|a,b|distance(**a,at).total_cmp(&distance(**b,at)))?,stop.clone()))
  }).collect()
 }
 /// Where a passer-by who takes the bus or a taxi leaves its path for a stop, and which one that is. Whose path begins at a
 /// stop has just got out there.
 pub(super) fn ride(&self,id:u64,path:usize)->Option<([f64;3],usize)>{
  let taxi=self.sources[*self.passers.get(&id)?].taxi?;
  let points=&self.paths[path].1;
  let ways=self.halts.iter().enumerate().filter(|(_,halt)|halt.taxi==taxi).flat_map(|(number,halt)|points.iter().enumerate().map(move |(i,&at)|(distance(at,halt.kerb.map(f64::from)),i,at,number)));
  ways.min_by(|a,b|a.0.total_cmp(&b.0)).filter(|way|way.0<TO_STOP&&way.1>0).map(|way|(way.2,way.3))
 }
 /// What somebody does who comes to a waiting point: nothing, if it is not their turn to stop there.
 // shortcut: two can sit in the same place; have the second pass by once benches get that crowded.
 pub(super) fn linger(&mut self,stop:&Stop)->Vec<Action>{
  if self.freeplay.random()>=f64::from(stop.chance){return Vec::new();}
  let at=stop.position.map(f64::from);
  let look=Action::Turn(std::array::from_fn(|i|at[i]+f64::from(stop.towards[i]*AHEAD)),0);
  let wait=Action::Wait((stop.seconds+stop.spread*(self.freeplay.random() as f32*2.0-1.0)).max(0.0));
  if stop.waits!=Waits::Sitting{return vec![look,wait];}
  vec![Action::Move{to:at,going:false},look,Action::Animate("sitdown".into()),Action::Wait(SITS_DOWN),Action::Animate("sit".into()),wait,Action::Animate("standup2".into()),Action::Wait(SITS_DOWN),Action::Animate(String::new())]
 }
 /// How fast somebody or something goes, in units a second: as the path it follows wants, or as it can.
 pub fn haste(&self,id:u64)->f64{
  let Some(thing)=self.thing(id) else{return DRIVES*STRIDE};
  let path=thing.line().filter(|_|!thing.fleeing&&thing.speed.is_none()).and_then(|path|thing.strides.or_else(||self.courses.get(path).map(|course|course.1.into())));
  let own=||if thing.kind!=PERSON{self.rated.get(&thing.prototype.to_lowercase()).copied().unwrap_or(DRIVES)}
   else if thing.fleeing||thing.hurries(){HURRIES.0}else{WALKS}*if thing.skills.contains(&1){super::FIT}else{1.0};
  path.or(thing.speed).filter(|speed|*speed>0.0).unwrap_or_else(own)*STRIDE
 }
 /// Lets passers-by appear, and forgets those that are gone. They come and go for hours, so nothing of them stays.
 pub(super) fn stream(&mut self,dt:f64){
  let gone:Vec<u64>=self.passers.keys().copied().filter(|&id|self.thing(id).is_none_or(|person|person.gone)).collect();
  for id in gone{self.passers.remove(&id);self.drive_out(id);}
  for at in 0..self.sources.len() {
   let source=&mut self.sources[at];
   if self.resting.contains(&source.number){continue;}
   source.due-=dt;
   if source.due>0.0{continue;}
   source.due+=source.every;
   source.pick=source.pick.wrapping_mul(1664525).wrapping_add(1013904223);
   let prototype=source.prototypes[e4m::lot(&source.chances,source.prototypes.len(),source.pick)].clone();
   let (name,position,path)=(source.name.clone(),source.position,source.path);
   if self.passers.values().filter(|from|**from==at).count()>=PASSERS{continue;}
   let id=self.next_id;
   let mut person=Thing::new(id,&name,&prototype,PERSON,position);
   person.path=Some((path,self.course(path)!=Course::Backward));
   self.add(person);
   self.passers.insert(id,at);
   self.changes.push(Change::Created(id));
  }
 }
 /// What a person can answer. A civilian the map gives no group of its own says what all say.
 pub(super) fn answers(&self,person:&Thing)->&[String]{
  let group=match &person.talk {Some(own)=>own,None if person.role==CIVILIAN=>&self.talk.default,None=>return &[]};
  self.talk.groups.iter().find(|known|known.0.eq_ignore_ascii_case(group)).map_or(&[],|known|&known.1)
 }
 /// Tells the player what a person has to say. Those of one group take turns, so that asking around brings all of it.
 // shortcut: which of its answers the game picks was not seen.
 pub(super) fn reply(&mut self,id:u64){
  let Some(answers)=self.thing(id).map(|person|self.answers(person)).filter(|answers|!answers.is_empty()) else{return};
  let key=answers[self.asked_so_far%answers.len()].clone();
  self.asked_so_far+=1;
  self.tell(key);
 }
 /// Civilians of the map who go where they are told, within this distance of a place.
 fn public(&self,at:[f64;3],reach:f64)->Vec<u64>{
  self.standing().filter(|person|person.role==CIVILIAN&&!person.yours&&!person.arrested&&person.guard.is_none()&&distance(at,person.position)<=reach).map(|person|person.id).collect()
 }
 /// Has those on a path stand still whom a policeman stops or is about to ask.
 pub(super) fn hold_up(&mut self){
  let mut held=BTreeSet::new();
  for thing in self.things() {
   if let Some(&Action::Direct{how:Direct::StopPersons,reach})=thing.actions.front(){held.extend(self.public(thing.position,reach));}
   held.extend(thing.actions.iter().find_map(|action|match action{Action::Work{name,target,..} if **name==*ANSWERS=>Some(*target),_=>None})
    .filter(|&target|self.thing(target).is_some_and(|target|distance(target.position,thing.position)<=HAILED)));
  }
  for thing in &mut self.things {
   let hold=held.contains(&thing.id);
   if std::mem::replace(&mut thing.stopped,hold)==hold||!hold||thing.line().is_none(){continue;}
   if let Some(Action::Move{going,..})=thing.actions.front_mut(){if std::mem::take(going){self.changes.push(Change::Sent(thing.id));}}
  }
 }
 /// Sends everybody near a policeman to a place, where they stand to each other as they do now.
 pub(super) fn send_off(&mut self,from:[f64;3],reach:f64,to:[f64;3]){
  let who=self.public(from,reach);
  let middle:[f64;3]=std::array::from_fn(|i|who.iter().filter_map(|&id|self.thing(id)).map(|person|person.position[i]).sum::<f64>()/who.len().max(1) as f64);
  for id in who {
   let Some(at)=self.thing(id).map(|person|person.position) else{continue};
   self.push(id,NEW_LIST,Action::Move{to:[to[0]+at[0]-middle[0],to[1]+at[1]-middle[1],to[2]],going:false});
  }
 }
 /// What a policeman tells a car of the traffic that comes towards him from where he looks.
 pub fn directed(&self,car:u64)->Option<Direct>{
  let car=self.thing(car)?;
  let at=car.position;
  self.standing().find_map(|officer|match officer.actions.front(){
   Some(&Action::Direct{how,reach}) if how!=Direct::StopPersons=>{
    let gap=[at[0]-officer.position[0],at[1]-officer.position[1]];
    let towards=|turn:&[f64;9]|gap[0]*turn[0]+gap[1]*turn[3];
    (gap[0].hypot(gap[1])<=reach&&towards(&officer.rotation)>0.0&&towards(&car.rotation)<0.0).then_some(how)
   },
   _=>None,
  })
 }
}
/// The order a script gives with `PushActionHalt` or, without a distance, with `PushActionRedirect`.
pub(super) fn direction(name:&str,args:&[Value])->Action{
 if name=="PushActionRedirect"{return Action::Direct{how:Direct::TurnCars,reach:TURNS};}
 let how=if args.get(2).is_some_and(|what|what.int()==HALT_VEHICLES){Direct::StopCars}else{Direct::StopPersons};
 Action::Direct{how,reach:args.get(1).map_or(TURNS,Value::float)}
}
pub(super) const HALT_VEHICLES:i64=2;

#[cfg(test)]
mod tests {
 use super::*;

 /// A policeman at the origin who looks along x, and a civilian on a path that runs past him.
 fn street(course:Course)->Scripts{
  let mut stage=Stage::default();
  for (id,name,x,y,role) in [(1,"officer",0.0,0.0,SQUAD),(2,"walker",-300.0,50.0,CIVILIAN),(3,"gaper",100.0,-50.0,CIVILIAN)] {
   let mut person=Thing::new(id,name,name,PERSON,[x,y,0.0]);
   person.role=role;
   stage.add(person);
  }
  stage.paths.push(("lane".into(),vec![[-300.0,50.0,0.0],[0.0,50.0,0.0],[900.0,50.0,0.0]]));
  stage.courses.push((course,2.0));
  stage.talk=Talk{groups:vec![("all".into(),vec!["A".into(),"B".into()]),("own".into(),vec!["C".into()])],default:"all".into()};
  stage.set_out(2,"Lane");
  Scripts::new(stage)
 }
 /// Has everybody be where he is going at once.
 fn walk(scripts:&mut Scripts,id:u64)->Option<[f64;3]>{
  scripts.step(0.1);
  let stage=scripts.stage();
  let to=stage.goal(id)?;
  stage.place(id,to,[1.0,0.0,0.0,0.0,1.0,0.0,0.0,0.0,1.0]);
  stage.arrived(id);
  Some(to)
 }
 #[test] fn a_path_is_walked_as_the_map_says(){
  let round=|course|{
   let mut scripts=street(course);
   // Where a way without an end begins anew, a step goes by without a goal.
   let way:Vec<_>=(0..7).filter_map(|_|walk(&mut scripts,2).map(|to|to[0])).collect();
   scripts.step(0.1);
   (way,scripts.stage().thing(2).is_none_or(|walker|walker.gone))
  };
  assert_eq!(round(Course::Forward),(vec![0.0,900.0],true));
  assert_eq!(round(Course::Backward),(vec![-300.0],true));
  assert_eq!(round(Course::Circle).0[..4],[0.0,900.0,-300.0,0.0]);
  assert_eq!(round(Course::Returns).0[..5],[0.0,900.0,0.0,-300.0,0.0]);
  let mut scripts=street(Course::Circle);
  scripts.step(0.1);
  assert_eq!((scripts.stage().haste(2),scripts.stage().haste(3)),(WALKS*STRIDE,WALKS*STRIDE));
 }
 #[test] fn who_comes_by_a_bench_sits_down_and_goes_on(){
  let bench=|waits,role,chance|{
   let mut scripts=street(Course::Forward);
   let stage=scripts.stage();
   stage.thing_mut(2).unwrap().role=role;
   stage.stops.push(Stop{name:"Bench".into(),id:5,radius:100.0,waits,towards:[0.0,-1.0,0.0],position:[20.0,120.0,0.0],reach:100.0,chance,seconds:4.0,spread:0.0});
   let (mut ways,mut poses)=(Vec::new(),Vec::new());
   for _ in 0..100 {
    match walk(&mut scripts,2){Some(to)=>ways.push(to[0]),None=>poses.push(scripts.stage().thing(2).map_or("gone".into(),|walker|walker.animation().to_string()))}
   }
   (ways,["sitdown","sit","standup2"].map(|pose|poses.iter().filter(|now|*now==pose).count()),poses.iter().filter(|now|now.is_empty()).count())
  };
  let (ways,[down,sits,up],_)=bench(Waits::Sitting,CIVILIAN,1.0);
  assert_eq!(ways,[0.0,20.0,900.0]);
  assert!((16..=18).contains(&down)&&(39..=42).contains(&sits)&&(16..=18).contains(&up),"{down} {sits} {up}");
  // At any other point they stay on the path and stand.
  let (ways,poses,stands)=bench(Waits::Anybody,CIVILIAN,1.0);
  assert!(ways==[0.0,900.0]&&poses==[0;3]&&stands>=39,"{ways:?} {stands}");
  for (waits,role,chance) in [(Waits::Sitting,CIVILIAN,0.0),(Waits::Gangsters,CIVILIAN,1.0),(Waits::Anybody,GANGSTER_ROLE,1.0)] {
   let (ways,_,stands)=bench(waits,role,chance);
   assert!(ways==[0.0,900.0]&&stands<3,"{waits:?} {stands}");
  }
 }
 #[test] fn who_is_asked_waits_and_answers(){
  let mut scripts=street(Course::Circle);
  let stage=scripts.stage();
  assert_eq!([1,2,3].map(|id|stage.method(id,"CanBeAsked",&[]).unwrap().truth()),[false,true,true]);
  stage.method(3,"SetMessageGroup",&[Value::text("own")]);
  scripts.step(0.1);
  for (id,said) in [(2,"A"),(3,"C"),(2,"C")] {
   let stage=scripts.stage();
   if said=="C"{stage.method(2,"SetMessageGroup",&[Value::text("own")]);}
   stage.method(1,"PushActionAskPerson",&[Value::Int(NEW_LIST),Value::Native(Rc::from("GameObject"),id)]);
   scripts.step(0.1);
   if id==2{assert!(scripts.stage().goal(2).is_none());}
   for _ in 0..40{scripts.step(0.1);}
   assert_eq!(std::mem::take(&mut scripts.stage().messages),[said]);
  }
  assert!(scripts.stage().goal(2).is_some());
  // Nobody has anything to say in a group without answers.
  let stage=scripts.stage();
  stage.method(3,"SetMessageGroup",&[Value::text("none")]);
  assert!(!stage.method(3,"CanBeAsked",&[]).unwrap().truth());
 }
 #[test] fn a_policeman_stops_the_public_and_sends_it_away(){
  let mut scripts=street(Course::Circle);
  scripts.step(0.1);
  let order=|scripts:&mut Scripts,name:&str,args:&[Value]|{scripts.stage().method(1,name,&[&[Value::Int(NEW_LIST)],args].concat());scripts.step(0.1);};
  order(&mut scripts,"PushActionHalt",&[Value::Float(400.0),Value::Int(1)]);
  scripts.step(0.1);
  let stage=scripts.stage();
  assert!(stage.goal(2).is_none()&&stage.method(1,"IsCurrentAction",&[Value::text("EActionHalt")]).unwrap().truth());
  assert_eq!(stage.thing(1).unwrap().animation(),"stopperson");
  order(&mut scripts,"PushActionSendPeople",&[Value::Float(150.0),Value::vector([0.0,-500.0,0.0])]);
  assert!(scripts.stage().goal(2).is_some());
  for _ in 0..25{scripts.step(0.1);}
  // Only the one who was near enough goes.
  assert_eq!((scripts.stage().goal(3),scripts.stage().goal(2)),(Some([0.0,-500.0,0.0]),Some([0.0,50.0,0.0])));
  // Cars that come towards him are turned round, not those he has behind him or that leave.
  order(&mut scripts,"PushActionRedirect",&[]);
  let stage=scripts.stage();
  let mut told=|x:f64,turn:f64|{
   let car=stage.drive_in("lane","car",[x,20.0,0.0]);
   stage.place(car,[x,20.0,0.0],[turn,0.0,0.0,0.0,turn,0.0,0.0,0.0,1.0]);
   stage.directed(car)
  };
  assert_eq!([told(200.0,-1.0),told(200.0,1.0),told(-200.0,1.0),told(300.0,-1.0)],[Some(Direct::TurnCars),None,None,None]);
 }
 #[test] fn passers_by_come_and_are_forgotten_once_they_are_gone(){
  let mut scripts=street(Course::Forward);
  scripts.stage().sources.push(Source{name:"corner".into(),number:0,prototypes:vec!["civil".into()],chances:Vec::new(),path:0,position:[-300.0,50.0,0.0],every:10.0,due:0.0,pick:1,taxi:None});
  scripts.step(0.1);
  let (&id,before)={let stage=scripts.stage();(stage.passers.keys().next().unwrap(),stage.things.len())};
  assert_eq!(scripts.stage().thing(id).unwrap().name,"corner");
  while walk(&mut scripts,id).is_some(){}
  for _ in 0..3{scripts.step(0.1);}
  let stage=scripts.stage();
  assert!(stage.thing(id).is_none()&&stage.passers.is_empty()&&stage.things.len()<=before);
 }
}
