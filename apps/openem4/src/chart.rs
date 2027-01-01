//! The overview map: the picture that lies beside each map, what is where on it, and which part of it the player sees.
use std::{collections::HashMap,path::Path};
use egui::{pos2,vec2,Pos2,Rect,TextureHandle,Vec2};
use em4_render::camera::OrbitCamera;
use crate::{assets,skin::{Click,Show,Skin}};

/// The part of the picture that is the map. The outline of the map fills one of its sides and lies in the middle of the other.
const SHEET:Vec2=vec2(210.0,150.0);

/// Where the player looks, from how far and in which direction.
#[derive(Clone,Copy,Debug,PartialEq)]
pub struct Look {pub at:[f32;2],pub distance:f32,pub yaw:f32,pub pitch:f32}
impl Look {
 pub fn of(camera:&OrbitCamera)->Look{Look{at:[camera.target[0],camera.target[1]],distance:camera.distance,yaw:camera.yaw,pitch:camera.pitch}}
}

/// Loads a picture of the game for the interface. A mod blanks a picture to be rid of a button, but for traces;
/// that counts as none.
pub fn load(ctx:&egui::Context,path:&Path)->Option<TextureHandle>{
 let (width,height,pixels)=assets::decode_image(path).ok().filter(|(_,_,pixels)|pixels.chunks_exact(4).any(|pixel|pixel[3]>8))?;
 Some(ctx.load_texture(path.to_string_lossy(),egui::ColorImage::from_rgba_unmultiplied([width as usize,height as usize],&pixels),egui::TextureOptions::LINEAR))
}

pub struct Chart {sheet:Option<TextureHandle>,pictures:HashMap<String,TextureHandle>,middle:[f32;2],scale:f32,
 /// What a script put in place of the picture of the map.
 pub other:Option<String>}
impl Chart {
 pub fn new(ctx:&egui::Context,root:&Path,map:&Path,bounds:[[f32;2];2])->Chart{
  let mut pictures=HashMap::new();
  for name in ["amb_p","amb_v","fir_p","fir_v","pol_p","pol_v","tec_p","tec_v","fleeing","injured","fire","teammate_person","teammate_vehicle","point","tfmbpoint","frgrbpoint"] {
   for ending in ["tga","dds"] {
    let file=assets::resolve_game_ref(root,&format!("UI/Game/radar/e3gui_radar_map_{name}_nos3tc.{ending}"));
    if let Some(picture)=file.and_then(|path|load(ctx,&path)){pictures.insert(name.to_string(),picture);break;}
   }
  }
  let view="e3gui_view_nos3tc";
  if let Some(picture)=assets::resolve_game_ref(root,&format!("UI/Game/radar/{view}.tga")).and_then(|path|load(ctx,&path)){pictures.insert(view.into(),picture);}
  let sheet=load(ctx,&map.with_extension("dds"));
  Chart{sheet,pictures,other:None,..Chart::fitted(bounds)}
 }
 fn fitted([low,high]:[[f32;2];2])->Chart{
  let scale=(SHEET.x/(high[0]-low[0]).max(1.0)).min(SHEET.y/(high[1]-low[1]).max(1.0));
  Chart{sheet:None,pictures:HashMap::new(),middle:[(low[0]+high[0])/2.0,(low[1]+high[1])/2.0],scale,other:None}
 }
 /// Shows another picture of the same part of the map.
 pub fn swap(&mut self,ctx:&egui::Context,root:&Path,file:&str){
  if let Some(sheet)=assets::resolve_game_ref(root,&format!("{file}.dds")).and_then(|path|load(ctx,&path)){self.sheet=Some(sheet);}
  self.other=Some(file.into());
 }
 /// Where a place of the map is on the picture, and back.
 fn to(&self,at:[f32;2])->Vec2{SHEET/2.0+vec2(at[0]-self.middle[0],self.middle[1]-at[1])*self.scale}
 fn from(&self,at:Vec2)->[f32;2]{let off=(at-SHEET/2.0)/self.scale;[self.middle[0]+off.x,self.middle[1]-off.y]}
}

/// The part of the game's window for the map that is on the screen, and how far up it goes when it is folded away.
pub const WINDOW:Vec2=vec2(246.0,202.0);
const FOLD:f32=187.0;
/// The buttons that hide what is on the map, by the ends of their names.
const HIDES:[(&str,&str);4]=[("vehicles","Fahrzeuge"),("men","Personal"),("injuries","Verletzte"),("fires","Brände")];

/// What the player set on the overview map: the views he keeps, what he does not want to see, and whether it is folded away.
#[derive(Default)]
pub struct Marks {looks:[Option<Look>;3],hides:[bool;4],pub folded:bool,
 /// Where the map was drawn last, and how large.
 field:std::cell::Cell<Option<(Rect,f32)>>}
impl Marks {
 /// The place of the map that a place on the screen shows, for orders given on it.
 pub fn under(&self,chart:&Chart,at:Pos2)->Option<[f32;2]>{
  self.field.get().filter(|(field,_)|!self.folded&&field.contains(at)).map(|(field,scale)|chart.from((at-field.min)/scale))
 }
 /// Draws the map in the upper right corner and says where the player wants to look now.
 pub fn draw(&mut self,ctx:&egui::Context,skin:&Skin,scale:f32,chart:&Chart,signs:&[(&'static str,[f32;2])],incidents:impl Iterator<Item=[f32;2]>,look:Look)->Option<Look>{
  let mut wanted=None;
  let corner=ctx.screen_rect().right_top()-vec2(WINDOW.x,if self.folded{FOLD}else{0.0})*scale;
  let show=|path:&str|{
   let name=path.rsplit('/').next().unwrap_or(path);
   if let Some(kept)=name.strip_prefix("radar_position").and_then(|n|n.parse::<usize>().ok()).and_then(|n|self.looks.get(n.wrapping_sub(1)).map(|kept|(n,kept.is_some()))) {
    let set=if kept.1{["on","ov","cl"].map(|state|skin.picture(ctx,&format!("mod:UI/Game/radar/cam{}_set_{state}.dds",kept.0)))}else{Default::default()};
    return Show{pictures:set,tip:Some(if kept.1{"Linksklick springt zu diesem Blick, Rechtsklick vergisst ihn."}else{"Merkt sich den jetzigen Blick."}.into()),..Show::default()};
   }
   if let Some(i)=HIDES.iter().position(|(what,_)|name.strip_prefix("radar_")==Some(what)){return Show{on:!self.hides[i],tip:Some(format!("{} {}",HIDES[i].1,if self.hides[i]{"zeigen"}else{"ausblenden"})),..Show::default()};}
   Show::hidden(match name{"btnOpen"=>!self.folded,"btnClose"=>self.folded,"radar_map_button"|"radar_clip"|"radar_map"=>true,_=>false})
  };
  let clicks=skin.draw(ctx,"radar","radarbox",corner,WINDOW,scale,&show,|ui,window|{
   let Some(field)=window.place("radar_map").map(|place|Rect::from_min_size(corner+place.min.to_vec2()*scale,SHEET*scale)) else{return};
   wanted=self.map(ui,field,scale,chart,signs,incidents,look);
  });
  for Click{path,right} in clicks {
   let name=path.rsplit('/').next().unwrap_or(&path);
   if let Some(kept)=name.strip_prefix("radar_position").and_then(|n|n.parse::<usize>().ok()).and_then(|n|self.looks.get_mut(n.wrapping_sub(1))) {
    if right{*kept=None;}else if kept.is_some(){wanted=*kept;}else{*kept=Some(look);}
   }else if let Some(i)=HIDES.iter().position(|(what,_)|name.strip_prefix("radar_")==Some(what)){self.hides[i]=!self.hides[i];}
   else if name=="btnOpen"||name=="btnClose"{self.folded=!self.folded;}
  }
  wanted
 }
 fn map(&self,ui:&mut egui::Ui,field:Rect,scale:f32,chart:&Chart,signs:&[(&'static str,[f32;2])],incidents:impl Iterator<Item=[f32;2]>,look:Look)->Option<Look>{
  let whole=Rect::from_min_max(Pos2::ZERO,pos2(1.0,1.0));
  self.field.set(Some((field,scale)));
  let response=ui.interact(field,ui.id().with("map"),egui::Sense::click_and_drag());
  let painter=ui.painter().with_clip_rect(field);
  painter.rect_filled(field,0.0,egui::Color32::from_rgb(20,40,55));
  if let Some(sheet)=&chart.sheet {
   let size=sheet.size_vec2();
   painter.image(sheet.id(),field,Rect::from_min_size(Pos2::ZERO,(SHEET/size).min(vec2(1.0,1.0))),egui::Color32::WHITE);
  }
  let place=|at:[f32;2]|field.min+chart.to(at)*scale;
  let put=|name:&str,at:[f32;2],tint|if let Some(picture)=chart.pictures.get(name){painter.image(picture.id(),Rect::from_center_size(place(at),picture.size_vec2()*scale),whole,tint);};
  for at in incidents{put("point",at,egui::Color32::from_rgb(255,176,0));}
  for &(name,at) in signs {
   let group=if name.ends_with("_v")||name=="teammate_vehicle"{0}else if name.ends_with("_p")||name=="teammate_person"{1}else if name=="injured"{2}else if name=="fire"{3}else{4};
   if !self.hides.get(group).is_some_and(|&hidden|hidden){put(name,at,egui::Color32::WHITE);}
  }
  if let Some(view)=chart.pictures.get("e3gui_view_nos3tc") {
   let mut wedge=egui::Mesh::with_texture(view.id());
   wedge.add_rect_with_uv(Rect::from_center_size(place(look.at),view.size_vec2()*scale),whole,egui::Color32::WHITE);
   // The picture opens to the right. The camera looks against its yaw, and down is ahead on the screen.
   wedge.rotate(egui::emath::Rot2::from_angle(look.yaw.sin().atan2(-look.yaw.cos())),place(look.at));
   painter.add(wedge);
  }
  let at=response.interact_pointer_pos().filter(|_|response.is_pointer_button_down_on()&&ui.input(|input|input.pointer.primary_down())||response.clicked())?;
  Some(Look{at:chart.from((field.clamp(at)-field.min)/scale),..look})
 }
}

#[cfg(test)]
mod tests {
 use super::*;
 #[test] fn a_place_of_the_map_is_found_on_the_picture_and_back(){
  // The outline of the city of the free play, which is higher than wide, and that of the third mission, which is not.
  let city=Chart::fitted([[-15520.0,-15598.0],[15181.0,15550.0]]);
  let corner=city.to([-15520.0,15550.0]);
  assert!((corner.x-31.0).abs()<0.5&&corner.y.abs()<0.01,"{corner:?}");
  let third=Chart::fitted([[-11454.0,-7344.0],[9347.0,7309.0]]);
  let corner=third.to([9347.0,-7344.0]);
  assert!((corner.x-210.0).abs()<0.01&&(corner.y-149.0).abs()<0.2,"{corner:?}");
  let back=third.from(third.to([1234.0,-567.0]));
  assert!((back[0]-1234.0).abs()<0.1&&(back[1]+567.0).abs()<0.1,"{back:?}");
 }
 #[test] fn a_click_on_the_map_looks_there_and_a_kept_view_comes_back(){
  let (chart,mut marks,ctx)=(Chart::fitted([[-1050.0,-750.0],[1050.0,750.0]]),Marks::default(),egui::Context::default());
  let look=Look{at:[5.0,6.0],distance:900.0,yaw:1.0,pitch:0.5};
  let skin=Skin::of(&[("radar",r#"<dialog><box id="radarbox"><button id="radar_position1" x="15" y="160" width="20" height="20"/><button id="radar_map" x="18" y="4" width="210" height="150"/></box></dialog>"#)]);
  crate::skin::dress(&ctx);
  let mut frame=|events:Vec<egui::Event>,look:Look|{
   let mut wanted=None;
   let input=egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,vec2(800.0,600.0))),events,..Default::default()};
   let _=ctx.run(input,|ctx|wanted=marks.draw(ctx,&skin,1.0,&chart,&[("fir_v",[0.0,0.0])],std::iter::empty(),look));
   wanted
  };
  frame(Vec::new(),look);
  let corner=pos2(800.0-WINDOW.x,0.0);
  let mut click=|pos:Pos2,look:Look|{
   let button=|pressed|egui::Event::PointerButton{pos,button:egui::PointerButton::Primary,pressed,modifiers:Default::default()};
   frame(vec![egui::Event::PointerMoved(pos)],look);
   let down=frame(vec![button(true)],look);
   frame(vec![button(false)],look).or(down)
  };
  // The middle of the right half.
  let there=click(corner+vec2(18.0+157.5,4.0+75.0),look).unwrap();
  assert!((there.at[0]-525.0).abs()<1.0&&there.at[1].abs()<1.0&&there.distance==900.0,"{there:?}");
  // The first of the buttons below keeps the view, and the next click on it brings it back.
  let first=corner+vec2(20.0,165.0);
  assert_eq!(click(first,look),None);
  assert_eq!(click(first,there),Some(look));
 }
}
