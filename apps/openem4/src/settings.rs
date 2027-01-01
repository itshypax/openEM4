//! What the player sets once for every map: how loud it is and whether the picture fills the screen.
use std::{fs,io};
use serde::{Deserialize,Serialize};
use crate::menu::state_dir;

/// `volume` is for all sounds, `music` for the music beside them, both from 0 to 1. `size` is that of the windows over
/// the map, where 1 fills a screen of 4:3 as the game does. `brightness` is that of the world under them, and `scroll` how
/// fast the camera moves, both with 1 as usual. `modern` shows the world with shadows and smooth edges.
/// How hard the game is. The handbook of the game says what goes with each.
#[derive(Clone,Copy,Debug,Default,PartialEq,Eq,Serialize,Deserialize)]
pub enum Level {Easy,#[default] Medium,Hard}
const LEVELS:[(Level,&str,&str);3]=[
 (Level::Easy,"Einfach","Mehr Geld für die Missionen und weniger Vorfälle im freien Spiel. In einer Pause lässt sich das Einsatzgebiet absuchen."),
 (Level::Medium,"Mittel","In einer Pause steht die Kamera still."),
 (Level::Hard,"Schwierig","Eine Pause verdeckt das Einsatzgebiet, es gibt keine Tipps, und beim Alarmieren läuft die Zeit weiter. Im freien Spiel gibt es mehr Vorfälle.")];
#[derive(Clone,Copy,Debug,PartialEq)]
pub struct Settings {pub level:Level,pub volume:f32,pub music:f32,pub size:f32,pub brightness:f32,pub scroll:f32,pub tips:bool,pub fullscreen:bool,pub modern:bool}
impl Default for Settings {fn default()->Self{Settings{level:Level::Medium,volume:1.0,music:0.5,size:0.9,brightness:1.0,scroll:1.0,tips:true,fullscreen:false,modern:false}}}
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
    _=>{},
   }
  }
  kept
 }
 fn text(&self)->String{format!("level={}\nvolume={}\nmusic={}\nsize={}\nbrightness={}\nscroll={}\ntips={}\nfullscreen={}\nmodern={}\n",self.level as u8,self.volume,self.music,self.size,self.brightness,self.scroll,u8::from(self.tips),u8::from(self.fullscreen),u8::from(self.modern))}
 pub fn load()->Self{state_dir().and_then(|dir|fs::read_to_string(dir.join("settings.txt")).ok()).map(|text|Settings::read(&text)).unwrap_or_default()}
 pub fn save(&self)->io::Result<()>{
  let Some(dir)=state_dir() else{return Ok(())};
  fs::create_dir_all(&dir)?;
  fs::write(dir.join("settings.txt"),self.text())
 }
 /// The controls, and whether the player changed one.
 pub fn show(&mut self,ui:&mut egui::Ui)->bool{
  let before=*self;
  for (share,name) in [(&mut self.volume,"Lautstärke"),(&mut self.music,"Musik")] {
   let mut percent=(*share*100.0).round() as u32;
   if ui.add(egui::Slider::new(&mut percent,0..=100).suffix(" %").text(name)).changed(){*share=percent as f32/100.0;}
  }
  let mut percent=(self.size*100.0).round() as u32;
  if ui.add(egui::Slider::new(&mut percent,SIZES).suffix(" %").text("Größe der Fenster")).changed(){self.size=percent as f32/100.0;}
  ui.horizontal(|ui|{
   ui.label("Schwierigkeitsgrad");
   for (level,name,why) in LEVELS{ui.selectable_value(&mut self.level,level,name).on_hover_text(why);}
  });
  ui.horizontal(|ui|{
   ui.label("Scrollgeschwindigkeit");
   for (speed,name) in SCROLLS{ui.selectable_value(&mut self.scroll,speed,name);}
  });
  let mut percent=(self.brightness*100.0).round() as u32;
  if ui.add(egui::Slider::new(&mut percent,BRIGHTNESS).suffix(" %").text("Helligkeit")).changed(){self.brightness=percent as f32/100.0;}
  ui.checkbox(&mut self.tips,"Tooltips");
  ui.checkbox(&mut self.fullscreen,"Karten im Vollbild");
  ui.horizontal(|ui|{
   ui.label("Grafik");
   for (modern,name,why) in [(false,"Original","Wie im Spiel, ohne Schatten."),(true,"Neu","Mit Schatten, glatten Kanten und einer Sonne, die mit der Uhrzeit wandert. Braucht mehr Grafikspeicher.")]{ui.selectable_value(&mut self.modern,modern,name).on_hover_text(format!("{why} F8 schaltet auf der Karte um."));}
  });
  *self!=before
 }
}

#[cfg(test)]
mod tests {
 use super::*;
 #[test] fn settings_come_back_as_they_were_kept(){
  let set=Settings{level:Level::Hard,volume:0.35,music:0.0,size:1.1,brightness:0.8,scroll:2.0,tips:false,fullscreen:true,modern:true};
  assert_eq!(Settings::read(&set.text()),set);
  assert_eq!(Settings::read("level=3\nvolume=7\nsize=9\nbrightness=3\nscroll=7\nmusic=loud\r\nfullscreen=1\nold=0.5"),Settings{fullscreen:true,..Settings::default()});
 }
}
