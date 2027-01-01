//! The control display of the game, which hangs down from the upper edge: what the mission wants, the map of the region and
//! hints. Its lower part with the line that messages run through comes out by itself while there are any.
use std::collections::VecDeque;
use egui::{pos2,vec2,Align2,Color32,FontId,Pos2,Rect,Sense,Vec2};
use crate::{game::SERVICES,hud::{Action,View},skin::{bold,Click,Show,Skin},team};

const SIZE:Vec2=vec2(610.0,512.0);
/// How much of it is above the screen while only its lower edge shows, and while the messages do.
const EDGE:f32=499.0;
const LINE:f32=451.0;
/// What the map and the list of vehicles leave free beside it on a screen of 4:3.
const BESIDE:f32=250.0;
/// How fast messages run, in units of the file per second, and how far they are apart.
const SPEED:f32=95.0;
const GAP:f32=60.0;
/// The colours the file has for what is going on and for what is done.
const RUNNING:Color32=Color32::from_rgb(255,255,0);
const POINTED:Color32=Color32::from_rgb(255,176,0);
const SOLVED:Color32=Color32::from_rgb(80,255,80);

#[derive(Clone,Copy,Debug,PartialEq)]
enum Tab{Briefing,Goals,Tasks,Map,Tips}
struct Row{done:Option<bool>,text:String,state:String,colour:Color32,tip:String,incident:Option<usize>}
#[derive(Default)]
pub struct Control{open:bool,tab:Option<Tab>,
 /// Whether the game had not begun yet when it was last drawn.
 waits:bool,
 /// The messages on their way through the line, each with where it begins once it was drawn.
 line:VecDeque<(String,Option<f32>)>}

/// What the first tab says about the mission and its incidents.
fn rows(view:&View,skin:&Skin)->Vec<Row>{
 let plain=|text:String,colour|Row{done:None,text,state:String::new(),colour,tip:String::new(),incident:None};
 let mut rows:Vec<Row>=view.objectives.iter().map(|&(text,done)|Row{done:Some(done),colour:if done{SOLVED}else{Color32::WHITE},..plain(text.into(),Color32::WHITE)}).collect();
 rows.extend(view.incidents.iter().enumerate().map(|(i,incident)|{
  let list=|services:u8|SERVICES.iter().filter(|service|services&service.0!=0).map(|service|service.1).collect::<Vec<_>>().join(", ");
  let missing=if incident.missing==0{String::new()}else{format!("\nNoch nicht da: {}",list(incident.missing))};
  Row{done:Some(false),state:format!("{:.0} %",incident.progress*100.0),tip:format!("Braucht: {}{missing}\nEin Klick zeigt die Stelle.",list(incident.needs)),incident:Some(i),..plain(incident.kind.to_string(),RUNNING)}
 }));
 if let Some((name,count))=view.tally{rows.push(plain(format!("{}: {count}",if name.eq_ignore_ascii_case("Not in car"){"Verletzte außerhalb der Fahrzeuge"}else{name}),Color32::WHITE));}
 if view.objectives.is_empty() {
  if view.incidents.is_empty(){rows.push(plain("Zurzeit gibt es keine Ereignisse.".into(),Color32::WHITE));}
  if view.finished>0{rows.push(Row{done:Some(true),..plain(format!("Gelöst: {}",view.finished),SOLVED)});}
 }
 rows.extend(view.room.into_iter().flat_map(|room|team::standing(skin,room)).map(|text|plain(text,Color32::WHITE)));
 rows
}
/// Something in a field of the display that is higher than that, with the bar of the game beside it.
fn scroll(ui:&mut egui::Ui,skin:&Skin,field:Rect,scale:f32,name:&str,add:impl FnOnce(&mut egui::Ui)){
 let id=egui::Id::new(("control",name));
 let mut shown=ui.child_ui(field.with_max_x(field.right()-18.0*scale),egui::Layout::top_down(egui::Align::Min),None);
 let mut out=egui::ScrollArea::vertical().id_source(id).auto_shrink([false;2]).max_height(field.height()).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(&mut shown,add);
 let over=out.content_size.y-out.inner_rect.height();
 if over<=1.0{return;}
 let bar=Rect::from_min_size(field.right_top()+vec2(-14.0,12.0)*scale,vec2(10.0,366.0)*scale);
 let way=bar.shrink2(vec2(0.0,12.0*scale));
 let knob=22.0*scale;
 let held=ui.interact(bar,id.with("bar"),Sense::click_and_drag());
 if let Some(at)=held.interact_pointer_pos() {
  out.state.offset.y=((at.y-way.top()-knob/2.0)/(way.height()-knob)).clamp(0.0,1.0)*over;
  out.state.store(ui.ctx(),out.id);
 }
 let top=way.top()+(way.height()-knob)*(out.state.offset.y/over).clamp(0.0,1.0);
 for (file,at) in [("BaseWindow/scrollbar",bar.min),("VehicleBrowser/scrollhandle",pos2(bar.left()+scale,top))] {
  if let Some(picture)=skin.picture(ui.ctx(),&format!("mod:UI/Game/{file}.dds")){picture.lay(ui.painter(),Rect::from_min_size(at,Vec2::splat(4096.0)),scale,Color32::WHITE);}
 }
}
impl Control {
 /// Has a message run through the line.
 pub fn say(&mut self,text:&str){self.line.push_back((text.split_whitespace().collect::<Vec<_>>().join(" "),None));}
 /// Forgets the messages, for a scene that shows them itself.
 pub fn hush(&mut self){self.line.clear();}
 pub fn open(&self)->bool{self.open}
 /// Shows what is to be done, or closes the display if that is what it shows.
 pub fn toggle(&mut self){(self.open,self.tab)=(!self.open||self.tab!=Some(Tab::Tasks),Some(Tab::Tasks));}
 /// Moves the messages on, `widths` wide each, through a line of this width.
 fn run(&mut self,by:f32,line:f32,widths:&[f32]){
  // What waits behind many others would come too late.
  let waiting:f32=self.line.iter().zip(widths).filter(|(message,_)|message.1.is_none_or(|at|at>line)).map(|(_,wide)|wide+GAP).sum();
  let by=by*(1.0+waiting/line);
  let mut free=line;
  for ((_,at),wide) in self.line.iter_mut().zip(widths) {
   let from=at.map_or(free,|at|at-by);
   *at=Some(from);
   free=line.max(from+wide+GAP);
  }
  if self.line.front().zip(widths.first()).is_some_and(|(first,wide)|first.1.is_some_and(|at|at+wide<0.0)){self.line.pop_front();}
 }
 pub fn draw(&mut self,ctx:&egui::Context,skin:&Skin,view:&View,scale:f32,actions:&mut Vec<Action>){
  // The player reads what he is to do before it begins.
  if view.fresh!=self.waits{(self.waits,self.open,self.tab)=(view.fresh,view.fresh,Some(if view.fresh{Tab::Briefing}else{Tab::Tasks}));}
  let mut tabs=Vec::new();
  if view.briefing.is_some(){tabs.push((Tab::Briefing,"Einsatzbefehl"));}
  if view.goals.is_some(){tabs.push((Tab::Goals,"Ziele"));}
  tabs.push((Tab::Tasks,if view.briefing.is_some()||!view.objectives.is_empty(){"Aufgaben"}else{"Ereignisse"}));
  if view.site.is_some()||view.goals.is_some(){tabs.push((Tab::Map,"Landkarte"));}
  if !view.tips.is_empty(){tabs.push((Tab::Tips,"Tipps"));}
  let tab=self.tab.filter(|tab|tabs.iter().any(|known|known.0==*tab)).unwrap_or(if view.goals.is_some(){Tab::Goals}else{Tab::Tasks});
  let above=if self.open{0.0}else if self.line.is_empty(){EDGE}else{LINE};
  let above=ctx.animate_value_with_time(egui::Id::new("control display"),above,0.25);
  let screen=ctx.screen_rect();
  // shortcut: the file is for a screen of 4:3; that the display stays in the middle of a wider one is a guess.
  let left=(screen.center().x-SIZE.x/2.0*scale).min(screen.right()-(BESIDE+SIZE.x)*scale);
  let corner=pos2(left,screen.top()-above*scale);
  let open=self.open;
  let show=|path:&str|{
   let name=path.rsplit('/').next().unwrap_or(path);
   if let Some(number)=name.strip_prefix("btn").and_then(|number|number.parse::<usize>().ok()) {
    return tabs.get(number.wrapping_sub(1)).map_or(Show::hidden(true),|known|Show{on:known.0==tab,text:Some(known.1.into()),..Show::default()});
   }
   if let Some((part,(text,done,price)))=name.strip_prefix("q_").filter(|_|tab==Tab::Goals).and_then(|name|{
    let (part,number)=name.split_at(name.find(|c:char|c.is_ascii_digit())?);
    Some((part,view.goals?.get(number.parse::<usize>().ok()?)?))
   }) {
    return match part {
     "button"=>Show::on(*done),
     "text"=>Show::text(text),
     _=>{
      let poor=view.funds.is_none_or(|funds|funds.budget<*price);
      Show{hidden:*done||*price==0,off:poor,tip:poor.then(||skin.word("ID_CAMP_QUESTBUY_TIPP","Dafür reicht das Budget nicht.").to_string()),..Show::default()}
     },
    };
   }
   match name {
    "boxQuests"=>Show::hidden(tab!=Tab::Goals),
    "btnOpen"=>Show{hidden:open,glows:view.blinks("tasks"),..Show::default()},
    "btnClose"=>Show{hidden:!open,glows:view.fresh,..Show::default()},
    "map_Box"=>Show::hidden(tab!=Tab::Map),
    "background"|"boxMessageTicker"|"mapBackground"|"map_basis"|"map_basistext"=>Show::default(),
    _=>Show::hidden(true),
   }
  };
  let by=ctx.input(|input|input.stable_dt).min(0.1)*SPEED;
  let clicks=skin.draw(ctx,"control","",corner,SIZE,scale,&show,|ui,window|{
   let place=|path:&str|window.place(path).map(|place|Rect::from_min_size(corner+place.min.to_vec2()*scale,place.size()*scale));
   let font=FontId::proportional(11.5*scale);
   if let Some(field)=place("boxMessageTicker") {
    let words:Vec<_>=self.line.iter().map(|(text,_)|ui.painter().layout_no_wrap(text.clone(),bold(11.0*scale),Color32::WHITE)).collect();
    let widths:Vec<f32>=words.iter().map(|words|words.size().x/scale).collect();
    let painter=ui.painter().with_clip_rect(field);
    for ((_,at),words) in self.line.iter().zip(words){if let Some(at)=at{painter.galley(pos2(field.left()+at*scale,field.center().y-words.size().y/2.0),words,Color32::WHITE);}}
    if self.line.is_empty()&&view.fresh{painter.text(field.center(),Align2::CENTER_CENTER,"Mit dem Griff darunter schließen, dann beginnt der Einsatz.",bold(11.0*scale),Color32::WHITE);}
    self.run(by,field.width()/scale,&widths);
   }
   if above>=LINE{return;}
   let Some(field)=place("boxObjectives") else{return};
   match tab {
    Tab::Briefing=>if let Some((title,text))=view.briefing {
     scroll(ui,skin,field,scale,"briefing",|ui|{
      ui.style_mut().override_font_id=Some(font.clone());
      let shown=if text.trim().is_empty(){title}else{text};
      ui.label(egui::RichText::new(shown).font(bold(11.0*scale)).color(Color32::WHITE));
     });
    },
    // The file has all of it.
    Tab::Goals=>{},
    Tab::Tips=>scroll(ui,skin,field,scale,"tips",|ui|{ui.label(egui::RichText::new(view.tips).font(bold(11.0*scale)).color(Color32::WHITE));}),
    Tab::Map=>if let Some((site,area))=view.site.zip(place("map_Box")) {
     let at=area.min+Vec2::from(site)*scale;
     // The mission that waits blinks until it is clicked.
     let waits=view.goals.is_some();
     let lit=waits&&ui.input(|input|input.time).fract()<0.5;
     if let Some(point)=skin.picture(ui.ctx(),&format!("mod:UI/Game/Map/Point{}_nos3tc.dds",if lit{"_ov"}else{""})){point.lay(ui.painter(),Rect::from_min_size(at,Vec2::splat(4096.0)),scale,Color32::WHITE);}
     if waits {
      ui.ctx().request_repaint();
      if ui.interact(Rect::from_min_size(at,Vec2::splat(16.0*scale)).expand(4.0*scale),egui::Id::new("mission ahead"),Sense::click()).on_hover_text("Ein Klick startet den Einsatz.").clicked(){actions.push(Action::Next);}
     }
     let title=view.briefing.map_or("",|briefing|briefing.0);
     // A name near the right edge goes to the other side of its point.
     let (align,x)=if site[0]>380.0{(Align2::RIGHT_CENTER,-3.0)}else{(Align2::LEFT_CENTER,19.0)};
     for (off,colour) in [(1.0,Color32::BLACK),(0.0,Color32::WHITE)]{ui.painter().text(at+vec2(x+off,8.0+off)*scale,align,title,bold(11.0*scale),colour);}
    },
    Tab::Tasks=>scroll(ui,skin,field,scale,"tasks",|ui|{
     ui.spacing_mut().item_spacing=Vec2::ZERO;
     for row in rows(view,skin) {
      let (start,end)=(if row.done.is_some(){24.0}else{4.0},if row.state.is_empty(){520.0}else{415.0});
      let words=ui.painter().layout(row.text,font.clone(),Color32::PLACEHOLDER,(end-start)*scale);
      let high=words.size().y.max(17.0*scale)+3.0*scale;
      let (line,mut held)=ui.allocate_exact_size(vec2(ui.available_width(),high),if row.incident.is_some(){Sense::click()}else{Sense::hover()});
      if !row.tip.is_empty(){held=held.on_hover_text(row.tip);}
      let colour=if row.incident.is_some()&&held.hovered(){POINTED}else{row.colour};
      if let Some(done)=row.done{skin.light(ui.painter(),Rect::from_min_size(line.min-vec2(0.0,2.0)*scale,Vec2::splat(22.0*scale)),done);}
      let top=line.top()+2.0*scale;
      ui.painter().galley(pos2(line.left()+start*scale,top),words,colour);
      ui.painter().text(Pos2::new(line.left()+420.0*scale,top),Align2::LEFT_TOP,row.state,font.clone(),colour);
      if let Some(incident)=row.incident.filter(|_|held.clicked()){actions.push(Action::ShowIncident(incident));}
     }
    }),
   }
  });
  for Click{path,..} in clicks {
   match path.as_str() {
    "btnOpen"=>self.open=true,
    "btnClose" if view.fresh=>actions.push(Action::Pause),
    "btnClose"=>self.open=false,
    path if path.contains("q_buy")=>if let Some(goal)=path.rsplit("q_buy").next().and_then(|number|number.parse().ok()){actions.push(Action::Reach(goal));},
    path=>if let Some(known)=path.strip_prefix("btn").and_then(|number|tabs.get(number.parse::<usize>().ok()?.checked_sub(1)?)){self.tab=Some(known.0);},
   }
  }
 }
}

#[cfg(test)]
mod tests {
 use super::*;
 use crate::game::Incident;
 #[test] fn messages_run_through_one_after_the_other(){
  let mut control=Control::default();
  control.say("Zwei\nZeilen");
  assert_eq!(control.line[0].0,"Zwei Zeilen");
  control.run(10.0,100.0,&[50.0]);
  control.say("noch eine");
  // The second waits outside until the first has made room.
  control.run(10.0,100.0,&[50.0,30.0]);
  let [first,second]=[0,1].map(|i|control.line[i].1.unwrap());
  assert!(first<100.0&&second>=first+50.0+GAP,"{first} {second}");
  for _ in 0..40{let widths=[50.0,30.0];let gone=2-control.line.len();control.run(10.0,100.0,&widths[gone..]);}
  assert!(control.line.is_empty());
 }
 #[test] fn an_incident_says_what_it_waits_for(){
  let incidents=[Incident{kind:"Brand",progress:0.4,needs:SERVICES[0].0|SERVICES[1].0,missing:SERVICES[1].0,..Incident::default()}];
  let found=rows(&View{incidents:&incidents,finished:2,objectives:vec![],..View::default()},&Skin::default());
  assert_eq!((found.len(),found[0].state.as_str(),found[0].incident,found[1].text.as_str()),(2,"40 %",Some(0),"Gelöst: 2"));
  assert!(found[0].tip.contains(&format!("Noch nicht da: {}\n",SERVICES[1].1)));
  let found=rows(&View{objectives:vec![("Löschen",true)],..View::default()},&Skin::default());
  assert_eq!((found.len(),found[0].done,found[0].colour),(1,Some(true),SOLVED));
 }
}
