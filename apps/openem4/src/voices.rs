//! What persons say and cry, by the tables `Specs/audiocommands.xml` and `Specs/audioscreams.xml`, and the sirens.
use em4_formats::{mpg,mpv};
use rodio::Source;
use serde::{Deserialize,Serialize};
use std::{collections::HashMap,fs,io::Cursor,path::Path,time::Instant};

/// The samples of each entry of such a table, by its name in small letters.
pub fn table(text:&str)->HashMap<String,Vec<String>>{
 let mut found:HashMap<String,Vec<String>>=HashMap::new();
 let mut name=String::new();
 for tag in text.split('<') {
  let value=|key:&str|tag.split_once(key).and_then(|(_,rest)|rest.split('"').next());
  if tag.starts_with("command ")||tag.starts_with("reason "){name=value("name=\"").unwrap_or_default().to_lowercase();}
  if tag.starts_with("sample "){if let Some(file)=value("file=\""){found.entry(name.clone()).or_default().push(file.to_string());}}
 }
 found
}
/// Whether a recording is a film, of which only the sound is wanted.
pub fn is_film(file:&str)->bool{file.to_lowercase().ends_with(".mpg")}
/// The sound of a film. It is read whole, as only that says how long it lasts.
pub fn film(path:&Path)->Option<rodio::buffer::SamplesBuffer>{
 let film=fs::read(path).ok()?;
 let sound=rodio::Decoder::new(Cursor::new(mpg::track(&film,mpg::SOUND))).ok()?;
 Some(rodio::buffer::SamplesBuffer::new(sound.channels(),sound.sample_rate(),sound.collect::<Vec<_>>()))
}
/// The pictures of a film that runs, and how many have been shown since the first.
pub struct Reel {pub film:mpv::Film,shown:usize}
impl Reel {
 pub fn open(path:&Path)->Option<Self>{
  let mut film=mpv::Film::new(mpg::track(&fs::read(path).ok()?,mpg::PICTURES))?;
  film.next().then_some(Self{film,shown:0})
 }
 /// Goes to the picture of the second `since` it began. Gives whether that is a new one and whether the film still runs;
 /// one that has run out keeps its last picture.
 pub fn follow(&mut self,since:f64)->(bool,bool){
  let (before,due)=(self.shown,(since*self.film.rate).max(0.0) as usize);
  while self.shown<due&&self.film.next(){self.shown+=1;}
  (self.shown>before,self.shown>=due)
 }
}
/// A film on a texture of the window.
pub struct Screen {voice:i64,reel:Reel,picture:egui::TextureHandle}
impl Screen {
 /// The film `voice` stands for, from its beginning.
 pub fn open(voice:i64,path:&Path,context:&egui::Context)->Option<Self>{
  let reel=Reel::open(path)?;
  let picture=context.load_texture("film",image(&reel.film),egui::TextureOptions::LINEAR);
  Some(Self{voice,reel,picture})
 }
 /// Shows the picture of the second `since` it began, and gives whether the film still runs.
 pub fn follow(&mut self,since:f64)->bool{
  let (new,runs)=self.reel.follow(since);
  if new{self.picture.set(image(&self.reel.film),egui::TextureOptions::LINEAR);}
  runs
 }
 pub fn voice(&self)->&i64{&self.voice}
 pub fn picture(&self)->&egui::TextureHandle{&self.picture}
}
/// A film that has the window to itself, as before a mission. It runs by the clock of the player, as the game waits for it.
pub struct Theatre {screen:Screen,_sound:Option<rodio::Player>,began:Instant}
impl Theatre {
 pub fn open(path:&Path,context:&egui::Context,mixer:Option<&rodio::mixer::Mixer>,volume:f32)->Option<Self>{
  let screen=Screen::open(0,path,context)?;
  let sound=mixer.zip(film(path)).map(|(mixer,sound)|{
   let player=rodio::Player::connect_new(mixer);
   player.set_volume(volume);
   player.append(sound);
   player
  });
  Some(Self{screen,_sound:sound,began:Instant::now()})
 }
 /// Goes on with it, and gives whether it still runs.
 pub fn follow(&mut self)->bool{self.screen.follow(self.began.elapsed().as_secs_f64())}
 pub fn picture(&self)->&egui::TextureHandle{self.screen.picture()}
 /// Whether a key ends it.
 pub fn skips(key:&winit::event::KeyEvent)->bool{
  use winit::keyboard::{KeyCode,PhysicalKey};
  key.state.is_pressed()&&[KeyCode::Escape,KeyCode::Space,KeyCode::Enter].iter().any(|code|key.physical_key==PhysicalKey::Code(*code))
 }
}
fn image(film:&mpv::Film)->egui::ColorImage{egui::ColorImage::from_rgba_unmultiplied([film.width,film.height],&film.rgba())}
/// The folder a person has its voice in, by the `Gender` and the `Voice` of its prototype. Animals have none, and neither have some persons.
pub fn folder(gender:i64,voice:i64)->Option<String>{
 let kind=["man","woman","child"].get(usize::try_from(gender).ok()?)?;
 (voice>=0).then(||format!("voices/{kind}/{voice}/"))
}
/// The siren of a vehicle by the `Sound` of its prototype, which is -1 for those without one.
// shortcut: the game has five of them and its vehicles the numbers 0 to 2, so the count is taken to start at the first; compare one with the game.
pub fn siren(sound:i64)->Option<String>{(sound>=0).then(||format!("mod:Audio/FX/sirens/Emsiren{:02}.wav",sound+1))}

/// How a person is, as far as one can hear it.
#[derive(Debug,Clone,Copy,PartialEq,Eq,Serialize,Deserialize)]
pub enum State {Well,Fleeing,Tainted,Hurt,Shot,Treated,Carried,Dead}
impl State {
 fn down(self)->bool{!matches!(self,State::Well|State::Fleeing|State::Tainted)}
 /// What somebody cries who was in this state and is in another now: an entry of `audioscreams.xml`.
 pub fn cry(self,now:State)->Option<&'static str>{
  if self==now{return None;}
  match now {
   State::Dead=>Some("death"),
   State::Carried=>Some("carried"),
   State::Treated=>Some("treated"),
   State::Shot if !self.down()=>Some("shot"),
   State::Hurt if !self.down()=>Some("collapse"),
   State::Tainted if self==State::Well=>Some("contamination"),
   State::Fleeing=>Some("flee"),
   _=>None,
  }
 }
 /// What somebody lets hear again and again who stays like this.
 pub fn moan(self)->Option<&'static str>{
  match self{State::Hurt|State::Shot=>Some("injured"),State::Tainted=>Some("contamination"),_=>None}
 }
}

#[cfg(test)]
mod tests {
 use super::*;
 #[test] fn a_table_gives_each_entry_its_samples(){
  let found=table("<xml>\r\n <command name=\"MoveTo\" comment=\"Aktion bewege zu\">\r\n  <sample file=\"COMMAND_02.wav\"/>\r\n  <sample file=\"COMMAND_03.wav\"/>\r\n </command><reason name=\"flee\"><sample file=\"flee01.wav\"/></reason></xml>");
  assert_eq!((found["moveto"].as_slice(),found["flee"].len(),found.len()),(&["COMMAND_02.wav".to_string(),"COMMAND_03.wav".into()][..],1,2));
 }
 #[test] fn who_falls_cries_once_and_who_has_no_voice_never(){
  use State::*;
  assert_eq!([Well.cry(Hurt),Hurt.cry(Hurt),Hurt.cry(Treated),Treated.cry(Hurt),Well.cry(Shot),Shot.cry(Dead),Hurt.cry(Well)],[Some("collapse"),None,Some("treated"),None,Some("shot"),Some("death"),None]);
  assert_eq!([folder(0,2),folder(2,1),folder(3,0),folder(1,-1)],[Some("voices/man/2/".into()),Some("voices/child/1/".into()),None,None]);
  assert_eq!([siren(0),siren(-1)],[Some("mod:Audio/FX/sirens/Emsiren01.wav".into()),None]);
 }
}
