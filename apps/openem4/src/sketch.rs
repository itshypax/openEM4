//! What the editor changes besides the objects: the ground, the areas, triggers and paths, the weather and the first view.
use std::{fs,ops::Range,path::Path};
use egui::{Color32,Pos2,Stroke};
use em4_formats::{e4m::{ground_z,Course,Map,Sky,View,CELL},e4m_draw::{Drawing,Line,Shape}};
use em4_render::camera::{transform_point,Mat4};
use crate::{assets,scripts::Stage,weather::Weather};

/// How near in points a click has to be to a point and to a line.
const NEAR:[f32;2]=[9.0,7.0];
/// How far off the ground something may stand and still go along when the ground does.
const STANDS:f64=3.0;
/// How high a new area reaches, as most of the game do.
const REACH:f32=512.0;

/// What takes one change back.
#[derive(Debug,PartialEq)]
pub enum Undo {Line(usize,Line,bool),Ground(Vec<(usize,u16)>,Vec<(u64,[f64;3])>),Weather(Sky,String),View(Option<View>)}
struct Drawn {line:Line,gone:bool,touched:bool}
impl Drawn {
 fn whole(&self)->bool{self.line.points.len()>=if matches!(self.line.shape,Shape::Path{..}){2}else{3}}
}
#[derive(Debug,Clone,Copy,PartialEq)]
enum Brush {Raise,Lower,Smooth,Level}
/// What the camera sees, and how large the window is in points.
#[derive(Clone,Copy,Default)]
pub struct Eye {pub view_proj:Mat4,pub size:[f32;2],pub look:View}
impl Eye {
 /// A stretch between two places as the window shows it, without what is behind the camera.
 fn stretch(&self,a:[f32;3],b:[f32;3])->Option<[Pos2;2]>{
  let (a,b)=(transform_point(self.view_proj,a),transform_point(self.view_proj,b));
  const NEAREST:f32=1.0;
  if a[3]<NEAREST&&b[3]<NEAREST{return None;}
  let cut=|p:[f32;4],q:[f32;4]|if p[3]>=NEAREST{p}else{let t=(NEAREST-p[3])/(q[3]-p[3]);std::array::from_fn(|i|p[i]+(q[i]-p[i])*t)};
  Some([cut(a,b),cut(b,a)].map(|p|Pos2::new((p[0]/p[3]+1.0)/2.0*self.size[0],(1.0-p[1]/p[3])/2.0*self.size[1])))
 }
 fn spot(&self,p:[f32;3])->Option<Pos2>{(transform_point(self.view_proj,p)[3]>=1.0).then(||self.stretch(p,p).map(|s|s[0])).flatten()}
}
/// How far a place is from a stretch.
fn beside(p:Pos2,[a,b]:[Pos2;2])->f32{
 let along=b-a;
 let t=((p-a).dot(along)/along.length_sq().max(1e-6)).clamp(0.0,1.0);
 (a+along*t).distance(p)
}
/// Where the stretches of a line begin and end. Areas close.
fn stretches(line:&Line)->impl Iterator<Item=(usize,usize)>{
 let count=line.points.len();
 let closed=!matches!(line.shape,Shape::Path{course,..} if course!=Course::Circle);
 (0..count).map(move|i|(i,(i+1)%count)).take(if closed&&count>2{count}else{count.saturating_sub(1)})
}
fn colour(line:&Line)->Color32{
 match &line.shape {
  Shape::Path{..}=>Color32::from_rgb(120,220,110),
  Shape::Trigger{..}=>Color32::from_rgb(255,190,60),
  Shape::Area{terrain,..} if terrain.contains("Water")=>Color32::from_rgb(90,160,255),
  Shape::Area{terrain,..} if terrain=="Barricade"||terrain.starts_with("No ")=>Color32::from_rgb(240,90,80),
  Shape::Area{..}=>Color32::from_rgb(220,230,235),
 }
}

pub struct Sketch {
 lines:Vec<Drawn>,
 pub chosen:Option<usize>,
 /// The point of the chosen line that was clicked last, and whether the button still holds it.
 point:Option<usize>,held:bool,
 /// What the next clicks draw.
 drawing:Option<Shape>,
 brush:Brush,radius:f32,force:f32,
 /// The ground as it was when the button went down, as it is, and how high it was there.
 stroke:Option<(Vec<u16>,Vec<f32>,f32)>,
 /// Heights that wait to be set.
 waiting:Vec<(usize,u16)>,
 shaped:bool,
 sky:Sky,light:String,weathered:bool,
 /// Set while the picture for the light has not been loaded again.
 relit:bool,
 view:Option<View>,viewed:bool,
 grounds:Vec<String>,lights:Vec<String>,
 search:String,
 eye:Eye,
 /// Set by every change until the editor asks.
 pub changed:bool,
}

/// The names of all grounds the game knows, from `Specs/terrain.xml`.
fn grounds(root:&Path)->Vec<String>{
 let text=assets::resolve_game_ref(root,"mod:Specs/terrain.xml").and_then(|file|assets::read_text(&file).ok()).unwrap_or_default();
 text.split("<terrain name=\"").skip(1).filter_map(|rest|Some(rest.split_once('"')?.0.to_string())).collect()
}
/// The pictures that say how light it is at each hour, as maps name them.
fn lights(root:&Path)->Vec<String>{
 let mut out:Vec<String>=[Some(root.to_path_buf()),assets::base_data(root)].into_iter().flatten().filter_map(|root|fs::read_dir(root.join("Textures/Timegradients")).ok()).flatten().flatten()
  .map(|entry|entry.file_name().to_string_lossy().into_owned()).filter(|name|name.to_lowercase().ends_with(".tga")).map(|name|format!("Textures/Timegradients/{name}")).collect();
 out.sort_by_key(|name|name.to_lowercase());
 out.dedup_by_key(|name|name.to_lowercase());
 out
}

impl Sketch {
 pub fn new(root:&Path,map:&Map)->Self{
  let lines=map.areas.iter().map(Line::from).chain(map.triggers.iter().map(Line::from)).chain(map.paths.iter().map(Line::from)).map(|line|Drawn{line,gone:false,touched:false}).collect();
  Self{lines,chosen:None,point:None,held:false,drawing:None,brush:Brush::Raise,radius:400.0,force:100.0,stroke:None,waiting:Vec::new(),shaped:false,sky:map.sky,light:map.light.clone(),weathered:false,relit:false,
   view:map.view,viewed:false,grounds:grounds(root),lights:lights(root),search:String::new(),eye:Eye::default(),changed:false}
 }
 /// The places of what is drawn go to where the ground is: each point of a path, and an area as a whole to its lowest one.
 fn settle(line:&mut Line,height:&impl Fn(f32,f32)->f32){
  for point in &mut line.points{point[2]=height(point[0],point[1]);}
  if !matches!(line.shape,Shape::Path{..}) {
   let low=line.points.iter().map(|p|p[2]).fold(f32::MAX,f32::min);
   for point in &mut line.points{point[2]=low;}
  }
 }
 fn state(&self,i:usize)->Undo{Undo::Line(i,self.lines[i].line.clone(),self.lines[i].gone)}
 /// The left button goes down over the lines. Gives what takes it back if something changed.
 pub fn press(&mut self,at:[f32;2],ground:Option<[f32;3]>,height:&impl Fn(f32,f32)->f32)->Option<Undo>{
  let at=Pos2::new(at[0],at[1]);
  if let Some(shape)=&self.drawing {
   let ground=ground?;
   let fresh=self.chosen.is_none();
   if fresh{self.lines.push(Drawn{line:Line{id:None,name:String::new(),points:Vec::new(),shape:shape.clone()},gone:true,touched:true});self.chosen=Some(self.lines.len()-1);}
   let i=self.chosen?;
   let undo=self.state(i);
   let drawn=&mut self.lines[i];
   drawn.gone=false;
   drawn.line.points.push(ground);
   Self::settle(&mut drawn.line,height);
   (self.point,self.held)=(Some(drawn.line.points.len()-1),true);
   return Some(undo);
  }
  if let Some(i)=self.chosen {
   let line=&self.lines[i].line;
   if let Some(point)=(0..line.points.len()).filter_map(|p|Some((self.eye.spot(line.points[p])?.distance(at),p))).filter(|near|near.0<NEAR[0]).min_by(|a,b|a.0.total_cmp(&b.0)) {
    (self.point,self.held)=(Some(point.1),true);
    return Some(self.state(i));
   }
   let ahead=stretches(line).find(|&(a,b)|self.eye.stretch(line.points[a],line.points[b]).is_some_and(|s|beside(at,s)<NEAR[1])).map(|(a,_)|a+1);
   if let Some((ahead,ground))=ahead.zip(ground) {
    let undo=self.state(i);
    let drawn=&mut self.lines[i];
    drawn.line.points.insert(ahead,ground);
    drawn.touched=true;
    Self::settle(&mut drawn.line,height);
    (self.point,self.held)=(Some(ahead),true);
    return Some(undo);
   }
  }
  self.point=None;
  self.chosen=self.lines.iter().enumerate().filter(|(_,drawn)|!drawn.gone).filter_map(|(i,drawn)|{
   let line=&drawn.line;
   Some((stretches(line).filter_map(|(a,b)|self.eye.stretch(line.points[a],line.points[b])).map(|s|beside(at,s)).min_by(f32::total_cmp)?,i))
  }).filter(|near|near.0<NEAR[1]).min_by(|a,b|a.0.total_cmp(&b.0)).map(|near|near.1);
  None
 }
 pub fn drag(&mut self,ground:[f32;3],height:&impl Fn(f32,f32)->f32){
  let (true,Some(i),Some(point))=(self.held,self.chosen,self.point) else{return};
  let drawn=&mut self.lines[i];
  let Some(there)=drawn.line.points.get_mut(point) else{return};
  *there=ground;
  drawn.touched=true;
  Self::settle(&mut drawn.line,height);
 }
 /// Whether the button held a point until now.
 pub fn release(&mut self)->bool{std::mem::take(&mut self.held)}
 /// Whether taking this back would change nothing, as after a click that did not drag.
 pub fn idle(&self,undo:&Undo)->bool{matches!(undo,Undo::Line(i,line,gone) if self.lines[*i].line==*line&&self.lines[*i].gone==*gone)}
 /// Takes away the clicked point, or the line if that is all there is to it.
 pub fn remove(&mut self)->Option<Undo>{
  let i=self.chosen?;
  let undo=self.state(i);
  let drawn=&mut self.lines[i];
  (drawn.touched,self.changed)=(true,true);
  match self.point.take().filter(|&point|point<drawn.line.points.len()) {
   Some(point) if drawn.whole()&&drawn.line.points.len()>if matches!(drawn.line.shape,Shape::Path{..}){2}else{3}=>{drawn.line.points.remove(point);}
   _=>{drawn.gone=true;self.chosen=None;}
  }
  Some(undo)
 }
 /// Ends drawing. What has too few points to be anything goes.
 pub fn stop(&mut self){
  if self.drawing.take().is_none(){self.chosen=None;}
  if let Some(drawn)=self.chosen.map(|i|&mut self.lines[i]).filter(|drawn|!drawn.whole()){drawn.gone=true;self.chosen=None;}
  self.point=None;
 }
 pub fn undo(&mut self,stage:&mut Stage,undo:Undo){
  match undo {
   Undo::Line(i,line,gone)=>{
    self.lines[i]=Drawn{line,gone,touched:true};
    (self.chosen,self.point)=((!gone).then_some(i),None);
   }
   Undo::Ground(heights,moved)=>{self.waiting.extend(heights);for (id,at) in moved{if let Some(rotation)=stage.thing(id).map(|thing|thing.rotation){stage.shift(id,at,rotation);}}}
   Undo::Weather(sky,light)=>{self.relit|=light!=self.light;(self.sky,self.light)=(sky,light);stage.weather=Weather::new(&self.sky);}
   Undo::View(view)=>self.view=view,
  }
 }
 /// The button goes down to work the ground.
 pub fn dig(&mut self,map:&Map,ground:[f32;3]){
  self.stroke=Some((map.heights.clone(),map.heights.iter().map(|&h|f32::from(h)).collect(),ground[2]));
 }
 /// Works the ground under the pointer for a moment, and sets what waits. Gives the rows of the map that changed.
 pub fn shape(&mut self,map:&mut Map,aim:Option<[f32;3]>,dt:f32)->Option<Range<usize>>{
  let mut rows:Option<Range<usize>>=None;
  let mut touched=|row:usize|rows=Some(rows.as_ref().map_or(row..row+1,|rows|rows.start.min(row)..rows.end.max(row+1)));
  for (i,h) in self.waiting.drain(..){map.heights[i]=h;touched(i/map.width);}
  if let Some(((_,now,level),[x,y,_]))=self.stroke.as_mut().zip(aim) {
   let half=map.half_extent();
   let span=|middle:f32,most:usize|((middle-self.radius)/CELL).ceil().max(0.0) as usize..(((middle+self.radius)/CELL).floor().max(-1.0)+1.0).min(most as f32) as usize;
   let level=*level*16.0+32512.0;
   let was=(self.brush==Brush::Smooth).then(||now.clone());
   for iy in span(half[1]-y,map.height){for ix in span(x+half[0],map.width) {
    let far=(ix as f32*CELL-half[0]-x).hypot(half[1]-iy as f32*CELL-y)/self.radius;
    if far>=1.0{continue;}
    let share=(1.0-far*far).powi(2);
    let i=iy*map.width+ix;
    let near=|to:f32,h:f32|h+(to-h)*(share*dt*self.force/15.0).min(1.0);
    now[i]=match self.brush {
     Brush::Raise=>now[i]+share*self.force*dt*16.0,
     Brush::Lower=>now[i]-share*self.force*dt*16.0,
     Brush::Level=>near(level,now[i]),
     Brush::Smooth=>{
      let was=was.as_ref()?;
      let around=[iy.saturating_sub(1)*map.width+ix,(iy+1).min(map.height-1)*map.width+ix,iy*map.width+ix.saturating_sub(1),iy*map.width+(ix+1).min(map.width-1)];
      near(around.map(|i|was[i]).iter().sum::<f32>()/4.0,now[i])
     }
    }.clamp(0.0,f32::from(u16::MAX));
    map.heights[i]=now[i].round() as u16;
    touched(iy);
   }}
  }
  rows
 }
 /// The button goes up again. What stood on the ground still does.
 pub fn rest(&mut self,stage:&mut Stage,map:&Map)->Option<Undo>{
  let (before,..)=self.stroke.take()?;
  let changed:Vec<(usize,u16)>=before.iter().zip(&map.heights).enumerate().filter(|(_,(a,b))|a!=b).map(|(i,(&a,_))|(i,a)).collect();
  if changed.is_empty(){return None;}
  self.shaped=true;
  let moved:Vec<(u64,[f64;3],[f64;9],f64)>=stage.things().filter(|thing|thing.placeable()).filter_map(|thing|{
   let [x,y,z]=thing.position;
   let [old,new]=[&before,&map.heights].map(|heights|f64::from(ground_z(map.width,map.height,heights,x as f32,y as f32)));
   ((z-old).abs()<STANDS&&old!=new).then_some((thing.id,thing.position,thing.rotation,new-old))
  }).collect();
  for (id,[x,y,z],rotation,by) in &moved{stage.shift(*id,[*x,*y,z+by],*rotation);}
  Some(Undo::Ground(changed,moved.into_iter().map(|(id,at,..)|(id,at)).collect()))
 }
 pub fn ring(&self,aim:Option<[f32;3]>)->Option<([f32;3],f32)>{aim.map(|at|(at,self.radius))}
 /// The picture for the light, if it is another one since the last call.
 pub fn relit(&mut self)->Option<&str>{std::mem::take(&mut self.relit).then_some(&*self.light)}
 pub fn drawing(&self,map:&Map)->Drawing{
  Drawing{heights:self.shaped.then(||map.heights.clone()),lines:self.lines.iter().filter(|drawn|drawn.touched&&!drawn.gone&&drawn.whole()).map(|drawn|drawn.line.clone()).collect(),
   erased:self.lines.iter().filter(|drawn|drawn.gone).filter_map(|drawn|drawn.line.id).collect(),weather:self.weathered.then(||(self.sky,self.light.clone())),view:self.view.filter(|_|self.viewed)}
 }
 /// Shows all lines over the map.
 pub fn show(&mut self,ctx:&egui::Context,eye:Eye){
  self.eye=eye;
  let painter=ctx.layer_painter(egui::LayerId::background());
  let screen=ctx.screen_rect().expand(50.0);
  for (i,drawn) in self.lines.iter().enumerate().filter(|(_,drawn)|!drawn.gone) {
   let chosen=self.chosen==Some(i);
   let line=&drawn.line;
   let stroke=Stroke::new(if chosen{3.0f32}else{1.5},colour(line).gamma_multiply(if chosen{1.0}else{0.75}));
   for (n,(a,b)) in stretches(line).enumerate() {
    let Some(ends)=eye.stretch(line.points[a],line.points[b]).filter(|ends|screen.intersects(egui::Rect::from_two_pos(ends[0],ends[1]))) else{continue};
    painter.line_segment(ends,stroke);
    // A mark on every stretch says which way a path goes.
    if let Shape::Path{course,..}=line.shape {
     let (from,to)=if course==Course::Backward{(ends[1],ends[0])}else{(ends[0],ends[1])};
     let ahead=(to-from).normalized();
     let middle=from+(to-from)*0.5;
     if from.distance(to)>24.0{for side in [1.0,-1.0]{painter.line_segment([middle,middle-ahead*8.0+egui::vec2(-ahead.y,ahead.x)*5.0*side],stroke);}}
    }
    if n==0&&!chosen&&!line.name.is_empty()&&eye.look.eye[2]<4000.0{painter.text(ends[0],egui::Align2::LEFT_BOTTOM,&line.name,egui::FontId::proportional(12.0),stroke.color);}
   }
   if chosen{for (n,at) in line.points.iter().enumerate().filter_map(|(n,&p)|Some((n,eye.spot(p)?))){
    painter.circle(at,5.0,if self.point==Some(n){Color32::from_rgb(255,220,80)}else{Color32::WHITE},Stroke::new(1.5f32,Color32::BLACK));
   }}
  }
 }
 /// The tools for the ground.
 pub fn tools(&mut self,ui:&mut egui::Ui){
  ui.strong("Gelände formen");
  ui.horizontal_wrapped(|ui|for (brush,label) in [(Brush::Raise,"Heben"),(Brush::Lower,"Senken"),(Brush::Smooth,"Glätten"),(Brush::Level,"Einebnen")]{ui.selectable_value(&mut self.brush,brush,label);});
  ui.add(egui::Slider::new(&mut self.radius,64.0..=3000.0).logarithmic(true).text("Radius").custom_formatter(|v,_|format!("{:.0} m",v/40.0)).custom_parser(|text|text.trim_end_matches(['m',' ']).parse::<f64>().ok().map(|v|v*40.0)));
  ui.add(egui::Slider::new(&mut self.force,10.0..=600.0).logarithmic(true).text("Stärke").integer());
  ui.weak("Die linke Taste halten und ziehen. Einebnen nimmt die Höhe der Stelle, an der man anfängt. Was auf dem Boden steht, geht mit.");
 }
 /// The areas, triggers and paths: the chosen one, new ones and the list. Gives where the camera is to look.
 pub fn list(&mut self,ui:&mut egui::Ui,undo:&mut Vec<Undo>)->Option<[f32;3]>{
  let mut look=None;
  if let Some(i)=self.chosen{self.about(ui,i,undo);}else{ui.weak("Ein Klick auf eine Linie wählt sie aus. Punkte lassen sich ziehen, ein Klick auf die gewählte Linie setzt einen neuen.");}
  ui.separator();
  ui.strong("Neu zeichnen");
  ui.horizontal(|ui|for (label,shape) in [("Fläche",Shape::Area{terrain:"Freely accessible".into(),height:REACH}),("Auslöser",Shape::Trigger{by:4,only:String::new(),height:REACH}),("Weg",Shape::Path{course:Course::Forward,speed:6.0})] {
   let on=self.drawing.as_ref().is_some_and(|drawing|std::mem::discriminant(drawing)==std::mem::discriminant(&shape));
   if ui.selectable_label(on,label).clicked(){self.stop();self.chosen=None;self.drawing=(!on).then_some(shape);}
  });
  if self.drawing.is_some(){ui.label("Jeder Klick setzt einen Punkt, Esc beendet.");}
  ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("Suchen").desired_width(f32::INFINITY));
  let word=self.search.to_lowercase();
  egui::ScrollArea::vertical().auto_shrink([false;2]).show(ui,|ui|for (title,kind) in [("Flächen",0),("Auslöser",1),("Wege",2)] {
   let found:Vec<usize>=(0..self.lines.len()).filter(|&i|{
    let drawn=&self.lines[i];
    !drawn.gone&&kind==match drawn.line.shape{Shape::Area{..}=>0,Shape::Trigger{..}=>1,Shape::Path{..}=>2}&&drawn.line.name.to_lowercase().contains(&word)
   }).collect();
   egui::CollapsingHeader::new(format!("{title} ({})",found.len())).id_source(title).open((!word.is_empty()).then_some(true)).show(ui,|ui|for i in found {
    let line=&self.lines[i].line;
    if ui.selectable_label(self.chosen==Some(i),if line.name.is_empty(){"ohne Namen"}else{&line.name}).clicked() {
     (self.chosen,self.point,self.drawing)=(Some(i),None,None);
     look=self.lines[i].line.points.first().copied();
    }
   });
  });
  look
 }
 fn about(&mut self,ui:&mut egui::Ui,i:usize,undo:&mut Vec<Undo>){
  let before=self.state(i);
  let line=&mut self.lines[i].line;
  ui.strong(match line.shape{Shape::Area{..}=>"Fläche",Shape::Trigger{..}=>"Auslöser",Shape::Path{..}=>"Weg"});
  ui.horizontal(|ui|{ui.label("Name");ui.add(egui::TextEdit::singleline(&mut line.name).char_limit(60).desired_width(f32::INFINITY)).on_hover_text("Unter diesem Namen finden ihn Skripte.");});
  let tall=|ui:&mut egui::Ui,height:&mut f32|{ui.add(egui::DragValue::new(height).prefix("Höhe ").speed(2.0).range(1.0..=20_000.0).max_decimals(0));};
  match &mut line.shape {
   Shape::Area{terrain,height}=>{
    egui::ComboBox::from_id_source("ground").width(260.0).selected_text(terrain.as_str()).show_ui(ui,|ui|for ground in &self.grounds{ui.selectable_value(terrain,ground.clone(),ground);});
    tall(ui,height);
   }
   Shape::Trigger{by,only,height}=>{
    ui.label("Meldet der Mission");
    for (bit,label) in [(1,"Objekte"),(2,"Fahrzeuge"),(4,"Personen"),(16,"Einsatzfahrzeuge"),(32,"Einsatzkräfte"),(8,"nur, wer so heißt:")] {
     let mut on=*by&bit!=0;
     if ui.checkbox(&mut on,label).changed(){*by^=bit;}
    }
    ui.add_enabled(*by&8!=0,egui::TextEdit::singleline(only).char_limit(60).desired_width(f32::INFINITY));
    tall(ui,height);
   }
   Shape::Path{course,speed}=>{
    for (way,label) in [(Course::Forward,"vom ersten Punkt zum letzten"),(Course::Backward,"vom letzten Punkt zum ersten"),(Course::Circle,"immer im Kreis"),(Course::Returns,"hin und zurück")]{ui.radio_value(course,way,label);}
    ui.add(egui::DragValue::new(speed).prefix("Tempo ").speed(0.1).range(0.0..=100.0).max_decimals(1)).on_hover_text("Im Spiel 6 auf Straßen und 2 für Fußgänger.");
   }
  }
  if !self.idle(&before) {
   (self.lines[i].touched,self.changed)=(true,true);
   // A word typed or a number dragged is one change.
   if !matches!(undo.last(),Some(Undo::Line(last,..)) if *last==i){undo.push(before);}
  }
  let mut gone=false;
  ui.horizontal(|ui|{
   if self.point.is_some()&&ui.button("Punkt entfernen").on_hover_text("Entf").clicked(){undo.extend(self.remove());}
   if ui.button("Ganz entfernen").clicked(){self.point=None;gone=true;}
  });
  if gone{undo.push(self.state(i));(self.lines[i].gone,self.lines[i].touched,self.chosen,self.changed)=(true,true,None,true);}
 }
 /// The weather, the light and where the camera begins.
 pub fn setting(&mut self,ui:&mut egui::Ui,stage:&mut Stage,undo:&mut Vec<Undo>){
  let before=(self.sky,self.light.clone());
  ui.strong("Wetter am Anfang");
  for (value,label) in [(&mut self.sky.rain,"Regen"),(&mut self.sky.fog,"Nebel"),(&mut self.sky.storm,"Sturm"),(&mut self.sky.snow,"Schnee"),(&mut self.sky.flash,"Blitze")]{ui.add(egui::Slider::new(value,0.0..=1.0).text(label).custom_formatter(|v,_|format!("{:.0} %",v*100.0)));}
  ui.horizontal(|ui|{ui.color_edit_button_srgb(&mut self.sky.fog_color);ui.label("Farbe des Nebels");});
  ui.add_space(6.0);
  ui.strong("Licht über den Tag");
  let short=|name:&str|name.rsplit('/').next().unwrap_or(name).trim_end_matches(".tga").to_string();
  egui::ComboBox::from_id_source("light").width(260.0).selected_text(short(&self.light)).show_ui(ui,|ui|for light in &self.lights{ui.selectable_value(&mut self.light,light.clone(),short(light));});
  if before!=(self.sky,self.light.clone()) {
   (self.changed,self.weathered,self.relit)=(true,true,self.relit||before.1!=self.light);
   stage.weather=Weather::new(&self.sky);
   if !matches!(undo.last(),Some(Undo::Weather(..))){undo.push(Undo::Weather(before.0,before.1));}
  }
  ui.add_space(6.0);
  ui.strong("Startansicht");
  if ui.button("So wie jetzt").on_hover_text("Die Karte beginnt mit dem Bild, das gerade zu sehen ist.").clicked() {
   undo.push(Undo::View(self.view));
   (self.view,self.viewed,self.changed)=(Some(self.eye.look),true,true);
  }
 }
 pub fn see(&mut self,eye:Eye){self.eye=eye;}
}

#[cfg(test)]
mod tests {
 use super::*;
 use crate::scripts::{Thing,OBJECT};
 use em4_render::camera::OrbitCamera;
 fn field()->Map{
  let mut map=em4_formats::e4m::parse(&em4_formats::e4m_write::empty()).unwrap();
  (map.width,map.height,map.heights)=(17,17,vec![32512;289]);
  map
 }
 #[test] fn a_hill_lifts_what_stands_on_it_and_goes_again(){
  let (mut map,mut stage)=(field(),Stage::default());
  for (id,z) in [(1,0.0),(2,50.0)]{stage.add(Thing::new(id,"lamp","mod:Prototypes/lamp.e4p",OBJECT,[0.0,0.0,z]));}
  let mut sketch=Sketch::new(Path::new("nowhere"),&map);
  sketch.dig(&map,[0.0;3]);
  assert_eq!(sketch.shape(&mut map,Some([0.0;3]),0.5),Some(2..15));
  let undo=sketch.rest(&mut stage,&map).unwrap();
  let heights=|stage:&Stage|[1,2].map(|id|stage.thing(id).unwrap().position[2]);
  assert_eq!((map.ground_z(0.0,0.0),map.ground_z(500.0,0.0),heights(&stage)),(50.0,0.0,[50.0,50.0]));
  assert!(sketch.drawing(&map).heights.is_some());
  // Level takes the height where one begins, which is the top here.
  sketch.brush=Brush::Level;
  sketch.dig(&map,[0.0,0.0,50.0]);
  for _ in 0..50{sketch.shape(&mut map,Some([0.0;3]),0.1);}
  assert!((map.ground_z(128.0,0.0)-50.0).abs()<0.5);
  let level=sketch.rest(&mut stage,&map).unwrap();
  for undo in [level,undo]{sketch.undo(&mut stage,undo);sketch.shape(&mut map,None,0.1);}
  assert_eq!((map.heights,heights(&stage)),(vec![32512;289],[0.0,50.0]));
 }
 #[test] fn an_area_is_drawn_by_clicks_and_its_points_move(){
  let map=field();
  let mut sketch=Sketch::new(Path::new("nowhere"),&map);
  let camera=OrbitCamera{target:[0.0;3],yaw:0.0,pitch:1.5,distance:1000.0};
  sketch.eye=Eye{view_proj:camera.view_proj(1.0),size:[800.0;2],look:View::default()};
  let slope=|x:f32,_:f32|x/10.0;
  let click=|sketch:&mut Sketch,x:f32,y:f32|{
   let at=sketch.eye.spot([x,y,0.0]).unwrap();
   let undo=sketch.press([at.x,at.y],Some([x,y,0.0]),&slope);
   sketch.release();
   undo
  };
  sketch.drawing=Some(Shape::Area{terrain:"Road".into(),height:100.0});
  for (x,y) in [(0.0,0.0),(200.0,0.0)]{click(&mut sketch,x,y).unwrap();}
  // Two points are no area yet.
  assert!(sketch.drawing(&map).lines.is_empty());
  click(&mut sketch,200.0,200.0).unwrap();
  sketch.stop();
  let points=|sketch:&Sketch|sketch.drawing(&map).lines[0].points.clone();
  assert_eq!(points(&sketch),[[0.0,0.0,0.0],[200.0,0.0,0.0],[200.0,200.0,0.0]]);
  // A click on its edge sets a point there, which the pointer then holds.
  let undo=click(&mut sketch,100.0,0.0).unwrap();
  assert_eq!((points(&sketch).len(),sketch.point),(4,Some(1)));
  sketch.held=true;
  sketch.drag([100.0,-50.0,0.0],&slope);
  assert_eq!(points(&sketch)[1],[100.0,-50.0,0.0]);
  sketch.undo(&mut Stage::default(),undo);
  assert_eq!(points(&sketch).len(),3);
  // The clicked corner of a triangle takes the whole of it along.
  click(&mut sketch,0.0,0.0);
  assert!(sketch.remove().is_some()&&sketch.drawing(&map).lines.is_empty()&&sketch.chosen.is_none());
 }
}
