//! The weather of a map: how strong rain, fog, storm, snow and lightning are, and what falls where.
use serde::{Deserialize,Serialize};
use crate::assets::attribute;
use em4_formats::e4m::Sky;
use em4_render::world::{Weather as Drawn,FALL};
use em4_script::interp::Value;

impl Climate {
 /// How far the weather that comes is there, of 1.
 fn part(&self)->f64{(self.gone/self.kinds[self.now].comes.max(1e-3)).min(1.0)}
}
/// How fast rain and snow fall, and how fast a full storm carries them along, in units a second.
// shortcut: guesses, as is how often it flashes; watch the rain of mission 8 in the game for all of them.
const RAIN:f64=1500.0;
const SNOW:f64=160.0;
const GUST:[f64;2]=[700.0,300.0];
/// How many seconds lie between two flashes on average when lightning is at its strongest, and how long one lights the ground.
const FLASHES:f64=5.0;
const FLASH:f64=0.35;
const HAILSTORM:&str="mod:Audio/FX/misc/hailstorm.wav";
const KINDS:[&str;5]=["rain","fog","storm","snow","flash"];

/// A weather the free play can have: how long it takes to come and stays, what it is like, the sounds it makes and which
/// may follow it, each with its weight.
#[derive(Clone,Debug,Default,PartialEq,Serialize,Deserialize)]
struct Kind {name:String,comes:f64,stays:[f64;2],strength:[f64;5],color:[u8;3],sounds:Vec<String>,next:Vec<(String,f64)>}
/// The weathers of the free play and where it is in them: the one that rules, what was before it, and for how many seconds
/// it has been there and will be.
#[derive(Serialize,Deserialize)]
pub struct Climate {kinds:Vec<Kind>,now:usize,before:([f64;5],[u8;3],Vec<String>),gone:f64,ends:f64}
/// Reads the `climate` of a parameter file of the free play. The comments must be out of it.
fn climate(text:&str)->Option<(Vec<Kind>,usize)>{
 let block=text.split_once("<climate")?.1.split("</climate>").next()?;
 let first=attribute(text,0,"climate","initial");
 let kinds:Vec<Kind>=block.split("<weather ").skip(1).map(|part|{
  let part=&format!("<weather {part}");
  let value=|element:&str,name:&str|part.find(&format!("<{element} ")).and_then(|at|attribute(part,at,element,name)).unwrap_or_default();
  let number=|element:&str,name:&str|value(element,name).trim().parse::<f64>().unwrap_or(0.0);
  let color=u32::from_str_radix(value("fog","color"),16).unwrap_or(0xffffff).to_be_bytes();
  // shortcut: `speed` of the storm is left out, as nothing says how it goes with the intensity; use it once wind is seen to differ.
  Kind{name:value("weather","name").to_string(),comes:number("weather","changeduration"),stays:[number("weather","minduration"),number("weather","maxduration")],
   strength:[number("rain","intensity"),number("fog","intensity"),number("storm","intensity"),0.0,number("flash","frequencyfactor")].map(|part|part.clamp(0.0,1.0)),color:[color[1],color[2],color[3]],
   sounds:["sound","sound2"].map(|sound|value(sound,"name")).into_iter().filter(|sound|!sound.is_empty()).map(str::to_string).collect(),
   next:part.match_indices("<transition ").filter_map(|(at,_)|Some((attribute(part,at,"transition","state")?.to_string(),attribute(part,at,"transition","weight")?.trim().parse().ok()?))).collect()}
 }).collect();
 let first=kinds.iter().position(|kind|Some(kind.name.as_str())==first).unwrap_or(0);
 (!kinds.is_empty()).then_some((kinds,first))
}
#[derive(Serialize,Deserialize)]
pub struct Weather {
 strength:[f64;5],visible:[bool;5],color:[u8;3],
 rain_at:[f64;3],snow_at:[f64;3],
 /// How long ago it last flashed.
 dark:f64,seed:u64,
 /// How many seconds it still hails.
 hail:f64,
 climate:Option<Climate>,
}
impl Default for Weather {
 fn default()->Self{Self::new(&Sky::default())}
}
impl Weather {
 pub fn new(sky:&Sky)->Self{
  Self{strength:[sky.rain,sky.fog,sky.storm,sky.snow,sky.flash].map(f64::from),visible:[true;5],color:sky.fog_color,rain_at:[0.0;3],snow_at:[0.0;3],dark:FLASH,seed:1,hail:0.0,climate:None}
 }
 /// Has the weather change by itself from now on, as the parameters of the free play say.
 pub fn change(&mut self,text:&str,seed:u64)->bool{
  let Some((kinds,now))=climate(text) else{return false};
  (self.strength,self.color,self.seed)=(kinds[now].strength,kinds[now].color,seed);
  let before=(self.strength,self.color,kinds[now].sounds.clone());
  self.climate=Some(Climate{kinds,now,before,gone:0.0,ends:0.0});
  let ends=self.stay();
  if let Some(climate)=&mut self.climate{climate.ends=ends;}
  true
 }
 /// A number from 0 up to but not with 1.
 fn chance(&mut self)->f64{
  self.seed=self.seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
  (self.seed>>33) as f64/f64::from(1u32<<31)
 }
 /// How long the weather that has just begun will last.
 fn stay(&mut self)->f64{
  let chance=self.chance();
  self.climate.as_ref().map_or(0.0,|climate|{let Kind{comes,stays:[least,most],..}=climate.kinds[climate.now];comes+least+(most-least).max(0.0)*chance})
 }
 /// Brings the weather on by some seconds.
 fn turn(&mut self,dt:f64){
  let Some(climate)=&mut self.climate else{return};
  climate.gone+=dt;
  if climate.gone>=climate.ends {
   let kind=&climate.kinds[climate.now];
   let all:f64=kind.next.iter().map(|next|next.1).sum();
   let next=kind.next.clone();
   let sounds=kind.sounds.clone();
   let mut at=self.chance()*all;
   let next=next.into_iter().find(|next|{at-=next.1;at<0.0}).map(|next|next.0);
   let (strength,color)=(self.strength,self.color);
   if let Some(climate)=&mut self.climate {
    climate.gone=0.0;
    if let Some(next)=next.and_then(|next|climate.kinds.iter().position(|kind|kind.name==next)){(climate.now,climate.before)=(next,(strength,color,sounds));}
   }
   let ends=self.stay();
   if let Some(climate)=&mut self.climate{climate.ends=ends;}
  }
  let Some(climate)=&self.climate else{return};
  let (kind,part)=(&climate.kinds[climate.now],climate.part());
  self.strength=std::array::from_fn(|i|climate.before.0[i]+(kind.strength[i]-climate.before.0[i])*part);
  self.color=std::array::from_fn(|i|(f64::from(climate.before.1[i])+(f64::from(kind.color[i])-f64::from(climate.before.1[i]))*part).round() as u8);
 }
 /// Has it hail for so many seconds, whatever the weather is.
 pub fn hail(&mut self,seconds:f64){self.hail=seconds;}
 /// The sounds of the weather of the free play, and how loud each is, of 1.
 pub fn sounds(&self)->Vec<(String,f64)>{
  let hail=(self.hail>0.0).then(||(HAILSTORM.to_string(),1.0));
  let Some(climate)=&self.climate else{return hail.into_iter().collect()};
  let (now,part)=(&climate.kinds[climate.now].sounds,climate.part());
  hail.into_iter().chain(now.iter().map(|sound|(sound.clone(),if climate.before.2.contains(sound){1.0}else{part}))
   .chain(climate.before.2.iter().filter(|sound|!now.contains(sound)&&part<1.0).map(|sound|(sound.clone(),1.0-part)))).collect()
 }
 /// What the scripts call as `Weather::<name>`.
 pub fn call(&mut self,name:&str,args:&[Value])->Value{
  let number=|i:usize|args.get(i).map_or(0.0,Value::float);
  let name=name.to_ascii_lowercase();
  if name=="setfogcolor"{
   if let Some(part)=self.color.get_mut(number(0) as usize){*part=number(1) as u8;}
   return Value::Void;
  }
  // A script that makes the weather has it stay as it wants it.
  if name.starts_with("set"){self.climate=None;}
  let Some((kind,what))=name.get(3..).and_then(|rest|KINDS.iter().enumerate().find_map(|(i,kind)|Some((i,rest.strip_prefix(kind)?)))) else{return Value::Void};
  match (&name[..3],what) {
   ("get","intensity")=>return Value::Float(self.strength[kind]),
   ("set","intensity")=>self.strength[kind]=number(0).clamp(0.0,1.0),
   ("set","visible")=>self.visible[kind]=args.first().is_some_and(Value::truth),
   _=>{},
  }
  Value::Void
 }
 fn shown(&self,kind:usize)->f64{if self.visible[kind]{self.strength[kind]}else{0.0}}
 fn wind(&self)->[f64;2]{GUST.map(|gust|gust*self.shown(2))}
 pub fn step(&mut self,dt:f64){
  let [x,y]=self.wind();
  for (at,speed) in [(&mut self.rain_at,RAIN),(&mut self.snow_at,if self.hail>0.0{RAIN}else{SNOW})] {
   // The renderer repeats what falls every `FALL` units, so the way wraps there and stays exact however long the game runs.
   for (at,by) in at.iter_mut().zip([x,y,-speed]){*at=(*at+by*dt).rem_euclid(f64::from(FALL));}
  }
  self.turn(dt);
  self.hail-=dt;
  self.dark+=dt;
  let chance=self.chance();
  if self.dark>FLASH&&chance<self.shown(4)*dt/FLASHES{self.dark=0.0;}
 }
 /// How much lightning there is, of 1.
 pub fn lightning(&self)->f64{self.shown(4)}
 /// How bright the last flash still is, of 1. It flickers once, as lightning does.
 fn glare(&self)->f64{
  let part=self.dark/FLASH;
  if part>=1.0{0.0}else if part>0.25&&part<0.4{0.2}else{1.0-part}
 }
 pub fn drawn(&self)->Drawn{
  let [x,y]=self.wind();
  Drawn{fog:self.shown(1) as f32,fog_color:self.color,rain:self.shown(0) as f32,snow:if self.hail>0.0{1.0}else{self.shown(3) as f32},
   rain_at:self.rain_at.map(|v|v as f32),snow_at:self.snow_at.map(|v|v as f32),lean:[x/RAIN,y/RAIN,-1.0].map(|v|v as f32),flash:self.glare() as f32}
 }
}

#[cfg(test)]
mod tests {
 use super::*;
 #[test] fn scripts_read_and_change_what_the_map_brings(){
  let mut weather=Weather::new(&Sky{rain:0.5,flash:1.0,fog_color:[10,20,30],..Sky::default()});
  assert_eq!(weather.call("GetRainIntensity",&[]).float(),0.5);
  weather.call("SetRainIntensity",&[Value::Float(0.25)]);
  weather.call("SetFogColor",&[Value::Int(2),Value::Int(120)]);
  assert_eq!((weather.drawn().rain,weather.drawn().fog_color),(0.25,[10,20,120]));
  // What is hidden keeps its strength.
  weather.call("SetRainVisible",&[Value::Int(0)]);
  assert_eq!((weather.drawn().rain,weather.call("GetRainIntensity",&[]).float()),(0.0,0.25));
 }
 const CLIMATE:&str="<p><climate initial=\"dry\"><weather name=\"wet\" changeduration=\"10.0\" minduration=\"60\" maxduration=\"60\"><fog intensity=\"0.4\" color=\"204060\"/><rain intensity=\"1.0\"/>
  <storm intensity=\"0.5\" speed=\"0.4\"/><flash frequencyfactor=\"1.0\"/><sound name=\"mod:rain.wav\"/><sound2 name=\"\"/><transition state=\"dry\" weight=\"1.0\"/></weather>
  <weather name=\"dry\" changeduration=\"10.0\" minduration=\"20\" maxduration=\"20\"><fog intensity=\"0.0\" color=\"204060\"/><rain intensity=\"0.0\"/><transition state=\"wet\" weight=\"2.0\"/><transition state=\"gone\" weight=\"0.0\"/></weather></climate></p>";
 #[test] fn the_weather_of_the_free_play_turns_from_one_to_the_next(){
  let mut weather=Weather::default();
  assert!(!weather.change("<p/>",3)&&weather.change(CLIMATE,3));
  for _ in 0..29{weather.step(1.0);}
  assert_eq!((weather.strength,weather.sounds()),([0.0;5],Vec::new()));
  // It takes ten seconds to come, its sound with it.
  for _ in 0..6{weather.step(1.0);}
  assert_eq!((weather.shown(0),weather.shown(1),weather.color,weather.sounds()),(0.5,0.2,[0x20,0x40,0x60],vec![("mod:rain.wav".into(),0.5)]));
  for _ in 0..60{weather.step(1.0);}
  assert_eq!((weather.lightning(),weather.sounds()),(1.0,vec![("mod:rain.wav".into(),1.0)]));
  // It goes as it came, unless a script takes over.
  for _ in 0..7{weather.step(1.0);}
  assert!((weather.shown(0)-0.8).abs()<1e-9&&(weather.sounds()[0].1-0.8).abs()<1e-9,"{} {:?}",weather.shown(0),weather.sounds());
  weather.call("SetRainIntensity",&[Value::Float(0.3)]);
  for _ in 0..99{weather.step(1.0);}
  assert_eq!((weather.shown(0),weather.sounds()),(0.3,Vec::new()));
 }
 #[test] fn it_flashes_now_and_then_and_only_in_a_thunderstorm(){
  let flashes=|flash:f32|{
   let mut weather=Weather::new(&Sky{flash,..Sky::default()});
   (0..6000).filter(|_|{weather.step(0.05);weather.dark==0.0}).count()
  };
  assert_eq!(flashes(0.0),0);
  assert!((30..90).contains(&flashes(1.0)),"{}",flashes(1.0));
 }
}
