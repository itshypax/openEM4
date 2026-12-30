//! The music of the missions: the table `Audio/Soundtracks/soundtracks.xml` and what plays of it.
use serde::{Deserialize,Serialize};
use crate::assets;
use std::{fs,path::Path,time::Duration};

/// How long a piece takes to give way to one that starts afresh, and to one that goes on in step with it.
// shortcut: guessed, the table only names the two ways; measure them in the game.
const FADES:[f32;2]=[1.0,3.0];

#[derive(Clone,Debug,Default,PartialEq,Serialize,Deserialize)]
struct Piece {id:String,file:String,level:f64,
 /// The id of what follows once it has run out, `prev` or `stop`.
 next:String,
 ways:Vec<Way>}
/// The change to another level that a piece allows.
#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
struct Way {to:f64,in_step:bool,
 /// The level that follows the piece this leads to, in place of what the table has next for that one.
 back:Option<f64>}
fn same(a:f64,b:f64)->bool{(a-b).abs()<0.01}

/// The pieces of the soundtrack of this name.
fn read(text:&str,name:&str)->Option<Vec<Piece>>{
 let text=text.replace(" = \"","=\"");
 let (at,_)=text.match_indices("<soundtrack ").find(|&(at,_)|assets::attribute(&text,at,"soundtrack","name").is_some_and(|n|n.eq_ignore_ascii_case(name)))?;
 let track=&text[at..];
 let track=&track[..track.find("</soundtrack>").unwrap_or(track.len())];
 let starts:Vec<usize>=track.match_indices("<music ").map(|(at,_)|at).collect();
 Some(starts.iter().enumerate().map(|(i,&at)|{
  let piece=&track[at..starts.get(i+1).copied().unwrap_or(track.len())];
  let word=|name:&str|assets::attribute(piece,0,"music",name).unwrap_or_default().to_string();
  let ways=piece.match_indices("<transition ").filter_map(|(at,_)|{
   let word=|name:&str|assets::attribute(piece,at,"transition",name);
   Some(Way{to:word("target")?.parse().ok()?,in_step:word("mode")==Some("fade_sync"),back:word("return").and_then(|level|level.parse().ok())})
  }).collect();
  Piece{id:word("id"),file:word("file"),level:word("level").parse().unwrap_or(0.0),next:word("next"),ways}
 }).collect())
}

/// The soundtrack a mission has put on.
#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
pub struct Music {pieces:Vec<Piece>,now:Option<usize>,
 /// What `prev` leads to: the last piece that does not lead back itself.
 before:Option<usize>,
 back:Option<f64>,in_step:bool,
 /// Counts the pieces, so a piece that follows itself is known as a new one.
 turn:u64}
impl Music {
 /// Looks in the table of the mod first and then in that of the game.
 pub fn load(root:&Path,name:&str,level:f64)->Option<Self>{
  let pieces=[Some(root.to_path_buf()),assets::base_data(root)].into_iter().flatten()
   .find_map(|data|read(&assets::read_text(&assets::resolve_game_ref(&data,"Audio/Soundtracks/soundtracks.xml")?).ok()?,name))?;
  Self::new(pieces,level)
 }
 fn new(pieces:Vec<Piece>,level:f64)->Option<Self>{
  let now=pieces.iter().position(|p|same(p.level,level)).or((!pieces.is_empty()).then_some(0))?;
  Some(Self{pieces,now:Some(now),before:None,back:None,in_step:false,turn:0})
 }
 /// The number of the piece that plays, its file, and whether it goes on where the one before it was.
 pub fn playing(&self)->Option<(u64,&str,bool)>{self.now.map(|now|(self.turn,self.pieces[now].file.as_str(),self.in_step))}
 pub fn level(&self)->Option<f64>{self.now.map(|now|self.pieces[now].level)}
 fn go(&mut self,to:Option<usize>,in_step:bool){
  if self.now!=to{if let Some(now)=self.now.filter(|&now|self.pieces[now].next!="prev"){self.before=Some(now);}}
  self.now=to;self.in_step=in_step;self.back=None;self.turn+=1;
 }
 fn at(&self,level:f64)->Option<usize>{self.pieces.iter().position(|p|same(p.level,level))}
 /// Changes to a level if the piece that plays allows it. The soundtracks of the free play list no ways at all, there every change is allowed.
 pub fn set_level(&mut self,level:f64){
  let (Some(now),Some(to))=(self.now,self.at(level)) else{return};
  if same(self.pieces[now].level,level){return;}
  let ways=&self.pieces[now].ways;
  let way=ways.iter().find(|way|same(way.to,level)).cloned();
  if way.is_none()&&!ways.is_empty(){return;}
  self.go(Some(to),way.as_ref().is_some_and(|way|way.in_step));
  self.back=way.and_then(|way|way.back);
 }
 /// The piece has run out.
 pub fn over(&mut self){
  let Some(now)=self.now else{return};
  let to=match (self.back,self.pieces[now].next.as_str()) {
   (Some(level),_)=>self.at(level),
   (_,"prev")=>self.before,
   (_,id)=>self.pieces.iter().position(|p|p.id==id),
  };
  self.go(to,false);
 }
}

struct Voice {turn:u64,player:Option<rodio::Player>,loud:f32,
 /// Where in the piece it began.
 from:Duration}
/// Plays the music: one piece, and those that still fade out behind it.
#[derive(Default)]
pub struct Jukebox {now:Option<Voice>,leaving:Vec<Voice>,fade:f32}
impl Jukebox {
 pub fn follow(&mut self,music:&mut Option<Music>,root:Option<&Path>,mixer:&rodio::mixer::Mixer,volume:f32,dt:f32){
  if self.now.as_ref().and_then(|voice|voice.player.as_ref()).is_some_and(rodio::Player::empty) {
   self.now=None;
   if let Some(music)=music{music.over();}
  }
  let wanted=music.as_ref().and_then(Music::playing);
  if self.now.as_ref().map(|voice|voice.turn)!=wanted.map(|(turn,..)|turn) {
   let in_step=wanted.is_some_and(|(_,_,in_step)|in_step);
   let at=self.now.as_ref().filter(|_|in_step).and_then(|voice|Some(voice.from+voice.player.as_ref()?.get_pos())).unwrap_or_default();
   self.leaving.extend(self.now.take());
   self.fade=FADES[in_step as usize];
   self.now=wanted.map(|(turn,file,_)|Voice{turn,player:root.and_then(|root|open(root,file,at,mixer)),loud:if in_step{0.0}else{1.0},from:at});
  }
  if let Some(voice)=&mut self.now{voice.loud=(voice.loud+dt/self.fade).min(1.0);}
  for voice in &mut self.leaving{voice.loud-=dt/self.fade;}
  self.leaving.retain(|voice|voice.loud>0.0);
  for voice in self.now.iter().chain(&self.leaving){if let Some(player)=&voice.player{player.set_volume(volume*voice.loud);}}
 }
}
pub fn open(root:&Path,file:&str,at:Duration,mixer:&rodio::mixer::Mixer)->Option<rodio::Player>{
 let mut piece=rodio::Decoder::try_from(fs::File::open(assets::resolve_game_ref(root,file)?).ok()?).ok()?;
 // Sought before it plays: a player waits for the thread of the sound device to seek, which would hold up the picture.
 if !at.is_zero(){let _=rodio::Source::try_seek(&mut piece,at);}
 let player=rodio::Player::connect_new(mixer);
 // Set before the first sample goes out: a piece that fades in would start with a crack.
 player.set_volume(0.0);
 player.append(piece);
 Some(player)
}

/// Plays the click of a button.
pub fn click(root:&Path,mixer:&rodio::mixer::Mixer,volume:f32){
 let Some(click)=open(root,"mod:Audio/FX/misc/Buttonklick01.wav",Duration::ZERO,mixer) else{return};
 click.set_volume(volume);
 click.detach();
}

#[cfg(test)]
mod tests {
 use super::*;
 const TABLE:&str=r#"<soundtracks><soundtrack name="1"><music id = "0" file="calm" level="0.0" next="0">
   <transition target="0.1" mode="fade_sync" /><transition target="0.2" mode="start" return="0.0" /><transition target="0.3" mode="start" /></music>
  <music id="1" file="loud" level="0.1" next="1"><transition target="0.3" mode="start" /><transition target="0.4" mode="start" /></music>
  <music id="2" file="short" level="0.2" next="3"></music>
  <music id="3" file="other" level="0.3" next="prev"><transition target="0.5" mode="start" /></music>
  <music id="5" file="also" level="0.5" next="prev"></music>
  <music id="4" file="lost" level="0.4" next="stop"></music></soundtrack>
  <soundtrack name="freeplay"><music id="0" file="a" level="0.0" next="0" /><music id="1" file="b" level="0.1" next="0" /></soundtrack></soundtracks>"#;
 fn put_on(name:&str)->Music{Music::new(read(TABLE,name).unwrap(),0.0).unwrap()}
 fn file(music:&Music)->&str{music.playing().map_or("",|(_,file,_)|file)}
 #[test]
 fn the_music_follows_the_table(){
  let mut music=put_on("1");
  assert_eq!(music.playing(),Some((0,"calm",false)));
  music.over();
  assert_eq!(music.playing(),Some((1,"calm",false)));
  music.set_level(0.4);
  assert_eq!(file(&music),"calm");
  music.set_level(0.1);
  assert_eq!(music.playing(),Some((2,"loud",true)));
  music.set_level(0.3);music.set_level(0.5);
  assert_eq!(file(&music),"also");
  music.over();
  assert_eq!(file(&music),"loud");
  music.set_level(0.4);
  assert_eq!(file(&music),"lost");
  music.over();
  assert_eq!(music.playing(),None);
 }
 #[test]
 fn a_way_may_lead_back(){
  let mut music=put_on("1");
  music.set_level(0.2);
  assert_eq!(file(&music),"short");
  music.over();
  assert_eq!(file(&music),"calm");
 }
 #[test]
 fn the_free_play_allows_every_change(){
  let mut music=put_on("freeplay");
  music.set_level(0.1);
  assert_eq!(file(&music),"b");
  music.over();
  assert_eq!(file(&music),"a");
  assert!(read(TABLE,"2").is_none());
 }
}
