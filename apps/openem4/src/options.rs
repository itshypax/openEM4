//! The page with the settings: that of the game with its four tabs, filled with what openEM4 has for them.
use crate::{menu::Device,settings::Settings,skin::{Click,Item,Show,Skin}};
use egui::{pos2,vec2,Color32,Rect};

const TABS:[(&str,&str);4]=[("btnSelectGameOptions","boxGameOptions"),("btnSelectGfxOptions","boxGfxOptions"),("btnSelectSoundOptions","boxSoundOptions"),("btnSelectMultiplayerOptions","boxMultiplayerOptions")];
/// What the game asks for and openEM4 does not need gives its row to something of ours.
const TITLES:[(&str,&str);4]=[("textVoiceOnOffTitle","Größe der Fenster"),("textScreenResolutionTitle","Bildschirm"),("textColorDepthTitle","Grafik"),("textVolumeEffects","Lautstärke Effekte")];

/// The open page. Changes count at once, so that the player sees them, and go again if he leaves with the cross.
pub struct Options{tab:usize,before:Settings,
 /// The name others read in a game together, and what it was.
 pub name:String,called:String}
impl Options {
 pub fn new(settings:Settings,name:String)->Self{Options{tab:0,before:settings,called:name.clone(),name}}
 /// The settings and the name from when it was opened.
 pub fn before(self)->(Settings,String){(self.before,self.called)}
 /// Gives whether the player is done here.
 pub fn draw(&mut self,ctx:&egui::Context,skin:&Skin,device:&Device,settings:&mut Settings)->bool{
  let (now,tab,scale,corner)=(*settings,self.tab,device.scale,device.corner);
  let show=|path:&str|{
   let Some((_,item))=path.split_once('/') else {
    return Show{on:path==TABS[tab].0,..Show::hidden(path.starts_with("box")&&path!=TABS[tab].1)};
   };
   if let Some(title)=TITLES.iter().find(|title|title.0==item){return Show::text(title.1);}
   if item.starts_with("slider")||item.starts_with("edit"){return Show::hidden(true);}
   let Some((value,tip))=now.row(row(item)) else{return Show::default()};
   let off=value.is_none();
   if item.starts_with("btn"){Show{off,tip:Some(tip.into()),..Show::default()}}else{Show{tint:off.then_some(Color32::from_gray(150)),..Show::text(value.unwrap_or("Neue Grafik".into()))}}
  };
  let name=&mut self.name;
  let clicks=skin.draw(ctx,"options","",corner,vec2(1024.0,768.0),scale,&show,|ui,page|{
   let Some(shown)=page.find(TABS[tab].1) else{return};
   for item in &shown.inside {
    let field=Rect::from_min_size(corner+(shown.at+item.at)*scale,item.size*scale);
    if let Some(share)=settings.share(&item.id){if let Some(share)=slider(ui,skin,item,field,scale,share){settings.set_share(&item.id,share);}}
    else if item.id.starts_with("edit") {
     ui.put(field,egui::TextEdit::singleline(name).frame(false).char_limit(20).font(egui::FontId::proportional(11.0*scale)).text_color(Color32::WHITE).hint_text("Dein Name im Mehrspieler"));
    }
   }
  });
  for Click{path,..} in clicks {
   if let Some(tab)=TABS.iter().position(|tab|tab.0==path){self.tab=tab;}
   match path.as_str() {
    "btnOk"=>return true,
    "btnCancel"=>{(*settings,self.name)=(self.before,self.called.clone());return true;},
    _=>{},
   }
   if let Some((_,item))=path.split_once('/'){settings.turn(row(item),item.ends_with("Right"));}
  }
  false
 }
}
/// What the value and the two buttons of a row have in common in their names.
fn row(item:&str)->&str{
 let name=item.strip_prefix("text").or(item.strip_prefix("btn")).unwrap_or(item);
 name.strip_suffix("Left").or(name.strip_suffix("Right")).unwrap_or(name)
}
/// A knob on a line that is painted on the page already. Gives where the player has moved it.
fn slider(ui:&mut egui::Ui,skin:&Skin,item:&Item,field:Rect,scale:f32,share:f32)->Option<f32>{
 let knob=skin.face_of(ui.ctx(),item);
 let wide=knob.as_ref().map_or(8.0,|knob|knob.used.width())*scale;
 let (from,to)=(field.left()+wide/2.0,field.right()-wide/2.0);
 let drag=ui.interact(field.expand2(vec2(0.0,4.0*scale)),ui.id().with(&item.id),egui::Sense::click_and_drag());
 let moved=drag.interact_pointer_pos().map(|at|(((at.x-from)/(to-from)).clamp(0.0,1.0)*100.0).round()/100.0);
 let share=moved.unwrap_or(share);
 let place=Rect::from_center_size(pos2(from+(to-from)*share,field.center().y),knob.as_ref().map_or(vec2(8.0,16.0),|knob|knob.used.size())*scale);
 match knob {Some(knob)=>knob.fill(ui.painter(),place,Color32::WHITE),None=>{ui.painter().rect_filled(place,2.0,Color32::WHITE);}}
 let drag=drag.on_hover_text(format!("{:.0} %",share*100.0));
 moved.filter(|_|drag.dragged()||drag.clicked())
}

#[cfg(test)]
mod tests {
 use super::*;
 #[test] fn the_buttons_of_a_row_belong_to_its_value(){
  assert_eq!(["textCampaign","btnCampaignLeft","btnCampaignRight","sliderBrightness"].map(row),["Campaign","Campaign","Campaign","sliderBrightness"]);
  assert_eq!(row("textCampaignTitle"),"CampaignTitle");
 }
}
