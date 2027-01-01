//! The events of the free play: which of those that `Specs/fp_params_endless.xml` lists happen when, what each does to the
//! map and when it is over.
use super::{*,city::{self,City}};
use crate::settings::Level;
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
 /// Somebody does harm again and again until he is stopped.
 Deed(Deed),
 /// One of the bombs the map has ready ticks, and who laid it runs off.
 Bomb,
 /// A car the map has for it is stolen.
 CarTheft,
 /// Somebody walks into the water.
 Drown,
 /// An armed man holds people in a house of the map.
 Hostages,
 /// Passers-by gather and throw things at the squad.
 Crowd,
 /// The traffic lights of a crossing go out.
 Lights,
 /// The gates of a level crossing no longer close.
 Gates,
 /// Somebody at a window threatens to jump.
 Window,
 /// Somebody walks onto the rails.
 Track,
 /// Dead birds lie about that give others what they had.
 Birds,
 /// Hail hurts people and breaks parked cars.
 Hail,
 /// Somebody drives a car round and round over whoever is in his way.
 Ram,
 /// More cars stand than the file lets pass.
 Jam,
 /// A hydrant blows its water over the road.
 Hydrant,
 /// A box of the power supply strikes whoever comes near.
 Power,
 /// Somebody makes the vehicles of the player blow up.
 Saboteur,
 /// Somebody shoots at everybody from one place.
 Sniper,
 /// Somebody lies hurt where nobody sees him.
 Missing,
 /// Somebody was killed, and who did it is still about.
 Homicide,
 /// A cloud goes over the map that contaminates people.
 Cloud,
 /// The dead walk, at Halloween.
 Zombies,
 /// Fireworks at the end of the year.
 Fireworks,
}
/// What a culprit does.
#[derive(Clone,Copy,Debug,PartialEq,Serialize,Deserialize)]
enum Deed {
 /// Sets one thing after the other on fire.
 Arson,
 /// Knocks people down.
 Brawl,
 /// A dog with rabies bites people.
 Bite,
 /// Shoots at whoever is near.
 Amok,
 /// Gets into a car and drives off with it, and runs once that has no tyres left.
 Drive,
 /// Goes under once he is in the water.
 Drown,
 /// Jumps from the house that is its target when his time is up, or once a cushion lies below.
 Jump,
 /// Waits on the rails for the train.
 Wait,
 /// Drives his car into people.
 Ram,
 /// Has one vehicle of the player after the other blow up.
 Sabotage,
 /// Shoots at whom he can hit from where he stands.
 Snipe,
}
/// Somebody at his deed: what he has picked for it and when he turns to the next.
#[derive(Serialize,Deserialize)]
struct Culprit {who:u64,deed:Deed,target:Option<u64>,next:f64}
/// The events by the names of the file, with what the list of incidents calls them.
// shortcut: how fast the ill get worse is a guess, the file has no number for it.
const EVENTS:[(&str,&str,Kind);44]=[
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
 ("EFPArsonist","Brandstiftung",Kind::Deed(Deed::Arson)),
 ("EFPRowdy","Randalierer",Kind::Deed(Deed::Brawl)),
 ("EFPRabidDog","Tollwütiger Hund",Kind::Deed(Deed::Bite)),
 ("EFPRunningAmok","Amoklauf",Kind::Deed(Deed::Amok)),
 ("EFPBomber","Bombenalarm",Kind::Bomb),
 ("EFPEventCarTheft","Autodiebstahl",Kind::CarTheft),
 ("EFPEventSuicideDrowning","Person im Wasser",Kind::Drown),
 ("EFPHostageTaking","Geiselnahme",Kind::Hostages),
 ("EFPDemonstration","Demonstration",Kind::Crowd),
 ("EFPEventTrafficLightFailure","Ampelausfall",Kind::Lights),
 ("EFPEventRailwayCrossingFailure","Bahnschranke defekt",Kind::Gates),
 ("EFPEventSuicideWindow","Person droht zu springen",Kind::Window),
 ("EFPEventSuicideTrack","Person auf den Gleisen",Kind::Track),
 ("EFPBirdFlu","Vogelgrippe",Kind::Birds),
 ("EFPHail","Hagelschauer",Kind::Hail),
 ("EFPAmokDrive","Amokfahrt",Kind::Ram),
 ("EFPTrafficJam",JAM,Kind::Jam),
 ("EFPHydrantDamaged","Wasserrohrbruch",Kind::Hydrant),
 ("EFPElectricShock","Defekter Schaltkasten",Kind::Power),
 ("EFPSaboteur","Saboteur",Kind::Saboteur),
 ("EFPSniper","Scharfschütze",Kind::Sniper),
 ("EFPMissingPerson",MISSED,Kind::Missing),
 ("EFPHomicide","Mordopfer",Kind::Homicide),
 ("EFPRadioactiveCloud","Radioaktive Wolke",Kind::Cloud),
 ("EFPZombie","Zombies",Kind::Zombies),
 ("EFPSylvester","Silvester",Kind::Fireworks),
];
const TAME:[(&str,&str);3]=[("EFPRandomFireNoHouses","EFPRandomFire"),("EFPEventCigaretteNoHouses","EFPEventCigarette"),("EFPCarAccidentNoWater","EFPEventCarAccident")];
const JAM:&str="Stau";
const MISSED:&str="Vermisste Person";
/// What the maps have ready for the events, by how the names begin. It is not to be seen before its event comes.
const READY:[&str;11]=["firework","ccar_","ccard_","ccarp_","bomb","gasexplosion","house_person","person_suicide","flu","missing","zombie"];
/// The injury of those who fall ill. The number is this engine's own.
const ILL:i64=0x7200;
/// The cushion as it lies ready.
const CUSHION_LAID:&str="mod:Prototypes/Objects/Equipment/jumppad02.e4p";
/// How near to a wagon somebody on the rails is hit: a wagon is 32 metres long.
const HIT:f64=640.0;
/// Half the width of a car, which is how far beside the rails its middle may be for a train to catch it.
const FLANK:f64=40.0;
const DOG:&str="mod:Prototypes/Persons/Animals/dog01.e4p";
/// How long somebody who has knocked another down or bitten him leaves the next in peace, and how many are held in a house.
// shortcut: guesses; count both in the game.
const PEACE:f64=10.0;
const HELD:usize=2;
/// Seconds somebody who strikes is seen to.
const BLOW:f32=2.0;
/// World units in a metre, in which the file has its distances.
const METRES:f64=40.0;
const THIEVES:[&str;2]=["mod:Prototypes/Persons/Civil/gangster02.e4p","mod:Prototypes/Persons/Civil/gangster03.e4p"];
/// What shows where a box of the power supply is broken, and the cloud, as wide as the file has it contaminate.
const SPARKS:&str="mod:Prototypes/Objects/Particles/sparks02.e4p";
const CLOUD:&str="mod:Prototypes/Objects/Particles/contam4.e4p";
/// How fast the wind carries the cloud, in units a second, how long it hails, and how near to its middle a car hits people.
// shortcut: guesses; time them in the game.
const DRIFT:f64=100.0;
const HAIL:f64=30.0;
const BUMPER:f64=100.0;
/// How many rockets go up each second, and how long one of them flies before the next goes up in its place.
const ROCKETS:usize=5;
const LAUNCHES:f64=16.0;
const FIREWORK_SOUND:&str="mod:Audio/FX/misc/fireworks01.wav";
/// How far from a parked car things catch fire, so that somebody can drive there.
const NEAR:f64=1500.0;
/// How far from an incident what burns or is hurt belongs to it: as far as the blast of a gas pipe goes.
const REACH:f64=2500.0;
/// How far somebody goes for a victim, the 25 m of `MaxDistanceToVictim`.
const VICTIM:f64=1000.0;
/// How long what is left of a crash lies about once it is dealt with, as `cleanup` in `freeplayparameters.xml` says.
const LITTER:f64=300.0;

/// The events that come more or less often by the hour, and what the hours of `timezones` call them.
const HOURLY:[(&str,&str);11]=[("EFPRunningAmok","runningamok"),("EFPBomber","bomber"),("EFPRowdy","rowdy"),("EFPHostageTaking","hostagetaking"),("EFPArsonist","arsonist"),("EFPRabidDog","rabiddog"),
 ("EFPDemonstration","demonstration"),("EFPPickpocketing","pickpocketing"),("EFPBecomingMurderer","murderer"),("EFPEventShopLifting","shoplifting"),("EFPBankRobbery","bankrobbery")];

/// A file of parameters without what is commented out in it.
pub(super) fn plain(text:&str)->String{
 text.split("<!--").enumerate().map(|(i,part)|if i==0{part}else{part.split_once("-->").map_or("",|rest|rest.1)}).collect()
}

/// The year, the month and the day it is.
pub fn today()->(u64,u32,u32){date(local(std::time::SystemTime::now())/86_400)}
/// A day and a time of day as the player reads them.
pub fn stamp(time:std::time::SystemTime)->(String,String){
 let seconds=local(time);
 let (year,month,day)=date(seconds/86_400);
 (format!("{day:02}.{month:02}.{year}"),format!("{:02}:{:02}",seconds/3600%24,seconds/60%60))
}
/// The seconds since 1970 by the clock on the wall.
// shortcut: on other systems than Windows by the time of Greenwich, as the standard library knows no other; take a crate once somebody plays there.
fn local(time:std::time::SystemTime)->u64{
 let since=time.duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs();
 #[cfg(windows)] {
  #[link(name="kernel32")] extern "system" {fn FileTimeToLocalFileTime(from:*const [u32;2],to:*mut [u32;2])->i32;}
  // Windows counts tenths of a millionth of a second from the year 1601 on.
  const SINCE_1601:u64=11_644_473_600;
  let ticks=(since+SINCE_1601)*10_000_000;
  let mut here=[0u32;2];
  // SAFETY: both point to two numbers of 32 bits, as the function asks for.
  if unsafe{FileTimeToLocalFileTime(&[ticks as u32,(ticks>>32) as u32],&mut here)}!=0{return ((u64::from(here[1])<<32|u64::from(here[0]))/10_000_000).saturating_sub(SINCE_1601);}
 }
 since
}
/// The day so many days after the first of January 1970.
fn date(days:u64)->(u64,u32,u32){
 // Counted from the first of March 2000 backwards by whole 400 years, a leap day is the last of its year.
 let (ages,day)=((days+719_468)/146_097,(days+719_468)%146_097);
 let year=(day-day/1460+day/36_524-day/146_096)/365;
 let day=day-(365*year+year/4-year/100);
 let month=(5*day+2)/153;
 (ages*400+year+u64::from(month>9),(if month<10{month+3}else{month-9}) as u32,(day-(153*month+2)/5+1) as u32)
}
/// Something that needs to be repaired: what shows it, how near people get hurt by it, and the area it closes, with what that was.
#[derive(Serialize,Deserialize)]
struct Broken {id:u64,shown:u64,reach:f64,area:Option<(usize,String)>}

#[derive(Default,Serialize,Deserialize)]
pub struct FreePlay {
 /// The points a player of several needs for each star, and how many of these are a medal.
 #[serde(default)]
 pub honours:(Vec<u32>,u32),
 /// The events that happen here: which, how many come in ten minutes, and the key of what the player is told.
 rates:Vec<(usize,f64,String)>,
 /// What came in for the running costs, until the player has read it.
 #[serde(skip)]
 pub grant:Option<String>,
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
 /// The numbers the file has for the events, as `<event>.<name>`.
 facts:HashMap<String,f64>,
 culprits:Vec<Culprit>,
 /// The bombs that tick, and when each goes off.
 bombs:Vec<(u64,f64)>,
 broken:Vec<Broken>,
 /// The cloud, the way it takes, and how far along that it is.
 cloud:Option<(u64,usize,f64)>,
 /// Whom a murderer has left behind and nobody has looked at yet, and those who were looked at.
 pub(super) murdered:Vec<u64>,
 examined:Vec<u64>,
 /// Until when a jam may last, and until when there are fireworks.
 jam:Option<f64>,
 fireworks:f64,
 /// Where the vehicles were a second ago.
 seen:HashMap<u64,[f64;3]>,
 /// The houses with a cushion in front of them.
 cushions:Vec<u64>,
 pub(super) seed:u64,
 /// The vehicles the map has standing about.
 cars:Vec<u64>,
 litter:Vec<(f64,Vec<u64>)>,
 /// Who is still inside a robbed house, and when he comes out.
 #[serde(default)]
 late:Vec<(f64,u64)>,
 /// How the map is put in order again, and when each thing is due for that.
 #[serde(default)]
 tidy:Option<Tidy>,
 #[serde(default)]
 dues:HashMap<u64,f64>,
 /// From which second of the day on how often each of the events comes, as a share of its rate.
 hours:Vec<(f64,Vec<(usize,f64)>)>,
 /// The sounds of the weather that play, by their files.
 skies:HashMap<String,i64>,
 pub incidents:Vec<Incident>,
 pub finished:u32,
 /// Mods whose events do not happen here have no money to earn.
 pub funds:Option<Funds>,
 /// Whether the map is one of the free play at all, also where no events are set.
 #[serde(default)]
 pub runs:bool,
 /// What is to be done in the city of the campaign, and what its services have learnt so far.
 #[serde(default)]
 pub city:Option<City>,
 #[serde(default)]
 pub levels:Vec<(String,u32)>,
 /// How often events come, as a share of what the file says.
 #[serde(default)]
 haste:Option<f64>,
 #[serde(default)]
 rating:Option<Rating>,
 #[serde(default)]
 pub level:Level,
 /// Whether this is the challenge, which gets harder and can be lost, and whether it is over.
 #[serde(default)]
 pub challenge:bool,
 #[serde(default)]
 pub over:bool,
 /// How many seconds this has gone on, and the part of a point that is earned already.
 #[serde(default)]
 pub played:f64,
 #[serde(default)]
 earned:f64,
}
/// How a file weighs what goes wrong: how much of it there may be on each level before no more events come, by how much
/// that grows with each tick, how far beyond it the challenge is lost, and the points for a minute of it when all is well.
#[derive(Serialize,Deserialize)]
struct Rating {limits:[f64;3],grows:f64,beyond:f64,pace:f64,weights:Vec<(String,f64)>}
/// What `cleanup` says: the least and the longest wait, and how far away the units of the player and every fire have to be
/// before a dead person, a wreck or something burnt out is seen to. For a felled tree the two distances differ.
#[derive(Serialize,Deserialize)]
struct Tidy {wait:[f64;2],dead:f64,wreck:f64,burnt:f64,tree:[f64;2]}
impl Tidy {
 fn read(plain:&str)->Option<Tidy>{
  let text=plain.split_once("<cleanup>")?.1.split("</cleanup>").next()?;
  let of=|tag:&str,key:&str|assets::attribute(text,text.find(&format!("<{tag}"))?,tag,key)?.trim().parse::<f64>().ok();
  let metres=|tag:&str,key:&str|of(tag,key).map_or(0.0,|far|far*METRE);
  Some(Tidy{wait:[of("wait","min")?,of("wait","max")?],dead:metres("killedperson","safetyradius"),wreck:metres("deletewreck","safetyradius"),burnt:metres("unburnobject","safetyradius"),
   tree:[metres("choppedtree","safetyradius_nopeople"),metres("choppedtree","safetyradius_nofire")]})
 }
}
/// How many ticks the game counts in a second.
// shortcut: taken from the forces of scripts, which are for a thirtieth of a second; time the challenge of the game to check it.
const TICKS:f64=30.0;
impl FreePlay {
 /// Reads the file of the events.
 pub(super) fn read(text:&str)->FreePlay{
  let plain=plain(text);
  let value=|within:&str,key:&str|within.match_indices(&format!("<{key}")).map(|(at,start)|&within[at+start.len()..]).find(|rest|rest.starts_with(char::is_whitespace))
   .and_then(|rest|rest.split('>').next()?.split('"').nth(1).map(str::to_string));
  let number=|within:&str,key:&str|value(within,key).and_then(|number|number.trim().parse::<f64>().ok());
  let mut play=FreePlay{between:number(&plain,"MinDurationBetweenEvents").unwrap_or(30.0),idle:number(&plain,"MaxIdleDuration").unwrap_or(5.0),bleeding:2.0,fuse:90.0,seed:1,..Default::default()};
  let limits=["Easy","Medium","Hard"].map(|level|number(&plain,&format!("UpperLimit{level}")).unwrap_or(f64::INFINITY));
  if limits.iter().all(|limit|limit.is_finite()) {
   let mut weights:Vec<(String,f64)>=plain.match_indices("<Factor ").filter_map(|(at,_)|Some((assets::attribute(&plain,at,"Factor","name")?.to_string(),assets::attribute(&plain,at,"Factor","value")?.trim().parse().ok()?))).collect();
   // The rules for two or three players stand before those for four, and both have all of these.
   let mut known=std::collections::HashSet::new();
   weights.retain(|weight|known.insert(weight.0.clone()));
   let usual=|key:&str|number(&plain,key).unwrap_or(0.0);
   play.rating=Some(Rating{limits,grows:usual("TimeFactor"),beyond:usual("ChallengeAbortRatingDifference"),pace:usual("InitialScorePerMinute"),weights});
  }
  play.last=play.between-number(&plain,"InitialEventWaitDuration").unwrap_or(5.0);
  play.tidy=Tidy::read(&plain);
  let factor=number(&plain,"GlobalEventFrequencyFactor").unwrap_or(1.0);
  for (index,(name,..)) in EVENTS.iter().enumerate() {
   // The city of the campaign has some that leave the houses or the water alone.
   let tame=TAME.iter().find(|tame|tame.1==*name).map(|tame|tame.0);
   let Some((at,block))=[Some(*name),tame].into_iter().flatten().find_map(|at|Some((at,plain.split_once(&format!("<{at}>"))?.1.split(&format!("</{at}>")).next()?))) else{continue};
   if Some(at)==tame{play.facts.insert(format!("{name}.Tame"),1.0);}
   let rate=number(block,"AverageFrequency").unwrap_or(0.0)*factor;
   if number(block,"Enabled")==Some(0.0)||rate<=0.0{continue;}
   if let Some(drain)=number(block,"LifeDrain"){play.bleeding=drain;}
   if let Some(fuse)=number(block,"AverageTimeTillExplode"){play.fuse=fuse;}
   for part in block.split('<').skip(1) {
    let key=part.split(char::is_whitespace).next().unwrap_or("");
    if let Some(fact)=number(&format!("<{part}"),key){play.facts.insert(format!("{name}.{key}"),fact);}
   }
   play.rates.push((index,rate,value(block,"SupervisorStart").unwrap_or_default()));
  }
  play
 }
 pub(super) fn haste(&self)->f64{self.haste.unwrap_or(1.0)}
 pub(super) fn hasten(&mut self,factor:f64){self.haste=Some(factor.max(0.0));}
 fn fact(&self,name:&str,usual:f64)->f64{self.facts.get(name).copied().unwrap_or(usual)}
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
 pub(super) fn random(&mut self)->f64{
  // From nothing nothing else would ever come, which is what a mission starts with.
  if self.seed==0{self.seed=0x9E37_79B9_7F4A_7C15;}
  self.seed^=self.seed<<13;self.seed^=self.seed>>7;self.seed^=self.seed<<17;
  (self.seed>>11) as f64/(1u64<<53) as f64
 }
 fn pick<T:Copy>(&mut self,from:&[T])->Option<T>{let at=(self.random()*from.len() as f64) as usize;from.get(at).copied()}
 /// Whether somebody is running amok with this car.
 pub(super) fn runs_amok(&self,car:u64)->bool{self.culprits.iter().any(|one|matches!(one.deed,Deed::Ram)&&one.target==Some(car))}
 fn involved(&self,id:u64)->bool{self.incidents.iter().any(|incident|incident.things.contains(&id))}
}

impl Stage {
 /// Gets a map ready for the free play.
 pub(super) fn freeplay(&mut self,map:&str){self.freeplay_for(map,1);}
 /// The same with the rules for so many players.
 pub fn freeplay_for(&mut self,map:&str,players:usize){
  if map.eq_ignore_ascii_case(city::CITY)&&self.city(){return;}
  let challenge=self.freeplay.challenge;
  let text=|file:&str|plain(&self.root.as_ref().and_then(|root|assets::resolve_game_ref(root,file)).and_then(|file|assets::read_text(&file).ok()).unwrap_or_default());
  let find=|file:&str|self.root.as_ref().and_then(|root|assets::resolve_game_ref(root,file));
  // What a mod changed counts more than the rules the game has for several.
  let shared=|name:&str,end:&str|Some(format!("Specs/{name}{end}.xml")).filter(|file|players>1&&find(file).is_some_and(|file|find(&format!("Specs/{name}.xml")).is_none_or(|own|own.parent()==file.parent())));
  let rules=|name:&str|text(&shared(name,"_mp").unwrap_or_else(||format!("Specs/{name}.xml")));
  let deluxe=if map.eq_ignore_ascii_case("dfreeplay"){"_d"}else{""};
  let kind=format!("fp_params_{}{deluxe}",if challenge{"challenge"}else{"endless"});
  // For two and three players the game only has what differs from the rules for four.
  let own=match players{2=>shared(&kind,"_2_mp"),3=>shared(&kind,"_3_mp"),_=>None}.map_or_else(String::new,|file|text(&file))+&rules(&kind);
  let common=text("Specs/freeplayparameters.xml");
  let funds=Funds::read(&own,&common,&rules(&format!("freeplaybase{deluxe}")));
  self.play_events(FreePlay{challenge,..FreePlay::read(&own)});
  self.rails.cycle=[&own,&common].into_iter().find_map(|text|assets::attribute(text,0,"TrainCycle","value")?.trim().parse().ok());
  let points=|tag:&str,key:&str|common.match_indices(&format!("<{tag} ")).filter_map(|(at,_)|assets::attribute(&common,at,tag,key)?.trim().parse().ok()).collect::<Vec<u32>>();
  self.freeplay.honours=(points("star","points"),points("medal","stars").first().copied().unwrap_or(0));
  self.freeplay.funds=funds.filter(|_|!self.freeplay.rates.is_empty());
  self.freeplay.runs=true;
  let seed=self.sow();
  // What the file of this kind of game leaves out stands in the common one.
  self.freeplay.read_hours(if own.contains("<timezone "){&own}else{&common});
  if !self.weather.change(&own,seed){self.weather.change(&common,seed);}
 }
 /// Has the events come in another order each time.
 pub(super) fn sow(&mut self)->u64{
  let seed=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1,|since|since.as_nanos() as u64);
  // Spread over all bits: two starts a moment apart would else begin alike.
  let seed=seed.wrapping_mul(0x9e37_79b9_7f4a_7c15)|1;
  self.freeplay.seed=seed;
  seed
 }
 pub(super) fn play_events(&mut self,play:FreePlay){
  // A script may have said how often they come before the file is read.
  self.freeplay=FreePlay{haste:self.freeplay.haste,..play};
  // Mods with calls of their own switch all of them off, and may use the names for something else.
  if self.freeplay.rates.is_empty(){return;}
  for thing in self.things.iter_mut() {
   let ready=READY.iter().any(|name|thing.begins(name))||thing.begins("industry_contam")&&thing.prototype.to_lowercase().contains("/particles/")
    ||thing.begins("hydrant")&&thing.name.to_lowercase().ends_with("effect");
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
  if self.freeplay.rates.is_empty()||self.freeplay.over{return;}
  self.freeplay.since+=dt;
  if self.freeplay.since<1.0{return;}
  let dt=std::mem::take(&mut self.freeplay.since);
  self.act();
  self.look_after();
  self.strive();
  let (lightning,hour)=(self.weather.lightning(),self.hour());
  self.account(hour);
  let play=&mut self.freeplay;
  play.last+=dt;
  play.calm=if play.incidents.is_empty(){play.calm+dt}else{0.0};
  play.played+=dt;
  if play.city.as_ref().is_some_and(|city|play.incidents.len()>=city.most()){return;}
  if !self.bearable(dt){return;}
  let play=&mut self.freeplay;
  let rates:Vec<f64>=play.rates.iter().map(|rate|if play.city.as_ref().is_some_and(|city|city.had(EVENTS[rate.0].0)){0.0}else if matches!(EVENTS[rate.0].2,Kind::Lightning){rate.1*lightning}else{rate.1*play.hourly(rate.0,hour)}*play.haste()).collect();
  let all:f64=rates.iter().sum();
  if all<=0.0||play.last<play.between||play.calm<play.idle&&play.random()>=all*dt/600.0{return;}
  // Some cannot happen: every crash was had, or nobody is about.
  for _ in 0..8 {
   let mut at=self.freeplay.random()*all;
   let Some(chosen)=rates.iter().position(|rate|{at-=rate;at<0.0}) else{return};
   let (event,_,told)=self.freeplay.rates[chosen].clone();
   let Some(more)=self.happen(event) else{continue};
   self.freeplay.last=-self.freeplay.fact(&format!("{}.MinDurationBetweenEventsOffset",EVENTS[event].0),0.0);
   self.say(&told);
   self.tell(told+more);
   return;
  }
 }
 /// Weighs what goes wrong and tells whether there is room for more. The challenge gives points for each minute, the
 /// fewer the more goes wrong, and is lost when it is too much.
 fn bearable(&mut self,dt:f64)->bool{
  let play=&self.freeplay;
  let Some(rating)=&play.rating else{return true};
  let now:f64=rating.weights.iter().map(|(what,weight)|self.count(what) as f64*weight).sum();
  let most=rating.limits[play.level as usize]+rating.grows*TICKS*play.played;
  let (earned,lost)=(rating.pace*dt/60.0*(1.0-now/most).max(0.0),now>most+rating.beyond);
  let play=&mut self.freeplay;
  if play.challenge {
   play.earned+=earned;
   if let Some(funds)=&mut play.funds{funds.points+=play.earned as i64;}
   play.earned=play.earned.fract();
   play.over=lost;
  }
  now<most&&!play.over
 }
 /// Which vehicles are back at the station, and the money of a new day.
 fn account(&mut self,hour:f64){
  let Some(mut funds)=self.freeplay.funds.take() else{return};
  funds.out.retain(|id,_|self.thing(*id).is_some_and(|thing|!thing.gone));
  if let Some(money)=funds.tick(hour){self.freeplay.grant=self.tell_filled("ID_FREEPLAY_EARNING",&[&money.to_string()]);}
  self.freeplay.funds=Some(funds);
 }
 /// Tells a text of the game with what goes into its gaps.
 fn tell_filled(&mut self,key:&str,gaps:&[&str])->Option<String>{
  let mut text=self.strings.get(&key.to_lowercase()).cloned()?;
  for gap in gaps{if let Some(at)=text.find("%d").into_iter().chain(text.find("%s")).min(){text.replace_range(at..at+2,gap);}}
  self.tell(text.clone());
  Some(text)
 }
 /// Passers-by who have nothing to do with any incident yet.
 fn passers(&self)->Vec<u64>{
  self.standing().filter(|person|person.role==CIVILIAN&&!person.yours&&person.house.is_none()&&person.guard.is_none()&&!person.arrested&&!person.fleeing&&!self.freeplay.involved(person.id)&&self.about(person.position)).map(|person|person.id).collect()
 }
 fn strike(&mut self,id:u64,drain:f64){
  let Some(person)=self.thing_mut(id) else{return};
  person.actions.clear();
  person.path=None;
  person.fall(ILL);
  person.drain=drain;
  self.changes.push(Change::Child(id));
 }
 /// A wagon that rolls over this place, turned so, hits whoever stands there. Says which vehicles it rams.
 // shortcut: a car of the traffic gets away with it, as one may still wait on a crossing for the road ahead; ram it once none does.
 pub(super) fn run_over(&mut self,prototype:&str,at:[f64;3],turn:f64)->Vec<u64>{
  let Some([back,right,front,left])=self.extent(prototype) else{return Vec::new()};
  let (sin,cos)=turn.sin_cos();
  let under=|place:[f64;3],wider:f64|{
   let to:[f64;3]=std::array::from_fn(|i|place[i]-at[i]);
   to[2].abs()<STEP&&(back..=front).contains(&(to[0]*cos+to[1]*sin))&&(right-wider..=left+wider).contains(&(to[1]*cos-to[0]*sin))
  };
  let hit:Vec<u64>=self.standing().filter(|person|person.house.is_none()&&under(person.position,0.0)).map(|person|person.id).collect();
  let rammed=self.things().filter(|thing|thing.kind==VEHICLE&&thing.visible()&&!thing.aloft()&&thing.burnt<BURNT&&!self.traffic.contains(&thing.id)&&!thing.on_rails()&&under(thing.position,FLANK)).map(|thing|thing.id).collect();
  for id in hit{self.strike(id,self.freeplay.bleeding);}
  rammed
 }
 /// Sets something on fire near a parked car.
 fn burn(&mut self,takes:impl Fn(&Thing)->bool)->Option<u64>{
  if self.freeplay.city.as_ref().is_some_and(City::zoned) {
   // Few cars of the whole city are near the areas, so what is in them is looked at first.
   let cars:Vec<[f64;3]>=self.freeplay.cars.iter().filter_map(|&car|Some(self.thing(car)?.position)).collect();
   let mut near:Vec<u64>=self.things().filter(|thing|!thing.hidden&&thing.burnt==0&&!thing.burning()&&takes(thing)&&self.about(thing.position)&&cars.iter().any(|&car|distance(car,thing.position)<NEAR)&&!self.freeplay.involved(thing.id)).map(|thing|thing.id).collect();
   while !near.is_empty() {
    let id=near.swap_remove((self.freeplay.random()*near.len() as f64) as usize);
    if self.kindle(id){return Some(id);}
   }
   return None;
  }
  for _ in 0..16 {
   let car=self.freeplay.pick(&self.freeplay.cars.clone())?;
   let Some(site)=self.thing(car).map(|car|car.position) else{continue};
   let near:Vec<u64>=self.things().filter(|thing|!thing.hidden&&thing.burnt==0&&!thing.burning()&&distance(site,thing.position)<NEAR&&takes(thing)&&!self.freeplay.involved(thing.id)).map(|thing|thing.id).collect();
   let Some(id)=self.freeplay.pick(&near) else{continue};
   if self.kindle(id){return Some(id);}
  }
  None
 }
 /// Whether events may happen here.
 fn about(&self,at:[f64;3])->bool{self.freeplay.city.as_ref().is_none_or(|city|city.covers(&self.areas,at))}
 fn kindle(&mut self,id:u64)->bool{
  // Cars have only places that hand no fire on.
  let Some((at,material))=self.fire_places(id).iter().enumerate().filter(|(_,place)|place.material.hottest>0.0).max_by_key(|(at,place)|(place.linked,std::cmp::Reverse(*at))).map(|(at,place)|(at,place.material)) else{return false};
  let now=self.seconds;
  let Some(thing)=self.thing_mut(id) else{return false};
  light(&mut thing.fires[at],&material);
  thing.effect=Some(now);
  true
 }
 /// Puts somebody new into the world.
 fn appear(&mut self,prototype:&str,kind:i64,at:[f64;3])->u64{
  let id=self.next_id;
  self.add(Thing::new(id,"Unnamed",prototype,kind,at));
  self.changes.push(Change::Created(id));
  id
 }
 /// The way of the map that begins nearest to a place, of those whose name begins like this.
 fn way_from(&self,name:&str,from:[f64;3])->Option<usize>{
  self.paths.iter().enumerate().filter(|(_,path)|path.0.get(..name.len()).is_some_and(|start|start.eq_ignore_ascii_case(name)))
   .filter_map(|(index,path)|Some((index,distance(from,*path.1.first()?)))).min_by(|a,b|a.1.total_cmp(&b.1)).map(|path|path.0)
 }
 /// Has the culprits go on with what they do, and lets the bombs go off whose time is up.
 fn act(&mut self){
  let now=self.seconds;
  let mut culprits=std::mem::take(&mut self.freeplay.culprits);
  culprits.retain_mut(|culprit|self.goes_on(culprit,now).unwrap_or(false));
  self.freeplay.culprits=culprits;
  let (due,ticking)=std::mem::take(&mut self.freeplay.bombs).into_iter().partition(|bomb:&(u64,f64)|bomb.1<=now);
  self.freeplay.bombs=ticking;
  for (bomb,_) in due{self.kindle(bomb);}
  self.come_out();
  self.shoot_back();
  self.shock();
  self.drift();
  if self.freeplay.fireworks>now {
   let ready:Vec<u64>=self.things().filter(|thing|thing.begins("firework")&&(thing.hidden||thing.effect.is_none_or(|since|now-since>LAUNCHES))).map(|thing|thing.id).collect();
   for _ in 0..ROCKETS {
    let Some(id)=self.freeplay.pick(&ready) else{break};
    self.show(id);
    let at=self.thing(id).map(|thing|thing.position);
    self.play(FIREWORK_SOUND.into(),at,false);
   }
  }
  if let Some(until)=self.freeplay.jam {
   let over=self.standing_cars().len() as f64<=self.freeplay.fact("EFPTrafficJam.NumCarsFinish",10.0);
   if over||now>until{self.freeplay.jam=None;}
   if !over&&now>until {
    self.freeplay.incidents.retain(|incident|incident.kind!=JAM);
    self.tell("Der Stau hat sich nicht rechtzeitig aufgelöst.".into());
   }
  }
  self.freeplay.seen=self.things().filter(|thing|thing.kind==VEHICLE&&!thing.hidden).map(|thing|(thing.id,thing.position)).collect();
 }
 /// Has the robber run off with what he took, and who was robbed come out and wave for help.
 fn come_out(&mut self){
  let now=self.seconds;
  let (due,left)=std::mem::take(&mut self.freeplay.late).into_iter().partition(|late:&(f64,u64)|late.0<=now);
  self.freeplay.late=left;
  for (_,id) in due {
   let Some(thing)=self.thing_mut(id) else{continue};
   thing.hidden=false;
   let robber=thing.role==GANGSTER_ROLE;
   self.changes.push(Change::Hidden(id));
   if robber{self.run_off(id);}
  }
 }
 /// Gives somebody a pistol as often as the file says, in percent.
 fn arm(&mut self,id:u64,fact:&str){
  if self.freeplay.random()*100.0<self.freeplay.fact(fact,0.0){if let Some(thing)=self.thing_mut(id){thing.equip(PISTOL);}}
 }
 /// Has those who run with a pistol stop for a shot when somebody of the squad comes near.
 // shortcut: the file only says how many are armed; that they shoot on the run is a guess.
 fn shoot_back(&mut self){
  let squad:Vec<(u64,[f64;3])>=self.standing().filter(|person|person.role==SQUAD&&person.house.is_none()).map(|person|(person.id,person.position)).collect();
  let shots:Vec<(u64,u64)>=self.standing().filter(|thing|thing.role==GANGSTER_ROLE&&thing.fleeing&&!thing.arrested&&thing.equipment==PISTOL&&thing.dazed.is_none()&&!matches!(thing.actions.front(),Some(Action::Shoot{..}))&&self.freeplay.involved(thing.id))
   .filter_map(|thing|{
    let reach=self.weapon(thing)?.reach;
    let near=squad.iter().map(|one|(distance(thing.position,one.1),one.0)).filter(|one|one.0<reach).min_by(|a,b|a.0.total_cmp(&b.0))?;
    Some((thing.id,near.1))
   }).collect();
  for (id,target) in shots{self.push(id,INSERT,Action::Shoot{target,left:0.0,chases:0});}
 }
 /// Shows an effect the map has ready, from its beginning.
 fn show(&mut self,id:u64){
  let now=self.seconds;
  if let Some(thing)=self.thing_mut(id){(thing.hidden,thing.effect)=(false,Some(now));}
  self.changes.push(Change::Hidden(id));
 }
 /// The cars of the traffic that did not move in the last second.
 fn standing_cars(&self)->Vec<u64>{
  self.traffic.iter().copied().filter(|&id|self.thing(id).zip(self.freeplay.seen.get(&id)).is_some_and(|(car,&seen)|distance(car.position,seen)<1.0)).collect()
 }
 /// Strikes who is too near to a broken box. Who can repair it knows how to go about it.
 fn shock(&mut self){
  let near:Vec<u64>=self.freeplay.broken.iter().filter(|broken|broken.reach>0.0).filter_map(|broken|Some((self.thing(broken.id)?.position,broken.reach)))
   .flat_map(|(at,reach)|self.standing().filter(move |person|distance(at,person.position)<reach&&!person.commands.contains("Use")).map(|person|person.id)).collect();
  for id in near{self.strike(id,self.freeplay.bleeding);}
 }
 /// Carries the cloud on, once a second.
 fn drift(&mut self){
  let Some((id,path,gone))=self.freeplay.cloud else{return};
  let mut left=gone+DRIFT;
  let at=self.paths[path].1.windows(2).find_map(|leg|{
   let long=distance(leg[0],leg[1]);
   if left>long{left-=long;return None;}
   Some(std::array::from_fn(|i|leg[0][i]+(leg[1][i]-leg[0][i])*left/long))
  });
  self.freeplay.cloud=at.map(|_|(id,path,gone+DRIFT));
  let Some(cloud)=self.thing_mut(id) else{return};
  match at{Some(at)=>cloud.position=at,None=>(cloud.hidden,cloud.taints)=(true,None)}
  self.changes.push(if at.is_some(){Change::Moved(id)}else{Change::Hidden(id)});
 }
 /// Has a parked car smoke until it blows up.
 fn spoil(&mut self)->Option<u64>{
  let mut parked=self.freeplay.cars.clone();
  parked.retain(|&id|self.thing(id).is_some_and(|car|!car.yours&&!car.hidden&&car.burnt==0&&car.smoking.is_none()&&self.about(car.position))&&!self.freeplay.involved(id)&&self.method(id,"IsCivilCar",&[]).is_some_and(|civil|civil.truth()));
  let car=self.freeplay.pick(&parked)?;
  let (now,fuse)=(self.seconds,self.freeplay.fuse*(0.5+self.freeplay.random()));
  let thing=self.thing_mut(car)?;
  (thing.smoking,thing.smoulder)=(Some(now),fuse);
  Some(car)
 }
 /// Has something be broken until somebody repairs it.
 fn break_down(&mut self,broken:Broken){
  self.usable(&[broken.id],true);
  self.freeplay.broken.push(broken);
 }
 /// The middle of one of the areas of a name, on the ground.
 fn place_in(&mut self,name:&str)->Option<[f64;3]>{
  let places:Vec<[f64;3]>=self.areas.iter().filter(|area|area.name.eq_ignore_ascii_case(name)).map(|area|std::array::from_fn(|i|f64::from(if i<2{(area.min[i]+area.max[i])/2.0}else{area.min[2]}))).collect();
  let [x,y,z]=self.freeplay.pick(&places)?;
  Some([x,y,self.floor_height(x,y).unwrap_or(z)])
 }
 /// Whether something only happens on another day than this.
 fn out_of_season(&self,event:&str,day:(u32,u32))->bool{self.freeplay.fact(&format!("{event}.IgnoreDate"),1.0)==0.0&&{let (_,month,now)=today();(month,now)!=day}}
 /// A dog has found somebody, who is no longer missing.
 pub(super) fn noticed(&mut self,id:u64){
  for incident in self.freeplay.incidents.iter_mut().filter(|incident|incident.kind==MISSED&&incident.things.contains(&id)){incident.helped=true;}
  self.tell("Der Rettungshund hat eine verletzte Person gefunden.".into());
 }
 /// Somebody has looked at who was killed, and knows now who did it.
 pub(super) fn examined(&mut self,id:u64){
  let Some(at)=self.freeplay.murdered.iter().position(|&body|body==id) else{return};
  self.freeplay.examined.push(self.freeplay.murdered.remove(at));
  self.freeplay.litter.push((self.seconds+LITTER,vec![id]));
  let near=self.freeplay.fact("EFPHomicide.AttractorRadius",1000.0);
  let Some(site)=self.thing(id).map(|body|body.position) else{return};
  let mut about:Vec<(f64,u64)>=self.passers().into_iter().filter_map(|id|Some((distance(site,self.thing(id)?.position),id))).collect();
  about.sort_by(|a,b|a.0.total_cmp(&b.0));
  // He is one of those who stand by and look, or whoever is nearest.
  let close:Vec<u64>=about.iter().filter(|who|who.0<near).map(|who|who.1).collect();
  let Some(who)=self.freeplay.pick(&close).or(about.first().map(|who|who.1)) else{return};
  if self.run_off(who).is_none(){return;}
  if let Some(incident)=self.freeplay.incidents.iter_mut().find(|incident|incident.things.contains(&id)){incident.things.push(who);}
  self.tell("Der Täter ist erkannt und flieht!".into());
 }
 /// The next step of a culprit. Nothing or `false` once he does no more harm.
 fn goes_on(&mut self,culprit:&mut Culprit,now:f64)->Option<bool>{
  let who=culprit.who;
  if matches!(culprit.deed,Deed::Drive|Deed::Ram)&&self.thing(who).is_some_and(|thief|thief.inside.is_some()) {
   let car=culprit.target?;
   let (flat,at,place,idle)=self.thing(car).map(|car|(car.flat||car.burnt==BURNT,beside(car),car.position,car.actions.is_empty()))?;
   if culprit.deed==Deed::Ram {
    let from=self.freeplay.seen.get(&car).copied().unwrap_or(place);
    let hit:Vec<u64>=self.standing().filter(|person|person.house.is_none()&&nearest(&[from,place],person.position).is_some_and(|near|distance(near.1,person.position)<BUMPER)).map(|person|person.id).collect();
    for id in hit{self.strike(id,self.freeplay.bleeding);}
    if idle&&!flat {
     // He begins his round anew.
     let path=self.way_past("amokdrivepath",place)?.0;
     for (_,to) in self.right_side(path,true){self.push(car,APPEND,Action::Move{to,going:false});}
    }
   }
   if !flat{return Some(true);}
   self.board(who,car,false);
   let thief=self.thing_mut(who)?;
   (thief.position,thief.inside,thief.hidden)=(at,None,false);
   self.changes.push(Change::Hidden(who));
   self.run_off(who);
   return Some(false);
  }
  let person=self.thing(who).filter(|person|!person.dead&&person.hurt.is_none()&&!person.arrested&&person.guard.is_none()&&person.inside.is_none())?;
  if person.dazed.is_some(){return Some(true);}
  let (at,busy)=(person.position,!person.actions.is_empty());
  match culprit.deed {
   Deed::Drive=>{
    let car=culprit.target?;
    let door=self.thing(car).filter(|car|!car.flat&&car.burnt==0).map(beside)?;
    if distance(at,door)>GRASP {
     if !busy{self.push(who,NEW_LIST,Action::Move{to:door,going:false});}
     return Some(true);
    }
    let path=self.way_from("carthief",door)?;
    self.board(who,car,true);
    self.thing_mut(car)?.parking=false;
    self.follow(car,path,true,NEW_LIST)?;
    return Some(true);
   },
   Deed::Drown=>{
    if !self.is_water(at){return Some(busy);}
    let drain=self.freeplay.bleeding;
    let person=self.thing_mut(who)?;
    person.actions.clear();
    person.path=None;
    person.fall(DROWNED);
    person.drain=drain;
    self.changes.push(Change::Child(who));
    return Some(false);
   },
   Deed::Jump=>{
    let house=culprit.target?;
    let safe=self.freeplay.cushions.contains(&house);
    if person.house.is_some() {
     if now<culprit.next&&!safe{return Some(true);}
     let place=self.cushion_place(house)?;
     let person=self.thing_mut(who)?;
     (person.position,person.house,person.fall)=([place[0],place[1],at[2]],None,Some(Fall::default()));
     self.changes.push(Change::Moved(who));
     return Some(true);
    }
    if self.floor_height(at[0],at[1]).is_some_and(|ground|at[2]>ground+GRASP/4.0){return Some(true);}
    if let Some(house)=self.thing_mut(house){house.flags.insert(TALKABLE,false);}
    if safe{
     self.calmed(who);
     self.play(format!("{TOOL_SOUNDS}jumpon.wav"),Some(at),false);
    }else{self.strike(who,self.freeplay.bleeding);}
    return Some(false);
   },
   Deed::Wait=>{
    let train=!busy&&self.rails.cars().filter_map(|car|self.thing(car)).any(|car|distance(at,car.position)<HIT);
    if train{self.strike(who,self.freeplay.bleeding);}
    return Some(!train);
   },
   Deed::Amok=>{
    // Whom he can see he shoots at, and he looks for others once nobody is left there.
    if let Some(target)=self.nearest_victim(who).filter(|_|!busy){self.push(who,NEW_LIST,Action::Shoot{target,left:0.0,chases:CHASES});}
    return Some(true);
   },
   Deed::Snipe=>{
    let reach=self.thing(who).and_then(|person|self.weapon(person)).map_or(0.0,|weapon|weapon.reach);
    let near=self.victims(who,reach);
    if let Some(target)=self.freeplay.pick(&near).filter(|_|!busy){self.push(who,NEW_LIST,Action::Shoot{target,left:0.0,chases:0});}
    return Some(true);
   },
   Deed::Sabotage=>{
    let whole=|car:&&Thing|car.kind==VEHICLE&&car.yours&&car.visible()&&car.burnt==0&&!car.burning()&&car.smoking.is_none()&&!car.free;
    let Some(door)=culprit.target.and_then(|car|self.thing(car)).filter(whole).map(beside) else{
     culprit.target=if now<culprit.next{None}else{self.things().filter(whole).min_by(|a,b|distance(at,a.position).total_cmp(&distance(at,b.position))).map(|car|car.id)};
     if culprit.target.is_some(){culprit.next=f64::MAX;}
     return Some(true);
    };
    if distance(at,door)>GRASP {
     // A vehicle that drives off is not lost sight of, but he starts anew.
     culprit.next=f64::MAX;
     self.push(who,NEW_LIST,Action::Move{to:door,going:false});
    }else if culprit.next==f64::MAX {
     culprit.next=now+self.freeplay.fact("EFPSaboteur.SaboteurTime",15.0);
     self.push(who,NEW_LIST,Action::Turn(door,culprit.target?));
    }else if now>=culprit.next {
     let fuse=self.freeplay.fact("EFPSaboteur.AverageTimeTillExplode",90.0)*(0.5+self.freeplay.random());
     let car=self.thing_mut(culprit.target.take()?)?;
     (car.smoking,car.smoulder)=(Some(now),fuse);
     culprit.next=now+self.freeplay.fact("EFPSaboteur.WaitTime",30.0);
    }
    return Some(true);
   },
   // Out of his car he only runs.
   Deed::Ram=>return Some(false),
   _=>{},
  }
  let Some(target)=culprit.target else{
   if now<culprit.next{return Some(true);}
   let range=self.range(culprit.deed);
   culprit.target=if culprit.deed==Deed::Arson {
    let near:Vec<u64>=self.things().filter(|thing|matches!(thing.kind,OBJECT|HOUSE)&&!thing.hidden&&!thing.burning()&&thing.burnt==0&&distance(at,thing.position)<range).map(|thing|thing.id).collect();
    (0..16).find_map(|_|self.freeplay.pick(&near).filter(|&id|self.fire_places(id).iter().any(|place|place.material.hottest>0.0)))
   }else{
    let near=self.victims(who,range);
    // With nobody left around him he goes to where people are.
    self.freeplay.pick(&near).or_else(||self.nearest_victim(who))
   };
   culprit.next=now;
   return Some(true);
  };
  // Who cannot be got at, or is down by another hand, is left alone.
  let goal=self.thing(target).filter(|mark|!mark.hidden&&!mark.seated()&&mark.hurt.is_none()&&!mark.burning()).map(|mark|mark.position);
  let Some(goal)=goal.filter(|_|now-culprit.next<PEACE*3.0) else{culprit.target=None;culprit.next=now;return Some(true);};
  let reach=if culprit.deed==Deed::Arson{self.reach(target)?+GRASP}else{GRASP};
  let far=distance(at,goal);
  if far>reach {
   // A person walks on in the meantime.
   if !busy||culprit.deed!=Deed::Arson{
    let share=if culprit.deed==Deed::Arson{(reach-GRASP/2.0)/far}else{0.0};
    self.push(who,NEW_LIST,Action::Move{to:std::array::from_fn(|i|goal[i]+(at[i]-goal[i])*share),going:false});
   }
   return Some(true);
  }
  self.push(who,NEW_LIST,Action::Turn(goal,target));
  if let Some(blow)=match culprit.deed{Deed::Bite=>Some("attack"),Deed::Brawl=>Some("fistfight"),_=>None} {
   for part in [Action::Animate(blow.into()),Action::Wait(BLOW),Action::Animate(String::new())]{self.push(who,APPEND,part);}
  }
  let pause=if culprit.deed==Deed::Arson{self.kindle(target);self.freeplay.fact("EFPArsonist.TimeToNextArson",45.0)}else{self.strike(target,self.freeplay.bleeding);PEACE};
  (culprit.target,culprit.next)=(None,now+pause);
  Some(true)
 }
 /// How far from him a culprit looks for what he does harm to.
 fn range(&self,deed:Deed)->f64{
  self.freeplay.fact(match deed{Deed::Arson=>"EFPArsonist.MaxDistance",Deed::Bite=>"EFPRabidDog.MaxDistance",Deed::Amok=>"EFPRunningAmok.ReactionRange",_=>"EFPRowdy.MaxDistance"},25.0)*METRES
 }
 /// Whom somebody could attack from where he is.
 fn victims(&self,who:u64,range:f64)->Vec<u64>{
  let Some(at)=self.thing(who).map(|thing|thing.position) else{return Vec::new()};
  self.standing().filter(|other|other.id!=who&&matches!(other.role,CIVILIAN|SQUAD)&&other.house.is_none()&&distance(at,other.position)<range).map(|other|other.id).collect()
 }
 fn nearest_victim(&self,who:u64)->Option<u64>{
  let far=|id|self.thing(id).zip(self.thing(who)).map_or(f64::MAX,|(thing,who)|distance(who.position,thing.position));
  self.victims(who,f64::MAX).into_iter().min_by(|&a,&b|far(a).total_cmp(&far(b)))
 }
 /// Somebody has done with a thing what it is there for: a bomb is harmless then.
 pub(super) fn used(&mut self,id:u64){
  if let Some(fixed)=self.crossings.iter_mut().find(|crossing|crossing.broken&&crossing.lights().contains(&id)) {
   fixed.broken=false;
   let lights=fixed.lights();
   self.usable(&lights,false);
   self.tell("Die Ampel ist repariert.".into());
  }
  if let Some(fixed)=self.rails.crossings.iter_mut().find(|crossing|crossing.broken&&crossing.gates.contains(&id)) {
   fixed.broken=false;
   let gates=fixed.gates.clone();
   self.usable(&gates,false);
   self.tell("Die Bahnschranke ist repariert.".into());
  }
  if let Some(at)=self.freeplay.broken.iter().position(|broken|broken.id==id) {
   let fixed=self.freeplay.broken.remove(at);
   self.usable(&[id],false);
   if let Some(shown)=self.thing_mut(fixed.shown){shown.hidden=true;}
   self.changes.push(Change::Hidden(fixed.shown));
   if let Some((area,was))=fixed.area{self.areas[area].terrain=was;}
   self.tell(if fixed.reach>0.0{"Der Schaltkasten ist repariert."}else{"Der Hydrant ist repariert."}.into());
  }
  if !self.freeplay.bombs.iter().any(|bomb|bomb.0==id){return;}
  self.freeplay.bombs.retain(|bomb|bomb.0!=id);
  if let Some(bomb)=self.thing_mut(id){bomb.hidden=true;bomb.flags.insert(USABLE,false);self.changes.push(Change::Hidden(id));}
  self.tell("Die Bombe ist entschärft.".into());
 }
 fn usable(&mut self,things:&[u64],usable:bool){
  for &id in things{if let Some(thing)=self.thing_mut(id){thing.flags.insert(USABLE,usable);}}
 }
 /// Somebody no longer wants to die.
 fn calmed(&mut self,who:u64){
  if let Some(person)=self.thing_mut(who){(person.behaviour,person.fall)=(0,None);person.actions.clear();person.path=None;}
  self.freeplay.litter.push((self.seconds+LITTER,vec![who]));
  self.tell("Die Person ist in Sicherheit.".into());
 }
 /// Somebody has been talked to, himself or up to his house: he may give up what he is about to do, or he waits longer.
 pub(super) fn talked(&mut self,to:u64){
  let Some(at)=self.freeplay.culprits.iter().position(|culprit|match culprit.deed {
   Deed::Jump=>(culprit.who==to||culprit.target==Some(to))&&self.thing(culprit.who).is_some_and(|person|person.house.is_some()),
   Deed::Wait=>culprit.who==to,
   _=>false,
  }) else{return};
  let name=if self.freeplay.culprits[at].deed==Deed::Jump{"EFPEventSuicideWindow"}else{"EFPEventSuicideTrack"};
  if self.freeplay.random()*100.0>=self.freeplay.fact(&format!("{name}.ChanceChangeMind"),25.0) {
   self.freeplay.culprits[at].next+=self.freeplay.fact(&format!("{name}.WaitingTimeIncrease"),0.0);
   self.tell("Die Person lässt sich noch nicht überzeugen.".into());
   return;
  }
  let culprit=self.freeplay.culprits.remove(at);
  self.calmed(culprit.who);
  let Some(house)=culprit.target else{return};
  if let Some(house)=self.thing_mut(house){house.flags.insert(TALKABLE,false);}
  // He goes back into the room behind him, which cannot be seen.
  if let Some(person)=self.thing_mut(culprit.who){person.hidden=true;}
  self.changes.push(Change::Hidden(culprit.who));
 }
 /// Lays the jump cushion in front of a house.
 pub(super) fn lay_cushion(&mut self,house:u64){
  let Some(place)=self.cushion_place(house) else{return};
  let laid=self.appear(CUSHION_LAID,OBJECT,place);
  self.play(format!("{TOOL_SOUNDS}Cushion01.wav"),Some(place),false);
  self.freeplay.cushions.push(house);
  self.freeplay.litter.push((self.seconds+LITTER,vec![laid]));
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
 /// The way of the map that goes by nearest to a place, of those whose name begins like this, and how far off it does.
 fn way_past(&self,name:&str,from:[f64;3])->Option<(usize,f64)>{
  self.paths.iter().enumerate().filter(|(_,path)|path.0.get(..name.len()).is_some_and(|start|start.eq_ignore_ascii_case(name)))
   .filter_map(|(index,path)|Some((index,distance(from,nearest(&path.1,from)?.1)))).min_by(|a,b|a.1.total_cmp(&b.1))
 }
 /// Makes an event happen, unless the map has nothing for it. Gives what the key of its text ends with.
 fn happen(&mut self,event:usize)->Option<&'static str>{
  let (name,kind,does)=EVENTS[event];
  let mut more="";
  let (mut things,mut wrecks,mut scene)=(Vec::new(),Vec::new(),Vec::new());
  match does {
   Kind::Ill(drain)=>{
    let who=self.freeplay.pick(&self.passers())?;
    self.strike(who,drain);
    things.push(who);
   },
   Kind::Fire(kinds,inside)=>{
    let tame=self.freeplay.fact(&format!("{name}.Tame"),0.0)>0.0;
    let what=self.burn(|thing|kinds.contains(&thing.kind)&&!(tame&&matches!(thing.kind,HOUSE|OPEN_HOUSE)))?;
    things.push(what);
    let within:Vec<u64>=self.standing().filter(|person|inside&&person.house==Some(what)).map(|person|person.id).collect();
    for person in within{if self.freeplay.random()*100.0<self.freeplay.fact(&format!("{name}.InjureInhousePersons"),50.0){self.strike(person,self.freeplay.bleeding);things.push(person);}}
   },
   Kind::Lightning=>things.push(self.burn(|thing|matches!(thing.kind,HOUSE|OBJECT))?),
   Kind::Defect=>{
    let car=self.spoil()?;
    things.push(car);
   },
   Kind::Crash=>{
    let number=|thing:&Thing|{
     let name=thing.name.to_lowercase();
     let (kind,rest)=name.split_once('_')?;
     matches!(kind,"ccar"|"ccard"|"ccarp").then(||rest.trim_end_matches(char::is_alphabetic).to_string())
    };
    let dry=self.freeplay.fact(&format!("{name}.Tame"),0.0)>0.0;
    let mut ready:Vec<String>=self.things().filter(|thing|thing.hidden&&thing.begins("ccar_")&&self.about(thing.position)&&!(dry&&self.in_water(thing.position))).filter_map(number).collect();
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
    let [long,strong]=[("CameraShakeDuration",10.0),("CameraShakeStrength",30.0)].map(|(name,usual)|self.freeplay.fact(&format!("EFPEarthquake.{name}"),usual));
    self.film.shake(long,strong,self.seconds);
    // The file has the numbers with half as many more or fewer.
    let [houses,hurt]=[("AverageNumberOfBurningHouses",2.0),("AverageNumberOfInjuredPersons",5.0)].map(|(name,usual)|(self.freeplay.fact(&format!("EFPEarthquake.{name}"),usual)*(0.5+self.freeplay.random())).round() as usize);
    for _ in 0..houses{things.extend(self.burn(|thing|thing.kind==HOUSE));}
    for _ in 0..hurt {
     let Some(who)=self.freeplay.pick(&self.passers().into_iter().filter(|who|!things.contains(who)).collect::<Vec<_>>()) else{break};
     self.strike(who,self.freeplay.bleeding);
     things.push(who);
    }
   },
   Kind::Theft(house)=>{
    let mut out=None;
    let at=if house.is_empty(){let victim=self.freeplay.pick(&self.passers())?;self.thing(victim)?.position}else{
     let robbed:Vec<u64>=self.things().filter(|thing|thing.is_named(house)&&self.about(thing.position)).map(|thing|thing.id).collect();
     let robbed=self.freeplay.pick(&robbed)?;
     let at=self.entrance(robbed,true,GRASP)?;
     if let Some(far)=self.freeplay.facts.get(&format!("{name}.VictimMoveDistance")).copied(){out=self.entrance(robbed,true,GRASP+far*METRES);}
     at
    };
    let prototype=self.freeplay.pick(&THIEVES)?;
    let id=self.appear(prototype,PERSON,at);
    if self.run_off(id).is_none() {
     self.thing_mut(id)?.gone=true;
     self.changes.push(Change::Deleted(id));
     return None;
    }
    self.arm(id,&format!("{name}.Armed"));
    self.arm(id,&format!("{name}.IsArmed"));
    let inside=self.freeplay.fact(&format!("{name}.TimeInBank"),0.0);
    if inside>0.0 {
     let robber=self.thing_mut(id)?;
     robber.hidden=true;
     robber.actions.clear();
     self.freeplay.late.push((self.seconds+inside,id));
    }
    if let (Some(out),Some(model))=(out,self.freeplay.pick(&self.passers()).and_then(|model|Some(self.thing(model)?.prototype.clone()))) {
     let robbed=self.appear(&model,PERSON,at);
     let person=self.thing_mut(robbed)?;
     (person.role,person.hidden)=(CIVILIAN,true);
     let [wait,wave]=[("VictimWaitTime",3.0),("VictimWaveTime",30.0)].map(|(what,usual)|self.freeplay.fact(&format!("{name}.{what}"),usual));
     self.freeplay.late.push((self.seconds+wait,robbed));
     self.push(robbed,NEW_LIST,Action::Wait(wait as f32));
     for step in [Action::Move{to:out,going:false},Action::Animate("wavehelp".into()),Action::Wait(wave as f32),Action::Animate(String::new()),Action::Move{to:at,going:false},Action::Delete]{self.push(robbed,APPEND,step);}
    }
    things.push(id);
   },
   Kind::Deed(deed)=>{
    let (near,range)=(self.passers(),self.range(deed));
    // The file wants somebody near him to be harmed; anybody can set a fire.
    let who=(0..16).find_map(|_|self.freeplay.pick(&near).filter(|&who|deed==Deed::Arson||!self.victims(who,range).is_empty()))?;
    let who=if deed==Deed::Bite {
     // It comes from somewhere near by, not out of the ground beside a man.
     let at=self.thing(who)?.position;
     let car=self.freeplay.cars.iter().filter_map(|&id|{let car=self.thing(id)?;Some((distance(at,car.position),beside(car)))}).min_by(|a,b|a.0.total_cmp(&b.0))?.1;
     let dog=self.appear(DOG,PERSON,car);
     self.thing_mut(dog)?.role=ANIMAL;
     dog
    }else {
     let shot=["ShootPower","ShootRange","ShotDuration"].map(|name|self.freeplay.facts.get(&format!("EFPRunningAmok.{name}")).copied());
     let person=self.thing_mut(who)?;
     person.actions.clear();
     (person.role,person.path)=(GANGSTER_ROLE,None);
     if deed==Deed::Amok{person.equip(PISTOL);person.shots=[shot[0],shot[1].map(|range|range*METRES),shot[2]];}
     self.changes.push(Change::Child(who));
     who
    };
    self.freeplay.culprits.push(Culprit{who,deed,target:None,next:self.seconds});
    things.push(who);
   },
   Kind::Bomb=>{
    let ready:Vec<u64>=self.things().filter(|thing|thing.hidden&&thing.burnt==0&&thing.is_named("bomb")).map(|thing|thing.id).collect();
    let bomb=self.freeplay.pick(&ready)?;
    let at=self.thing(bomb)?.position;
    let prototype=self.freeplay.pick(&THIEVES)?;
    let who=self.appear(prototype,PERSON,at);
    self.run_off(who)?;
    self.arm(who,"EFPBomber.Armed");
    let (least,most)=(self.freeplay.fact("EFPBomber.MinBombTime",90.0),self.freeplay.fact("EFPBomber.MaxBombTime",120.0));
    let due=self.seconds+least+(most-least)*self.freeplay.random();
    self.freeplay.bombs.push((bomb,due));
    let thing=self.thing_mut(bomb)?;
    thing.hidden=false;
    thing.flags.insert(USABLE,true);
    self.changes.push(Change::Hidden(bomb));
    things=vec![bomb,who];
   },
   Kind::CarTheft=>{
    let ready:Vec<u64>=self.things().filter(|thing|thing.is_named("stolencar")&&!thing.hidden&&thing.burnt==0&&!thing.flat&&!self.freeplay.involved(thing.id)).map(|thing|thing.id).collect();
    let near=self.passers();
    let (car,who)=(self.freeplay.pick(&ready)?,self.freeplay.pick(&near)?);
    // That is why the file can ask for it so often: hardly ever is somebody near enough.
    if distance(self.thing(car)?.position,self.thing(who)?.position)>self.freeplay.fact("EFPEventCarTheft.MaxRadius",75.0)*METRES{return None;}
    self.way_from("carthief",self.thing(car)?.position)?;
    let person=self.thing_mut(who)?;
    person.actions.clear();
    (person.role,person.path)=(GANGSTER_ROLE,None);
    self.changes.push(Change::Child(who));
    self.freeplay.culprits.push(Culprit{who,deed:Deed::Drive,target:Some(car),next:self.seconds});
    things=vec![car,who];
   },
   Kind::Drown=>{
    let ways:Vec<usize>=self.paths.iter().enumerate().filter(|(_,path)|path.0.to_lowercase().starts_with("drowning")&&!path.1.is_empty()).map(|path|path.0).collect();
    let path=self.freeplay.pick(&ways)?;
    let near=self.passers();
    let model=self.freeplay.pick(&near)?;
    let model=self.thing(model)?.prototype.clone();
    let who=self.appear(&model,PERSON,self.paths[path].1[0]);
    self.follow(who,path,true,NEW_LIST)?;
    self.freeplay.culprits.push(Culprit{who,deed:Deed::Drown,target:None,next:self.seconds});
    things.push(who);
   },
   Kind::Hostages=>{
    let ready:Vec<u64>=self.things().filter(|thing|thing.hidden&&thing.is_named("house_person")&&thing.house.is_some()).map(|thing|thing.id).collect();
    let who=self.freeplay.pick(&ready)?;
    let near=self.passers();
    let armed=GANGSTERS.iter().position(|name|*name=="ATTACKSQUAD")? as i64;
    let taker=self.thing_mut(who)?;
    (taker.hidden,taker.role,taker.behaviour)=(false,GANGSTER_ROLE,BEHAVIOURS+armed);
    taker.equip(PISTOL);
    let (at,house)=(taker.position,taker.house);
    self.changes.push(Change::Hidden(who));
    for side in 0..HELD {
     let model=self.freeplay.pick(&near)?;
     let model=self.thing(model)?.prototype.clone();
     let held=self.appear(&model,PERSON,[at[0]+GRASP*(side as f64-0.5),at[1]+GRASP*(side as f64-0.5),at[2]]);
     self.thing_mut(held)?.house=house;
     scene.push(held);
    }
    things.push(who);
   },
   Kind::Crowd=>{
    let near=self.passers();
    let (range,most)=(self.freeplay.fact("EFPDemonstration.MaxDistance",50.0)*METRES,self.freeplay.fact("EFPDemonstration.MaxDemonstrants",10.0));
    // Two are no crowd.
    let middle=(0..16).find_map(|_|{
     let middle=self.freeplay.pick(&near)?;
     let middle=self.thing(middle)?.position;
     things=near.iter().copied().filter(|&id|self.thing(id).is_some_and(|person|distance(middle,person.position)<range)).take(most as usize).collect();
     (things.len()>2).then_some(middle)
    })?;
    let throws=["THROWSTONES","THROWSTONES","THROWMOLOTOV"].map(|name|BEHAVIOURS+GANGSTERS.iter().position(|known|*known==name).unwrap_or(0) as i64);
    for (at,&id) in things.iter().enumerate() {
     let (sin,cos)=(at as f64/things.len() as f64*std::f64::consts::TAU).sin_cos();
     let person=self.thing_mut(id)?;
     (person.role,person.path,person.behaviour)=(GANGSTER_ROLE,None,throws[at%throws.len()]);
     self.push(id,NEW_LIST,Action::Move{to:[middle[0]+cos*GRASP*1.5,middle[1]+sin*GRASP*1.5,middle[2]],going:false});
    }
   },
   Kind::Lights=>{
    let whole:Vec<usize>=self.crossings.iter().enumerate().filter(|(_,crossing)|!crossing.broken&&!crossing.lights().is_empty()).map(|crossing|crossing.0).collect();
    let crossing=self.freeplay.pick(&whole)?;
    self.crossings[crossing].broken=true;
    let lights=self.crossings[crossing].lights();
    self.usable(&lights,true);
    things.push(lights[0]);
   },
   Kind::Gates=>{
    let whole:Vec<usize>=self.rails.crossings.iter().enumerate().filter(|(_,crossing)|!crossing.broken).map(|crossing|crossing.0).collect();
    let crossing=self.freeplay.pick(&whole)?;
    self.rails.crossings[crossing].broken=true;
    let gates=self.rails.crossings[crossing].gates.clone();
    self.usable(&gates,true);
    things.push(gates[0]);
   },
   Kind::Window=>{
    let ready:Vec<(u64,u64)>=self.things().filter(|thing|thing.hidden&&thing.is_named("person_suicide_window")&&!thing.dead).filter_map(|thing|Some((thing.id,thing.house?))).collect();
    let (who,house)=self.freeplay.pick(&ready)?;
    self.cushion_place(house)?;
    self.freeplay.cushions.retain(|&laid|laid!=house);
    self.thing_mut(house)?.flags.insert(TALKABLE,true);
    let person=self.thing_mut(who)?;
    (person.hidden,person.behaviour)=(false,PANIC);
    self.changes.push(Change::Hidden(who));
    let next=self.seconds+self.freeplay.fact("EFPEventSuicideWindow.WaitingTime",180.0);
    self.freeplay.culprits.push(Culprit{who,deed:Deed::Jump,target:Some(house),next});
    things.push(who);
   },
   Kind::Track=>{
    let ways:Vec<usize>=self.paths.iter().enumerate().filter(|(_,path)|path.0.to_lowercase().starts_with("path_suicide_track")&&!path.1.is_empty()).map(|path|path.0).collect();
    let path=self.freeplay.pick(&ways)?;
    let near=self.passers();
    let model=self.freeplay.pick(&near)?;
    let model=self.thing(model)?.prototype.clone();
    let who=self.appear(&model,PERSON,self.paths[path].1[0]);
    self.follow(who,path,true,NEW_LIST)?;
    let person=self.thing_mut(who)?;
    person.behaviour=PANIC;
    // What comes last takes him off the map, but he stays there.
    person.actions.pop_back();
    self.freeplay.culprits.push(Culprit{who,deed:Deed::Wait,target:None,next:self.seconds});
    things.push(who);
   },
   Kind::Birds=>{
    let mut ready:Vec<String>=self.things().filter(|thing|thing.hidden&&thing.begins("flu")).map(|thing|thing.name.to_lowercase()).collect();
    ready.sort();
    ready.dedup();
    let flock=ready.get((self.freeplay.random()*ready.len() as f64) as usize)?.clone();
    let taint=(self.constant("CONTAMINATION_BIOLOGICAL")?.int(),self.freeplay.fact("EFPBirdFlu.ContamRange",5.0)*METRES);
    things=self.things().filter(|thing|thing.is_named(&flock)).map(|thing|thing.id).collect();
    for &id in &things {
     let bird=self.thing_mut(id)?;
     (bird.hidden,bird.dead,bird.taints)=(false,true,Some(taint));
     bird.flags.insert(PULLABLE,true);
     self.changes.push(Change::Hidden(id));
    }
   },
   Kind::Hail=>{
    let mut some=|least:&str,most:&str|{
     let (least,most)=(self.freeplay.fact(least,1.0),self.freeplay.fact(most,3.0));
     (least+(most-least+1.0)*self.freeplay.random()) as usize
    };
    let (hurt,broken)=(some("EFPHail.MinVictims","EFPHail.MaxVictims"),some("EFPHail.MinDamagedVehicles","EFPHail.MaxDamagedVehicles"));
    for _ in 0..hurt {
     let Some(who)=self.freeplay.pick(&self.passers().into_iter().filter(|who|!things.contains(who)).collect::<Vec<_>>()) else{break};
     self.strike(who,self.freeplay.bleeding);
     things.push(who);
    }
    for _ in 0..broken{things.extend(self.spoil());}
    self.weather.hail(HAIL);
   },
   Kind::Ram=>{
    let most=self.freeplay.fact("EFPAmokDrive.MaxPathDistance",2000.0);
    let mut parked=self.freeplay.cars.clone();
    parked.retain(|&id|self.thing(id).is_some_and(|car|!car.yours&&!car.hidden&&car.burnt==0&&!car.flat&&car.smoking.is_none()&&self.way_past("amokdrivepath",car.position).is_some_and(|way|way.1<most))
     &&!self.freeplay.involved(id)&&self.method(id,"IsCivilCar",&[]).is_some_and(|civil|civil.truth()));
    let car=self.freeplay.pick(&parked)?;
    let (at,door)=self.thing(car).map(|car|(car.position,beside(car)))?;
    let (path,_)=self.way_past("amokdrivepath",at)?;
    let prototype=self.freeplay.pick(&THIEVES)?;
    let who=self.appear(prototype,PERSON,door);
    self.thing_mut(who)?.role=GANGSTER_ROLE;
    self.board(who,car,true);
    self.thing_mut(car)?.parking=false;
    self.follow(car,path,true,NEW_LIST)?;
    // What comes last takes the car off the map, but he goes on.
    self.thing_mut(car)?.actions.pop_back();
    self.freeplay.culprits.push(Culprit{who,deed:Deed::Ram,target:Some(car),next:self.seconds});
    things=vec![car,who];
   },
   Kind::Jam=>{
    let stuck=self.standing_cars();
    if self.freeplay.jam.is_some()||(stuck.len() as f64)<self.freeplay.fact("EFPTrafficJam.NumCarsStart",20.0){return None;}
    self.freeplay.jam=Some(self.seconds+self.freeplay.fact("EFPTrafficJam.CountdownTime",300.0));
    things.push(stuck[stuck.len()/2]);
   },
   Kind::Hydrant=>{
    let ready:Vec<(u64,u64)>=self.things().filter(|jet|jet.hidden&&jet.begins("hydrant")).filter_map(|jet|{
     let number=jet.name.to_lowercase().strip_suffix("effect")?.to_string();
     Some((self.things().find(|thing|thing.is_named(&number)&&thing.burnt==0)?.id,jet.id))
    }).collect();
    let (id,shown)=self.freeplay.pick(&ready)?;
    let water=format!("{}water",self.thing(id)?.name);
    let area=self.areas.iter().position(|area|area.name.eq_ignore_ascii_case(&water));
    let area=area.map(|area|(area,std::mem::replace(&mut self.areas[area].terrain,crate::signals::STOP.into())));
    self.show(shown);
    self.break_down(Broken{id,shown,reach:0.0,area});
    things.push(id);
   },
   Kind::Power=>{
    let ready:Vec<u64>=self.things().filter(|thing|thing.begins("ebox")&&!thing.hidden&&thing.burnt==0&&!self.freeplay.involved(thing.id)).map(|thing|thing.id).collect();
    let id=self.freeplay.pick(&ready)?;
    let at=self.thing(id)?.position;
    let shown=self.appear(SPARKS,OBJECT,[at[0],at[1],at[2]+GRASP/2.0]);
    self.show(shown);
    let reach=self.freeplay.fact("EFPElectricShock.AreaRadius",100.0);
    self.break_down(Broken{id,shown,reach,area:None});
    things.push(id);
   },
   Kind::Saboteur=>{
    let vehicles:Vec<[f64;3]>=self.things().filter(|car|car.kind==VEHICLE&&car.yours&&car.visible()&&car.burnt==0).map(|car|car.position).collect();
    let goal=self.freeplay.pick(&vehicles)?;
    let who=self.passers().into_iter().filter_map(|id|Some((distance(goal,self.thing(id)?.position),id))).min_by(|a,b|a.0.total_cmp(&b.0))?.1;
    let person=self.thing_mut(who)?;
    person.actions.clear();
    (person.role,person.path)=(GANGSTER_ROLE,None);
    self.changes.push(Change::Child(who));
    self.freeplay.culprits.push(Culprit{who,deed:Deed::Sabotage,target:None,next:self.seconds});
    things.push(who);
   },
   Kind::Sniper=>{
    let at=self.place_in("sniper")?;
    let prototype=self.freeplay.pick(&THIEVES)?;
    let who=self.appear(prototype,PERSON,at);
    let person=self.thing_mut(who)?;
    person.role=GANGSTER_ROLE;
    person.equip(RIFLE);
    self.freeplay.culprits.push(Culprit{who,deed:Deed::Snipe,target:None,next:self.seconds});
    things.push(who);
   },
   Kind::Missing=>{
    const PLACES:[(&str,&str);5]=[("missingA","A"),("missingB","B"),("missingC","C"),("missingD","D"),("missingE","E")];
    let ready:Vec<(u64,&(&str,&str))>=self.things().filter(|thing|thing.kind==PERSON&&thing.hidden&&thing.hurt.is_none()).filter_map(|thing|Some((thing.id,PLACES.iter().find(|place|thing.is_named(place.0))?))).collect();
    let (who,place)=self.freeplay.pick(&ready)?;
    let drain=self.freeplay.bleeding*self.freeplay.fact("EFPMissingPerson.InjureFactor",0.1);
    self.thing_mut(who)?.hidden=false;
    self.strike(who,drain);
    self.changes.push(Change::Hidden(who));
    (more,things)=(place.1,vec![who]);
   },
   Kind::Homicide=>{
    let at=self.place_in("homicide")?;
    let near=self.passers();
    let model=self.freeplay.pick(&near)?;
    let model=self.thing(model)?.prototype.clone();
    let who=self.appear(&model,PERSON,at);
    self.strike(who,0.0);
    self.thing_mut(who)?.dead=true;
    self.freeplay.murdered.push(who);
    things.push(who);
   },
   Kind::Cloud=>{
    if self.freeplay.cloud.is_some(){return None;}
    let ways:Vec<usize>=self.paths.iter().enumerate().filter(|(_,path)|path.0.to_lowercase().starts_with("radioactive")&&path.1.len()>1).map(|path|path.0).collect();
    let path=self.freeplay.pick(&ways)?;
    let taint=(self.constant("CONTAMINATION_ATOMIC")?.int(),self.freeplay.fact("EFPRadioactiveCloud.ContaminationRadius",1000.0));
    let id=self.appear(CLOUD,OBJECT,self.paths[path].1[0]);
    self.thing_mut(id)?.taints=Some(taint);
    self.show(id);
    self.freeplay.cloud=Some((id,path,0.0));
    things.push(id);
   },
   Kind::Zombies=>{
    if self.out_of_season(name,(10,31)){return None;}
    things=self.things().filter(|thing|thing.kind==PERSON&&thing.hidden&&!thing.dead&&thing.is_named("zombie")).map(|thing|thing.id).collect();
    for &who in &things {
     let zombie=self.thing_mut(who)?;
     (zombie.hidden,zombie.role)=(false,GANGSTER_ROLE);
     self.changes.push(Change::Hidden(who));
     self.freeplay.culprits.push(Culprit{who,deed:Deed::Brawl,target:None,next:self.seconds});
    }
   },
   Kind::Fireworks=>{
    if self.out_of_season(name,(12,31))||!self.things().any(|thing|thing.begins("firework")){return None;}
    self.freeplay.fireworks=self.seconds+self.freeplay.fact("EFPSylvester.Duration",90.0);
    return Some(more);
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
  // The map says in which area to look for who is missed.
  let position=self.thing(things[0]).filter(|_|kind==MISSED).and_then(|who|self.areas.iter().find(|area|area.name.eq_ignore_ascii_case(&who.name))).map_or(position,|area|[0,1].map(|i|(area.min[i]+area.max[i])/2.0));
  let mut incident=Incident{kind,position,at:position,things,wrecks,scene,..Default::default()};
  incident.needs=self.needs(&incident).iter().fold(0,|all,need|all|need.1);
  incident.missing=incident.needs;
  self.freeplay.incidents.push(incident);
  Some(more)
 }
 /// What of an incident is still to be dealt with, each with the services that do so.
 fn needs(&self,incident:&Incident)->Vec<(u64,u8)>{
  if incident.kind==JAM{return self.freeplay.jam.map(|_|(incident.things[0],POLICE)).into_iter().collect();}
  let towed=|id:u64|self.things().any(|truck|truck.cargo==Some(id));
  incident.things.iter().filter_map(|&id|{
   let thing=self.thing(id)?;
   if self.freeplay.murdered.contains(&id){return Some((id,POLICE));}
   if self.freeplay.broken.iter().any(|broken|broken.id==id){return Some((id,TECHNICAL));}
   if thing.taints.is_some()&&!thing.hidden{return Some((id,FIRE_SERVICE));}
   if self.freeplay.culprits.iter().any(|culprit|matches!(culprit.deed,Deed::Drive|Deed::Ram)&&culprit.target==Some(id)&&self.thing(culprit.who).is_some_and(|thief|thief.inside==Some(id))){return Some((id,POLICE));}
   if self.freeplay.bombs.iter().any(|bomb|bomb.0==id){return Some((id,TECHNICAL));}
   if self.freeplay.culprits.iter().any(|culprit|culprit.deed==Deed::Drown&&culprit.who==id){return Some((id,RESCUE));}
   if let Some(culprit)=self.freeplay.culprits.iter().find(|culprit|matches!(culprit.deed,Deed::Jump|Deed::Wait)&&culprit.who==id){return Some((id,if culprit.deed==Deed::Jump{FIRE_SERVICE|POLICE}else{POLICE}));}
   if self.crossings.iter().any(|crossing|crossing.broken&&crossing.lights().contains(&id))||self.rails.crossings.iter().any(|crossing|crossing.broken&&crossing.gates.contains(&id)){return Some((id,TECHNICAL));}
   let mut needs=if thing.burning()||thing.smoking.is_some(){FIRE_SERVICE}else{0};
   if thing.kind==PERSON {
    if thing.inside.is_some()||thing.dead{return None;}
    if thing.role==GANGSTER_ROLE||self.freeplay.culprits.iter().any(|culprit|culprit.who==id&&culprit.deed==Deed::Bite&&thing.hurt.is_none()){needs|=POLICE;}
    if thing.hurt.is_some()&&thing.role!=ANIMAL{needs|=RESCUE;}
    if !thing.tainted.is_empty(){needs|=FIRE_SERVICE;}
    if thing.hurt.is_some()&&self.held_fast(id){needs|=TECHNICAL;}
   }else if (incident.wrecks.contains(&id)||thing.kind==VEHICLE&&thing.burnt==BURNT)&&!towed(id){needs|=TECHNICAL;}
   (needs!=0).then_some((id,needs))
  }).collect()
 }
 /// Whether an incident ended badly: somebody died, or what burnt is gone.
 fn lost(&self,incident:&Incident)->bool{
  let fire=EVENTS.iter().any(|event|event.1==incident.kind&&matches!(event.2,Kind::Fire(..)));
  incident.things.iter().filter_map(|&id|self.by_id.get(&id)).map(|&at|&self.things[at]).any(|thing|thing.kind==PERSON&&thing.dead&&thing.role!=GANGSTER_ROLE&&thing.role!=ANIMAL&&!self.freeplay.examined.contains(&thing.id)||fire&&thing.kind!=PERSON&&thing.burnt==BURNT)
 }
 fn look_after(&mut self){
  let now=self.seconds;
  let mut incidents=std::mem::take(&mut self.freeplay.incidents);
  // What an incident sets on fire or hurts belongs to it.
  let fresh:Vec<(u64,[f64;3])>=self.things().filter(|thing|!thing.hidden&&(thing.burning()||thing.smoking.is_some()||thing.kind==PERSON&&(thing.hurt.is_some()||!thing.tainted.is_empty())&&!thing.dead&&thing.inside.is_none()&&thing.role!=ANIMAL)
   &&!incidents.iter().any(|incident|incident.things.contains(&thing.id))).map(|thing|(thing.id,thing.position)).collect();
  for (id,at) in fresh {
   let near=incidents.iter().enumerate().filter_map(|(i,incident)|Some((i,incident.things.iter().filter_map(|&id|Some(distance(at,self.thing(id)?.position))).min_by(f64::total_cmp)?))).filter(|near|near.1<REACH).min_by(|a,b|a.1.total_cmp(&b.1));
   if let Some((i,_))=near{incidents[i].things.push(id);}
  }
  let (mut escaped,mut solved)=(false,Vec::new());
  for incident in &mut incidents {
   let open=self.needs(incident);
   incident.helped|=self.things().any(|thing|thing.yours&&!thing.hidden&&thing.inside.is_none()&&incident.things.iter().any(|&id|self.thing(id).is_some_and(|part|distance(thing.position,part.position)<=NEAR)));
   incident.needs=open.iter().fold(0,|all,need|all|need.1);
   incident.progress=1.0-open.len() as f32/incident.things.len().max(1) as f32;
   // Where somebody who is missed lies nobody can tell before he is found.
   if let Some(thing)=open.first().filter(|_|incident.kind!=MISSED||incident.helped).and_then(|need|self.thing(need.0)){incident.at=[thing.position[0] as f32,thing.position[1] as f32];}
   let fled=open.is_empty()&&incident.things.iter().filter_map(|id|self.by_id.get(id)).any(|&at|{let thing=&self.things[at];thing.gone&&thing.role==GANGSTER_ROLE&&!thing.arrested&&!thing.dead&&thing.inside.is_none_or(|car|self.thing(car).is_none())});
   escaped|=fled;
   if open.is_empty()&&incident.helped&&!fled&&!self.lost(incident){solved.push(incident.kind);}
   if open.is_empty()&&!incident.scene.is_empty(){self.freeplay.litter.push((now+LITTER,std::mem::take(&mut incident.scene)));}
  }
  if escaped{self.tell("Der Täter ist entkommen.".into());}
  for kind in solved {
   if let Some(mut city)=self.freeplay.city.take() {
    if let Some((event,worth))=EVENTS.iter().find(|event|event.1==kind).and_then(|event|Some((event.0,*self.freeplay.facts.get(&format!("{}.ResolveValue",event.0))? as i64))) {
     city.dealt(event);
     if let Some(funds)=&mut self.freeplay.funds{funds.earn(worth);}
     self.tell_filled("ID_CAMP_CREDITS",&[&worth.to_string(),kind]);
    }
    self.freeplay.city=Some(city);
    continue;
   }
   let points=EVENTS.iter().find(|event|event.1==kind).and_then(|event|Some(self.freeplay.funds.as_mut()?.solved(event.0))).unwrap_or(0);
   if points>0{self.tell_filled("ID_FREEPLAY_POINTS",&[&points.to_string(),kind]);}
  }
  let all=incidents.len();
  incidents.retain(|incident|incident.needs!=0);
  self.freeplay.finished+=(all-incidents.len()) as u32;
  self.freeplay.incidents=incidents;
  let (gone,left)=std::mem::take(&mut self.freeplay.litter).into_iter().partition(|litter:&(f64,Vec<u64>)|litter.0<=now);
  self.freeplay.litter=left;
  for id in gone.into_iter().flat_map(|litter:(f64,Vec<u64>)|litter.1) {
   if let Some(thing)=self.thing_mut(id){thing.hidden=true;self.changes.push(Change::Hidden(id));}
  }
  self.clear_up();
 }
 /// Has the map be as it was where nobody has anything to do any more: the dead and the wrecks go, what burnt is whole
 /// again and felled trees stand.
 // shortcut: the files only give the distances; that they are kept from units and fires is a guess.
 fn clear_up(&mut self){
  let Some(tidy)=self.freeplay.tidy.take() else{return};
  let (now,mut dues)=(self.seconds,std::mem::take(&mut self.freeplay.dues));
  let untidy=|thing:&Thing|->Option<[f64;2]>{
   if thing.hidden||thing.burning()||thing.carried()||thing.inside.is_some()||thing.house.is_some()||self.freeplay.involved(thing.id){return None;}
   match thing.kind {
    PERSON=>thing.dead.then_some([tidy.dead;2]),
    VEHICLE=>(thing.burnt==BURNT&&!thing.yours).then_some([tidy.wreck;2]),
    OBJECT|HOUSE|OPEN_HOUSE if thing.burnt>0=>Some([tidy.burnt;2]),
    OBJECT if thing.animation=="slice"&&thing.flags.get(&CUTTABLE)==Some(&false)=>Some(tidy.tree),
    _=>None,
   }
  };
  let found:Vec<(u64,[f64;3],[f64;2])>=self.things().filter_map(|thing|Some((thing.id,thing.position,untidy(thing)?))).collect();
  dues.retain(|id,_|found.iter().any(|found|found.0==*id));
  for (id,at,[units,fires]) in found {
   let due=match dues.get(&id){Some(&due)=>due,None=>{let due=now+tidy.wait[0]+(tidy.wait[1]-tidy.wait[0])*self.freeplay.random();dues.insert(id,due);due}};
   if now<due||self.things().any(|other|other.id!=id&&!other.hidden&&(other.burning()&&distance(at,other.position)<fires||other.yours&&!other.dead&&other.inside.is_none()&&distance(at,other.position)<units)){continue;}
   let Some(thing)=self.thing_mut(id) else{continue};
   if matches!(thing.kind,PERSON|VEHICLE) {
    thing.gone=true;
    self.changes.push(Change::Deleted(id));
   }else {
    if thing.burnt>0{thing.spent.fill(0.0);(thing.burnt,thing.effect)=(0,None);}else{thing.animation.clear();thing.flags.remove(&CUTTABLE);}
    self.changes.push(Change::Child(id));
   }
   dues.remove(&id);
  }
  (self.freeplay.tidy,self.freeplay.dues)=(Some(tidy),dues);
 }
}

#[cfg(test)]
mod tests {
 use super::*;
 #[test] fn a_train_hits_who_stands_on_the_rails(){
  let mut stage=Stage::default();
  stage.extents.insert("wagon.e4p".into(),Some([-600.0,-50.0,600.0,50.0]));
  for (id,at) in [(1,[0.0,500.0,0.0]),(2,[100.0,0.0,0.0]),(3,[0.0,-700.0,0.0]),(4,[0.0,0.0,300.0])]{stage.add(Thing::new(id,"","",PERSON,at));}
  // It drives north, so it is long that way. The bridge above the rails is out of its reach.
  for (id,at) in [(5,[-80.0,300.0,0.0]),(6,[120.0,300.0,0.0]),(7,[0.0,300.0,0.0]),(8,[0.0,-300.0,0.0])]{stage.add(Thing::new(id,"","",VEHICLE,at));}
  stage.traffic.insert(7);
  stage.thing_mut(8).unwrap().burnt=BURNT;
  assert_eq!(stage.run_over("wagon.e4p",[0.0;3],std::f64::consts::FRAC_PI_2),[5]);
  assert_eq!([1,2,3,4].map(|id|stage.thing(id).unwrap().hurt.is_some()),[true,false,false,false]);
 }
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
 #[test] fn a_script_can_have_no_events_come(){
  let happened=|factor:Option<f64>|{
   let mut stage=stage();
   if let Some(factor)=factor{stage.global("Game::SetGlobalEventFrequencyFactor",&[Value::Float(factor)]);}
   stage.play_events(FreePlay{rates:vec![(event("EFPEventStroke"),600.0,String::new())],last:100.0,..FreePlay::default()});
   for _ in 0..3{stage.events(1.0);}
   stage.freeplay.incidents.len()
  };
  assert_eq!((happened(Some(0.0)),happened(None)>0),(0,true));
 }
 #[test] fn the_level_and_the_time_say_how_much_may_go_wrong(){
  let rules=r#"<r><InitialScorePerMinute value="600"/><Rating><UpperLimitEasy value = "6.0" /><UpperLimitMedium value="16"/><UpperLimitHard value="20"/>
   <ChallengeAbortRatingDifference value="4"/><TimeFactor value="0.01" /><Factor name="Burning Houses" value="15.0" /><Factor name="Injured Persons" value="8.0" /></Rating></r>"#;
  // One who is hurt weighs 8: with room for 6 nobody else gets ill, until there is room for more with the time.
  let runs=|level,challenge,hurt:usize,seconds:usize|{
   let mut stage=stage();
   for id in 10..10+hurt as u64{stage.add(Thing::new(id,"more","",PERSON,[9000.0,0.0,0.0]));stage.thing_mut(id).unwrap().fall(3);}
   stage.play_events(FreePlay{rates:vec![(event("EFPEventStroke"),600.0,String::new())],last:1000.0,between:1000.0,level,challenge,funds:Some(Funds::default()),..FreePlay::read(rules)});
   for _ in 0..seconds{stage.events(1.0);}
   (stage.freeplay.incidents.len(),stage.freeplay.funds.as_ref().unwrap().points,stage.freeplay.over)
  };
  assert_eq!([runs(Level::Easy,false,1,3),runs(Level::Medium,false,1,1)],[(0,0,false),(1,0,false)]);
  assert_eq!(runs(Level::Easy,false,1,20).0,1);
  // All is half bad on the middle level, which brings half of the 10 points a second has.
  assert_eq!(runs(Level::Medium,true,1,1),(1,5,false));
  assert_eq!(runs(Level::Medium,true,3,9),(0,0,true));
 }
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
 #[test] fn a_doctor_is_a_woman_as_often_as_a_man(){
  let mut stage=stage();
  stage.others.insert("doctor_m".into(),"doctor_f".into());
  let unit=assets::UnitSpec{crew:vec!["Doctor_m".into();200],skills:HashMap::from([("Doctor_m".to_string(),vec![1])]),..Default::default()};
  stage.bring(&unit,[0.0;3],[1.0,0.0,0.0,0.0,1.0,0.0,0.0,0.0,1.0]);
  let women:Vec<&Thing>=stage.things().filter(|thing|thing.prototype=="doctor_f").collect();
  assert!((70..130).contains(&women.len())&&women.iter().all(|woman|woman.skills==[1]));
 }
 #[test] fn the_map_is_put_in_order_where_nobody_has_anything_to_do(){
  let rules=r#"<p><cleanup><wait min="300.0" max="600.0"/><choppedtree safetyradius_nopeople="8.0" safetyradius_nofire="50.0"/><killedperson safetyradius="20.0"/><deletewreck safetyradius="20.0"/><unburnobject safetyradius="100.0"/></cleanup></p>"#;
  let mut stage=stage();
  stage.play_events(FreePlay::read(rules));
  {let dead=stage.thing_mut(1).unwrap();dead.fall(3);dead.dead=true;}
  {let wreck=stage.thing_mut(3).unwrap();wreck.burnt=BURNT;}
  {let bin=stage.thing_mut(4).unwrap();bin.burnt=BURNT;bin.spent=vec![9.0];}
  stage.add(Thing::new(30,"Unnamed","mod:Prototypes/Objects/Trees/oak.e4p",OBJECT,[20000.0,0.0,0.0]));
  {let tree=stage.thing_mut(30).unwrap();tree.animation="slice".into();tree.flags.insert(CUTTABLE,false);}
  // Somebody of the player's stands by the dead one.
  let mut medic=Thing::new(31,"Unnamed","",PERSON,[100.0,0.0,0.0]);
  medic.yours=true;
  stage.add(medic);
  let state=|stage:&Stage|(stage.things().any(|thing|thing.id==1),stage.things().any(|thing|thing.id==3),stage.thing(4).unwrap().burnt==0,stage.thing(30).unwrap().animation.is_empty());
  stage.clear_up();
  stage.seconds+=299.0;
  stage.clear_up();
  assert_eq!(state(&stage),(true,true,false,false));
  stage.seconds+=302.0;
  stage.clear_up();
  assert_eq!(state(&stage),(true,false,true,true));
  assert_eq!(stage.thing(4).unwrap().spent,[0.0]);
  stage.thing_mut(31).unwrap().position[0]=2000.0;
  stage.clear_up();
  assert!(!state(&stage).0&&stage.freeplay.dues.is_empty());
 }
 /// A stage with somebody for an event, whom the list of the game asks to have others near him.
 fn crowded()->Stage{
  let mut stage=stage();
  for (id,x) in [(20,300.0),(21,600.0)]{let mut person=Thing::new(id,"Unnamed","",PERSON,[x,0.0,0.0]);person.role=CIVILIAN;stage.add(person);}
  stage.play_events(FreePlay::read(LIST));
  stage
 }
 /// Lets time pass, in which everybody gets where he wants to.
 fn pass(stage:&mut Stage,seconds:u32){
  for _ in 0..seconds {
   stage.seconds+=1.0;
   stage.act();
   let goals:Vec<(u64,[f64;3])>=stage.things().filter_map(|thing|match thing.actions.front(){Some(&Action::Move{to,..})=>Some((thing.id,to)),_=>None}).collect();
   for (id,to) in goals{let thing=stage.thing_mut(id).unwrap();thing.position=to;thing.actions.clear();}
  }
 }
 #[test] fn a_rowdy_strikes_one_after_the_other_until_he_is_held(){
  let mut stage=crowded();
  stage.happen(event("EFPRowdy")).unwrap();
  let who=stage.freeplay.incidents[0].things[0];
  let down=|stage:&Stage|stage.things().filter(|thing|thing.kind==PERSON&&!thing.hidden&&thing.hurt.is_some()).count();
  pass(&mut stage,4);
  assert_eq!((stage.freeplay.incidents[0].needs,down(&stage)),(POLICE,1));
  pass(&mut stage,PEACE as u32+4);
  assert_eq!(down(&stage),2);
  stage.add({let mut person=Thing::new(22,"Unnamed","",PERSON,[0.0;3]);person.role=CIVILIAN;person});
  stage.thing_mut(who).unwrap().arrested=true;
  pass(&mut stage,30);
  assert_eq!((down(&stage),stage.freeplay.culprits.len()),(2,0));
 }
 #[test] fn points_come_for_who_was_saved_and_not_for_who_died(){
  let ends=|helped:bool,how:fn(&mut Thing)|{
   let mut stage=crowded();
   stage.add(Thing::new(30,"stw","",VEHICLE,[0.0;3]));
   stage.thing_mut(30).unwrap().yours=helped;
   stage.strings.insert("id_freeplay_points".into(),"%d Punkte: %s".into());
   stage.freeplay.funds=Funds::read("<StartBudget value=\"0\"/>","<ScoreRowdy value=\"2000\"/>","");
   stage.happen(event("EFPRowdy")).unwrap();
   let who=stage.freeplay.incidents[0].things[0];
   pass(&mut stage,4);
   stage.look_after();
   let hurt=stage.things().find(|thing|thing.kind==PERSON&&!thing.hidden&&thing.hurt.is_some()).unwrap().id;
   how(stage.thing_mut(hurt).unwrap());
   stage.thing_mut(who).unwrap().arrested=true;
   stage.thing_mut(who).unwrap().inside=Some(5);
   stage.look_after();
   (stage.freeplay.incidents.len(),stage.freeplay.funds.as_ref().unwrap().points,stage.messages.last().cloned())
  };
  assert_eq!(ends(true,|person|person.hurt=None),(0,2000,Some("2000 Punkte: Randalierer".into())));
  // What ends by itself brings nothing.
  assert_eq!(ends(false,|person|person.hurt=None).1,0);
  let (open,points,told)=ends(true,|person|person.dead=true);
  assert_eq!((open,points),(0,0));
  assert!(told.is_none_or(|told|!told.contains("Punkte")));
 }
 #[test] fn the_city_pays_for_what_is_dealt_with_and_has_events_in_its_areas_only(){
  let mut stage=crowded();
  stage.add(Thing::new(30,"stw","",VEHICLE,[0.0;3]));
  stage.thing_mut(30).unwrap().yours=true;
  stage.strings.insert("id_camp_credits".into(),"%d Credits: %s".into());
  stage.freeplay.funds=Some(Funds::city(100,0,Vec::new()));
  stage.freeplay.city=Some(City::default());
  stage.freeplay.facts.insert("EFPRowdy.ResolveValue".into(),2500.0);
  stage.happen(event("EFPRowdy")).unwrap();
  let who=stage.freeplay.incidents[0].things[0];
  stage.look_after();
  stage.thing_mut(who).unwrap().arrested=true;
  stage.thing_mut(who).unwrap().inside=Some(5);
  stage.look_after();
  assert_eq!((stage.freeplay.funds.as_ref().unwrap().budget,stage.messages.last().map(String::as_str)),(2600,Some("2500 Credits: Randalierer")));
  assert!(!stage.passers().is_empty());
  stage.freeplay.city=Some(City::nowhere());
  assert!(stage.passers().is_empty());
 }
 #[test] fn a_bomb_ticks_until_somebody_sees_to_it(){
  let mut stage=crowded();
  stage.add(Thing::new(30,"bomb","",OBJECT,[0.0;3]));
  stage.thing_mut(30).unwrap().hidden=true;
  stage.happen(event("EFPBomber")).unwrap();
  let bomb=stage.thing(30).unwrap();
  assert_eq!((bomb.hidden,bomb.flags.get(&USABLE),stage.freeplay.incidents[0].needs),(false,Some(&true),POLICE|TECHNICAL));
  stage.used(30);
  assert!(stage.thing(30).unwrap().hidden&&stage.freeplay.bombs.is_empty()&&stage.messages.len()==1);
  // Nobody sees to the next one.
  let bomb=stage.thing_mut(30).unwrap();
  bomb.hidden=true;
  stage.happen(event("EFPBomber")).unwrap();
  pass(&mut stage,89);
  assert_eq!(stage.freeplay.bombs.len(),1);
  pass(&mut stage,32);
  assert!(stage.freeplay.bombs.is_empty());
 }
 #[test] fn who_wants_to_jump_is_talked_round_or_falls_on_a_cushion(){
  let place=|stage:&mut Stage|{
   stage.prototypes.insert("house".into(),Prototype{cushion:Some([200.0,0.0,0.0]),..Default::default()});
   stage.add(Thing::new(40,"","house",OPEN_HOUSE,[0.0;3]));
   let mut person=Thing::new(41,"person_suicide_window","",PERSON,[0.0,0.0,300.0]);
   (person.role,person.house,person.hidden)=(CIVILIAN,Some(40),true);
   stage.add(person);
   stage.happen(event("EFPEventSuicideWindow")).unwrap();
  };
  let ends=|does:&dyn Fn(&mut Stage)|{
   let mut stage=crowded();
   place(&mut stage);
   assert_eq!((stage.freeplay.incidents[0].needs,stage.thing(41).unwrap().hidden,stage.thing(40).unwrap().flags.get(&TALKABLE)),(FIRE_SERVICE|POLICE,false,Some(&true)));
   does(&mut stage);
   for _ in 0..3{stage.act();}
   stage.look_after();
   let person=stage.thing(41).unwrap();
   (person.hurt.is_some(),person.hidden,person.position[0],stage.freeplay.incidents.len())
  };
  assert_eq!(ends(&|_|{}),(false,false,0.0,1));
  assert_eq!(ends(&|stage|stage.seconds+=181.0),(true,false,200.0,1));
  assert_eq!(ends(&|stage|stage.lay_cushion(40)),(false,false,200.0,0));
  assert_eq!(ends(&|stage|for _ in 0..200{stage.talked(40);}),(false,true,0.0,0));
 }
 #[test] fn a_thief_takes_a_car_that_somebody_stands_near(){
  let mut stage=crowded();
  stage.paths.push(("CarThief01".into(),vec![[0.0,0.0,0.0],[9000.0,0.0,0.0]]));
  stage.add(Thing::new(31,"stolencar","",VEHICLE,[9000.0,9000.0,0.0]));
  assert!(stage.happen(event("EFPEventCarTheft")).is_none());
  stage.thing_mut(31).unwrap().position=[0.0;3];
  stage.happen(event("EFPEventCarTheft")).unwrap();
  let who=stage.freeplay.incidents[0].things[1];
  for _ in 0..3{stage.seconds+=1.0;stage.act();let to=stage.goal(who);if let Some(to)=to{let thief=stage.thing_mut(who).unwrap();thief.position=to;thief.actions.clear();}}
  stage.look_after();
  assert_eq!((stage.thing(who).unwrap().inside,stage.thing(31).unwrap().line(),stage.freeplay.incidents[0].needs),(Some(31),Some(1),POLICE));
  // Without tyres it stands, and he runs.
  stage.thing_mut(31).unwrap().flat=true;
  stage.act();
  assert!(stage.thing(who).unwrap().flees()&&stage.thing(who).unwrap().inside.is_none());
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
 #[test] fn a_bank_robber_comes_out_later_and_shoots_if_he_is_armed(){
  let mut stage=stage();
  stage.play_events(FreePlay::read(LIST));
  for (name,value) in [("EFPPickpocketing.TimeInBank",15.0),("EFPPickpocketing.Armed",100.0)]{stage.freeplay.facts.insert(name.into(),value);}
  stage.happen(event("EFPPickpocketing")).unwrap();
  let thief=stage.freeplay.incidents[0].things[0];
  let mut police=Thing::new(40,"Unnamed","",PERSON,stage.thing(thief).unwrap().position);
  police.role=SQUAD;
  stage.add(police);
  stage.seconds+=14.0;
  stage.act();
  stage.look_after();
  assert!(stage.thing(thief).unwrap().hidden&&stage.freeplay.incidents[0].needs==POLICE);
  stage.seconds+=1.0;
  stage.act();
  let robber=stage.thing(thief).unwrap();
  assert!(!robber.hidden&&robber.flees()&&matches!(robber.actions.front(),Some(Action::Shoot{target:40,..}))&&robber.actions.len()>1);
 }
 #[test] fn days_are_counted_into_months(){
  assert_eq!([0,58,59,364,365,11_016,11_017,20_757,20_816].map(date),[(1970,1,1),(1970,2,28),(1970,3,1),(1970,12,31),(1971,1,1),(2000,2,29),(2000,3,1),(2026,10,31),(2026,12,29)]);
 }
 #[test] fn a_broken_hydrant_closes_its_road_and_a_broken_box_strikes_until_repaired(){
  let mut stage=crowded();
  stage.add(Thing::new(30,"hydrant01","",OBJECT,[0.0,2000.0,0.0]));
  stage.add(Thing::new(31,"hydrant01effect","",OBJECT,[0.0,2000.0,50.0]));
  stage.thing_mut(31).unwrap().hidden=true;
  stage.areas.push(Area{name:"hydrant01water".into(),id:90,min:[0.0,2000.0,0.0],max:[50.0,2050.0,10.0],terrain:"Road".into(),points:Vec::new()});
  stage.happen(event("EFPHydrantDamaged")).unwrap();
  assert_eq!((stage.thing(31).unwrap().hidden,stage.areas[0].terrain.as_str(),stage.freeplay.incidents[0].needs),(false,crate::signals::STOP,TECHNICAL));
  assert!(stage.happen(event("EFPHydrantDamaged")).is_none());
  stage.used(30);
  stage.look_after();
  assert_eq!((stage.thing(31).unwrap().hidden,stage.areas[0].terrain.as_str(),stage.freeplay.incidents.len()),(true,"Road",0));
  stage.add(Thing::new(32,"ebox01","",OBJECT,[300.0,50.0,0.0]));
  stage.thing_mut(21).unwrap().position=[320.0,0.0,0.0];
  stage.thing_mut(21).unwrap().commands.insert("Use".into());
  stage.happen(event("EFPElectricShock")).unwrap();
  pass(&mut stage,1);
  assert_eq!([1,20,21].map(|id|stage.thing(id).unwrap().hurt.is_some()),[false,true,false]);
  stage.look_after();
  assert_eq!(stage.freeplay.incidents[0].needs,TECHNICAL|RESCUE);
  stage.used(32);
  stage.look_after();
  assert_eq!(stage.freeplay.incidents[0].needs,RESCUE);
 }
 #[test] fn dead_birds_contaminate_until_they_are_picked_up(){
  let mut stage=crowded();
  for (id,name,x) in [(30,"flu01",300.0),(31,"flu01",9000.0),(32,"flu02",0.0)]{let mut bird=Thing::new(id,name,"",PERSON,[x,0.0,0.0]);(bird.role,bird.hidden)=(ANIMAL,true);stage.add(bird);}
  stage.freeplay.seed=1;
  while !stage.thing(32).unwrap().hidden||stage.thing(30).unwrap().hidden{stage.thing_mut(32).unwrap().hidden=true;stage.freeplay.incidents.clear();stage.happen(event("EFPBirdFlu")).unwrap();}
  assert_eq!((stage.freeplay.incidents[0].things.as_slice(),stage.freeplay.incidents[0].needs),(&[30,31][..],FIRE_SERVICE));
  stage.sicken(0.0);
  stage.look_after();
  assert!(!stage.thing(20).unwrap().tainted.is_empty()&&stage.thing(1).unwrap().tainted.is_empty()&&stage.freeplay.incidents[0].things.contains(&20));
  for id in [30,31]{stage.thing_mut(id).unwrap().hidden=true;}
  stage.look_after();
  assert_eq!(stage.freeplay.incidents[0].needs,FIRE_SERVICE);
  stage.thing_mut(20).unwrap().tainted.clear();
  stage.look_after();
  assert!(stage.freeplay.incidents.is_empty());
 }
 #[test] fn a_saboteur_has_the_vehicles_of_the_player_smoke(){
  let mut stage=crowded();
  assert!(stage.happen(event("EFPSaboteur")).is_none());
  let mut car=Thing::new(30,"rtw","",VEHICLE,[0.0;3]);
  car.yours=true;
  stage.add(car);
  stage.happen(event("EFPSaboteur")).unwrap();
  let who=stage.freeplay.incidents[0].things[0];
  let at=beside(stage.thing(30).unwrap());
  for _ in 0..2{stage.act();}
  assert!(stage.goal(who).is_some());
  let person=stage.thing_mut(who).unwrap();
  person.position=at;
  person.actions.clear();
  pass(&mut stage,14);
  assert!(stage.thing(30).unwrap().smoking.is_none());
  pass(&mut stage,3);
  assert!(stage.thing(30).unwrap().smoking.is_some());
  stage.look_after();
  assert_eq!(stage.freeplay.incidents[0].needs,POLICE|FIRE_SERVICE);
 }
 #[test] fn a_car_that_runs_amok_hits_who_is_in_its_way_and_goes_round(){
  let mut stage=crowded();
  stage.paths.push(("amokdrivepath01".into(),vec![[0.0,900.0,0.0],[600.0,900.0,0.0],[600.0,-500.0,0.0]]));
  let mut car=Thing::new(30,"","",VEHICLE,[0.0,800.0,0.0]);
  car.parking=true;
  stage.add(car);
  stage.freeplay.cars.push(30);
  if stage.happen(event("EFPAmokDrive")).is_none(){return;}
  let who=stage.freeplay.incidents[0].things[1];
  assert_eq!((stage.thing(who).unwrap().inside,stage.freeplay.incidents[0].needs),(Some(30),POLICE));
  stage.act();
  let car=stage.thing_mut(30).unwrap();
  car.position=[600.0,900.0,0.0];
  stage.act();
  let car=stage.thing_mut(30).unwrap();
  car.position=[600.0,-500.0,0.0];
  car.actions.clear();
  stage.act();
  assert_eq!([1,20,21].map(|id|stage.thing(id).unwrap().hurt.is_some()),[false,false,true]);
  assert_eq!(stage.goal(30),Some([0.0,900.0,0.0]));
 }
 #[test] fn who_did_a_murder_is_known_once_the_body_was_looked_at(){
  let mut stage=crowded();
  stage.areas.push(Area{name:"homicide".into(),id:90,min:[0.0;3],max:[200.0,200.0,10.0],terrain:String::new(),points:Vec::new()});
  stage.happen(event("EFPHomicide")).unwrap();
  let body=stage.freeplay.incidents[0].things[0];
  stage.look_after();
  assert_eq!((stage.freeplay.incidents[0].needs,stage.method(body,"IsVictim",&[]).unwrap().truth()),(POLICE,true));
  stage.examined(body);
  let who=stage.freeplay.incidents[0].things[1];
  stage.look_after();
  assert!(stage.thing(who).unwrap().flees()&&!stage.lost(&stage.freeplay.incidents[0])&&stage.freeplay.incidents[0].needs==POLICE);
 }
 #[test] fn a_cloud_goes_along_its_way_and_is_gone_at_the_end(){
  let mut stage=crowded();
  stage.paths.push(("radioactive01".into(),vec![[0.0,5000.0,0.0],[0.0,5150.0,0.0],[0.0,5250.0,0.0]]));
  stage.happen(event("EFPRadioactiveCloud")).unwrap();
  let cloud=stage.freeplay.incidents[0].things[0];
  pass(&mut stage,2);
  assert_eq!((stage.thing(cloud).unwrap().position,stage.freeplay.incidents[0].needs),([0.0,5200.0,0.0],FIRE_SERVICE));
  pass(&mut stage,1);
  stage.look_after();
  assert!(stage.thing(cloud).unwrap().hidden&&stage.freeplay.incidents.is_empty());
 }
 #[test] fn a_jam_clears_or_runs_out_of_time(){
  let jam=|clears:bool|{
   let mut stage=crowded();
   let cars:Vec<u64>=(0..20).map(|i|stage.drive_in("road","",[f64::from(i)*400.0,3000.0,0.0])).collect();
   assert!(stage.happen(event("EFPTrafficJam")).is_none());
   stage.act();
   stage.happen(event("EFPTrafficJam")).unwrap();
   assert_eq!(stage.freeplay.incidents[0].needs,POLICE);
   if clears{for &car in &cars[..10]{stage.thing_mut(car).unwrap().position[1]+=50.0;}}else{stage.seconds+=301.0;}
   stage.act();
   stage.look_after();
   (stage.freeplay.incidents.len(),stage.messages.len(),stage.freeplay.finished)
  };
  assert_eq!([jam(true),jam(false)],[(0,0,1),(0,1,0)]);
 }
 #[test] fn who_is_missed_is_looked_for_in_his_area_until_somebody_finds_him(){
  let mut stage=crowded();
  let mut lost=Thing::new(30,"missingB","",PERSON,[6000.0,6000.0,0.0]);
  (lost.role,lost.hidden)=(CIVILIAN,true);
  stage.add(lost);
  stage.areas.push(Area{name:"missingB".into(),id:90,min:[5000.0,5000.0,0.0],max:[5200.0,5400.0,10.0],terrain:String::new(),points:Vec::new()});
  assert_eq!(stage.happen(event("EFPMissingPerson")),Some("B"));
  stage.look_after();
  assert_eq!((stage.freeplay.incidents[0].at,stage.freeplay.incidents[0].needs),([5100.0,5200.0],RESCUE));
  let mut finder=Thing::new(31,"","",PERSON,[6100.0,6000.0,0.0]);
  finder.yours=true;
  stage.add(finder);
  stage.look_after();
  assert_eq!(stage.freeplay.incidents[0].at,[6000.0,6000.0]);
 }
 #[test] fn several_players_have_rules_of_their_own(){
  let root=std::env::temp_dir().join(format!("openem4-shared-{}",std::process::id()));
  let (game,changed)=(root.join("Data"),root.join("Mods/Stadt"));
  for folder in [&game,&changed]{std::fs::create_dir_all(folder.join("Specs")).unwrap();}
  let fire=|rate:u32|format!("<EFPRandomFire><AverageFrequency value=\"{rate}\"/><Enabled value=\"1\"/></EFPRandomFire>");
  let (fire,factor)=(fire(3),"<Factor name=\"Gangsters\" value=\"10\"/>");
  let limits="<UpperLimitEasy value=\"1\"/><UpperLimitMedium value=\"2\"/><UpperLimitHard value=\"3\"/>";
  for (name,text) in [("fp_params_endless",format!("<StartBudget value=\"1\"/>{fire}")),("fp_params_endless_mp",format!("<StartBudget value=\"4\"/>{limits}{factor}{fire}")),
   ("fp_params_endless_2_mp",format!("<StartBudget value=\"2\"/>{limits}{factor}")),("freeplayparameters","<star id=\"0\" points=\"100\"/><star id=\"1\" points=\"300\"/><medal stars=\"4\"/>".into())] {
   std::fs::write(game.join(format!("Specs/{name}.xml")),text).unwrap();
  }
  let start=|root:&std::path::Path,players:usize|{
   let mut stage=stage();
   stage.root=Some(root.to_path_buf());
   stage.freeplay_for("freeplay",players);
   let play=&stage.freeplay;
   (play.funds.as_ref().map(|funds|funds.budget),play.rates.len(),play.rating.as_ref().map_or(0,|rating|rating.weights.len()),play.honours.clone())
  };
  let found:Vec<_>=[1,2,3,4].map(|players|start(&game,players)).into();
  std::fs::write(changed.join("Specs/fp_params_endless.xml"),format!("<StartBudget value=\"7\"/>{fire}")).unwrap();
  let own=start(&changed,2).0;
  std::fs::remove_dir_all(&root).unwrap();
  assert_eq!(found.iter().map(|found|(found.0,found.1,found.2)).collect::<Vec<_>>(),[(Some(1),1,0),(Some(2),1,1),(Some(4),1,1),(Some(4),1,1)]);
  assert_eq!((&found[0].3,own),(&(vec![100,300],4),Some(7)));
 }
}
