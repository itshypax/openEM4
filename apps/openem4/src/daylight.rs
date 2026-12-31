//! The light of the day: the picture a map names for it, and the hour a map starts at.
use std::path::Path;
use em4_render::world::STEPS;
use crate::assets;

pub const NOON:f64=43200.0;
const DAY:f64=86400.0;
/// How bright the picture's white is. The picture has room above the colours of a sunny noon.
const BRIGHT:f32=2.0;

/// From the shaded to the lit side of a thing across, and from midnight to midnight down.
pub struct Daylight {width:usize,height:usize,pixels:Vec<u8>}
impl Daylight {
 pub fn load(root:&Path,name:&str)->Option<Self>{
  if name.is_empty(){return None;}
  let (width,height,pixels)=assets::decode_image(&assets::resolve_game_ref(root,name)?).ok()?;
  (width>0&&height>0).then_some(Self{width:width as usize,height:height as usize,pixels})
 }
 /// The colours of the light so many seconds after midnight, from a side that is turned away from the sun to one that faces it.
 pub fn at(&self,seconds:f64)->[[f32;4];STEPS]{
  let row=seconds.rem_euclid(DAY)/DAY*self.height as f64;
  let (upper,part)=(row as usize%self.height,row.fract() as f32);
  let lower=(upper+1)%self.height;
  std::array::from_fn(|step|{
   let column=step*(self.width-1)/(STEPS-1);
   let shade=|row:usize,channel:usize|f32::from(self.pixels[(row*self.width+column)*4+channel])/255.0;
   std::array::from_fn(|channel|if channel==3{1.0}else{((shade(upper,channel)*(1.0-part)+shade(lower,channel)*part)*BRIGHT).powf(2.2)})
  })
 }
}

/// Where the sun stands so many seconds after midnight, as a way towards it, and how hard its shadows are. East is +x and north +y.
/// It takes the way of a day in May over the middle of Germany, and stays above the ground at night, when its shadows are gone.
pub fn sun(seconds:f64)->([f32;3],f32){
 let turn=((seconds.rem_euclid(DAY)-NOON)/DAY*std::f64::consts::TAU) as f32;
 let ((ns,nc),(ds,dc))=(50.0f32.to_radians().sin_cos(),15.0f32.to_radians().sin_cos());
 let height=ns*ds+nc*dc*turn.cos();
 ([-dc*turn.sin(),nc*ds-ns*dc*turn.cos(),height.max(0.2)],((height-0.03)/0.2).clamp(0.0,1.0))
}
/// When the clock starts, in seconds after midnight, and how many times faster than a real one it runs.
/// A mission begins at the hour of its map, or without one at that of the free play that leads to it.
pub fn start(root:&Path,map:&str,campaign:bool,hour:Option<[u32;3]>)->(f64,f64){
 let read=|name:&str|assets::resolve_game_ref(root,name).and_then(|file|assets::read_text(&file).ok()).unwrap_or_default();
 let hour=hour.map(|[hours,minutes,seconds]|clock(hours.into(),minutes.into())+f64::from(seconds));
 if !campaign{return free_play(&read("Specs/freeplayparameters.xml")).unwrap_or((hour.unwrap_or(NOON),0.0));}
 (hour.or_else(||mission(&read("Specs/campaign.xml"),&read("Specs/campaign_params.xml"),map)).unwrap_or(NOON),0.0)
}
fn clock(hours:f64,minutes:f64)->f64{hours*3600.0+minutes*60.0}
fn free_play(text:&str)->Option<(f64,f64)>{
 let value=|element:&str|assets::attribute(text,text.find(&format!("<{element} "))?,element,"value");
 let (hours,minutes)=value("starttime")?.split_once(':')?;
 let speed=value("TimeSpeedFactor").and_then(|speed|speed.trim().parse::<f64>().ok()).unwrap_or(0.0);
 // shortcut: taken as minutes a second, which makes a day of 20 minutes from the usual 1.2; compare with the clock of the game.
 Some((clock(hours.trim().parse().ok()?,minutes.trim().parse().ok()?),speed*60.0))
}
fn mission(campaign:&str,params:&str,map:&str)->Option<f64>{
 let wanted=format!("/{map}.e4m").to_lowercase();
 let at=campaign.match_indices("<mission ").map(|(at,_)|at).find(|&at|assets::attribute(campaign,at,"mission","map").is_some_and(|file|file.to_lowercase().ends_with(&wanted)))?;
 let index=assets::attribute(campaign,at,"mission","index")?;
 let params=params.replace(" = ","=");
 let rest=&params[params.find(&format!("<Mission index=\"{index}\""))?..];
 let rest=&rest[..rest.find("</Mission>").unwrap_or(rest.len())];
 let at=rest.find("<StartTime ")?;
 let number=|name:&str|assets::attribute(rest,at,"StartTime",name)?.trim().parse().ok();
 Some(clock(number("hour")?,number("minute")?))
}

#[cfg(test)]
mod tests {
 use super::*;
 #[test]
 fn the_sun_rises_in_the_east_and_is_gone_at_night(){
  let at=|hour:f64|sun(hour*3600.0);
  let (morning,noon,evening)=(at(8.0),at(12.0),at(17.0));
  assert!(morning.0[0]>0.3&&evening.0[0]< -0.3&&noon.0[0].abs()<1e-3&&noon.0[1]< -0.5&&noon.0[2]>0.8);
  assert_eq!([morning.1,noon.1,evening.1,at(0.0).1,at(4.0).1],[1.0,1.0,1.0,0.0,0.0]);
 }
 #[test]
 fn the_light_follows_the_hour(){
  // Two columns and four rows: black at midnight, and at noon half grey in the shade and white in the light.
  let mut pixels=vec![0;2*4*4];
  pixels[2*2*4..3*2*4].copy_from_slice(&[128,128,128,255,255,255,255,255]);
  let light=Daylight{width:2,height:4,pixels};
  assert_eq!(light.at(0.0)[STEPS-1][0],0.0);
  let noon=light.at(NOON);
  assert!((noon[0][0]-1.0).abs()<0.02&&noon[STEPS-1][0]>4.0,"{noon:?}");
  assert!(light.at(NOON-3.0*3600.0)[STEPS-1][0]<noon[STEPS-1][0]);
  assert_eq!(light.at(NOON+DAY),noon);
 }
 #[test]
 fn the_hour_of_the_start_is_read(){
  let campaign="<mission name=\"A\" index=\"3\" map=\"mod:Maps/m03.e4m\" script=\"x\"/><mission index=\"30\" map=\"mod:Maps/m30.e4m\"/>";
  let params="<Mission index = \"30\"><StartTime hour = \"5\" minute = \"0\" /></Mission><Mission index = \"3\">\n<StartTime hour = \"18\" minute = \"30\" /></Mission>";
  assert_eq!(mission(campaign,params,"M03"),Some(66600.0));
  assert_eq!(mission(campaign,"","m03"),None);
  assert_eq!(free_play("<f><TimeSpeedFactor value=\"1.2\"/><starttime value=\"7:30\"/></f>"),Some((27000.0,72.0)));
 }
}
