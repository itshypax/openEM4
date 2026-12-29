//! The events of the free play: which of those that `Specs/fp_params_endless.xml` lists happen when, what each does to the
//! map and when it is over.
use super::*;
use crate::game::{Incident,FIRE as FIRE_SERVICE,POLICE,RESCUE,TECHNICAL};

#[derive(Clone,Copy)]
enum Kind {
 /// Somebody falls who loses so much of its life each second.
 Ill(f64),
 /// Something of one of these kinds catches fire. With `true` those in the house may get hurt.
 Fire(&'static [i64],bool),
 /// The same, while lightning strikes.
 Lightning,
 /// A parked car smokes and blows up unless somebody sees to it.
 Defect,
 /// One of the crashes the map has ready.
 Crash,
 /// One of the gas pipes the map has ready blows up.
 Gas,
 Quake,
 /// Somebody runs off from a house of this name, or from a passer-by if there is none.
 Theft(&'static str),
 /// A passer-by attacks another and runs off.
 Murder,
}
/// The events by the names of the file, with what the list of incidents calls them.
// shortcut: 13 of the file's 31 events are missing, those with bombs, hostages, crowds, dogs and suicides among them; add
// each as its behaviour is built. How fast the ill get worse is a guess, the file has no number for it.
const EVENTS:[(&str,&str,Kind);18]=[
 ("EFPEventFall","Gestürzte Person",Kind::Ill(0.5)),
 ("EFPEventShock","Person unter Schock",Kind::Ill(1.0)),
 ("EFPEventCirculatoryCollapse","Kreislaufversagen",Kind::Ill(1.5)),
 ("EFPEventFoodPoisoning","Lebensmittelvergiftung",Kind::Ill(0.5)),
 ("EFPEventHeartAttack","Herzinfarkt",Kind::Ill(3.0)),
 ("EFPEventStroke","Schlaganfall",Kind::Ill(2.5)),
 ("EFPRandomFire","Brand",Kind::Fire(&[HOUSE,OBJECT],false)),
 ("EFPEventCigarette","Brand durch Zigarette",Kind::Fire(&[OBJECT],false)),
 ("EFPEventShortCircuit","Gebäudebrand",Kind::Fire(&[HOUSE,OPEN_HOUSE],true)),
 ("EFPEventFlashStrike","Blitzeinschlag",Kind::Lightning),
 ("EFPEventCivilcarDefect","Fahrzeugbrand",Kind::Defect),
 ("EFPEventCarAccident","Verkehrsunfall",Kind::Crash),
 ("EFPGasExplosion","Gasexplosion",Kind::Gas),
 ("EFPEarthquake","Erdbeben",Kind::Quake),
 ("EFPEventShopLifting","Ladendiebstahl",Kind::Theft("shop")),
 ("EFPBankRobbery","Banküberfall",Kind::Theft("bank")),
 ("EFPPickpocketing","Taschendiebstahl",Kind::Theft("")),
 ("EFPBecomingMurderer","Gewaltverbrechen",Kind::Murder),
];
/// What the maps have ready for the events, by how the names begin. It is not to be seen before its event comes.
const READY:[&str;10]=["ccar_","ccard_","ccarp_","bomb","gasexplosion","house_person","person_suicide","flu","missing","zombie"];
/// The injury of those who fall ill. The number is this engine's own.
const ILL:i64=0x7200;
const THIEVES:[&str;2]=["mod:Prototypes/Persons/Civil/gangster02.e4p","mod:Prototypes/Persons/Civil/gangster03.e4p"];
/// How far from a parked car things catch fire, so that somebody can drive there.
const NEAR:f64=1500.0;
/// How far from an incident what burns or is hurt belongs to it: as far as the blast of a gas pipe goes.
const REACH:f64=2500.0;
/// How far somebody goes for a victim, the 25 m of `MaxDistanceToVictim`.
const VICTIM:f64=1000.0;
/// How long what is left of a crash lies about once it is dealt with, as `cleanup` in `freeplayparameters.xml` says.
const LITTER:f64=300.0;

/// The events that come more or less often by the hour, and what the hours of `timezones` call them.
const HOURLY:[(&str,&str);4]=[("EFPPickpocketing","pickpocketing"),("EFPBecomingMurderer","murderer"),("EFPEventShopLifting","shoplifting"),("EFPBankRobbery","bankrobbery")];

/// A file of parameters without what is commented out in it.
fn plain(text:&str)->String{
 text.split("<!--").enumerate().map(|(i,part)|if i==0{part}else{part.split_once("-->").map_or("",|rest|rest.1)}).collect()
}

#[derive(Default)]
pub struct FreePlay {
 /// The events that happen here: which, how many come in ten minutes, and the key of what the player is told.
 rates:Vec<(usize,f64,String)>,
 /// The least time from one to the next, and after how long without any there is one.
 between:f64,
 idle:f64,
 /// Seconds since the last event came, without any, and since this was last looked at.
 last:f64,
 calm:f64,
 since:f64,
 /// What those hurt in a crash lose of their life each second, and after how long a burning car blows up.
 bleeding:f64,
 fuse:f64,
 seed:u64,
 /// The vehicles the map has standing about.
 cars:Vec<u64>,
 litter:Vec<(f64,Vec<u64>)>,
 /// From which second of the day on how often each of the events comes, as a share of its rate.
 hours:Vec<(f64,Vec<(usize,f64)>)>,
 /// The sounds of the weather that play, by their files.
 skies:HashMap<String,i64>,
 pub incidents:Vec<Incident>,
 pub finished:u32,
}
impl FreePlay {
 /// Reads the file of the events.
 fn read(text:&str)->FreePlay{
  let plain=plain(text);
  let value=|within:&str,key:&str|within.match_indices(&format!("<{key}")).map(|(at,start)|&within[at+start.len()..]).find(|rest|rest.starts_with(char::is_whitespace))
   .and_then(|rest|rest.split('>').next()?.split('"').nth(1).map(str::to_string));
  let number=|within:&str,key:&str|value(within,key).and_then(|number|number.trim().parse::<f64>().ok());
  let mut play=FreePlay{between:number(&plain,"MinDurationBetweenEvents").unwrap_or(30.0),idle:number(&plain,"MaxIdleDuration").unwrap_or(5.0),bleeding:2.0,fuse:90.0,seed:1,..Default::default()};
  play.last=play.between-number(&plain,"InitialEventWaitDuration").unwrap_or(5.0);
  let factor=number(&plain,"GlobalEventFrequencyFactor").unwrap_or(1.0);
  for (index,(name,..)) in EVENTS.iter().enumerate() {
   let Some(block)=plain.split_once(&format!("<{name}>")).and_then(|(_,rest)|rest.split(&format!("</{name}>")).next()) else{continue};
   let rate=number(block,"AverageFrequency").unwrap_or(0.0)*factor;
   if number(block,"Enabled")==Some(0.0)||rate<=0.0{continue;}
   if let Some(drain)=number(block,"LifeDrain"){play.bleeding=drain;}
   if let Some(fuse)=number(block,"AverageTimeTillExplode"){play.fuse=fuse;}
   play.rates.push((index,rate,value(block,"SupervisorStart").unwrap_or_default()));
  }
  play
 }
 /// Reads how the hour changes how often events come.
 // shortcut: the traffic of the hours is left out, as the game has more of it by day and mods more by night; take it over once the game shows which way it counts.
 fn read_hours(&mut self,text:&str){
  let kinds:Vec<(usize,&str)>=HOURLY.iter().filter_map(|(event,name)|Some((EVENTS.iter().position(|known|known.0==*event)?,*name))).collect();
  self.hours=text.split("<timezone ").skip(1).filter_map(|part|{
   let part=&format!("<timezone {}",part.split("</timezone>").next()?);
   let (hours,minutes)=assets::attribute(part,0,"timezone","starttime")?.split_once(':')?;
   let from=hours.trim().parse::<f64>().ok()?*3600.0+minutes.trim().parse::<f64>().ok()?*60.0;
   Some((from,kinds.iter().filter_map(|&(event,name)|Some((event,assets::attribute(part,0,name,"factor")?.trim().parse().ok()?))).collect()))
  }).collect();
  self.hours.sort_by(|a,b|a.0.total_cmp(&b.0));
 }
 /// How often an event comes at a time of the day, as a share of its rate. Before the first hour the last still holds.
 fn hourly(&self,event:usize,hour:f64)->f64{
  self.hours.iter().rev().find(|hours|hours.0<=hour).or(self.hours.last()).and_then(|hours|hours.1.iter().find(|share|share.0==event)).map_or(1.0,|share|share.1)
 }
 /// A number from 0 up to but not with 1.
 fn random(&mut self)->f64{
  self.seed^=self.seed<<13;self.seed^=self.seed>>7;self.seed^=self.seed<<17;
  (self.seed>>11) as f64/(1u64<<53) as f64
 }
 fn pick<T:Copy>(&mut self,from:&[T])->Option<T>{let at=(self.random()*from.len() as f64) as usize;from.get(at).copied()}
 fn involved(&self,id:u64)->bool{self.incidents.iter().any(|incident|incident.things.contains(&id))}
}

impl Stage {
 /// Gets a map ready for the free play.
 pub(super) fn freeplay(&mut self,map:&str){
  let text=|file:&str|plain(&self.root.as_ref().and_then(|root|assets::resolve_game_ref(root,file)).and_then(|file|assets::read_text(&file).ok()).unwrap_or_default());
  let (own,common)=(text(&format!("Specs/fp_params_endless{}.xml",if map.eq_ignore_ascii_case("dfreeplay"){"_d"}else{""})),text("Specs/freeplayparameters.xml"));
  self.play_events(FreePlay::read(&own));
  let seed=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1,|since|since.as_nanos() as u64);
  // Spread over all bits: two starts a moment apart would else begin alike.
  let seed=seed.wrapping_mul(0x9e37_79b9_7f4a_7c15)|1;
  self.freeplay.seed=seed;
  // What the file of this kind of game leaves out stands in the common one.
  self.freeplay.read_hours(if own.contains("<timezone "){&own}else{&common});
  if !self.weather.change(&own,seed){self.weather.change(&common,seed);}
 }
 fn play_events(&mut self,play:FreePlay){
  self.freeplay=play;
  // Mods with calls of their own switch all of them off, and may use the names for something else.
  if self.freeplay.rates.is_empty(){return;}
  for thing in self.things.iter_mut() {
   let ready=READY.iter().any(|name|thing.begins(name))||thing.begins("industry_contam")&&thing.prototype.to_lowercase().contains("/particles/");
   if ready{thing.hidden=true;self.changes.push(Change::Hidden(thing.id));}
   else if thing.kind==VEHICLE&&!thing.prototype.to_lowercase().contains("/water craft/"){self.freeplay.cars.push(thing.id);}
  }
 }
 /// Has the weather be heard.
 pub(super) fn hear_weather(&mut self){
  let wanted=self.weather.sounds();
  if wanted.is_empty()&&self.freeplay.skies.is_empty(){return;}
  let mut skies=std::mem::take(&mut self.freeplay.skies);
  skies.retain(|file,id|{let keep=wanted.iter().any(|sound|sound.0==*file);if !keep{self.sounds.remove(id);}keep});
  for (file,volume) in wanted {
   let id=*skies.entry(file).or_insert_with_key(|file|self.play(file.clone(),None,true));
   if let Some(sound)=self.sounds.get_mut(&id){sound.volume=volume;}
  }
  self.freeplay.skies=skies;
 }
 /// Lets events come and looks how far each is dealt with, once a second.
 pub(super) fn events(&mut self,dt:f64){
  if self.freeplay.rates.is_empty(){return;}
  self.freeplay.since+=dt;
  if self.freeplay.since<1.0{return;}
  let dt=std::mem::take(&mut self.freeplay.since);
  self.look_after();
  let (lightning,hour)=(self.weather.lightning(),self.hour());
  let play=&mut self.freeplay;
  play.last+=dt;
  play.calm=if play.incidents.is_empty(){play.calm+dt}else{0.0};
  let rates:Vec<f64>=play.rates.iter().map(|rate|if matches!(EVENTS[rate.0].2,Kind::Lightning){rate.1*lightning}else{rate.1*play.hourly(rate.0,hour)}).collect();
  let all:f64=rates.iter().sum();
  if play.last<play.between||play.calm<play.idle&&play.random()>=all*dt/600.0{return;}
  // Some cannot happen: every crash was had, or nobody is about.
  for _ in 0..8 {
   let mut at=self.freeplay.random()*all;
   let Some(chosen)=rates.iter().position(|rate|{at-=rate;at<0.0}) else{return};
   let (event,_,told)=self.freeplay.rates[chosen].clone();
   if self.happen(event).is_none(){continue;}
   self.freeplay.last=0.0;
   self.tell(told);
   return;
  }
 }
 /// Passers-by who have nothing to do with any incident yet.
 fn passers(&self)->Vec<u64>{
  self.standing().filter(|person|person.role==CIVILIAN&&!person.yours&&person.house.is_none()&&person.guard.is_none()&&!person.arrested&&!person.fleeing&&!self.freeplay.involved(person.id)).map(|person|person.id).collect()
 }
 fn strike(&mut self,id:u64,drain:f64){
  let Some(person)=self.thing_mut(id) else{return};
  person.actions.clear();
  person.path=None;
  person.fall(ILL);
  person.drain=drain;
  self.changes.push(Change::Child(id));
 }
 /// Sets something on fire near a parked car.
 fn burn(&mut self,takes:impl Fn(&Thing)->bool)->Option<u64>{
  for _ in 0..16 {
   let car=self.freeplay.pick(&self.freeplay.cars.clone())?;
   let Some(site)=self.thing(car).map(|car|car.position) else{continue};
   let near:Vec<u64>=self.things().filter(|thing|!thing.hidden&&thing.burnt==0&&!thing.burning()&&distance(site,thing.position)<NEAR&&takes(thing)&&!self.freeplay.involved(thing.id)).map(|thing|thing.id).collect();
   let Some(id)=self.freeplay.pick(&near) else{continue};
   if self.kindle(id){return Some(id);}
  }
  None
 }
 fn kindle(&mut self,id:u64)->bool{
  // Cars have only places that hand no fire on.
  let Some((at,material))=self.fire_places(id).iter().enumerate().filter(|(_,place)|place.material.hottest>0.0).max_by_key(|(at,place)|(place.linked,std::cmp::Reverse(*at))).map(|(at,place)|(at,place.material)) else{return false};
  let now=self.seconds;
  let Some(thing)=self.thing_mut(id) else{return false};
  light(&mut thing.fires[at],&material);
  thing.effect=Some(now);
  true
 }
 /// Has somebody run off along the nearest way the map has for it.
 fn run_off(&mut self,id:u64)->Option<()>{
  let from=self.thing(id)?.position;
  let path=self.paths.iter().enumerate().filter(|(_,path)|path.0.get(..10).is_some_and(|start|start.eq_ignore_ascii_case("escapepath")))
   .filter_map(|(index,path)|Some((index,distance(from,nearest(&path.1,from)?.1)))).min_by(|a,b|a.1.total_cmp(&b.1))?.0;
  let person=self.thing_mut(id)?;
  (person.role,person.fleeing,person.escape)=(GANGSTER_ROLE,true,Some(path));
  self.follow(id,path,true,NEW_LIST)
 }
 /// Makes an event happen, unless the map has nothing for it.
 fn happen(&mut self,event:usize)->Option<()>{
  let (_,kind,does)=EVENTS[event];
  let (mut things,mut wrecks,mut scene)=(Vec::new(),Vec::new(),Vec::new());
  match does {
   Kind::Ill(drain)=>{
    let who=self.freeplay.pick(&self.passers())?;
    self.strike(who,drain);
    things.push(who);
   },
   Kind::Fire(kinds,inside)=>{
    let what=self.burn(|thing|kinds.contains(&thing.kind))?;
    things.push(what);
    let within:Vec<u64>=self.standing().filter(|person|inside&&person.house==Some(what)).map(|person|person.id).collect();
    for person in within{if self.freeplay.random()<0.5{self.strike(person,self.freeplay.bleeding);things.push(person);}}
   },
   Kind::Lightning=>things.push(self.burn(|thing|matches!(thing.kind,HOUSE|OBJECT))?),
   Kind::Defect=>{
    let mut parked=self.freeplay.cars.clone();
    parked.retain(|&id|self.thing(id).is_some_and(|car|!car.yours&&!car.hidden&&car.burnt==0&&car.smoking.is_none())&&!self.freeplay.involved(id)&&self.method(id,"IsCivilCar",&[]).is_some_and(|civil|civil.truth()));
    let car=self.freeplay.pick(&parked)?;
    let (now,fuse)=(self.seconds,self.freeplay.fuse*(0.5+self.freeplay.random()));
    let thing=self.thing_mut(car)?;
    (thing.smoking,thing.smoulder)=(Some(now),fuse);
    things.push(car);
   },
   Kind::Crash=>{
    let number=|thing:&Thing|{
     let name=thing.name.to_lowercase();
     let (kind,rest)=name.split_once('_')?;
     matches!(kind,"ccar"|"ccard"|"ccarp").then(||rest.trim_end_matches(char::is_alphabetic).to_string())
    };
    let mut ready:Vec<String>=self.things().filter(|thing|thing.hidden&&thing.begins("ccar_")).filter_map(number).collect();
    ready.sort();
    let chosen=ready.get((self.freeplay.random()*ready.len() as f64) as usize)?.clone();
    scene=self.things().filter(|thing|number(thing).as_deref()==Some(&chosen)).map(|thing|thing.id).collect();
    let bleeding=self.freeplay.bleeding;
    for &id in &scene {
     let clear=self.marked(id,TRANSPORTABLE)||self.marked(id,RECOVERABLE);
     let thing=self.thing_mut(id)?;
     thing.hidden=false;
     if thing.kind==PERSON{thing.drain=bleeding;things.push(id);}else if clear{wrecks.push(id);things.push(id);}
     self.changes.push(Change::Hidden(id));
    }
    scene.retain(|id|!things.contains(id));
   },
   Kind::Gas=>{
    let ready:Vec<u64>=self.things().filter(|thing|thing.hidden&&thing.begins("gasexplosion")).map(|thing|thing.id).collect();
    let pipe=self.freeplay.pick(&ready)?;
    let thing=self.thing_mut(pipe)?;
    thing.hidden=false;
    let at=thing.position;
    self.changes.push(Change::Hidden(pipe));
    // It explodes as soon as it burns.
    self.kindle(pipe);
    things.push(pipe);
    let mut around:Vec<(f64,u64)>=self.things().filter(|thing|matches!(thing.kind,HOUSE|OBJECT|VEHICLE)&&!thing.hidden&&thing.id!=pipe&&thing.burnt==0).map(|thing|(distance(at,thing.position),thing.id)).filter(|near|near.0<NEAR/2.0).collect();
    around.sort_by(|a,b|a.0.total_cmp(&b.0));
    let lit:Vec<u64>=around.into_iter().map(|near|near.1).filter(|&id|self.kindle(id)).take(2).collect();
    things.extend(lit);
   },
   Kind::Quake=>{
    for _ in 0..2{things.extend(self.burn(|thing|thing.kind==HOUSE));}
    for _ in 0..5 {
     let Some(who)=self.freeplay.pick(&self.passers().into_iter().filter(|who|!things.contains(who)).collect::<Vec<_>>()) else{break};
     self.strike(who,self.freeplay.bleeding);
     things.push(who);
    }
   },
   Kind::Theft(house)=>{
    let at=if house.is_empty(){let victim=self.freeplay.pick(&self.passers())?;self.thing(victim)?.position}else{
     let robbed:Vec<u64>=self.things().filter(|thing|thing.is_named(house)).map(|thing|thing.id).collect();
     let robbed=self.freeplay.pick(&robbed)?;
     self.entrance(robbed,true,GRASP)?
    };
    let (id,prototype)=(self.next_id,self.freeplay.pick(&THIEVES)?);
    self.add(Thing::new(id,"Unnamed",prototype,PERSON,at));
    self.changes.push(Change::Created(id));
    if self.run_off(id).is_none() {
     self.thing_mut(id)?.gone=true;
     self.changes.push(Change::Deleted(id));
     return None;
    }
    things.push(id);
   },
   Kind::Murder=>{
    let about:Vec<(u64,[f64;3])>=self.passers().into_iter().filter_map(|id|Some((id,self.thing(id)?.position))).collect();
    let pairs:Vec<(u64,u64)>=about.iter().flat_map(|a|about.iter().filter(|b|a.0!=b.0&&distance(a.1,b.1)<VICTIM).map(|b|(a.0,b.0))).collect();
    let (culprit,victim)=self.freeplay.pick(&pairs)?;
    self.run_off(culprit)?;
    self.strike(victim,self.freeplay.bleeding);
    things=vec![victim,culprit];
   },
  }
  let first=self.thing(*things.first()?)?.position;
  let position=[first[0] as f32,first[1] as f32];
  let mut incident=Incident{kind,position,at:position,things,wrecks,scene,..Default::default()};
  incident.needs=self.needs(&incident).iter().fold(0,|all,need|all|need.1);
  incident.missing=incident.needs;
  self.freeplay.incidents.push(incident);
  Some(())
 }
 /// What of an incident is still to be dealt with, each with the services that do so.
 fn needs(&self,incident:&Incident)->Vec<(u64,u8)>{
  let towed=|id:u64|self.things().any(|truck|truck.cargo==Some(id));
  incident.things.iter().filter_map(|&id|{
   let thing=self.thing(id)?;
   let mut needs=if thing.burning()||thing.smoking.is_some(){FIRE_SERVICE}else{0};
   if thing.kind==PERSON {
    if thing.inside.is_some()||thing.dead{return None;}
    if thing.role==GANGSTER_ROLE{needs|=POLICE;}
    if thing.hurt.is_some()&&thing.role!=ANIMAL{needs|=RESCUE;}
    if thing.hurt.is_some()&&self.held_fast(id){needs|=TECHNICAL;}
   }else if (incident.wrecks.contains(&id)||thing.kind==VEHICLE&&thing.burnt==BURNT)&&!towed(id){needs|=TECHNICAL;}
   (needs!=0).then_some((id,needs))
  }).collect()
 }
 fn look_after(&mut self){
  let now=self.seconds;
  let mut incidents=std::mem::take(&mut self.freeplay.incidents);
  // What an incident sets on fire or hurts belongs to it.
  let fresh:Vec<(u64,[f64;3])>=self.things().filter(|thing|!thing.hidden&&(thing.burning()||thing.kind==PERSON&&thing.hurt.is_some()&&!thing.dead&&thing.inside.is_none()&&thing.role!=ANIMAL)
   &&!incidents.iter().any(|incident|incident.things.contains(&thing.id))).map(|thing|(thing.id,thing.position)).collect();
  for (id,at) in fresh {
   let near=incidents.iter().enumerate().filter_map(|(i,incident)|Some((i,incident.things.iter().filter_map(|&id|Some(distance(at,self.thing(id)?.position))).min_by(f64::total_cmp)?))).filter(|near|near.1<REACH).min_by(|a,b|a.1.total_cmp(&b.1));
   if let Some((i,_))=near{incidents[i].things.push(id);}
  }
  let mut escaped=false;
  for incident in &mut incidents {
   let open=self.needs(incident);
   incident.needs=open.iter().fold(0,|all,need|all|need.1);
   incident.progress=1.0-open.len() as f32/incident.things.len().max(1) as f32;
   if let Some(thing)=open.first().and_then(|need|self.thing(need.0)){incident.at=[thing.position[0] as f32,thing.position[1] as f32];}
   escaped|=open.is_empty()&&incident.things.iter().filter_map(|id|self.by_id.get(id)).any(|&at|{let thing=&self.things[at];thing.gone&&thing.role==GANGSTER_ROLE&&!thing.arrested&&!thing.dead&&thing.inside.is_none()});
   if open.is_empty()&&!incident.scene.is_empty(){self.freeplay.litter.push((now+LITTER,std::mem::take(&mut incident.scene)));}
  }
  if escaped{self.tell("Der Täter ist entkommen.".into());}
  let all=incidents.len();
  incidents.retain(|incident|incident.needs!=0);
  self.freeplay.finished+=(all-incidents.len()) as u32;
  self.freeplay.incidents=incidents;
  let (gone,left)=std::mem::take(&mut self.freeplay.litter).into_iter().partition(|litter:&(f64,Vec<u64>)|litter.0<=now);
  self.freeplay.litter=left;
  for id in gone.into_iter().flat_map(|litter:(f64,Vec<u64>)|litter.1) {
   if let Some(thing)=self.thing_mut(id){thing.hidden=true;self.changes.push(Change::Hidden(id));}
  }
 }
}

#[cfg(test)]
mod tests {
 use super::*;
 const LIST:&str="<p><MinDurationBetweenEvents value = \"30.0\" /><MaxIdleDuration value=\"5\"/><InitialEventWaitDuration value=\"5.0\"/><events><!-- <EFPEventFall><Enabled value=\"1\"/><AverageFrequency value=\"9\"/></EFPEventFall> -->
  <EFPEventStroke><Enabled value = \"1\" /><!-- AverageFrequency: per 10 minutes --><AverageFrequency value = \"0.6\" /><SupervisorStart value = \"ID_SUPERV_EVENT22\" /></EFPEventStroke>
  <EFPEventCarAccident><Enabled value = \"0\" /><AverageFrequency value = \"2.5\" /></EFPEventCarAccident></events></p>";
 fn stage()->Stage{
  let mut stage=Stage::default();
  let civil=|id,name:&str,x|{let mut person=Thing::new(id,name,"",PERSON,[x,0.0,0.0]);person.role=CIVILIAN;person};
  stage.add(civil(1,"Unnamed",0.0));
  stage.add(civil(2,"ccarp_7a",5000.0));
  stage.thing_mut(2).unwrap().fall(3);
  stage.add(Thing::new(3,"ccar_7","",VEHICLE,[5000.0,0.0,0.0]));
  stage.thing_mut(3).unwrap().marks=Some(TRANSPORTABLE);
  stage.add(Thing::new(4,"ccard_7","",OBJECT,[5000.0,50.0,0.0]));
  stage.add(Thing::new(5,"ccar_12","",VEHICLE,[9000.0,0.0,0.0]));
  stage.paths=vec![("escapepath1".into(),vec![[0.0,100.0,0.0],[3000.0,100.0,0.0]])];
  stage
 }
 fn event(name:&str)->usize{EVENTS.iter().position(|event|event.0==name).unwrap()}
 #[test] fn some_events_come_more_often_at_some_hours(){
  let mut play=FreePlay::read(LIST);
  let (shop,fall)=(event("EFPEventShopLifting"),event("EFPEventFall"));
  assert_eq!(play.hourly(shop,0.0),1.0);
  play.read_hours("<timezones><timezone starttime=\"06:00\"><shoplifting factor=\"0.0\"/></timezone><timezone starttime=\"18:30\"><shoplifting factor=\"3.0\"/></timezone></timezones>");
  assert_eq!([5.9,6.0,18.4,18.5].map(|hour|play.hourly(shop,hour*3600.0)),[3.0,0.0,0.0,3.0]);
  assert_eq!(play.hourly(fall,7.0*3600.0),1.0);
 }
 #[test] fn the_list_of_the_game_says_what_happens_and_when(){
  let play=FreePlay::read(LIST);
  assert_eq!((play.rates,play.between,play.idle,play.last),(vec![(event("EFPEventStroke"),0.6,"ID_SUPERV_EVENT22".into())],30.0,5.0,25.0));
  let mut stage=stage();
  stage.play_events(FreePlay::read(LIST));
  // What the map has ready is not to be seen, and the first event comes after five seconds.
  assert_eq!([1,2,3,4].map(|id|stage.thing(id).unwrap().hidden),[false,true,true,true]);
  for _ in 0..3{stage.events(1.0);}
  assert!(stage.freeplay.incidents.is_empty());
  for _ in 0..3{stage.events(1.0);}
  let incident=&stage.freeplay.incidents[0];
  assert_eq!((incident.kind,incident.things.as_slice(),incident.needs,stage.messages.as_slice()),("Schlaganfall",&[1][..],RESCUE,&["ID_SUPERV_EVENT22".to_string()][..]));
  // It is over once the ill person lies in an ambulance.
  stage.add(Thing::new(9,"rtw","",VEHICLE,[0.0;3]));
  stage.transport(1,Some(9));
  stage.events(1.0);
  assert_eq!((stage.freeplay.incidents.len(),stage.freeplay.finished),(0,1));
 }
 #[test] fn a_crash_shows_its_scene_and_needs_its_wreck_towed(){
  let mut stage=stage();
  stage.play_events(FreePlay::read(LIST));
  stage.thing_mut(5).unwrap().gone=true;
  stage.happen(event("EFPEventCarAccident")).unwrap();
  assert_eq!([2,3,4].map(|id|stage.thing(id).unwrap().hidden),[false;3]);
  assert_eq!((stage.freeplay.incidents[0].needs,stage.freeplay.incidents[0].scene.as_slice()),(RESCUE|TECHNICAL,&[4][..]));
  stage.thing_mut(2).unwrap().gone=true;
  stage.look_after();
  assert_eq!((stage.freeplay.incidents[0].needs,stage.freeplay.incidents[0].progress),(TECHNICAL,0.5));
  stage.add(Thing::new(9,"asf","",VEHICLE,[5000.0,0.0,0.0]));
  stage.haul(9,3);
  stage.look_after();
  assert!(stage.freeplay.incidents.is_empty());
  // The broken glass goes some minutes later, and there is no other crash to be had.
  stage.seconds+=LITTER;
  stage.look_after();
  assert!(stage.thing(4).unwrap().hidden&&stage.happen(event("EFPEventCarAccident")).is_none());
 }
 #[test] fn a_thief_runs_and_is_gone_or_caught(){
  let mut stage=stage();
  stage.play_events(FreePlay::read(LIST));
  stage.happen(event("EFPPickpocketing")).unwrap();
  let thief=stage.freeplay.incidents[0].things[0];
  assert!(stage.thing(thief).unwrap().flees()&&stage.freeplay.incidents[0].needs==POLICE);
  stage.thing_mut(thief).unwrap().gone=true;
  stage.look_after();
  assert_eq!((stage.messages.len(),stage.freeplay.incidents.len()),(1,0));
 }
}
