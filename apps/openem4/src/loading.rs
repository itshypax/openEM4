//! What the player sees while a map loads: the page of the game for it, with how far loading is.
use std::path::Path;
use crate::{assets,menu,scripts,skin::{Show,Skin}};

pub struct Loading{skin:Skin,
 /// The picture around the device. Each mission has one of its own.
 around:Option<String>,
 /// What is written on the device: what loads, its name and how old it is.
 lines:[String;3]}
impl Loading {
 /// For a map, with a saved game of it if there is one. `joins` tells that somebody else plays on it.
 pub fn new(map:&Path,game:Option<&Path>,challenge:bool,joins:bool)->Self{
  let root=assets::data_root(map).unwrap_or_default();
  let (skin,name)=(Skin::loading(&root),assets::map_name(map).to_lowercase());
  let mission=assets::mission(&root,&name);
  let title=mission.as_ref().map_or_else(||map.file_stem().unwrap_or_default().to_string_lossy().into_owned(),|mission|skin.word(&mission.name.to_lowercase(),&mission.name).to_string());
  let (what,title)=match name.as_str() {
   scripts::city::CITY=>(skin.word("id_loading_campaign","").to_string(),String::new()),
   "freeplay"|"dfreeplay"=>(skin.word(if challenge{"id_loading_freeplay_challenge"}else{"id_loading_freeplay_neverending"},"").to_string(),String::new()),
   _=>(String::new(),title),
  };
  let lines=match game.map(|game|menu::games(map).into_iter().find(|kept|kept.file==game)) {
   None=>[what,title,String::new()],
   Some(kept)=>{
    let (name,age)=kept.map_or_else(Default::default,|kept|(kept.name.clone(),kept.age(std::time::SystemTime::now())));
    [skin.word("id_game_is_loading","").to_string(),if name.is_empty(){title}else{name},age]
   },
  };
  let around=joins.then(||"multiplayer".to_string()).into_iter().chain(pictures(mission.map(|mission|mission.index),&name)).map(|picture|format!("mod:UI/Game/Loading/bg_{picture}.dds")).find(|picture|assets::resolve_game_ref(&root,picture).is_some());
  Loading{skin,around,lines}
 }
 /// `share` is how much is loaded, from 0 to 1.
 pub fn draw(&self,ctx:&egui::Context,share:f32){
  let whole=ctx.screen_rect();
  ctx.layer_painter(egui::LayerId::background()).rect_filled(whole,0.0,egui::Color32::BLACK);
  // The picture fills the window as long as that leaves the whole device in it.
  let scale=(whole.width()/PAGE.x).min(whole.height()/DEVICE);
  let corner=whole.center()-egui::vec2(PAGE.x/2.0,MIDDLE)*scale;
  let around=self.around.as_deref().and_then(|picture|self.skin.picture(ctx,picture));
  let show=|path:&str|match path {
   "textMessage"=>Show::text(&self.lines[0]),
   "name"=>Show::text(&self.lines[1]),
   "creationTime"=>Show::text(&self.lines[2]),
   "background"=>Show{pictures:[around.clone(),None,None],..Show::default()},
   _=>Show::hidden(["btnContinue","btnCancel","briefing","progressbar"].contains(&path)),
  };
  self.skin.draw(ctx,"loading","",corner,PAGE,scale,&show,|ui,page|{
   let Some((bar,picture))=page.find("progressbar").and_then(|bar|Some((bar,self.skin.face_of(ui.ctx(),bar)?))) else{return};
   // Below the bar its picture has white that is no part of it.
   let share=ui.ctx().animate_value_with_time("loaded".into(),share,0.25);
   let size=picture.used.max.to_vec2().min(egui::vec2(f32::INFINITY,bar.size.y));
   picture.lay(ui.painter(),egui::Rect::from_min_size(corner+bar.at*scale,egui::vec2(size.x*share.clamp(0.0,1.0),size.y)*scale),scale,egui::Color32::WHITE);
  });
 }
}
/// The size of the page, how high the device on it is with some room around it, and where the middle of that is.
const PAGE:egui::Vec2=egui::vec2(1024.0,768.0);
const DEVICE:f32=540.0;
const MIDDLE:f32=384.0;
/// The pictures that suit a map, the best first.
fn pictures(mission:Option<u32>,map:&str)->Vec<String>{
 let city=if map==scripts::city::CITY{"campaign"}else{"freeplay"};
 mission.map(|index|format!("m{index:02}")).into_iter().chain([map.to_string(),city.to_string()]).collect()
}

/// How far a map is once its models are there, its ground lies, its objects stand and the windows over it are read, of 1.
/// Measured with a mission of the game and with AUBPlus.
pub const STAGES:[f32;4]=[0.5,0.53,0.95,0.99];

#[cfg(test)]
mod tests {
 use super::*;
 #[test] fn each_map_has_a_picture_while_it_loads(){
  assert_eq!(pictures(Some(5),"m05"),["m05","m05","freeplay"]);
  assert_eq!(pictures(None,scripts::city::CITY).last().unwrap(),"campaign");
  assert_eq!(pictures(None,"dfreeplay"),["dfreeplay","freeplay"]);
 }
}
