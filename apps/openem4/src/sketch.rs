//! What the editor changes besides the objects: the ground, the areas, triggers and paths, the weather and the first view.
use std::{fs,ops::Range,path::Path};
use egui::{Color32,Pos2,Stroke};
use em4_formats::{e4m::{ground_z,Course,Gate,Liquid,Map,Medium,Sky,View,Waits,CELL,EVERYONE},e4m_draw::{Drawing,Line,Shape},e4p_assembly::FireEffect};
use em4_render::camera::{transform_point,Mat4};
use crate::{assets,goals::{self,Goals},scripts::Stage,weather::Weather};

/// How near in points a click has to be to a point and to a line.
const NEAR:[f32;2]=[9.0,7.0];
/// How far off the ground something may stand and still go along when the ground does.
const STANDS:f64=3.0;
/// How high a new area reaches, as most of the game do.
const REACH:f32=512.0;
/// How many finds the list of what may appear at a spawn point shows.
const FINDS:usize=12;

/// How far below the lowest point of its rim new water stands.
const BRIM:f32=4.0;
/// The looks maps have for lakes and for rivers.
const LAKES:[&str;11]=["Liquid0","Liquid1","Liquid2","Liquid3","Liquid4","Liquid5","Liquid6","Liquid7","Liquid8","Liquid9","Liquid10"];
const RIVERS:[&str;4]=["River0","River2","River3","River4"];
/// What a place that burns can show, as the small and as the large fire. The maps of the game have these pairs.
const FLAMES:[(&str,&[(bool,&str)]);8]=[("nichts",&[]),("Flammen am Boden",&[(false,"burningfloor03a"),(true,"burningfloor03b")]),("brennender Gegenstand",&[(false,"burningobject03a"),(true,"burningobject03b")]),
 ("brennende Reifen",&[(false,"burningtires01a"),(true,"burningtires01b")]),("brennendes Wrack",&[(false,"aircraftfire01b"),(true,"aircraftfire01b")]),("Rauch",&[(true,"tunnelsmoke01")]),
 ("Explosion",&[(true,"explosionbig01")]),("Flammen, dann Explosion",&[(false,"burningfloor01b"),(true,"explosionbig01")])];
fn flames(shown:&[(bool,&str)])->Vec<FireEffect>{shown.iter().map(|&(large,name)|FireEffect{large,name:name.into(),position:[0.0;3],turn:0.0}).collect()}
/// The kinds of vehicles a gate can be for.
const KINDS:[(u32,&str);29]=[(EVERYONE,"alle Fahrzeuge"),(1,"Kran"),(2,"Brückenleger"),(3,"FGr I"),(4,"ASF"),(5,"Dekon-P"),(6,"DLK"),(7,"RW"),(8,"TLF"),(9,"LF"),(10,"FLB"),(11,"LPF"),(12,"FMB"),(13,"TFMB"),(14,"SW"),(15,"MTW"),
 (16,"PHC"),(17,"STW"),(18,"WaWe"),(19,"Fluchtwagen"),(20,"ITW"),(21,"NEF"),(22,"RHC"),(23,"RHF"),(24,"RTW"),(100,"Bulldozer"),(101,"Transporter für Bulldozer"),(200,"GTF"),(300,"GTW")];
/// What the list calls a gate, which has no name of its own.
fn title(line:&Line)->String{
 let Shape::Gate{leaves,medium,kind,..}=line.shape else{return if line.name.is_empty(){"ohne Namen".into()}else{line.name.clone()}};
 let who=KINDS.iter().find(|known|known.0==kind).map_or_else(||format!("Art {kind}"),|known|known.1.to_string());
 format!("{}{}, {who}",if leaves{"Ausfahrt"}else{"Einfahrt"},match medium{Medium::Land=>"",Medium::Water=>" für Boote",Medium::Air=>" durch die Luft"})
}

/// What takes one change back.
#[derive(Debug,PartialEq)]
pub enum Undo {Line(usize,Line,bool),Ground(Vec<(usize,u16)>,Vec<(u64,[f64;3])>),Weather(Sky,String),View(Option<View>),Hour(Option<[u32;3]>),Scoring([[u32;3];7]),Goals(Option<Goals>),Cameras(Vec<(String,View)>)}
struct Drawn {line:Line,gone:bool,touched:bool}
impl Drawn {
 fn whole(&self)->bool{self.line.points.len()>=self.line.least()}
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
 let closed=line.least()>2||matches!(line.shape,Shape::Path{course:Course::Circle,..});
 (0..count).map(move|i|(i,(i+1)%count)).take(if closed&&count>2{count}else{count.saturating_sub(1)})
}
fn colour(line:&Line)->Color32{
 match &line.shape {
  Shape::Path{..}=>Color32::from_rgb(120,220,110),
  Shape::Spawn{..}=>Color32::from_rgb(235,120,220),
  Shape::Wait{..}=>Color32::from_rgb(110,225,225),
  Shape::Halt{..}=>Color32::from_rgb(170,150,255),
  Shape::Water{..}=>Color32::from_rgb(70,130,255),
  Shape::Fire{..}=>Color32::from_rgb(255,110,50),
  Shape::Gate{leaves:false,..}=>Color32::from_rgb(250,240,110),
  Shape::Gate{..}=>Color32::from_rgb(230,150,110),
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
 hour:Option<[u32;3]>,timed:bool,
 /// What the mission is scored by, all noughts for no scoring, or nothing where the map has no place for it.
 scoring:Option<[[u32;3];7]>,scored:bool,
 /// What the map is won and lost by, whether that changed, and whether it has a script somebody wrote by hand instead.
 pub goals:Option<Goals>,pub aimed:bool,pub scripted:bool,
 cameras:Vec<(String,View)>,filmed:bool,
 /// The water as the picture has it.
 wet:Vec<Liquid>,
 grounds:Vec<String>,materials:Vec<String>,lights:Vec<String>,
 search:String,
 /// The persons and the vehicles that can appear, and the word that looks for one.
 pub cast:[Vec<(String,String)>;2],wanted:String,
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
/// What a mission can be scored by, with what each is counted in.
const COUNTS:[(&str,&str);7]=[("Verletzte",""),("Tote",""),("Abgebrannte Häuser",""),("Abgebrannte Fahrzeuge",""),("Abgebrannte Objekte",""),("Dauer"," min"),("Ausgaben"," €")];
/// What a scoring begins with where there was none.
const SCORING:[[u32;3];7]=[[0,10,25],[0,5,35],[0,1,5],[0,2,5],[0,10,5],[10,30,15],[10_000,20_000,10]];
fn shares(rows:&[[u32;3];7])->u32{rows.iter().map(|row|row[2]).sum()}
/// The names of the materials things can be of, as `Specs/materials.xml` has them.
fn materials(root:&Path)->Vec<String>{
 let text=assets::resolve_game_ref(root,"Specs/materials.xml").and_then(|file|assets::read_text(&file).ok()).unwrap_or_default();
 let mut out:Vec<String>=text.split("<material ").skip(1).filter_map(|line|line.split_once("name=\"")?.1.split('"').next().map(str::to_string)).filter(|name|name.is_ascii()&&!name.is_empty()).collect();
 out.sort_by_key(|name|name.to_lowercase());
 out.dedup();
 out
}

impl Sketch {
 pub fn new(root:&Path,map:&Map)->Self{
  let lines=map.areas.iter().map(Line::from).chain(map.triggers.iter().map(Line::from)).chain(map.paths.iter().map(Line::from)).chain(map.spawn_points.iter().map(Line::from)).chain(map.stops.iter().map(Line::from)).chain(map.liquids.iter().map(Line::from)).chain(map.fires.iter().map(Line::from)).chain(map.halts.iter().map(Line::from)).chain(map.gates.iter().map(Line::from)).map(|line|Drawn{line,gone:false,touched:false}).collect();
  Self{lines,chosen:None,point:None,held:false,drawing:None,brush:Brush::Raise,radius:400.0,force:100.0,stroke:None,waiting:Vec::new(),shaped:false,sky:map.sky,light:map.light.clone(),weathered:false,relit:false,
   view:map.view,viewed:false,hour:map.hour,timed:false,scoring:None,scored:false,goals:None,aimed:false,scripted:false,cameras:map.cameras.clone(),filmed:false,wet:map.liquids.clone(),grounds:grounds(root),materials:materials(root),lights:lights(root),search:String::new(),cast:Default::default(),wanted:String::new(),eye:Eye::default(),changed:false}
 }
 /// The places of what is drawn go to where the ground is: each point of a path, and an area as a whole to its lowest one.
 fn settle(line:&mut Line,height:&impl Fn(f32,f32)->f32){
  if let Shape::Water{level,..}=line.shape{for point in &mut line.points{point[2]=level;}return;}
  for point in &mut line.points{point[2]=height(point[0],point[1]);}
  if let Some(reach)=line.ahead() {
   // The second point only says which way they look.
   if let [at,ahead]=&mut line.points[..] {
    let to=[ahead[0]-at[0],ahead[1]-at[1]];
    let far=to[0].hypot(to[1]);
    let to=if far>1.0{to.map(|v|v/far)}else{[0.0,1.0]};
    *ahead=[at[0]+to[0]*reach,at[1]+to[1]*reach,at[2]];
   }
  }else if line.least()>2 {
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
   if drawn.line.grows(){let end=drawn.line.points.len();drawn.line.insert(end,ground);}
   else{drawn.line.points=vec![ground;drawn.line.least()];}
   if let Shape::Water{level,..}=&mut drawn.line.shape{*level=drawn.line.points.iter().map(|p|height(p[0],p[1])).fold(f32::MAX,f32::min)-BRIM;}
   Self::settle(&mut drawn.line,height);
   let more=drawn.line.grows();
   (self.point,self.held)=(Some(drawn.line.points.len()-1),true);
   // A place of its own is done with one click, and the pointer turns it until it lets go.
   if !more{self.drawing=None;}
   return Some(undo);
  }
  if let Some(i)=self.chosen {
   let line=&self.lines[i].line;
   if let Some(point)=(0..line.points.len()).filter_map(|p|Some((self.eye.spot(line.points[p])?.distance(at),p))).filter(|near|near.0<NEAR[0]).min_by(|a,b|a.0.total_cmp(&b.0)) {
    (self.point,self.held)=(Some(point.1),true);
    return Some(self.state(i));
   }
   let ahead=stretches(line).filter(|_|line.grows()).find(|&(a,b)|self.eye.stretch(line.points[a],line.points[b]).is_some_and(|s|beside(at,s)<NEAR[1])).map(|(a,_)|a+1);
   if let Some((ahead,ground))=ahead.zip(ground) {
    let undo=self.state(i);
    let drawn=&mut self.lines[i];
    drawn.line.insert(ahead,ground);
    drawn.touched=true;
    Self::settle(&mut drawn.line,height);
    (self.point,self.held)=(Some(ahead),true);
    return Some(undo);
   }
  }
  self.point=None;
  self.chosen=self.lines.iter().enumerate().filter(|(_,drawn)|!drawn.gone).filter_map(|(i,drawn)|{
   let line=&drawn.line;
   let near=stretches(line).filter_map(|(a,b)|self.eye.stretch(line.points[a],line.points[b])).map(|s|beside(at,s));
   Some((near.chain(line.points.first().filter(|_|!line.grows()).and_then(|&p|self.eye.spot(p)).map(|p|p.distance(at))).min_by(f32::total_cmp)?,i))
  }).filter(|near|near.0<NEAR[1]).min_by(|a,b|a.0.total_cmp(&b.0)).map(|near|near.1);
  None
 }
 pub fn drag(&mut self,ground:[f32;3],height:&impl Fn(f32,f32)->f32){
  let (true,Some(i),Some(point))=(self.held,self.chosen,self.point) else{return};
  let drawn=&mut self.lines[i];
  let Some(there)=drawn.line.points.get_mut(point) else{return};
  let by=[ground[0]-there[0],ground[1]-there[1]];
  *there=ground;
  // Whoever comes in drives as far as the second point.
  if let (1,Shape::Gate{leaves:false,reach,..},[at,to])=(point,&mut drawn.line.shape,&drawn.line.points[..]){*reach=(to[0]-at[0]).hypot(to[1]-at[1]);}
  if point==0&&drawn.line.ahead().is_some(){for i in 0..2{drawn.line.points[1][i]+=by[i];}}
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
   Some(point) if drawn.line.points.len()>drawn.line.least()=>drawn.line.remove(point),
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
 /// Reads what the mission is scored by from the file of the map.
 pub fn count(&mut self,map:&Map,bytes:&[u8]){self.scoring=em4_formats::e4m::scoring_at(bytes).map(|_|map.scoring.map_or([[0;3];7],|scoring|scoring.rows));}
 fn score(&mut self,ui:&mut egui::Ui,undo:&mut Vec<Undo>){
  let Some(was)=self.scoring else{return};
  let mut rows=was;
  ui.add_space(6.0);
  ui.strong("Wertung");
  let mut wanted=was!=[[0;3];7];
  if ui.checkbox(&mut wanted,"Der Einsatz wird bewertet").changed(){rows=if wanted{SCORING}else{[[0;3];7]};}
  if wanted {
   egui::Grid::new("scoring").num_columns(4).show(ui,|ui|{
    for (label,why) in [("",""),("Gut bis","Bis hierhin gibt es alle Punkte."),("Schlecht ab","Ab hier gibt es keine mehr."),("Anteil","Alle Anteile zusammen sind 100 %.")]{ui.weak(label).on_hover_text(why);}
    ui.end_row();
    for ((label,unit),row) in COUNTS.iter().zip(&mut rows) {
     let speed=if *unit==" €"{100.0}else{0.1};
     let [best,worst,share]=row;
     ui.label(*label);
     ui.add(egui::DragValue::new(best).speed(speed).range(0..=1_000_000).suffix(*unit));
     *worst=(*worst).max(*best);
     ui.add(egui::DragValue::new(worst).speed(speed).range(*best..=1_000_000).suffix(*unit));
     ui.add(egui::DragValue::new(share).speed(0.2).range(0..=100).suffix(" %"));
     ui.end_row();
    }
   });
   if shares(&rows)!=100{ui.colored_label(Color32::from_rgb(255,190,60),format!("Die Anteile ergeben {} %. Gespeichert wird die Wertung erst mit 100 %.",shares(&rows)));}
  }
  if rows!=was {
   if wanted!=(was!=[[0;3];7])||!matches!(undo.last(),Some(Undo::Scoring(_))){undo.push(Undo::Scoring(was));}
   (self.scoring,self.scored,self.changed)=(Some(rows),true,true);
  }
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
   Undo::Cameras(cameras)=>self.cameras=cameras,
   Undo::Hour(hour)=>{self.hour=hour;self.dial(stage);}
   Undo::Scoring(rows)=>self.scoring=Some(rows),
   Undo::Goals(goals)=>self.goals=goals,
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
 /// The water of the map, if it is another one since the last call. While a point is dragged it stays as it was.
 pub fn wet(&mut self)->Option<Vec<Liquid>>{
  if self.held{return None;}
  let now:Vec<Liquid>=self.lines.iter().filter(|drawn|!drawn.gone&&drawn.whole()).filter_map(|drawn|drawn.line.liquid()).collect();
  (now!=self.wet).then(||{self.wet.clone_from(&now);now})
 }
 /// The picture for the light, if it is another one since the last call.
 pub fn relit(&mut self)->Option<&str>{std::mem::take(&mut self.relit).then_some(&*self.light)}
 pub fn drawing(&self,map:&Map)->Drawing{
  let gates=|gone:bool|self.lines.iter().filter(move |drawn|gone||!drawn.gone).filter(|drawn|matches!(drawn.line.shape,Shape::Gate{..}));
  Drawing{floor:None,gates:gates(true).any(|drawn|drawn.touched).then(||gates(false).filter_map(|drawn|drawn.line.gate()).collect::<Vec<Gate>>()),hour:self.hour.filter(|_|self.timed),
   // While the shares do not make 100 yet, the map keeps the scoring it has.
   scoring:self.scoring.filter(|rows|self.scored&&[0,100].contains(&shares(rows))),
   heights:self.shaped.then(||map.heights.clone()),lines:self.lines.iter().filter(|drawn|drawn.touched&&!drawn.gone&&drawn.whole()&&!matches!(drawn.line.shape,Shape::Gate{..})).map(|drawn|drawn.line.clone()).collect(),
   erased:self.lines.iter().filter(|drawn|drawn.gone).filter_map(|drawn|drawn.line.id).collect(),weather:self.weathered.then(||(self.sky,self.light.clone())),view:self.view.filter(|_|self.viewed),cameras:self.filmed.then(||self.cameras.clone())}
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
    if matches!(line.shape,Shape::Path{..})||line.ahead().is_some() {
     let (from,to)=if matches!(line.shape,Shape::Path{course:Course::Backward,..}){(ends[1],ends[0])}else{(ends[0],ends[1])};
     let ahead=(to-from).normalized();
     let middle=from+(to-from)*0.5;
     if from.distance(to)>24.0{for side in [1.0,-1.0]{painter.line_segment([middle,middle-ahead*8.0+egui::vec2(-ahead.y,ahead.x)*5.0*side],stroke);}}
    }
    if n==0&&!chosen&&(!line.name.is_empty()||matches!(line.shape,Shape::Gate{..}))&&eye.look.eye[2]<4000.0{
     // The gates for several kinds of vehicles often begin at one place.
     let above=if matches!(line.shape,Shape::Gate{..}){self.lines[..i].iter().filter(|other|!other.gone&&matches!(other.line.shape,Shape::Gate{..})&&(0..2).all(|axis|(other.line.points[0][axis]-line.points[0][axis]).abs()<80.0)).count()}else{0};
     painter.text(ends[0]-egui::vec2(0.0,above as f32*13.0),egui::Align2::LEFT_BOTTOM,title(line),egui::FontId::proportional(12.0),stroke.color);}
   }
   // How far off a path may run for those on it to stop here, and where they begin.
   let rims=match line.shape{Shape::Wait{reach,..}=>vec![reach],Shape::Fire{reach,..}=>reach.to_vec(),_=>Vec::new()};
   for reach in rims {
    let rim=|n:usize|{let (s,c)=(n as f32*std::f32::consts::TAU/24.0).sin_cos();let [x,y,z]=line.points[0];[x+c*reach,y+s*reach,z]};
    for n in 0..24{if let Some(ends)=eye.stretch(rim(n),rim(n+1)){painter.line_segment(ends,stroke);}}
   }
   if let (Shape::Fire{..},false,Some(at))=(&line.shape,chosen,line.points.first().and_then(|&p|eye.spot(p)).filter(|at|screen.contains(*at))) {
    painter.circle_filled(at,4.0,stroke.color);
    if eye.look.eye[2]<4000.0{painter.text(at+egui::vec2(7.0,0.0),egui::Align2::LEFT_CENTER,&line.name,egui::FontId::proportional(12.0),stroke.color);}
   }
   if let (Shape::Spawn{path,..},Some(at))=(&line.shape,line.points.first().and_then(|&p|eye.spot(p)).filter(|at|screen.contains(*at))) {
    painter.rect_filled(egui::Rect::from_center_size(at,egui::vec2(9.0,9.0)),0.0,stroke.color);
    if !chosen&&eye.look.eye[2]<4000.0{painter.text(at+egui::vec2(7.0,0.0),egui::Align2::LEFT_CENTER,&line.name,egui::FontId::proportional(12.0),stroke.color);}
    let start=self.lines.iter().filter(|other|!other.gone&&matches!(other.line.shape,Shape::Path{..})&&other.line.name.eq_ignore_ascii_case(path)).flat_map(|other|&other.line.points)
     .min_by(|a,b|{let far=|p:&[f32;3]|(p[0]-line.points[0][0]).hypot(p[1]-line.points[0][1]);far(a).total_cmp(&far(b))});
    if let Some(ends)=start.filter(|_|chosen).and_then(|&start|eye.stretch(line.points[0],start)){painter.line_segment(ends,stroke);}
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
  ui.horizontal_wrapped(|ui|for (label,shape) in [("Fläche",Shape::Area{terrain:"Freely accessible".into(),height:REACH}),("Auslöser",Shape::Trigger{by:4,only:String::new(),height:REACH}),("Weg",Shape::Path{course:Course::Forward,speed:6.0,beside:vec![100.0]}),
   ("Startpunkt",Shape::Spawn{vehicles:true,every:30.0,path:String::new(),cast:Vec::new(),taxi:None}),("Wartepunkt",Shape::Wait{waits:Waits::Anybody,reach:100.0,chance:1.0,seconds:5.0,spread:3.0,radius:100.0}),
   ("See",Shape::Water{level:0.0,half_width:None,look:LAKES[10].into()}),("Fluss",Shape::Water{level:0.0,half_width:Some(400.0),look:RIVERS[1].into()}),
   ("Brandstelle",Shape::Fire{reach:[100.0,250.0],material:"kazonka".into(),effects:flames(FLAMES[1].1)}),("Haltestelle",Shape::Halt{taxi:false}),("Einfahrt",Shape::Gate{leaves:false,medium:Medium::Land,reach:500.0,kind:EVERYONE}),("Ausfahrt",Shape::Gate{leaves:true,medium:Medium::Land,reach:500.0,kind:EVERYONE})] {
   let on=self.drawing.as_ref().is_some_and(|drawing|std::mem::discriminant(drawing)==std::mem::discriminant(&shape)&&!matches!((drawing,&shape),(Shape::Gate{leaves:a,..},Shape::Gate{leaves:b,..}) if a!=b)&&!matches!((drawing,&shape),(Shape::Water{half_width:a,..},Shape::Water{half_width:b,..}) if a!=b));
   if ui.selectable_label(on,label).clicked(){self.stop();self.chosen=None;self.drawing=(!on).then_some(shape);}
  });
  match &self.drawing {
   Some(Shape::Wait{..})=>{ui.label("Ein Klick setzt ihn. Ziehen, bevor man loslässt, bestimmt die Blickrichtung.");}
   Some(Shape::Spawn{..})=>{ui.label("Ein Klick setzt ihn.");}
   Some(Shape::Fire{..})=>{ui.label("Ein Klick setzt sie.");ui.weak("Sie brennt, sobald ein Feuer sie erreicht oder ein Skript sie anzündet, und trägt es weiter. Was von Anfang an brennen soll, stellt man am Objekt ein.");}
   Some(Shape::Halt{..})=>{ui.label("Ein Klick setzt den Bordstein, an dem gewartet wird. Ziehen, bevor man loslässt, zeigt zur Straße.");}
   Some(Shape::Gate{leaves,..})=>{ui.label(if *leaves{"Ein Klick setzt sie. Ziehen, bevor man loslässt, bestimmt die Richtung nach draußen."}else{"Ein Klick setzt sie. Ziehen, bevor man loslässt, zeigt auf den Sammelpunkt."});}
   Some(Shape::Water{half_width,..})=>{ui.label(if half_width.is_some(){"Jeder Klick setzt einen Punkt seines Laufs, Esc beendet."}else{"Jeder Klick setzt einen Punkt am Ufer, Esc beendet."});ui.weak("Wasser steht nur, wo der Boden tiefer liegt. Eine Mulde gräbt man unter Gelände mit Senken.");}
   Some(_)=>{ui.label("Jeder Klick setzt einen Punkt, Esc beendet.");}
   None=>{}
  }
  ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("Suchen").desired_width(f32::INFINITY));
  let word=self.search.to_lowercase();
  egui::ScrollArea::vertical().auto_shrink([false;2]).show(ui,|ui|for (heading,kind) in [("Flächen",0),("Auslöser",1),("Wege",2),("Startpunkte",3),("Wartepunkte",4),("Wasser",7),("Brandstellen",8),("Haltestellen",5),("Ein- und Ausfahrten",6)] {
   let found:Vec<usize>=(0..self.lines.len()).filter(|&i|{
    let drawn=&self.lines[i];
    !drawn.gone&&kind==match drawn.line.shape{Shape::Area{..}=>0,Shape::Trigger{..}=>1,Shape::Path{..}=>2,Shape::Spawn{..}=>3,Shape::Wait{..}=>4,Shape::Halt{..}=>5,Shape::Gate{..}=>6,Shape::Water{..}=>7,Shape::Fire{..}=>8}&&title(&drawn.line).to_lowercase().contains(&word)
   }).collect();
   egui::CollapsingHeader::new(format!("{heading} ({})",found.len())).id_source(heading).open((!word.is_empty()).then_some(true)).show(ui,|ui|for i in found {
    let line=&self.lines[i].line;
    if ui.selectable_label(self.chosen==Some(i),title(line)).clicked() {
     (self.chosen,self.point,self.drawing)=(Some(i),None,None);
     look=self.lines[i].line.points.first().copied();
    }
   });
  });
  look
 }
 fn about(&mut self,ui:&mut egui::Ui,i:usize,undo:&mut Vec<Undo>){
  let before=self.state(i);
  let mut paths:Vec<String>=if matches!(self.lines[i].line.shape,Shape::Spawn{..}){self.lines.iter().filter(|drawn|!drawn.gone&&matches!(drawn.line.shape,Shape::Path{..})&&!drawn.line.name.is_empty()).map(|drawn|drawn.line.name.clone()).collect()}else{Vec::new()};
  paths.sort_by_key(|name|name.to_lowercase());
  let mut turned=false;
  let stretch=self.point;
  let line=&mut self.lines[i].line;
  ui.strong(match line.shape{Shape::Area{..}=>"Fläche",Shape::Trigger{..}=>"Auslöser",Shape::Path{..}=>"Weg",Shape::Spawn{..}=>"Startpunkt",Shape::Wait{..}=>"Wartepunkt",Shape::Water{half_width:Some(_),..}=>"Fluss",Shape::Water{..}=>"See",Shape::Fire{..}=>"Brandstelle",Shape::Halt{..}=>"Haltestelle",Shape::Gate{leaves:false,..}=>"Einfahrt",Shape::Gate{..}=>"Ausfahrt"});
  if !matches!(line.shape,Shape::Gate{..}){ui.horizontal(|ui|{ui.label("Name");ui.add(egui::TextEdit::singleline(&mut line.name).char_limit(60).desired_width(f32::INFINITY)).on_hover_text("Unter diesem Namen finden ihn Skripte.");});}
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
   Shape::Path{course,speed,beside}=>{
    for (way,label) in [(Course::Forward,"vom ersten Punkt zum letzten"),(Course::Backward,"vom letzten Punkt zum ersten"),(Course::Circle,"immer im Kreis"),(Course::Returns,"hin und zurück")]{ui.radio_value(course,way,label);}
    ui.add(egui::DragValue::new(speed).prefix("Tempo ").speed(0.1).range(0.0..=100.0).max_decimals(1)).on_hover_text("Im Spiel 6 auf Straßen und 2 für Fußgänger.");
    // The chosen point stands for the stretch behind it, and without one all of them change.
    let one=stretch.filter(|&n|n<beside.len());
    if let Some(first)=beside.get(one.unwrap_or(0)).copied() {
     let mut right=first;
     let said=if one.is_some(){"Abstand rechts, diese Strecke "}else{"Abstand rechts, alle Strecken "};
     if ui.add(egui::DragValue::new(&mut right).prefix(said).speed(1.0).range(-2000.0..=2000.0).max_decimals(0)).on_hover_text("So weit rechts von der Linie wird gefahren und gegangen, 40 sind ein Meter. Ein gewählter Punkt steht für die Strecke hinter ihm.").changed() {
      match one{Some(n)=>beside[n]=right,None=>beside.fill(right)}
     }
    }
   }
   Shape::Spawn{vehicles,every,path,cast,taxi}=>{
    ui.horizontal(|ui|for (kind,label) in [(true,"Fahrzeuge"),(false,"Personen")]{if ui.radio(*vehicles==kind,label).clicked()&&*vehicles!=kind{*vehicles=kind;cast.clear();}});
    egui::ComboBox::from_id_source("lane").width(260.0).selected_text(if path.is_empty(){"kein Weg"}else{path.as_str()}).show_ui(ui,|ui|for name in &paths{ui.selectable_value(path,name.clone(),name);});
    ui.add(egui::DragValue::new(every).prefix("alle ").suffix(" s").speed(0.5).range(0.5..=3600.0).max_decimals(1));
    if !*vehicles{ui.horizontal(|ui|for (ride,label) in [(None,"zu Fuß"),(Some(false),"mit dem Bus"),(Some(true),"mit dem Taxi")]{ui.radio_value(taxi,ride,label);});}
    ui.label("Wer erscheint, und wie oft im Verhältnis zu den anderen");
    let mut out=None;
    egui::ScrollArea::vertical().id_source("cast").max_height(160.0).show(ui,|ui|for (n,(prototype,chance)) in cast.iter_mut().enumerate(){ui.horizontal(|ui|{
     if ui.small_button("Entfernen").clicked(){out=Some(n);}
     ui.add(egui::DragValue::new(chance).speed(0.05).range(0.0..=100.0).max_decimals(2));
     ui.label(prototype.rsplit('/').next().unwrap_or(prototype).trim_end_matches(".e4p"));
    });});
    if let Some(n)=out{cast.remove(n);}
    ui.add(egui::TextEdit::singleline(&mut self.wanted).hint_text("Hinzufügen, etwa civilcar").desired_width(f32::INFINITY));
    let words:Vec<String>=self.wanted.to_lowercase().split_whitespace().map(str::to_string).collect();
    if !words.is_empty(){for (label,prototype) in self.cast[usize::from(*vehicles)].iter().filter(|ware|words.iter().all(|word|ware.0.to_lowercase().contains(word))).take(FINDS){if ui.selectable_label(false,label).clicked(){cast.push((prototype.clone(),1.0));}}}
   }
   Shape::Fire{reach,material,effects}=>{
    let [inner,outer]=reach;
    ui.add(egui::DragValue::new(inner).prefix("Kern ").speed(1.0).range(1.0..=5000.0).max_decimals(0)).on_hover_text("So weit ist es am heißesten, 40 sind ein Meter.");
    ui.add(egui::DragValue::new(outer).prefix("Strahlung ").speed(1.0).range(*inner..=5000.0).max_decimals(0)).on_hover_text("Was näher ist, fängt nach einer Weile Feuer.");
    ui.label("Material");
    egui::ComboBox::from_id_source("material").width(260.0).selected_text(material.as_str()).show_ui(ui,|ui|for known in &self.materials{ui.selectable_value(material,known.clone(),known);})
     .response.on_hover_text("Es bestimmt, wie leicht es Feuer fängt, wie heiß es wird und wie lange es brennt.");
    ui.label("Zeigt");
    let same=|shown:&[(bool,&str)]|effects.len()==shown.len()&&shown.iter().all(|&(large,name)|effects.iter().any(|effect|effect.large==large&&effect.name.eq_ignore_ascii_case(name)));
    let now=FLAMES.iter().position(|(_,shown)|same(shown));
    let mut next=now;
    egui::ComboBox::from_id_source("flames").width(260.0).selected_text(now.map_or("eigene Effekte",|now|FLAMES[now].0)).show_ui(ui,|ui|for (n,(label,_)) in FLAMES.iter().enumerate(){ui.selectable_value(&mut next,Some(n),*label);});
    if let Some(next)=next.filter(|_|next!=now){*effects=flames(FLAMES[next].1);}
   }
   Shape::Water{level,half_width,look}=>{
    turned|=ui.add(egui::DragValue::new(level).prefix("Wasserstand ").speed(1.0).max_decimals(1)).on_hover_text("40 sind ein Meter.").changed();
    if let Some(reach)=half_width{ui.add(egui::DragValue::new(reach).prefix("zu jeder Seite ").speed(4.0).range(20.0..=10_000.0).max_decimals(0)).on_hover_text("So weit reicht das Wasser vom Lauf nach links und nach rechts.");}
    let looks=if half_width.is_some(){&RIVERS[..]}else{&LAKES};
    egui::ComboBox::from_id_source("look").width(260.0).selected_text(look.as_str()).show_ui(ui,|ui|for known in looks{ui.selectable_value(look,known.to_string(),*known);});
   }
   Shape::Halt{taxi}=>{
    ui.horizontal(|ui|for (kind,label) in [(false,"für Busse"),(true,"für Taxis")]{ui.radio_value(taxi,kind,label);});
    ui.weak("Der erste Punkt ist der Bordstein, der zweite der Platz des Fahrzeugs.");
   }
   Shape::Gate{leaves,medium,reach,kind}=>{
    ui.horizontal(|ui|for (out,label) in [(false,"Einfahrt"),(true,"Ausfahrt")]{turned|=ui.radio_value(leaves,out,label).changed();});
    ui.horizontal(|ui|for (way,label) in [(Medium::Land,"an Land"),(Medium::Water,"auf dem Wasser"),(Medium::Air,"in der Luft")]{ui.radio_value(medium,way,label);});
    egui::ComboBox::from_id_source("whom").width(260.0).selected_text(KINDS.iter().find(|known|known.0==*kind).map_or_else(||format!("Art {kind}"),|known|known.1.to_string())).show_ui(ui,|ui|for (of,label) in KINDS{ui.selectable_value(kind,of,label);})
     .response.on_hover_text("Fahrzeuge nehmen die Einfahrt für ihre Art, und nur ohne eine solche die für alle.");
    if !*leaves{turned|=ui.add(egui::DragValue::new(reach).prefix("Sammelpunkt nach ").speed(2.0).range(50.0..=10_000.0).max_decimals(0)).on_hover_text("So weit fahren gerufene Fahrzeuge herein, 40 sind ein Meter.").changed();}
   }
   Shape::Wait{waits,reach,chance,seconds,spread,radius}=>{
    for (who,label) in [(Waits::Anybody,"Passanten bleiben stehen"),(Waits::Sitting,"Passanten setzen sich"),(Waits::Gangsters,"Verbrecher bleiben stehen"),(Waits::Truck,"Anleger für den Bootstransporter"),(Waits::Boat,"Anleger für das Boot")]{ui.radio_value(waits,who,label);}
    if matches!(waits,Waits::Truck|Waits::Boat){ui.add(egui::DragValue::new(radius).prefix("Umkreis zum Anklicken ").speed(2.0).range(50.0..=2000.0).max_decimals(0));}
    else {
     turned|=ui.add(egui::DragValue::new(reach).prefix("Umkreis ").speed(1.0).range(10.0..=2000.0).max_decimals(0)).on_hover_text("Wer auf einem Weg so nah vorbeikommt, bleibt hier vielleicht stehen.").changed();
     ui.add(egui::Slider::new(chance,0.0..=1.0).text("bleiben stehen").custom_formatter(|v,_|format!("{:.0} %",v*100.0)));
     ui.horizontal(|ui|{ui.add(egui::DragValue::new(seconds).suffix(" s").speed(0.2).range(0.0..=600.0).max_decimals(1));ui.label("lang, mehr oder weniger um");ui.add(egui::DragValue::new(spread).suffix(" s").speed(0.2).range(0.0..=600.0).max_decimals(1));});
    }
   }
  }
  if turned{let flat=self.lines[i].line.points[0][2];Self::settle(&mut self.lines[i].line,&|_,_|flat);}
  if !self.idle(&before) {
   (self.lines[i].touched,self.changed)=(true,true);
   // A word typed or a number dragged is one change.
   if !matches!(undo.last(),Some(Undo::Line(last,..)) if *last==i){undo.push(before);}
  }
  let mut gone=false;
  ui.horizontal(|ui|{
   if self.point.is_some()&&self.lines[i].line.grows()&&ui.button("Punkt entfernen").on_hover_text("Entf").clicked(){undo.extend(self.remove());}
   if ui.button("Ganz entfernen").clicked(){self.point=None;gone=true;}
  });
  if gone{undo.push(self.state(i));(self.lines[i].gone,self.lines[i].touched,self.chosen,self.changed)=(true,true,None,true);}
 }
 /// Shows the map in the light of the hour it begins at.
 fn dial(&self,stage:&mut Stage){if let Some([hour,minute,second])=self.hour{stage.set_hour(f64::from(hour*3600+minute*60+second));}}
 /// The weather, the light, the hour, where the camera begins and the cameras of the scripts. Gives what is to be seen now.
 pub fn setting(&mut self,ui:&mut egui::Ui,stage:&mut Stage,undo:&mut Vec<Undo>)->Option<View>{
  let mut look=None;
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
  if let Some(was)=self.hour {
   ui.add_space(6.0);
   ui.strong("Uhrzeit am Anfang");
   let [mut hour,mut minute,second]=was;
   ui.horizontal(|ui|{ui.add(egui::DragValue::new(&mut hour).speed(0.1).range(0..=23));ui.label(":");ui.add(egui::DragValue::new(&mut minute).speed(0.3).range(0..=59).custom_formatter(|v,_|format!("{v:02.0}")));ui.label("Uhr");})
    .response.on_hover_text("Missionen beginnen um diese Zeit. Das freie Spiel hat eine eigene in seinen Einstellungen.");
   if [hour,minute,second]!=was {
    if !matches!(undo.last(),Some(Undo::Hour(_))){undo.push(Undo::Hour(self.hour));}
    (self.hour,self.timed,self.changed)=(Some([hour,minute,second]),true,true);
    self.dial(stage);
   }
  }
  ui.add_space(6.0);
  if self.scripted{ui.strong("Ziele");ui.label("Neben der Karte liegt ein selbst geschriebenes Skript. Es bleibt, wie es ist.");}
  else{
   let was=self.goals.clone();
   goals::show(ui,&mut self.goals,|name|stage.things().any(|thing|thing.is_named(name)));
   if self.goals!=was {
    if self.goals.is_some()!=was.is_some()||!matches!(undo.last(),Some(Undo::Goals(_))){undo.push(Undo::Goals(was));}
    (self.aimed,self.changed)=(true,true);
   }
  }
  self.score(ui,undo);
  ui.add_space(6.0);
  ui.strong("Startansicht");
  if ui.button("So wie jetzt").on_hover_text("Die Karte beginnt mit dem Bild, das gerade zu sehen ist.").clicked() {
   undo.push(Undo::View(self.view));
   (self.view,self.viewed,self.changed)=(Some(self.eye.look),true,true);
  }
  ui.add_space(6.0);
  ui.strong("Kameras");
  let before=self.cameras.clone();
  let (mut gone,mut set)=(None,false);
  egui::ScrollArea::vertical().id_source("cameras").max_height(240.0).show(ui,|ui|for (i,(name,view)) in self.cameras.iter_mut().enumerate() {
   ui.horizontal(|ui|{
    // Scripts find it by its name, which has only letters the map can hold and at least one of them.
    let was=name.clone();
    if ui.add(egui::TextEdit::singleline(name).char_limit(40).desired_width(80.0)).changed()&&(name.is_empty()||!name.bytes().all(|c|c.is_ascii_graphic())){*name=was;}
    if ui.small_button("Ansehen").clicked(){look=Some(*view);}
    if ui.small_button("So wie jetzt").clicked(){(*view,set)=(self.eye.look,true);}
    if ui.small_button("Entfernen").clicked(){(gone,set)=(Some(i),true);}
   });
  });
  if let Some(i)=gone{self.cameras.remove(i);}
  if self.cameras.len()<64&&ui.button("Neue Kamera").on_hover_text("Mit dem Bild, das gerade zu sehen ist. Skripte fahren sie unter ihrem Namen an.").clicked() {
   let name=(1..).map(|n|format!("cs{n}")).find(|name|!self.cameras.iter().any(|camera|camera.0.eq_ignore_ascii_case(name))).unwrap_or_default();
   self.cameras.push((name,self.eye.look));
   set=true;
  }
  if self.cameras!=before {
   (self.filmed,self.changed)=(true,true);
   // Only the letters of a name typed one after the other are one change.
   if set||!matches!(undo.last(),Some(Undo::Cameras(_))){undo.push(Undo::Cameras(before));}
  }
  look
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
 #[test] fn a_waiting_point_is_turned_and_moved_as_one(){
  let map=field();
  let mut sketch=Sketch::new(Path::new("nowhere"),&map);
  let camera=OrbitCamera{target:[0.0;3],yaw:0.0,pitch:1.5,distance:1000.0};
  sketch.eye=Eye{view_proj:camera.view_proj(1.0),size:[800.0;2],look:View::default()};
  let flat=|_:f32,_:f32|0.0;
  let spot=|sketch:&Sketch,x:f32,y:f32|{let at=sketch.eye.spot([x,y,0.0]).unwrap();[at.x,at.y]};
  let points=|sketch:&Sketch|sketch.drawing(&map).lines[0].points.clone();
  sketch.drawing=Some(Shape::Wait{waits:Waits::Anybody,reach:100.0,chance:1.0,seconds:5.0,spread:3.0,radius:100.0});
  let at=spot(&sketch,0.0,0.0);
  sketch.press(at,Some([0.0;3]),&flat);
  sketch.drag([30.0,0.0,0.0],&flat);
  sketch.release();
  assert_eq!((points(&sketch),sketch.drawing.is_some()),(vec![[0.0;3],[100.0,0.0,0.0]],false));
  // Its middle takes the direction along, and a click between the two sets no third point.
  sketch.press(at,Some([0.0;3]),&flat);
  sketch.drag([50.0,20.0,0.0],&flat);
  sketch.release();
  let between=spot(&sketch,100.0,20.0);
  sketch.press(between,Some([100.0,20.0,0.0]),&flat);
  sketch.release();
  assert_eq!(points(&sketch),[[50.0,20.0,0.0],[150.0,20.0,0.0]]);
 }
 #[test] fn a_scoring_is_written_once_its_shares_make_100(){
  let mut sketch=Sketch::new(Path::new("nowhere"),&field());
  sketch.count(&field(),&em4_formats::e4m_write::blank());
  assert_eq!((sketch.scoring,sketch.drawing(&field()).scoring),(Some([[0;3];7]),None));
  (sketch.scoring,sketch.scored)=(Some(SCORING),true);
  assert_eq!(sketch.drawing(&field()).scoring,Some(SCORING));
  sketch.scoring.as_mut().unwrap()[0][2]=30;
  assert_eq!(sketch.drawing(&field()).scoring,None);
 }
 #[test] fn a_new_fire_goes_to_the_map_where_it_was_set(){
  let mut sketch=Sketch::new(Path::new("nowhere"),&field());
  sketch.drawing=Some(Shape::Fire{reach:[100.0,250.0],material:"kazonka".into(),effects:flames(FLAMES[2].1)});
  sketch.press([0.0;2],Some([100.0,20.0,0.0]),&|_,_|7.0);
  sketch.release();
  let lines=sketch.drawing(&field()).lines;
  assert_eq!((lines.len(),&lines[0].points[..]),(1,&[[100.0,20.0,7.0]][..]));
  assert!(matches!(&lines[0].shape,Shape::Fire{effects,..} if effects.len()==2&&effects[1].large));
 }
 #[test] fn cameras_go_to_the_map_once_one_changed_and_come_back(){
  let mut map=field();
  let view=View{eye:[1.0,2.0,900.0],yaw:0.0,pitch:45.0};
  map.cameras=vec![("cs1".into(),view)];
  let mut sketch=Sketch::new(Path::new("nowhere"),&map);
  sketch.eye.look=View{eye:[5.0,6.0,700.0],..view};
  let (ctx,mut stage,mut undo)=(egui::Context::default(),Stage::default(),Vec::new());
  let _=ctx.run(egui::RawInput::default(),|ctx|{egui::CentralPanel::default().show(ctx,|ui|{assert!(sketch.setting(ui,&mut stage,&mut undo).is_none());});});
  assert!(undo.is_empty()&&sketch.drawing(&map).cameras.is_none());
  (sketch.cameras,sketch.filmed)=(Vec::new(),true);
  assert_eq!(sketch.drawing(&map).cameras,Some(Vec::new()));
  sketch.undo(&mut stage,Undo::Cameras(map.cameras.clone()));
  assert_eq!(sketch.drawing(&map).cameras,Some(map.cameras.clone()));
 }
 #[test] fn new_water_stands_below_its_rim_and_shows_once_let_go(){
  let mut map=field();
  map.liquids=vec![Liquid{name:"sea".into(),id:9,points:vec![[0.0,0.0,-30.0],[90.0,0.0,-30.0],[90.0,90.0,-30.0]],half_width:None,material:"Liquid1".into()}];
  let mut sketch=Sketch::new(Path::new("nowhere"),&map);
  assert!(sketch.wet().is_none());
  let slope=|x:f32,_:f32|x/10.0;
  sketch.drawing=Some(Shape::Water{level:0.0,half_width:None,look:"Liquid10".into()});
  for (x,y) in [(100.0,0.0),(200.0,0.0),(200.0,200.0)]{sketch.press([0.0;2],Some([x,y,0.0]),&slope);assert!(sketch.wet().is_none());sketch.release();}
  let now=sketch.wet().unwrap();
  assert_eq!((now.len(),&now[1].points[..]),(2,&[[100.0,0.0,6.0],[200.0,0.0,6.0],[200.0,200.0,6.0]][..]));
  assert!(sketch.wet().is_none());
  // The sea keeps its level, whatever the ground does under the point that is moved.
  sketch.stop();
  let sea=sketch.lines.iter().position(|drawn|drawn.line.name=="sea").unwrap();
  (sketch.chosen,sketch.point,sketch.held)=(Some(sea),Some(0),true);
  sketch.drag([-500.0,0.0,-50.0],&slope);
  sketch.release();
  assert_eq!(sketch.wet().unwrap()[0].points[0],[-500.0,0.0,-30.0]);
 }
 #[test] fn gates_go_to_the_map_all_together_and_only_once_one_changed(){
  let mut map=field();
  let gate=|x:f32,leaves:bool|Gate{leaves,medium:Medium::Land,position:[x,0.0,0.0],towards:[1.0,0.0,0.0],reach:400.0,kind:EVERYONE};
  map.gates=vec![gate(0.0,false),gate(-900.0,true)];
  let mut sketch=Sketch::new(Path::new("nowhere"),&map);
  let camera=OrbitCamera{target:[0.0;3],yaw:0.0,pitch:1.5,distance:1000.0};
  sketch.eye=Eye{view_proj:camera.view_proj(1.0),size:[800.0;2],look:View::default()};
  let flat=|_:f32,_:f32|0.0;
  assert!(sketch.drawing(&map).gates.is_none());
  // Pulled further away, the gathering point turns the gate and says how far one drives.
  let i=sketch.lines.iter().position(|drawn|drawn.line.gate().is_some()).unwrap();
  let undo=sketch.state(i);
  (sketch.chosen,sketch.point,sketch.held)=(Some(i),Some(1),true);
  sketch.drag([0.0,600.0,0.0],&flat);
  let changed=sketch.drawing(&map);
  let gates=changed.gates.unwrap();
  assert_eq!((gates[0].towards,gates[0].reach,&gates[1],changed.lines.len()),([0.0,1.0,0.0],600.0,&map.gates[1],0));
  sketch.undo(&mut Stage::default(),undo);
  assert_eq!(sketch.drawing(&map).gates.unwrap(),map.gates);
  // One taken away leaves the other.
  (sketch.chosen,sketch.point)=(Some(i),None);
  sketch.remove().unwrap();
  assert_eq!(sketch.drawing(&map).gates.unwrap(),map.gates[1..]);
 }
}
