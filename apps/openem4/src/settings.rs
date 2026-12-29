//! What the player sets once for every map: how loud it is and whether the picture fills the screen.
use std::{fs,io};
use crate::menu::state_dir;

/// `volume` is for all sounds, `music` for the music beside them, both from 0 to 1.
#[derive(Clone,Copy,Debug,PartialEq)]
pub struct Settings {pub volume:f32,pub music:f32,pub fullscreen:bool}
impl Default for Settings {fn default()->Self{Settings{volume:1.0,music:0.5,fullscreen:false}}}
impl Settings {
 /// What was kept. A line nobody understands leaves the usual value.
 fn read(text:&str)->Self{
  let mut kept=Settings::default();
  for (name,value) in text.lines().filter_map(|line|line.split_once('=')) {
   let share=value.trim().parse::<f32>().ok().filter(|share|(0.0..=1.0).contains(share));
   match (name.trim(),share) {
    ("volume",Some(share))=>kept.volume=share,
    ("music",Some(share))=>kept.music=share,
    ("fullscreen",Some(on))=>kept.fullscreen=on>0.0,
    _=>{},
   }
  }
  kept
 }
 fn text(&self)->String{format!("volume={}\nmusic={}\nfullscreen={}\n",self.volume,self.music,u8::from(self.fullscreen))}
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
  ui.checkbox(&mut self.fullscreen,"Karten im Vollbild");
  *self!=before
 }
}

#[cfg(test)]
mod tests {
 use super::*;
 #[test] fn settings_come_back_as_they_were_kept(){
  let set=Settings{volume:0.35,music:0.0,fullscreen:true};
  assert_eq!(Settings::read(&set.text()),set);
  assert_eq!(Settings::read("volume=7\nmusic=loud\r\nfullscreen=1\nold=0.5"),Settings{fullscreen:true,..Settings::default()});
 }
}
