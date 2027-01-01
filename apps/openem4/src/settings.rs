//! What the player sets once for every map: how loud it is and whether the picture fills the screen.
use std::{fs,io};
use serde::{Deserialize,Serialize};
use crate::menu::state_dir;

/// `volume` is for all sounds, `music` for the music beside them, both from 0 to 1. `size` is that of the windows over
/// the map, where 1 fills a screen of 4:3 as the game does. `brightness` is that of the world under them, and `scroll` how
/// fast the camera moves, both with 1 as usual. `modern` shows the world with shadows and smooth edges. `films` is how loud
/// films are, `news` whether vehicles that are new in a mission are pointed out, `training` whether a campaign begins with that.
/// `shine` mirrors the sky in paint and glass, `particles` goes from fire alone to smoke and hot air, and `shaded` says whether
/// shadows of the newer look fall on things and on the ground.
/// How hard the game is. The handbook of the game says what goes with each.
#[derive(Clone,Copy,Debug,Default,PartialEq,Eq,Serialize,Deserialize)]
pub enum Level {Easy,#[default] Medium,Hard}
const LEVELS:[(Level,&str,&str);3]=[
 (Level::Easy,"Einfach","Mehr Geld für die Missionen und weniger Vorfälle im freien Spiel. In einer Pause lässt sich das Einsatzgebiet absuchen."),
 (Level::Medium,"Mittel","In einer Pause steht die Kamera still."),
 (Level::Hard,"Schwierig","Eine Pause verdeckt das Einsatzgebiet, es gibt keine Tipps, und beim Alarmieren läuft die Zeit weiter. Im freien Spiel gibt es mehr Vorfälle.")];
#[derive(Clone,Copy,Debug,PartialEq)]
pub struct Settings {pub level:Level,pub volume:f32,pub music:f32,pub size:f32,pub brightness:f32,pub scroll:f32,pub tips:bool,pub fullscreen:bool,pub modern:bool,
 pub films:f32,pub news:bool,pub training:bool,pub shine:bool,pub particles:u8,pub shaded:[bool;2]}
impl Default for Settings {fn default()->Self{Settings{level:Level::Medium,volume:1.0,music:0.5,size:0.9,brightness:1.0,scroll:1.0,tips:true,fullscreen:false,modern:false,
 films:1.0,news:true,training:true,shine:true,particles:2,shaded:[true;2]}}}
/// How small and how large the player can have the windows, in percent.
const SIZES:std::ops::RangeInclusive<u32>=50..=110;
/// How dark and how bright the world can be, in percent.
const BRIGHTNESS:std::ops::RangeInclusive<u32>=60..=150;
/// The speeds of the camera.
const SCROLLS:[(f32,&str);3]=[(0.5,"Langsam"),(1.0,"Mittel"),(2.0,"Schnell")];
impl Settings {
 /// What was kept. A line nobody understands leaves the usual value.
 fn read(text:&str)->Self{
  let mut kept=Settings::default();
  for (name,value) in text.lines().filter_map(|line|line.split_once('=')) {
   let value=value.trim().parse::<f32>().ok();
   let share=value.filter(|share|(0.0..=1.0).contains(share));
   match (name.trim(),share) {
    ("level",_)=>kept.level=LEVELS.iter().find(|level|value==Some(f32::from(level.0 as u8))).map_or(kept.level,|level|level.0),
    ("size",_)=>kept.size=value.filter(|size|SIZES.contains(&((size*100.0).round() as u32))).unwrap_or(kept.size),
    ("brightness",_)=>kept.brightness=value.filter(|much|BRIGHTNESS.contains(&((much*100.0).round() as u32))).unwrap_or(kept.brightness),
    ("scroll",_)=>kept.scroll=SCROLLS.iter().find(|speed|value==Some(speed.0)).map_or(kept.scroll,|speed|speed.0),
    ("tips",Some(on))=>kept.tips=on>0.0,
    ("volume",Some(share))=>kept.volume=share,
    ("music",Some(share))=>kept.music=share,
    ("fullscreen",Some(on))=>kept.fullscreen=on>0.0,
    ("modern",Some(on))=>kept.modern=on>0.0,
    ("films",Some(share))=>kept.films=share,
    ("news",Some(on))=>kept.news=on>0.0,
    ("training",Some(on))=>kept.training=on>0.0,
    ("shine",Some(on))=>kept.shine=on>0.0,
    ("particles",_)=>kept.particles=value.filter(|much|[0.0,1.0,2.0].contains(much)).map_or(kept.particles,|much|much as u8),
    ("object shadows",Some(on))=>kept.shaded[0]=on>0.0,
    ("floor shadows",Some(on))=>kept.shaded[1]=on>0.0,
    _=>{},
   }
  }
  kept
 }
 fn text(&self)->String{
  let on=u8::from;
  format!("level={}\nvolume={}\nmusic={}\nfilms={}\nsize={}\nbrightness={}\nscroll={}\ntips={}\nnews={}\ntraining={}\nfullscreen={}\nmodern={}\nshine={}\nparticles={}\nobject shadows={}\nfloor shadows={}\n",self.level as u8,self.volume,self.music,self.films,
   self.size,self.brightness,self.scroll,on(self.tips),on(self.news),on(self.training),on(self.fullscreen),on(self.modern),on(self.shine),self.particles,on(self.shaded[0]),on(self.shaded[1]))
 }
 pub fn load()->Self{state_dir().and_then(|dir|fs::read_to_string(dir.join("settings.txt")).ok()).map(|text|Settings::read(&text)).unwrap_or_default()}
 pub fn save(&self)->io::Result<()>{
  let Some(dir)=state_dir() else{return Ok(())};
  fs::create_dir_all(&dir)?;
  fs::write(dir.join("settings.txt"),self.text())
 }
 /// What a row of the page with the settings shows, and what its buttons say about it. Without a value it counts only in the newer look.
 pub fn row(&self,name:&str)->Option<(Option<String>,&'static str)>{
  let on=|on:bool|Some(if on{"An"}else{"Aus"}.to_string());
  let new=|set:bool|on(set).filter(|_|self.modern);
  Some(match name {
   "Campaign"=>{let level=LEVELS[self.level as usize];(Some(level.1.into()),level.2)},
   "Tooltips"=>(on(self.tips),"Sagt, wozu ein Knopf da ist, wenn die Maus auf ihm liegt."),
   "HighlightNewVehicles"=>(on(self.news),"Nennt zu Beginn eines Einsatzes die Fahrzeuge, die es vorher nicht gab, und lässt sie in der Liste blinken."),
   "Scrollspeed"=>(SCROLLS.iter().find(|speed|speed.0==self.scroll).map(|speed|speed.1.into()),"Wie schnell die Kamera fährt."),
   "Tutorial"=>(on(self.training),"Ob eine neue Kampagne mit dem Training beginnt."),
   "VoiceOnOff"=>(Some(format!("{:.0} %",self.size*100.0)),"Wie groß die Fenster über der Karte sind."),
   "ScreenResolution"=>(Some(if self.fullscreen{"Vollbild"}else{"Fenster"}.into()),"Ob openEM4 den ganzen Bildschirm füllt."),
   "ColorDepth"=>(Some(if self.modern{"Neu"}else{"Original"}.into()),"Original sieht aus wie das Spiel. Neu hat Schatten, glatte Kanten und eine Sonne, die mit der Uhrzeit wandert, und braucht mehr Grafikspeicher. F8 wechselt im Spiel."),
   "GfxDetails"=>(Some(if self.shine{"Hoch"}else{"Niedrig"}.into()),"Hoch spiegelt den Himmel in Lack und Scheiben."),
   "ParticleDetails"=>(Some(["Niedrig","Mittel","Hoch"][usize::from(self.particles)].into()),"Niedrig zeigt nur Feuer, Mittel auch Rauch, Hoch dazu die Hitze über den Flammen."),
   "ObjectShadows"=>(new(self.shaded[0]),"Ob Schatten auf Häuser, Fahrzeuge und Personen fallen. Nur in der neuen Grafik."),
   "FloorShadows"=>(new(self.shaded[1]),"Ob Schatten auf den Boden fallen. Nur in der neuen Grafik."),
   _=>return None,
  })
 }
 /// Turns a row on to its next value or back to the one before.
 pub fn turn(&mut self,name:&str,on:bool){
  let step=|at:usize,count:usize|(at+if on{1}else{count-1})%count;
  match name {
   "Campaign"=>self.level=LEVELS[step(self.level as usize,LEVELS.len())].0,
   "Tooltips"=>self.tips=!self.tips,
   "HighlightNewVehicles"=>self.news=!self.news,
   "Scrollspeed"=>self.scroll=SCROLLS[step(SCROLLS.iter().position(|speed|speed.0==self.scroll).unwrap_or(1),SCROLLS.len())].0,
   "Tutorial"=>self.training=!self.training,
   "VoiceOnOff"=>{let size=(self.size*10.0).round() as u32*10;self.size=if on{size+10}else{size-10}.clamp(*SIZES.start(),*SIZES.end()) as f32/100.0;},
   "ScreenResolution"=>self.fullscreen=!self.fullscreen,
   "ColorDepth"=>self.modern=!self.modern,
   "GfxDetails"=>self.shine=!self.shine,
   "ParticleDetails"=>self.particles=step(usize::from(self.particles),3) as u8,
   "ObjectShadows"=>self.shaded[0]=!self.shaded[0],
   "FloorShadows"=>self.shaded[1]=!self.shaded[1],
   _=>{},
  }
 }
 /// Where the knob of a slider stands, from 0 to 1.
 pub fn share(&self,name:&str)->Option<f32>{
  Some(match name {
   "sliderVolumeMusic"=>self.music,"sliderVolumeFX"=>self.volume,"sliderVolumeVideos"=>self.films,
   "sliderBrightness"=>(self.brightness*100.0-*BRIGHTNESS.start() as f32)/(BRIGHTNESS.end()-BRIGHTNESS.start()) as f32,
   _=>return None,
  })
 }
 pub fn set_share(&mut self,name:&str,share:f32){
  match name {
   "sliderVolumeMusic"=>self.music=share,"sliderVolumeFX"=>self.volume=share,"sliderVolumeVideos"=>self.films=share,
   "sliderBrightness"=>self.brightness=(*BRIGHTNESS.start() as f32+share*(BRIGHTNESS.end()-BRIGHTNESS.start()) as f32).round()/100.0,
   _=>{},
  }
 }
}

#[cfg(test)]
mod tests {
 use super::*;
 #[test] fn settings_come_back_as_they_were_kept(){
  let set=Settings{level:Level::Hard,volume:0.35,music:0.0,size:1.1,brightness:0.8,scroll:2.0,tips:false,fullscreen:true,modern:true,films:0.2,news:false,training:false,shine:false,particles:1,shaded:[false,true]};
  assert_eq!(Settings::read(&set.text()),set);
  assert_eq!(Settings::read("level=3\nvolume=7\nsize=9\nbrightness=3\nscroll=7\nmusic=loud\r\nfullscreen=1\nold=0.5"),Settings{fullscreen:true,..Settings::default()});
 }
 #[test] fn a_row_goes_through_its_values_and_back(){
  let mut set=Settings::default();
  let value=|set:&Settings,name:&str|set.row(name).unwrap().0;
  for (name,values) in [("Campaign",["Mittel","Schwierig","Einfach"]),("ParticleDetails",["Hoch","Niedrig","Mittel"]),("VoiceOnOff",["90 %","100 %","110 %"])] {
   for wanted in values {assert_eq!(value(&set,name).as_deref(),Some(wanted));set.turn(name,true);}
  }
  set.turn("VoiceOnOff",true);
  assert_eq!(value(&set,"VoiceOnOff").as_deref(),Some("110 %"));
  set.turn("Campaign",false);
  assert_eq!((value(&set,"Campaign").as_deref(),value(&set,"FloorShadows")),(Some("Einfach"),None));
  set.turn("ColorDepth",true);
  assert_eq!(value(&set,"FloorShadows").as_deref(),Some("An"));
  for share in [0.0,0.5,1.0]{set.set_share("sliderBrightness",share);assert!((set.share("sliderBrightness").unwrap()-share).abs()<0.01);}
 }
}
