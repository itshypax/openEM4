//! The weather of a map: how strong rain, fog, storm, snow and lightning are, and what falls where.
use em4_formats::e4m::Sky;
use em4_render::world::{Weather as Drawn,FALL};
use em4_script::interp::Value;

/// How fast rain and snow fall, and how fast a full storm carries them along, in units a second.
// shortcut: guesses, as is how often it flashes; watch the rain of mission 8 in the game for all of them.
const RAIN:f64=1500.0;
const SNOW:f64=160.0;
const GUST:[f64;2]=[700.0,300.0];
/// How many seconds lie between two flashes on average when lightning is at its strongest, and how long one lights the ground.
const FLASHES:f64=5.0;
const FLASH:f64=0.35;
const KINDS:[&str;5]=["rain","fog","storm","snow","flash"];

pub struct Weather {
 strength:[f64;5],visible:[bool;5],color:[u8;3],
 rain_at:[f64;3],snow_at:[f64;3],
 /// How long ago it last flashed.
 dark:f64,seed:u64,
}
impl Default for Weather {
 fn default()->Self{Self::new(&Sky::default())}
}
impl Weather {
 pub fn new(sky:&Sky)->Self{
  Self{strength:[sky.rain,sky.fog,sky.storm,sky.snow,sky.flash].map(f64::from),visible:[true;5],color:sky.fog_color,rain_at:[0.0;3],snow_at:[0.0;3],dark:FLASH,seed:1}
 }
 /// What the scripts call as `Weather::<name>`.
 pub fn call(&mut self,name:&str,args:&[Value])->Value{
  let number=|i:usize|args.get(i).map_or(0.0,Value::float);
  let name=name.to_ascii_lowercase();
  if name=="setfogcolor"{
   if let Some(part)=self.color.get_mut(number(0) as usize){*part=number(1) as u8;}
   return Value::Void;
  }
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
  for (at,speed) in [(&mut self.rain_at,RAIN),(&mut self.snow_at,SNOW)] {
   // The renderer repeats what falls every `FALL` units, so the way wraps there and stays exact however long the game runs.
   for (at,by) in at.iter_mut().zip([x,y,-speed]){*at=(*at+by*dt).rem_euclid(f64::from(FALL));}
  }
  self.dark+=dt;
  self.seed=self.seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
  let chance=(self.seed>>33) as f64/f64::from(1u32<<31);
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
  Drawn{fog:self.shown(1) as f32,fog_color:self.color,rain:self.shown(0) as f32,snow:self.shown(3) as f32,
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
 #[test] fn it_flashes_now_and_then_and_only_in_a_thunderstorm(){
  let flashes=|flash:f32|{
   let mut weather=Weather::new(&Sky{flash,..Sky::default()});
   (0..6000).filter(|_|{weather.step(0.05);weather.dark==0.0}).count()
  };
  assert_eq!(flashes(0.0),0);
  assert!((30..90).contains(&flashes(1.0)),"{}",flashes(1.0));
 }
}
