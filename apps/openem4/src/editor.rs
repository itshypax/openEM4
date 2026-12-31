//! Changes a map: places, moves, turns and removes its objects. Nothing of the game is written; the changed map goes to a folder
//! of openEM4 and says which game or mod it belongs to.
use std::{collections::{BTreeSet,HashMap,HashSet},fs,path::{Path,PathBuf},sync::Arc};
use em4_formats::{e4m::{Map,View},e4m_draw,e4m_write::{self,Added,Edit,Moved},e4p_assembly,eft::{self,FloorTexture}};
use crate::{assets,goals::Goals,menu,sketch::{Eye,Sketch,Undo},scripts::{Stage,Thing,HOUSE,OBJECT,OPEN_HOUSE,PERSON,VEHICLE}};

/// How far one press of a key or a button turns, and lifts.
pub const TURN:f64=std::f64::consts::PI/12.0;
pub const LIFT:f64=5.0;
/// How many finds the list shows at once.
const LISTED:usize=300;
/// Half the size of what has no model, such as a flame, to click on.
const SPOT:f32=25.0;
/// The folders under `Prototypes`, what the player reads for them, and what kind the maps have for what is in them.
const SHELVES:[(&str,&str,i64);5]=[("Objects","Objekte",OBJECT),("Houses","Häuser",HOUSE),("OpenHouses","Begehbare Häuser",OPEN_HOUSE),("Vehicles","Fahrzeuge",VEHICLE),("Persons","Personen",PERSON)];

/// What takes one change back.
#[derive(Debug,PartialEq)]
enum Step {Moved(u64,[f64;3],[f64;9]),Added(u64),Gone(u64),Named(u64,String),Drawn(Undo),Floor(Floor),Lit(u64,Vec<u32>)}
/// The floor of the map: how the map names it, and the bytes of one the player brought.
#[derive(Clone,Debug,PartialEq)]
struct Floor {name:String,own:Option<Arc<Vec<u8>>>}
/// What the left button works on.
#[derive(Clone,Copy,PartialEq)]
enum Tool {Objects,Ground,Lines,Setting}
/// A prototype one can place.
#[derive(Clone,Debug,PartialEq)]
struct Ware {shelf:usize,label:String,prototype:String}
pub enum Act {Menu,Try(PathBuf),Look([f32;3]),See(View)}

pub struct Editor {
 root:PathBuf,
 /// The map as it was opened, which every saving starts from.
 bytes:Vec<u8>,
 file:PathBuf,
 /// The map of the game or mod it came from.
 home:PathBuf,
 pub chosen:Option<u64>,
 tool:Tool,
 pub sketch:Sketch,
 floor:Floor,
 floored:bool,
 /// The floors that come with the game and the mod.
 floors:Vec<String>,
 /// A floor the picture does not have yet.
 pub relaid:Option<FloorTexture>,
 /// What takes the drag back that is under way.
 dragged:Option<Undo>,
 /// Where on the ground the pointer is.
 pub aim:Option<[f32;3]>,
 /// What the next click on the ground places, and which way it faces.
 placing:Option<(Ware,[f64;9])>,
 /// Where the pointer took hold of what is chosen, from its middle, and where that was before.
 held:Option<([f64;2],[f64;3],[f64;9])>,
 undo:Vec<Step>,
 moved:BTreeSet<u64>,
 added:BTreeSet<u64>,
 gone:BTreeSet<u64>,
 named:BTreeSet<u64>,
 /// What was set on fire or put out.
 lit:BTreeSet<u64>,
 /// What the objects of the map covered as it was opened, and where they stood.
 boxes:HashMap<u64,([f32;6],[f64;3],[f64;9])>,
 /// The same for a prototype on its own, at the origin.
 sizes:HashMap<String,[f32;6]>,
 wares:Vec<Ware>,
 search:String,
 name:String,
 said:String,
 /// The file a click on saving would overwrite, once the player has been told.
 warned:Option<PathBuf>,
 saved:bool,
}

const UPRIGHT:[f64;9]=[1.0,0.0,0.0,0.0,1.0,0.0,0.0,0.0,1.0];
fn turned_by(rotation:&[f64;9],by:f64)->[f64;9]{
 let (sin,cos)=by.sin_cos();
 std::array::from_fn(|i|{
  let (row,column)=(i/3,i%3);
  match row{0=>cos*rotation[column]-sin*rotation[3+column],1=>sin*rotation[column]+cos*rotation[3+column],_=>rotation[i]}
 })
}
fn single(v:[f64;3])->[f32;3]{v.map(|v|v as f32)}
/// How far along a ray it enters a box, if it does.
fn enters(bounds:&[f32;6],origin:[f32;3],direction:[f32;3])->Option<f32>{
 let (mut near,mut far)=(0.0f32,f32::MAX);
 for i in 0..3 {
  if direction[i].abs()<1e-9{if !(bounds[i]..=bounds[i+3]).contains(&origin[i]){return None;}continue;}
  let (a,b)=((bounds[i]-origin[i])/direction[i],(bounds[i+3]-origin[i])/direction[i]);
  (near,far)=(near.max(a.min(b)),far.min(a.max(b)));
 }
 (near<=far).then_some(near)
}
/// All prototypes of the game and its mod, those of the mod in place of those of the same name.
fn wares(root:&Path)->Vec<Ware>{
 fn below(folder:&Path,path:&str,found:&mut Vec<String>){
  for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
   let name=entry.file_name().to_string_lossy().into_owned();
   let path=format!("{path}/{name}");
   if entry.file_type().is_ok_and(|kind|kind.is_dir()){below(&entry.path(),&path,found);}
   else if name.to_lowercase().ends_with(".e4p"){found.push(path);}
  }
 }
 let mut seen=HashSet::new();
 let mut out=Vec::new();
 for root in [Some(root.to_path_buf()),assets::base_data(root)].into_iter().flatten() {
  for (shelf,(folder,_,kind)) in SHELVES.iter().enumerate() {
   let Some(there)=assets::lookup_in_root(&root,&format!("Prototypes/{folder}")).or_else(||Some(root.join("Prototypes").join(folder)).filter(|there|there.is_dir())) else{continue};
   let mut found=Vec::new();
   below(&there,"",&mut found);
   for path in found {
    // The storeys and the walls of a house one can enter are files of their own next to it.
    if *kind==OPEN_HOUSE&&!path.to_lowercase().ends_with("_floor.e4p"){continue;}
    let prototype=format!("mod:Prototypes/{folder}{path}");
    if seen.insert(prototype.to_lowercase()){out.push(Ware{shelf,label:path[1..path.len()-4].to_string(),prototype});}
   }
  }
 }
 out.sort_by_key(|ware|(ware.shelf,ware.label.to_lowercase()));
 out
}

/// The names of all floors in the folders with the maps, those of the mod first.
fn floors(root:&Path)->Vec<String>{
 let base=assets::base_data(root).filter(|base|base!=root);
 let list=|folder:&Path,kind:&str|{
  let mut names:Vec<String>=fs::read_dir(folder.join("Maps")).into_iter().flatten().flatten().map(|entry|entry.file_name().to_string_lossy().into_owned())
   .filter(|name|name.is_ascii()&&name.to_lowercase().ends_with(".eft")).map(|name|format!("{kind}:Maps/{name}")).collect();
  names.sort_by_key(|name|name.to_lowercase());
  names
 };
 let mut out=list(root,"mod");
 if let Some(base)=base{out.extend(list(&base,"base"));}
 out
}

impl Editor {
 pub fn new(root:&Path,file:&Path,map:&Map,bytes:Vec<u8>)->Self{
  let own=menu::own_maps().is_some_and(|folder|file.starts_with(folder));
  let name=file.file_stem().map(|name|name.to_string_lossy().into_owned()).unwrap_or_default();
  let wares=wares(root);
  let mut sketch=Sketch::new(root,map);
  sketch.count(map,&bytes);
  if let Some(script)=assets::own_script(file).and_then(|file|fs::read(file).ok()){sketch.goals=Goals::read(&script);sketch.scripted=sketch.goals.is_none();}
  sketch.cast=[PERSON,VEHICLE].map(|kind|wares.iter().filter(|ware|SHELVES[ware.shelf].2==kind).map(|ware|(ware.label.clone(),ware.prototype.clone())).collect());
  let floor=Floor{name:map.floor_texture.clone(),own:assets::own_floor(file,&map.floor_texture).and_then(|file|fs::read(file).ok()).map(Arc::new)};
  Self{floor,floored:false,floors:floors(root),relaid:None,root:root.to_path_buf(),bytes,file:file.to_path_buf(),home:assets::home(file),chosen:None,tool:Tool::Objects,sketch,dragged:None,aim:None,placing:None,held:None,undo:Vec::new(),moved:BTreeSet::new(),added:BTreeSet::new(),gone:BTreeSet::new(),named:BTreeSet::new(),lit:BTreeSet::new(),
   boxes:map.objects.iter().map(|object|(u64::from(object.id),(object.bounds,object.position.map(f64::from),object.rotation.map(f64::from)))).collect(),
   sizes:HashMap::new(),wares,search:String::new(),name:if own{name}else{format!("{name} bearbeitet")},said:String::new(),warned:None,saved:true}
 }
 fn size(&mut self,prototype:&str)->[f32;6]{
  let root=&self.root;
  *self.sizes.entry(prototype.to_lowercase()).or_insert_with(||assets::extent(root,prototype).zip(assets::heights(root,prototype))
   .map_or([-SPOT,-SPOT,0.0,SPOT,SPOT,2.0*SPOT],|(ground,(low,high))|[ground[0],ground[1],low,ground[2],ground[3],high].map(|v|v as f32)))
 }
 /// What a thing covers now.
 fn bounds(&mut self,thing:&Thing)->[f32;6]{
  let now=(single(thing.position),thing.rotation.map(|v|v as f32));
  match self.boxes.get(&thing.id).filter(|known|known.0.iter().all(|v|v.abs()<1e6)) {
   Some((bounds,position,rotation)) if (position,rotation)==(&thing.position,&thing.rotation)=>*bounds,
   Some((bounds,position,rotation))=>e4m_write::turned(*bounds,(single(*position),rotation.map(|v|v as f32)),now),
   None=>{let size=self.size(&thing.prototype);e4m_write::turned(size,([0.0;3],UPRIGHT.map(|v|v as f32)),now)},
  }
 }
 /// Where the ring around what is chosen goes, and how wide it is.
 pub fn ring(&mut self,stage:&Stage)->Option<([f32;3],f32)>{
  match self.tool{Tool::Objects=>{},Tool::Ground=>return self.sketch.ring(self.aim),_=>return None}
  let thing=stage.thing(self.chosen?)?;
  let bounds=self.bounds(thing);
  Some(([(bounds[0]+bounds[3])/2.0,(bounds[1]+bounds[4])/2.0,bounds[2].max(single(thing.position)[2])],((bounds[3]-bounds[0]).hypot(bounds[4]-bounds[1])/2.0).clamp(15.0,4000.0)))
 }
 /// The object under the pointer: of those the ray meets ahead of the ground the smallest, so that a lamp is found under the
 /// roof of a petrol station.
 fn under(&mut self,stage:&Stage,origin:[f32;3],direction:[f32;3],ground:[f32;3])->Option<u64>{
  let reach=(0..3).map(|i|(ground[i]-origin[i])*direction[i]).sum::<f32>()/direction.iter().map(|d|d*d).sum::<f32>();
  let mut best:Option<(f32,u64)>=None;
  for thing in stage.things().filter(|thing|thing.placeable()&&thing.visible()) {
   if (0..2).any(|i|(single(thing.position)[i]-ground[i]).abs()>6000.0){continue;}
   if !self.boxes.contains_key(&thing.id)&&!self.added.contains(&thing.id){continue;}
   let bounds=self.bounds(thing);
   if enters(&bounds,origin,direction).is_none_or(|far|far>reach*1.001){continue;}
   let bulk=(0..3).map(|i|(bounds[i+3]-bounds[i]).max(1.0)).product();
   if best.is_none_or(|best|bulk<best.0){best=Some((bulk,thing.id));}
  }
  best.map(|best|best.1)
 }
 /// The left button goes down: places what is held ready, takes hold of what is chosen, or chooses.
 /// `at` is where the pointer is in the window, in points.
 pub fn press(&mut self,stage:&mut Stage,map:&Map,at:[f32;2],(origin,direction):([f32;3],[f32;3]),ground:Option<[f32;3]>,height:impl Fn(f32,f32)->f32){
  match self.tool {
   Tool::Objects=>{},
   Tool::Ground=>{self.aim=ground;if let Some(ground)=ground{self.sketch.dig(map,ground);}return;},
   Tool::Lines=>{self.dragged=self.sketch.press(at,ground,&height);return;},
   Tool::Setting=>return,
  }
  let Some(ground)=ground else{return};
  if let Some((ware,rotation))=self.placing.clone() {
   let id=stage.build(&ware.prototype,SHELVES[ware.shelf].2,ground.map(f64::from),rotation);
   self.added.insert(id);
   self.chosen=Some(id);
   self.done(Step::Added(id));
   return;
  }
  let hit=self.under(stage,origin,direction,ground);
  if hit.is_some()&&hit==self.chosen {
   if let Some(thing)=hit.and_then(|id|stage.thing(id)){self.held=Some(([thing.position[0]-f64::from(ground[0]),thing.position[1]-f64::from(ground[1])],thing.position,thing.rotation));}
  }
  self.chosen=hit;
 }
 /// The pointer moves with the button down. What is held keeps its height above the ground.
 pub fn drag(&mut self,stage:&mut Stage,ground:Option<[f32;3]>,height:impl Fn(f32,f32)->f32){
  self.aim=ground;
  if let Some(ground)=ground{self.sketch.drag(ground,&height);}
  let (Some(id),Some((from,..)),Some(ground))=(self.chosen,self.held,ground) else{return};
  let Some((was,rotation))=stage.thing(id).map(|thing|(thing.position,thing.rotation)) else{return};
  let (x,y)=(f64::from(ground[0])+from[0],f64::from(ground[1])+from[1]);
  let above=was[2]-f64::from(height(was[0] as f32,was[1] as f32));
  stage.shift(id,[x,y,f64::from(height(x as f32,y as f32))+above],rotation);
 }
 pub fn release(&mut self,stage:&mut Stage,map:&Map){
  self.sketch.release();
  let drawn=self.dragged.take().filter(|undo|!self.sketch.idle(undo)).or_else(||self.sketch.rest(stage,map));
  if let Some(undo)=drawn{self.done(Step::Drawn(undo));}
  let (Some(id),Some((_,position,rotation)))=(self.chosen,self.held.take()) else{return};
  if stage.thing(id).is_some_and(|thing|thing.position!=position){self.moved.insert(id);self.done(Step::Moved(id,position,rotation));}
 }
 fn done(&mut self,step:Step){self.undo.push(step);(self.saved,self.warned)=(false,None);self.said.clear();}
 fn put(&mut self,stage:&mut Stage,position:[f64;3],rotation:[f64;9]){
  let Some((id,was))=self.chosen.and_then(|id|Some((id,stage.thing(id)?))) else{return};
  let step=Step::Moved(id,was.position,was.rotation);
  // Dragging a number is one change, not one for each picture.
  if !matches!(self.undo.last(),Some(Step::Moved(last,..)) if *last==id&&self.moved.contains(&id)){self.done(step);}else{self.saved=false;}
  self.moved.insert(id);
  stage.shift(id,position,rotation);
 }
 fn rename(&mut self,stage:&mut Stage,id:u64,name:String){
  let Some(was)=stage.rename(id,name) else{return};
  // A word typed is one change, not one for each letter.
  if !matches!(self.undo.last(),Some(Step::Named(last,_)) if *last==id){self.done(Step::Named(id,was));}
  self.saved=false;
  self.named.insert(id);
 }
 pub fn turn(&mut self,stage:&mut Stage,by:f64){
  if self.tool!=Tool::Objects{return;}
  if let Some((_,rotation))=&mut self.placing{*rotation=turned_by(rotation,by);return;}
  if let Some((position,rotation))=self.chosen.and_then(|id|stage.thing(id)).map(|thing|(thing.position,turned_by(&thing.rotation,by))){self.put(stage,position,rotation);}
 }
 pub fn lift(&mut self,stage:&mut Stage,by:f64){
  if self.tool!=Tool::Objects{return;}
  if let Some(([x,y,z],rotation))=self.chosen.and_then(|id|stage.thing(id)).map(|thing|(thing.position,thing.rotation)){self.put(stage,[x,y,z+by],rotation);}
 }
 pub fn remove(&mut self,stage:&mut Stage){
  if self.tool==Tool::Lines{if let Some(undo)=self.sketch.remove(){self.done(Step::Drawn(undo));}return;}
  let Some(id)=self.chosen.take() else{return};
  stage.take_away(id);
  self.gone.insert(id);
  self.done(Step::Gone(id));
 }
 /// Holds another one like the chosen one ready.
 pub fn copy(&mut self,stage:&Stage){
  let Some(thing)=self.chosen.and_then(|id|stage.thing(id)) else{return};
  let Some(shelf)=SHELVES.iter().position(|shelf|shelf.2==thing.kind) else{return};
  self.placing=Some((Ware{shelf,label:thing.prototype.clone(),prototype:thing.prototype.clone()},thing.rotation));
 }

 pub fn drop_it(&mut self){if self.tool==Tool::Lines{self.sketch.stop();}else if self.placing.take().is_none(){self.chosen=None;}}
 /// Lays another floor. If it cannot be read, the old one stays.
 fn lay(&mut self,floor:Floor)->bool{
  let read=match &floor.own {
   Some(bytes)=>eft::parse(bytes),
   None=>assets::floor(&self.root,&self.file,&floor.name).ok_or_else(||std::io::ErrorKind::NotFound.into()).and_then(fs::read).and_then(|bytes|eft::parse(&bytes)),
  };
  match read {
   Ok(texture)=>{(self.relaid,self.floor,self.floored,self.saved)=(Some(texture),floor,true,false);true},
   Err(error)=>{self.said=format!("Dieser Boden lässt sich nicht lesen ({error}).");false},
  }
 }
 fn exchange(&mut self,floor:Floor){
  let before=self.floor.clone();
  if self.lay(floor){self.done(Step::Floor(before));}
 }
 /// Takes a floor or a picture of the player for the floor.
 fn bring(&mut self,file:&Path){
  let bytes=if file.extension().is_some_and(|kind|kind.eq_ignore_ascii_case("eft")){fs::read(file).map_err(|error|error.to_string())}else{
   assets::decode_image(file).and_then(|(width,height,pixels)|eft::from_picture(width,height,&pixels)
    .map_err(|_|format!("es hat {width} x {height} Bildpunkte, Breite und Höhe müssen aber Vielfache von {} und dürfen höchstens {} sein",eft::TILE_SIZE,eft::LARGEST)))
  };
  match bytes{Ok(bytes)=>self.exchange(Floor{name:String::new(),own:Some(Arc::new(bytes))}),Err(error)=>self.said=format!("Dieses Bild passt nicht als Boden: {error}.")}
 }
 fn ground(&mut self,ui:&mut egui::Ui){
  ui.separator();
  ui.strong("Boden");
  let short=|name:&str|{
   let file=name.rsplit(['/','\\']).next().unwrap_or(name).trim_end_matches(".eft").to_string();
   if name.starts_with("base:"){format!("{file} (Grundspiel)")}else{file}
  };
  let mut name=self.floor.name.clone();
  egui::ComboBox::from_id_source("floor").width(260.0).selected_text(if self.floor.own.is_some(){"Eigenes Bild".into()}else{short(&name)})
   .show_ui(ui,|ui|for floor in &self.floors{ui.selectable_value(&mut name,floor.clone(),short(floor));});
  if name!=self.floor.name{self.exchange(Floor{name,own:None});}
  ui.weak("Ein eigenes Bild zieht man als PNG, TGA oder JPG auf das Fenster. Oben ist Norden, und 512 Bildpunkte sind 51 Meter. Breite und Höhe müssen Vielfache von 512 sein, 8192 mal 8192 bedeckt die ganze Karte. Ein kleineres liegt in der Mitte und wiederholt sich.");
 }
 pub fn undo(&mut self,stage:&mut Stage){
  let Some(step)=self.undo.pop() else{return};
  self.saved=false;
  let step=match step{Step::Drawn(undo)=>return self.sketch.undo(stage,undo),step=>step};
  self.chosen=Some(match step {
   Step::Moved(id,position,rotation)=>{stage.shift(id,position,rotation);id},
   Step::Added(id)=>{stage.take_away(id);self.added.remove(&id);self.chosen=None;return;},
   Step::Named(id,name)=>{stage.rename(id,name);id},
   Step::Lit(id,burning)=>{stage.set_alight(id,&burning);id},
   Step::Gone(id)=>{stage.bring_back(id);self.gone.remove(&id);id},
   Step::Floor(floor)=>{self.lay(floor);return;},
   Step::Drawn(_)=>return,
  });
 }
 /// What has changed about the map, as its file is told.
 fn edit(&mut self,stage:&mut Stage)->Edit{
  let alight=|stage:&mut Stage,id:u64|stage.hearths(id).into_iter().filter(|place|place.1).map(|place|place.0).collect::<Vec<u32>>();
  let number=|id:&u64|u32::try_from(*id).ok();
  let mut edit=Edit{gone:self.gone.iter().filter(|id|self.boxes.contains_key(id)).filter_map(number).collect(),..Edit::default()};
  for (id,thing) in self.moved.iter().filter(|id|self.boxes.contains_key(id)).filter_map(|id|Some((number(id)?,stage.thing(*id)?))) {
   edit.moved.push(Moved{id,position:single(thing.position),rotation:thing.rotation.map(|v|v as f32)});
  }
  edit.named=self.named.iter().filter(|id|self.boxes.contains_key(id)).filter_map(|id|Some((number(id)?,stage.thing(*id)?.name.clone()))).collect();
  edit.burning=self.lit.iter().filter(|id|self.boxes.contains_key(id)&&!self.gone.contains(id)).filter_map(|id|Some((number(id)?,alight(stage,*id)))).collect();
  for id in self.added.clone() {
   let burning=alight(stage,id);
   let Some(thing)=stage.thing(id) else{continue};
   let bytes=assets::resolve_game_ref(&self.root,&thing.prototype).and_then(|path|fs::read(path).ok()).unwrap_or_default();
   edit.added.push(Added{kind:thing.kind as u32,name:thing.name.clone(),prototype:thing.prototype.clone(),position:single(thing.position),rotation:thing.rotation.map(|v|v as f32),
    bounds:self.bounds(thing),terrain:e4p_assembly::terrain(&bytes).unwrap_or(0),flags:e4p_assembly::flags(&bytes),role:e4p_assembly::role(&bytes).unwrap_or(1),
    animation:e4p_assembly::default_animation(&bytes).unwrap_or_else(||"none".into()),fires:e4p_assembly::fire_children(&bytes).into_iter().map(|fire|fire.id).collect(),burning});
  }
  edit
 }
 /// Writes the map into the folder for the player's own, and which game or mod it belongs to next to it.
 fn save(&mut self,stage:&mut Stage,map:&Map,folder:&Path)->Result<(),String>{
  let name:String=self.name.trim().chars().map(|c|if c.is_control()||"<>:\"/\\|?*".contains(c){'_'}else{c}).collect();
  if name.trim_matches('.').is_empty(){return Err("Die Karte braucht einen Namen.".into());}
  let file=folder.join(format!("{name}.e4m"));
  if file.exists()&&file!=self.file&&self.warned.as_ref()!=Some(&file) {
   self.warned=Some(file);
   return Err(format!("Es gibt schon eine Karte \"{name}\". Noch einmal auf Speichern überschreibt sie."));
  }
  let edit=self.edit(stage);
  let mut drawing=self.sketch.drawing(map);
  let beside=assets::floor_beside(&file);
  if self.floor.own.is_some(){self.floor.name=format!("mod:Maps/{}",beside.file_name().unwrap_or_default().to_string_lossy());}
  drawing.floor=(self.floored||self.floor.own.is_some()).then(||self.floor.name.clone());
  let (map,_)=e4m_draw::redraw(&self.bytes,&drawing).and_then(|bytes|e4m_write::rewrite(&bytes,&edit)).map_err(|error|format!("Die Karte lässt sich nicht schreiben ({error})."))?;
  let new_file=folder.join("new.tmp");
  let script=if self.sketch.aimed{self.sketch.goals.as_ref().map(|goals|goals.script().into_bytes())}else{assets::own_script(&self.file).and_then(|file|fs::read(file).ok())};
  let write=||{
   fs::create_dir_all(folder)?;
   let kept=file.with_extension("script");
   match &script {
    Some(script)=>{fs::write(&new_file,script)?;fs::rename(&new_file,kept)?;},
    None if kept.exists()=>fs::remove_file(kept)?,
    None=>{},
   }
   if let Some(floor)=&self.floor.own{fs::write(&new_file,&**floor)?;fs::rename(&new_file,&beside)?;}
   fs::write(&new_file,map)?;
   fs::write(file.with_extension("root"),format!("{}\n{}\n",self.root.display(),self.home.display()))?;
   fs::rename(&new_file,&file)
  };
  write().map_err(|error|format!("Die Karte lässt sich nicht speichern ({error})."))?;
  (self.file,self.saved,self.warned,self.sketch.aimed)=(file,true,None,false);
  Ok(())
 }
 fn keep(&mut self,stage:&mut Stage,map:&Map)->bool{
  let kept=menu::own_maps().ok_or_else(||"Es gibt keinen Ordner für eigene Karten.".to_string()).and_then(|folder|self.save(stage,map,&folder));
  let good=kept.is_ok();
  self.said=kept.map_or_else(|error|error,|()|"Gespeichert. Die Karte steht im Hauptmenü unter Eigene Karten.".into());
  good
 }
 pub fn say(&mut self,what:String){self.said=what;}
 pub fn draw(&mut self,ctx:&egui::Context,stage:&mut Stage,map:&Map,eye:Eye)->Option<Act>{
  let mut act=None;
  if let Some(file)=ctx.input(|input|input.raw.dropped_files.iter().find_map(|file|file.path.clone())){self.tool=Tool::Ground;self.bring(&file);}
  if self.tool==Tool::Lines{self.sketch.show(ctx,eye);}else{self.sketch.see(eye);}
  egui::SidePanel::right("editor").resizable(false).exact_width(340.0).show(ctx,|ui|{
   ui.add_space(8.0);
   ui.heading("Karte bearbeiten");
   ui.add(egui::TextEdit::singleline(&mut self.name).hint_text("Name der Karte").char_limit(60).desired_width(f32::INFINITY));
   ui.horizontal(|ui|{
    if ui.button("Speichern").on_hover_text("Strg+S").clicked(){self.keep(stage,map);}
    if ui.button("Speichern und spielen").clicked()&&self.keep(stage,map){act=Some(Act::Try(self.file.clone()));}
    if ui.add_enabled(!self.undo.is_empty(),egui::Button::new("Rückgängig")).on_hover_text("Strg+Z").clicked(){self.undo(stage);}
   });
   ui.menu_button("Zum Hauptmenü",|ui|{
    if !self.saved{ui.label("Die Änderungen sind nicht gespeichert.");}
    if ui.button(if self.saved{"Verlassen"}else{"Verwerfen und verlassen"}).clicked(){act=Some(Act::Menu);}
   });
   if !self.said.is_empty(){ui.label(&self.said);}
   ui.separator();
   ui.horizontal(|ui|for (tool,label) in [(Tool::Objects,"Objekte"),(Tool::Ground,"Gelände"),(Tool::Lines,"Flächen und Wege"),(Tool::Setting,"Karte")] {
    if ui.selectable_label(self.tool==tool,label).clicked()&&self.tool!=tool{self.sketch.stop();self.placing=None;self.tool=tool;}
   });
   ui.separator();
   // The last change goes along, since typing and dragging go on with it.
   let mut drawn:Vec<Undo>=self.undo.pop_if(|step|matches!(step,Step::Drawn(_))).and_then(|step|if let Step::Drawn(undo)=step{Some(undo)}else{None}).into_iter().collect();
   match self.tool {
    Tool::Objects=>{},
    Tool::Ground=>self.sketch.tools(ui),
    Tool::Lines=>if let Some(at)=self.sketch.list(ui,&mut drawn){act=Some(Act::Look(at));},
    Tool::Setting=>if let Some(view)=egui::ScrollArea::vertical().auto_shrink([false;2]).show(ui,|ui|self.sketch.setting(ui,stage,&mut drawn)).inner{act=Some(Act::See(view));},
   }
   self.undo.extend(drawn.into_iter().map(Step::Drawn));
   if std::mem::take(&mut self.sketch.changed){(self.saved,self.warned)=(false,None);self.said.clear();}
   if self.tool==Tool::Ground{self.ground(ui);}
   if self.tool==Tool::Objects {
    self.about(ui,stage);
    ui.separator();
    self.shop(ui);
   }
  });
  act
 }
 /// The chosen object with its numbers.
 fn about(&mut self,ui:&mut egui::Ui,stage:&mut Stage){
  let Some((id,name,prototype,position,rotation))=self.chosen.and_then(|id|stage.thing(id)).map(|thing|(thing.id,thing.name.clone(),thing.prototype.clone(),thing.position,thing.rotation)) else {
   ui.weak("Ein Klick wählt ein Objekt aus, ein zweiter hält es zum Verschieben fest.");
   return;
  };
  let title=stage.title(id);
  ui.strong(if title.is_empty()||title=="Unnamed"{prototype.rsplit('/').next().unwrap_or(&prototype).to_string()}else{title});
  ui.weak(prototype.trim_start_matches("mod:Prototypes/"));
  let mut called=name.clone();
  ui.horizontal(|ui|{
   ui.label("Name");
   ui.add(egui::TextEdit::singleline(&mut called).char_limit(60).desired_width(f32::INFINITY)).on_hover_text("Unter diesem Namen finden Skripte das Objekt.");
  });
  if called!=name{self.rename(stage,id,called);}
  let (mut place,mut angle)=(position,rotation[3].atan2(rotation[0]).to_degrees());
  ui.horizontal(|ui|for (label,value) in ["x","y","z"].into_iter().zip(&mut place){ui.add(egui::DragValue::new(value).prefix(format!("{label} ")).speed(1.0).max_decimals(1));});
  ui.horizontal(|ui|{
   ui.add(egui::DragValue::new(&mut angle).prefix("Winkel ").suffix("°").speed(1.0).max_decimals(1));
   for (label,by) in [("15° links",TURN),("15° rechts",-TURN)]{if ui.button(label).clicked(){angle+=by.to_degrees();}}
  });
  let by=angle.to_radians()-rotation[3].atan2(rotation[0]);
  if place!=position||by.abs()>1e-6{self.put(stage,place,turned_by(&rotation,by));}
  let hearths=stage.hearths(id);
  if !hearths.is_empty() {
   let mut burns=hearths.iter().any(|place|place.1);
   if ui.checkbox(&mut burns,"Brennt am Anfang").changed() {
    let pick=|all:bool|hearths.iter().filter(|place|all||place.1).map(|place|place.0).collect::<Vec<u32>>();
    stage.set_alight(id,&if burns{pick(true)}else{Vec::new()});
    self.lit.insert(id);
    self.done(Step::Lit(id,pick(false)));
   }
  }
  ui.horizontal(|ui|{
   if ui.button("Kopieren").on_hover_text("Strg+D").clicked(){self.copy(stage);}
   if ui.button("Entfernen").on_hover_text("Entf").clicked(){self.remove(stage);}
  });
  ui.weak("R und Umschalt+R drehen, Bild auf und Bild ab heben und senken.");
 }
 /// What there is to place.
 fn shop(&mut self,ui:&mut egui::Ui){
  ui.strong("Objekt setzen");
  if let Some((ware,_))=&self.placing{ui.label(format!("{}: ein Klick auf die Karte setzt es, Esc beendet.",ware.label));}
  ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("Suchen, etwa hydrant oder tree").desired_width(f32::INFINITY));
  let words:Vec<String>=self.search.to_lowercase().split_whitespace().map(str::to_string).collect();
  egui::ScrollArea::vertical().auto_shrink([false;2]).show(ui,|ui|{
   for (shelf,(_,title,_)) in SHELVES.iter().enumerate() {
    let found:Vec<&Ware>=self.wares.iter().filter(|ware|ware.shelf==shelf&&words.iter().all(|word|ware.label.to_lowercase().contains(word))).collect();
    if found.is_empty(){continue;}
    egui::CollapsingHeader::new(format!("{title} ({})",found.len())).id_source(shelf).open((!words.is_empty()).then_some(true)).show(ui,|ui|{
     for ware in found.iter().take(LISTED) {
      let ready=self.placing.as_ref().is_some_and(|placing|placing.0==**ware);
      if ui.selectable_label(ready,&ware.label).clicked(){self.placing=(!ready).then(||((*ware).clone(),UPRIGHT));}
     }
     if found.len()>LISTED{ui.weak(format!("{} weitere, die Suche grenzt sie ein.",found.len()-LISTED));}
    });
   }
  });
 }
 /// The keys of the editor. Gives whether one was meant for it.
 pub fn key(&mut self,stage:&mut Stage,map:&Map,code:winit::keyboard::KeyCode,control:bool,shift:bool)->bool{
  use winit::keyboard::KeyCode as Key;
  match code {
   Key::KeyS if control=>{self.keep(stage,map);},
   Key::KeyZ if control=>self.undo(stage),
   Key::KeyD if control=>self.copy(stage),
   Key::KeyR=>self.turn(stage,if shift{-TURN}else{TURN}),
   Key::PageUp=>self.lift(stage,LIFT),
   Key::PageDown=>self.lift(stage,-LIFT),
   Key::Delete=>self.remove(stage),
   Key::Escape|Key::Enter=>self.drop_it(),
   _=>return false,
  }
  true
 }
}

#[cfg(test)]
mod tests {
 use super::*;
 #[test] fn a_ray_finds_the_box_it_goes_through(){
  let bounds=[-10.0,-10.0,0.0,10.0,10.0,20.0];
  assert_eq!(enters(&bounds,[0.0,0.0,100.0],[0.0,0.0,-1.0]),Some(80.0));
  assert_eq!(enters(&bounds,[30.0,0.0,100.0],[0.0,0.0,-1.0]),None);
  assert_eq!(enters(&bounds,[-50.0,0.0,10.0],[2.0,0.0,0.0]),Some(20.0));
 }
 #[test] fn a_picture_becomes_the_floor_of_a_kept_map_and_can_be_taken_back(){
  let folder=std::env::temp_dir().join(format!("openem4-floor-{}",std::process::id()));
  fs::create_dir_all(folder.join("Data/Maps")).unwrap();
  let own=folder.join("own");
  let bytes=e4m_write::empty();
  let map=em4_formats::e4m::parse(&bytes).unwrap();
  let picture=folder.join("street.png");
  image::RgbImage::from_pixel(512,1024,image::Rgb([200,40,40])).save(&picture).unwrap();
  fs::write(folder.join("Data/Maps/m01.eft"),eft::from_picture(512,512,&[90;512*512*4]).unwrap()).unwrap();
  let mut editor=Editor::new(&folder.join("Data"),&folder.join("Data/Maps/süd.e4m"),&map,bytes);
  assert_eq!(editor.floors,["mod:Maps/m01.eft"]);
  let mut stage=Stage::default();
  editor.exchange(Floor{name:"mod:Maps/m01.eft".into(),own:None});
  let ctx=egui::Context::default();
  let dropped=egui::RawInput{dropped_files:vec![egui::DroppedFile{path:Some(picture.clone()),..Default::default()}],..Default::default()};
  let _=ctx.run(dropped,|ctx|{editor.draw(ctx,&mut stage,&map,Eye::default());});
  assert_eq!(editor.relaid.as_ref().map(|floor|(floor.tiles_x,floor.tiles_y)),Some((1,2)));
  editor.bring(&folder.join("missing.png"));
  assert!(editor.floor.own.is_some()&&!editor.said.is_empty());
  assert_eq!(editor.save(&mut stage,&map,&own),Ok(()));
  let file=editor.file.clone();
  let bytes=fs::read(&file).unwrap();
  let kept=em4_formats::e4m::parse(&bytes).unwrap();
  assert_eq!(kept.floor_texture,"mod:Maps/sfcd bearbeitet_floor.eft");
  assert_eq!(assets::floor(&folder.join("Data"),&file,&kept.floor_texture),Some(assets::floor_beside(&file)));
  // Opened again it still has its floor, also under another name.
  let mut again=Editor::new(&folder.join("Data"),&file,&kept,bytes);
  again.name="west".into();
  assert_eq!(again.save(&mut stage,&kept,&own),Ok(()));
  assert!(own.join("west_floor.eft").is_file());
  editor.undo(&mut stage);
  assert_eq!((editor.floor.name.as_str(),editor.floor.own.is_some(),editor.relaid.as_ref().map(|floor|floor.tiles_y)),("mod:Maps/m01.eft",false,Some(1)));
  let _=fs::remove_dir_all(&folder);
 }
 #[test] fn a_changed_map_is_kept_and_reads_as_it_was_shown(){
  let folder=std::env::temp_dir().join(format!("openem4-editor-{}",std::process::id()));
  let (bytes,ids)=e4m_write::rewrite(&em4_formats::e4m_write::empty(),&Edit{added:["lamp","bench"].map(|name|Added{kind:2,name:name.into(),prototype:format!("mod:Prototypes/Objects/Street/{name}.e4p"),
   position:[10.0,20.0,3.0],rotation:UPRIGHT.map(|v|v as f32),bounds:[0.0,10.0,3.0,20.0,30.0,13.0],terrain:0,flags:0,role:0,animation:"none".into(),fires:Vec::new(),burning:Vec::new()}).to_vec(),..Edit::default()}).unwrap();
  let map=em4_formats::e4m::parse(&bytes).unwrap();
  let mut stage=Stage::default();
  for object in &map.objects{stage.add(Thing::new(object.id.into(),&object.name,&object.prototype,OBJECT,object.position.map(f64::from)));}
  let mut editor=Editor::new(&folder,&folder.join("test.e4m"),&map,bytes);
  let (origin,down)=([12.0,22.0,500.0],[0.0,0.0,-1.0]);
  // The first click chooses, the second holds.
  editor.chosen=Some(ids[0].into());
  let flat=|_:f32,_:f32|0.0;
  editor.press(&mut stage,&map,[0.0;2],(origin,down),Some([12.0,22.0,0.0]),flat);
  editor.drag(&mut stage,Some([112.0,22.0,0.0]),|_,_|0.0);
  editor.release(&mut stage,&map);
  assert_eq!(stage.thing(ids[0].into()).unwrap().position,[110.0,20.0,3.0]);
  for name in ["l","la"]{editor.rename(&mut stage,ids[0].into(),name.into());}
  editor.chosen=Some(ids[1].into());
  editor.remove(&mut stage);
  editor.placing=Some((Ware{shelf:4,label:"man".into(),prototype:"mod:Prototypes/Persons/Civil/man.e4p".into()},UPRIGHT));
  editor.press(&mut stage,&map,[0.0;2],(origin,down),Some([-50.0,0.0,0.0]),flat);
  editor.turn(&mut stage,TURN);
  editor.placing=None;
  editor.turn(&mut stage,TURN*6.0);
  assert_eq!(editor.save(&mut stage,&map,&folder),Ok(()));
  let kept=em4_formats::e4m::parse(&fs::read(&editor.file).unwrap()).unwrap();
  let found:Vec<_>=kept.objects.iter().map(|object|(object.kind,object.position.map(|v|v.round()))).collect();
  assert_eq!(found,[(16,[-50.0,0.0,0.0]),(2,[110.0,20.0,3.0])]);
  assert_eq!(kept.objects[1].name,"la");
  // Goals go along under every name, a script written by hand too, and without goals none is left.
  let script=editor.file.with_extension("script");
  assert!(!script.exists());
  (editor.sketch.goals,editor.sketch.aimed)=(Some(Goals::default()),true);
  assert_eq!(editor.save(&mut stage,&map,&folder),Ok(()));
  assert_eq!(Goals::read(&fs::read(&script).unwrap()),Some(Goals::default()));
  fs::write(&script,"// by hand").unwrap();
  let mut again=Editor::new(&folder,&editor.file,&map,editor.bytes.clone());
  assert!(again.sketch.scripted);
  again.name="other".into();
  assert_eq!(again.save(&mut stage,&map,&folder),Ok(()));
  assert_eq!(fs::read_to_string(folder.join("other.script")).unwrap(),"// by hand");
  (editor.sketch.goals,editor.sketch.aimed)=(None,true);
  assert_eq!(editor.save(&mut stage,&map,&folder),Ok(()));
  assert!(!script.exists());
  assert!((kept.objects[0].rotation[3]-1.0).abs()<1e-5&&kept.objects[1].bounds[0]==100.0);
  assert_eq!((assets::data_root(&editor.file),assets::map_name(&editor.file)),(Ok(folder.clone()),"test".into()));
  // Turned back, taken away again and brought back.
  for _ in 0..5{editor.undo(&mut stage);}
  assert_eq!(stage.thing(ids[0].into()).unwrap().name,"lamp");
  assert_eq!((stage.thing(ids[0].into()).unwrap().position[0],stage.things().count(),editor.undo.len()),(10.0,2,0));
  fs::remove_dir_all(folder).unwrap();
 }
}
