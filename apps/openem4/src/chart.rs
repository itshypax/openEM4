//! The overview map: the picture that lies beside each map, what is where on it, and which part of it the player sees.
use std::{collections::HashMap,path::Path};
use egui::{pos2,vec2,Pos2,Rect,TextureHandle,Vec2};
use em4_render::camera::OrbitCamera;
use crate::assets;

/// The part of the picture that is the map. The outline of the map fills one of its sides and lies in the middle of the other.
const SHEET:Vec2=vec2(210.0,150.0);
/// How much larger than in the game it is shown. It ends where the messages begin in a window 1600 wide.
const LARGER:f32=1.35;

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
  for name in ["amb_p","amb_v","fir_p","fir_v","pol_p","pol_v","tec_p","tec_v","fleeing","injured","point","tfmbpoint","frgrbpoint"] {
   for ending in ["tga","dds"] {
    let file=assets::resolve_game_ref(root,&format!("UI/Game/radar/e3gui_radar_map_{name}_nos3tc.{ending}"));
    if let Some(picture)=file.and_then(|path|load(ctx,&path)){pictures.insert(name.to_string(),picture);break;}
   }
  }
  for name in ["e3gui_view_nos3tc.tga","vehicles_on.dds","vehicles_cl.dds","person_on.dds","person_cl.dds","injuries_on.dds","injuries_cl.dds","cam1_on.dds","cam2_on.dds","cam3_on.dds","cam1_set_on.dds","cam2_set_on.dds","cam3_set_on.dds"] {
   if let Some(picture)=assets::resolve_game_ref(root,&format!("UI/Game/radar/{name}")).and_then(|path|load(ctx,&path)){pictures.insert(name.split('.').next().unwrap_or(name).to_string(),picture);}
  }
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

/// What the player set on the overview map: the views he keeps, and what he does not want to see.
#[derive(Default)]
pub struct Marks {looks:[Option<Look>;3],hides:[bool;3]}
impl Marks {
 /// Draws the map and says where the player wants to look now.
 pub fn draw(&mut self,ui:&mut egui::Ui,chart:&Chart,signs:&[(&'static str,[f32;2])],incidents:impl Iterator<Item=[f32;2]>,look:Look)->Option<Look>{
  let mut wanted=None;
  let whole=Rect::from_min_max(Pos2::ZERO,pos2(1.0,1.0));
  let (response,painter)=ui.allocate_painter(SHEET*LARGER,egui::Sense::click_and_drag());
  let field=response.rect;
  painter.rect_filled(field,0.0,egui::Color32::from_rgb(20,40,55));
  if let Some(sheet)=&chart.sheet {
   let size=sheet.size_vec2();
   painter.image(sheet.id(),field,Rect::from_min_size(Pos2::ZERO,(SHEET/size).min(vec2(1.0,1.0))),egui::Color32::WHITE);
  }
  let place=|at:[f32;2]|field.min+chart.to(at)*LARGER;
  let put=|name:&str,at:[f32;2],tint|if let Some(picture)=chart.pictures.get(name){painter.image(picture.id(),Rect::from_center_size(place(at),picture.size_vec2()*LARGER),whole,tint);};
  for at in incidents{put("point",at,egui::Color32::from_rgb(255,176,0));}
  for &(name,at) in signs {
   let group=if name.ends_with("_v"){0}else if name.ends_with("_p"){1}else if name=="injured"{2}else{3};
   if !self.hides.get(group).is_some_and(|&hidden|hidden){put(name,at,egui::Color32::WHITE);}
  }
  if let Some(view)=chart.pictures.get("e3gui_view_nos3tc") {
   let mut wedge=egui::Mesh::with_texture(view.id());
   wedge.add_rect_with_uv(Rect::from_center_size(place(look.at),view.size_vec2()*LARGER),whole,egui::Color32::WHITE);
   // The picture opens to the right. The camera looks against its yaw, and down is ahead on the screen.
   wedge.rotate(egui::emath::Rot2::from_angle(look.yaw.sin().atan2(-look.yaw.cos())),place(look.at));
   painter.add(wedge);
  }
  if let Some(at)=response.interact_pointer_pos().filter(|_|response.is_pointer_button_down_on()||response.clicked()) {
   wanted=Some(Look{at:chart.from((field.clamp(at)-field.min)/LARGER),..look});
  }
  ui.horizontal(|ui|{
   let button=|ui:&mut egui::Ui,name:String,instead:&str|match chart.pictures.get(&name) {
    Some(picture)=>ui.add(egui::ImageButton::new((picture.id(),picture.size_vec2())).frame(false)),
    None=>ui.small_button(instead),
   };
   for (i,kept) in self.looks.iter_mut().enumerate() {
    let click=button(ui,format!("cam{}_{}on",i+1,if kept.is_some(){"set_"}else{""}),&format!("{}",i+1));
    let click=click.on_hover_text(if kept.is_some(){"Linksklick springt zu diesem Blick, Rechtsklick vergisst ihn."}else{"Merkt sich den jetzigen Blick."});
    if click.secondary_clicked(){*kept=None;}
    if click.clicked(){if kept.is_some(){wanted=*kept;}else{*kept=Some(look);}}
   }
   ui.add_space(12.0);
   for (i,(name,what)) in [("vehicles","Fahrzeuge"),("person","Personal"),("injuries","Verletzte")].into_iter().enumerate() {
    let hidden=&mut self.hides[i];
    if button(ui,format!("{name}_{}",if *hidden{"on"}else{"cl"}),what).on_hover_text(format!("{what} {}",if *hidden{"zeigen"}else{"ausblenden"})).clicked(){*hidden=!*hidden;}
   }
  });
  wanted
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
  let mut frame=|events:Vec<egui::Event>,look:Look|{
   let (mut wanted,mut field)=(None,Rect::NOTHING);
   let input=egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,vec2(800.0,600.0))),events,..Default::default()};
   let _=ctx.run(input,|ctx|{egui::CentralPanel::default().show(ctx,|ui|{field=ui.available_rect_before_wrap();wanted=marks.draw(ui,&chart,&[("fir_v",[0.0,0.0])],std::iter::empty(),look);});});
   (wanted,field.min)
  };
  let corner=frame(Vec::new(),look).1;
  let mut click=|pos:Pos2,look:Look|{
   let button=|pressed|egui::Event::PointerButton{pos,button:egui::PointerButton::Primary,pressed,modifiers:Default::default()};
   frame(vec![egui::Event::PointerMoved(pos)],look);
   let down=frame(vec![button(true)],look).0;
   frame(vec![button(false)],look).0.or(down)
  };
  // The middle of the right half.
  let there=click(corner+vec2(157.5,75.0)*LARGER,look).unwrap();
  assert!((there.at[0]-525.0).abs()<1.0&&there.at[1].abs()<1.0&&there.distance==900.0,"{there:?}");
  // The first of the buttons below keeps the view, and the next click on it brings it back.
  let first=corner+vec2(8.0,150.0*LARGER+12.0);
  assert_eq!(click(first,look),None);
  assert_eq!(click(first,there),Some(look));
 }
}
