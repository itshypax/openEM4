//! Locating and loading game assets below `Data/` or `Mods/<name>/`. Never writes.
use std::{collections::{HashMap,HashSet},fs,path::{Path,PathBuf},sync::{atomic::{AtomicUsize,Ordering},Arc,RwLock},time::{Duration,Instant}};
use em4_formats::{dds,e4p_assembly::{self,Attachment},skeletal,v3o_mesh::{self,Frame,Mesh,Shine,Vertex},v3o_packed};

fn is_mod_root(root:&Path)->bool{
 root.parent().and_then(|p|p.file_name()).is_some_and(|n|n.to_string_lossy().eq_ignore_ascii_case("Mods"))
}
/// The original game's `Data` directory that a mod falls back to.
pub fn base_data(root:&Path)->Option<PathBuf>{
 if !is_mod_root(root){return Some(root.to_path_buf());}
 let base=root.parent()?.parent()?.join("Data");
 base.is_dir().then_some(base)
}
/// What stands next to a map the player changed: the folder of the game or mod it belongs to, and the map it came from.
fn origin(map:&Path)->Option<(PathBuf,PathBuf)>{
 let text=fs::read_to_string(map.with_extension("root")).ok()?;
 let mut lines=text.lines();
 Some((lines.next()?.into(),lines.next()?.into()))
}
/// The map of the game or mod a map is or came from. The pictures that belong to it lie next to that one.
pub fn home(map:&Path)->PathBuf{origin(map).map_or_else(||map.to_path_buf(),|origin|origin.1)}
/// Where a map of the player keeps a floor of its own. The name has only letters the map can hold.
pub fn floor_beside(map:&Path)->PathBuf{
 let name:String=map.file_stem().unwrap_or_default().to_string_lossy().chars().map(|c|if c.is_ascii_alphanumeric()||" _-.".contains(c){c.to_string()}else{format!("{:x}",c as u32)}).collect();
 map.with_file_name(format!("{name}_floor.eft"))
}
/// That file, if the map names it and it is there.
pub fn own_floor(map:&Path,reference:&str)->Option<PathBuf>{
 let file=floor_beside(map);
 (origin(map).is_some()&&file.file_name()?.to_str()?==reference.rsplit(['/','\\']).next()?&&file.is_file()).then_some(file)
}
/// The script the player gave a map of his own.
pub fn own_script(map:&Path)->Option<PathBuf>{
 let file=map.with_extension("script");
 (origin(map).is_some()&&file.is_file()).then_some(file)
}
/// The file with the floor of a map.
pub fn floor(root:&Path,map:&Path,reference:&str)->Option<PathBuf>{
 own_floor(map,reference).or_else(||resolve_game_ref(root,reference)).or_else(||Some(home(map).with_extension("eft")).filter(|file|file.is_file()))
}
/// The name of a map its scripts go by.
pub fn map_name(map:&Path)->String{home(map).file_stem().map(|name|name.to_string_lossy().into_owned()).unwrap_or_default()}
pub fn data_root(path:&Path)->Result<PathBuf,String>{
 if let Some((root,_))=origin(path){return Ok(root);}
 // Standalone games use Data/, while mods live under Mods/<mod name>/.
 for ancestor in path.ancestors(){
  let Some(name)=ancestor.file_name()else{continue};
  if name.to_string_lossy().eq_ignore_ascii_case("Data"){return Ok(ancestor.to_path_buf());}
  if is_mod_root(ancestor){return Ok(ancestor.to_path_buf());}
 }
 Err("file must be inside Data/ or Mods/<mod name>/".into())
}
/// The folder with the texts of a game or a mod. Mods from elsewhere bring only the English ones.
pub fn language(data:&Path)->&'static str{if !data.join("Lang/de").is_dir()&&data.join("Lang/en").is_dir(){"Lang/en"}else{"Lang/de"}}
/// Does the same with each of these on all cores and gives what came of it in their order.
pub fn on_all_cores<T:Sync,R:Send>(items:&[T],work:impl Fn(&T)->R+Sync)->Vec<R>{
 let next=AtomicUsize::new(0);
 let mut done:Vec<(usize,R)>=std::thread::scope(|scope|{
  let one=||{let mut done=Vec::new();while let Some((i,item))=Some(next.fetch_add(1,Ordering::Relaxed)).and_then(|i|Some((i,items.get(i)?))){done.push((i,work(item)));}done};
  let workers:Vec<_>=(0..std::thread::available_parallelism().map_or(1,usize::from).min(items.len())).map(|_|scope.spawn(one)).collect();
  workers.into_iter().flat_map(|worker|worker.join().unwrap()).collect()
 });
 done.sort_by_key(|(i,_)|*i);
 done.into_iter().map(|(_,result)|result).collect()
}
/// What lies in a folder of the game, by the names in small letters: each with whether it is a folder, and when it was listed.
/// Mods spell half of their files otherwise than they name them, and to ask the disk for each of thousands takes seconds.
struct Listed{names:HashMap<String,(PathBuf,bool)>,at:Instant}
fn listed(folder:&Path)->Arc<Listed>{
 static KNOWN:RwLock<Option<HashMap<PathBuf,Arc<Listed>>>>=RwLock::new(None);
 if let Some(list)=KNOWN.read().unwrap().as_ref().and_then(|known|known.get(folder)){return list.clone();}
 let names=fs::read_dir(folder).into_iter().flatten().flatten().map(|entry|(entry.file_name().to_string_lossy().to_lowercase(),(entry.path(),entry.file_type().is_ok_and(|kind|kind.is_dir())))).collect();
 let list=Arc::new(Listed{names,at:Instant::now()});
 KNOWN.write().unwrap().get_or_insert_default().insert(folder.to_path_buf(),list.clone());
 list
}
/// For how long a list is believed, which is about while a map loads. After that the disk has the last word, as files come and go.
/// Tests change theirs all the time.
const LISTED:Duration=Duration::from_secs(if cfg!(test){0}else{20});
pub fn lookup_in_root(root:&Path,relative:&str)->Option<PathBuf>{
 if relative.split('/').any(|c|c==".."||c.contains(':')){return None;}
 if let Some((_,file))=relative.split_at_checked(8).filter(|(folder,_)|folder.eq_ignore_ascii_case("Lang/de/")&&language(root)=="Lang/en"){return lookup_in_root(root,&format!("Lang/en/{file}"));}
 let (mut current,mut folder,mut old)=(root.to_path_buf(),true,false);
 for component in relative.split('/').filter(|component|!component.is_empty()&&*component!=".") {
  let list=listed(&current);
  old|=list.at.elapsed()>LISTED;
  let Some((path,is_folder))=list.names.get(&component.to_lowercase()) else{return old.then(||root.join(relative)).filter(|file|file.is_file())};
  (current,folder)=(path.clone(),*is_folder);
 }
 (!folder).then_some(current).filter(|file|!old||file.is_file())
}
pub fn resolve_game_ref(root:&Path,reference:&str)->Option<PathBuf>{
 // `base:` is the original game, also for a mod that has a file of that name.
 if let Some(reference)=reference.strip_prefix("base:"){return resolve_game_ref(&base_data(root)?,reference);}
 let reference=reference.strip_prefix("mod:").unwrap_or(reference).trim_start_matches('/');
 let relative=reference.replace('\\',"/");
 if relative.is_empty()||relative.contains(':'){return None;}
 // Prefer mod overrides, falling back to original Data when an asset is not bundled.
 if let Some(path)=lookup_in_root(root,&relative){return Some(path);}
 if is_mod_root(root){return lookup_in_root(&base_data(root)?,&relative);}
 None
}
/// `folder/relative` as a path below `root` with `..` resolved; None if it leaves the root.
fn below_root(root:&Path,folder:&Path,relative:&str)->Option<String>{
 let mut parts:Vec<String>=folder.strip_prefix(root).ok()?.components().map(|c|c.as_os_str().to_string_lossy().into_owned()).collect();
 for part in relative.split('/'){
  match part {""|"."=>{},".."=>{parts.pop()?;},name=>parts.push(name.to_string())}
 }
 Some(parts.join("/"))
}
/// Texture names in models are file names relative to the model, `mod:` references or absolute paths.
pub fn resolve_texture(model_path:&Path,filename:&str)->Option<PathBuf>{
 let requested=filename.trim().replace('\\',"/");
 if requested.is_empty(){return None;}
 let path=Path::new(&requested);
 if path.is_absolute(){return path.is_file().then(||path.to_path_buf());}
 let root=data_root(model_path).ok();
 if let Some(game_ref)=requested.strip_prefix("mod:"){return resolve_game_ref(root.as_deref()?,game_ref);}
 let beside=match (&root,model_path.parent()){
  // Through the root, so a mod model also finds a texture that only the original game ships.
  (Some(root),Some(folder))=>below_root(root,folder,&requested).and_then(|r|resolve_game_ref(root,&r)),
  (None,Some(folder))=>lookup_in_root(folder,&requested),
  _=>None,
 };
 beside.or_else(||resolve_game_ref(root.as_deref()?,&requested))
  // Many original house and object textures live in the flat basedata folder.
  .or_else(||lookup_in_root(&base_data(root.as_deref()?)?.join("basedata"),path.file_name()?.to_str()?))
}
/// A file as it was before it was packed. Mods pack textures and scripts the way the game packs its models.
pub fn read(path:&Path)->std::io::Result<Vec<u8>>{
 let bytes=fs::read(path)?;
 if bytes.starts_with(&v3o_packed::MAGIC.to_le_bytes()){v3o_packed::unpack_resource(&bytes)}else{Ok(bytes)}
}
/// A picture for the renderer. Blocks are kept as they are, which takes a quarter of the memory of pixels or less.
#[derive(Debug,Clone,PartialEq)]
pub enum Picture {
 Pixels(u32,u32,Vec<u8>),
 /// With whether a surface that wears it is drawn blended, and whether it can be seen through nowhere.
 Blocks(dds::Blocks,bool,bool),
}
/// From how many pixels on a picture is packed that is not. Mods bring hundreds of PNG files, which took 8 GB of a graphics card;
/// a sign or an icon loses more by it than it saves.
const LARGE:usize=1<<14;
pub fn picture(path:&Path)->Result<Picture,String>{
 let bytes=read(path).map_err(|e|e.to_string())?;
 let (width,height,pixels)=decode(path,&bytes)?;
 let (blended,opaque)=(em4_render::world::blended(&pixels),pixels.chunks_exact(4).all(|pixel|pixel[3]==255));
 let packs=pixels.len()/4>=LARGE&&width%4==0&&height%4==0;
 Ok(match dds::blocks(&bytes) {
  Some(blocks)=>Picture::Blocks(blocks,blended,opaque),
  None if packs=>Picture::Blocks(pack(width,height,pixels,opaque),blended,opaque),
  None=>Picture::Pixels(width,height,pixels),
 })
}
/// Packs a picture in all of its sizes.
fn pack(width:u32,height:u32,pixels:Vec<u8>,opaque:bool)->dds::Blocks{
 let mut levels=Vec::new();
 let mut level=(width,height,pixels);
 loop {
  levels.push(dds::pack_blocks(level.0 as usize,level.1 as usize,&level.2,opaque));
  if level.0.max(level.1)==1{return dds::Blocks{width,height,kind:if opaque{1}else{3},levels};}
  level=em4_render::world::half_image(level.0,level.1,&level.2);
 }
}
pub fn decode_image(path:&Path)->Result<(u32,u32,Vec<u8>),String>{decode(path,&read(path).map_err(|e|e.to_string())?)}
fn decode(path:&Path,bytes:&[u8])->Result<(u32,u32,Vec<u8>),String>{
 if path.extension().is_some_and(|e|e.to_string_lossy().eq_ignore_ascii_case("dds")){
  dds::decode_dds(bytes).map(|im|(im.width,im.height,im.pixels)).map_err(|e|e.to_string())
 }else{
  // TGA has no signature to guess from, so the extension decides first.
  let decoded=match image::ImageFormat::from_path(path){
   Ok(format)=>image::load_from_memory_with_format(bytes,format).or_else(|_|image::load_from_memory(bytes)),
   Err(_)=>image::load_from_memory(bytes),
  };
  decoded.map(|im|{let rgba=im.to_rgba8();(rgba.width(),rgba.height(),rgba.into_raw())}).map_err(|e|e.to_string())
 }
}

pub fn append_model(target:&mut Mesh,source:Mesh,attachment:Option<&Attachment>,transpose_rotation:bool){
 let vertex_start=target.vertices.len() as u32;
 let surface_start=target.surfaces.len();
 let mut verts=source.vertices;
 let mut sways=source.sways;
 for (vertex,..) in sways.iter_mut().flatten().flat_map(|frame|&mut frame.moved){*vertex+=vertex_start as usize;}
 if let Some(a)=attachment {
  let r=&a.rotation;
  let matrix=|row:usize,col:usize|if transpose_rotation{r[col*3+row]}else{r[row*3+col]};
  let turn=|v:[f32;3]|[0,1,2].map(|row|matrix(row,0)*v[0]+matrix(row,1)*v[1]+matrix(row,2)*v[2]);
  for (_,by,normal) in sways.iter_mut().flatten().flat_map(|frame|&mut frame.moved){(*by,*normal)=(turn(*by),turn(*normal));}
  for v in &mut verts {
   // V3O coordinates are already converted in v3o_mesh; E4P attachment
   // offsets are in the same working coordinate units and must not be divided again.
   let p=turn(v.position);
   v.position=[p[0]+a.position[0],p[1]+a.position[1],p[2]+a.position[2]];
   v.normal=turn(v.normal);
  }
 }
 target.vertices.extend(verts);
 target.sways.extend(sways);
 target.surfaces.extend(source.surfaces);
 for mut t in source.triangles{
  for i in &mut t.indices{*i+=vertex_start;}
  t.surface_index+=surface_start;
  target.triangles.push(t);
 }
}

/// The poses all grown persons share; a model's own file has little more than its bind pose.
const SHARED_POSES:&str="mod:Models/Persons/adult_anim.vmo";
/// The first of the animations `names` that is for the bones of a model. The model's own file goes
/// before the shared one.
fn animation_for(root:&Path,model_ref:&str,skeleton:&skeletal::Skeleton,mesh:&Mesh,names:&[&str])->Option<skeletal::Animation>{
 // A mod that brings its own model may leave the poses to the game.
 let own=model_ref.rsplit_once('.').and_then(|(stem,_)|resolve_game_ref(root,&format!("{stem}.vmo")));
 let files:Vec<Vec<u8>>=own.into_iter().chain(resolve_game_ref(root,SHARED_POSES)).filter_map(|path|fs::read(path).ok()).collect();
 names.iter().flat_map(|name|files.iter().map(move|file|(name,file))).find_map(|(name,file)|
  skeletal::animation(file,name).ok().flatten().filter(|animation|animation.pose(0.0,skeleton,&mesh.vertices).is_some()))
}
/// The model a reference names with its bones, if it has any. Its vertices and textures are as the file has them.
fn read_model(root:&Path,model_ref:&str)->Result<(PathBuf,Mesh,Option<skeletal::Skeleton>),String>{
 let path=resolve_game_ref(root,model_ref).ok_or_else(||format!("model not found: {model_ref}"))?;
 // Unpacked here, so that it happens once for the mesh and the bones.
 let bytes=fs::read(&path).and_then(|bytes|v3o_packed::unpack(&bytes)).map_err(|e|format!("{}: {e}",path.display()))?;
 let mesh=v3o_mesh::parse(&bytes).map_err(|e|format!("{}: {e}",path.display()))?;
 let skeleton=skeletal::skeleton(&bytes).map_err(|e|format!("{}: {e}",path.display()))?;
 Ok((path,mesh,skeleton))
}
/// Replaces every surface texture of a model by its resolved absolute path, or empty if missing.
fn find_textures(path:&Path,mesh:&mut Mesh,shine:Shine){
 for surface in &mut mesh.surfaces {
  // Railings and leaves are not always marked in the model, so only a prototype that shines makes the rest solid.
  surface.see_through|=shine==Shine::None;
  // Where the alpha is how much one sees, it cannot be the shine as well.
  surface.shine=if shine==Shine::Alpha&&surface.see_through{Shine::None}else{shine};
  let found=resolve_texture(path,&surface.texture);
  if found.is_none()&&!surface.texture.trim().is_empty(){mesh.warnings.push(format!("texture not found: {}",surface.texture));}
  surface.texture=found.map(|p|p.to_string_lossy().into_owned()).unwrap_or_default();
 }
}
/// Default animations that wait for a script to play them, once, unless they end as they begin. All others run
/// over and over: nothing in a prototype or a model tells the two apart.
const ONCE:[&str;2]=["slice","open"];
/// A model with its textures found, of a prototype with that `shine`, and the frames of `animation` if they run over and over.
/// A skeletal model stands as the first of them has it.
fn load_part(root:&Path,model_ref:&str,animation:Option<&str>,shine:Shine)->Result<Mesh,String>{
 let (path,mut mesh,skeleton)=read_model(root,model_ref)?;
 let mut frames=Vec::new();
 if let Some(skeleton)=skeleton {
  // Some models have no `BindPose`; the first animation of their file starts with one.
  let names:Vec<&str>=animation.into_iter().chain(["BindPose",""]).collect();
  let (found,still)=animation_for(root,model_ref,&skeleton,&mesh,&names).and_then(|found|{let still=found.pose(0.0,&skeleton,&mesh.vertices)?;Some((found,still))})
   .ok_or_else(||format!("{}: no pose for the bones of the model",path.display()))?;
  if animation.is_some_and(|name|found.name.eq_ignore_ascii_case(name)) {
   frames=found.durations.iter().enumerate().filter_map(|(at,&lasts)|{
    let moved=found.pose(at as f32,&skeleton,&mesh.vertices)?.iter().zip(&still).enumerate().filter(|(_,(to,from))|to.position!=from.position||to.normal!=from.normal)
     .map(|(vertex,(to,from))|(vertex,std::array::from_fn(|axis|to.position[axis]-from.position[axis]),to.normal)).collect();
    Some(Frame{name:found.name.clone(),lasts:lasts as f32/1000.0,moved})
   }).collect();
  }
  mesh.vertices=still;
 } else if let Some(name)=animation {
  frames=v3o_mesh::animation(fs::read(&path).ok().and_then(|bytes|v3o_mesh::frames(&bytes).ok()).unwrap_or_default(),name);
  for frame in &mut frames{frame.moved.retain(|&(vertex,..)|vertex<mesh.vertices.len());}
 }
 let once=animation.is_some_and(|name|ONCE.iter().any(|once|name.eq_ignore_ascii_case(once)))&&frames.first().map(|frame|&frame.moved)!=frames.last().map(|frame|&frame.moved);
 if !once&&v3o_mesh::duration(&frames)>0.0&&frames.iter().any(|frame|!frame.moved.is_empty()){mesh.sways.push(frames);}
 find_textures(&path,&mut mesh,shine);
 Ok(mesh)
}
/// Poses an animation is drawn with for each second it lasts, and the most for one.
const POSES_A_SECOND:f32=20.0;
const MOST_POSES:usize=60;
/// The model of something a person holds, by the reference scripts give it.
pub fn load_tool(root:&Path,model_ref:&str)->Result<Mesh,String>{load_part(root,model_ref,None,Shine::None)}
/// A person in one pose: its vertices and where its right hand is, a matrix by rows, if its skeleton has one.
pub type Pose=(Vec<Vertex>,Option<[f32;16]>);
/// What a woman and a child walk and stand in, told by what their prototype has them do when nothing is asked of them.
fn own_way(usual:&str,animation:&str)->String{
 match (usual.to_ascii_lowercase().as_str(),animation) {
  ("idlefemale","walk"|"run"|"idle")=>format!("{animation}female"),
  ("idle_i","walk"|"run"|"idle")=>format!("{animation}_i"),
  _=>animation.to_string(),
 }
}
/// The animation in which somebody goes down who is hurt. It ends before he lies, so his last pose goes over into this one.
pub const FALLS:&str="becomeunconsc";
pub const LIES:&str="layingwounded01";
const SETTLES:usize=5;
/// The body of a person's prototype, the poses of an animation, evenly spread over one cycle, and the seconds a cycle takes.
pub fn load_poses(root:&Path,prototype:&str,animation:&str)->Result<(Mesh,Vec<Pose>,f32),String>{
 let (model_ref,shine,usual)=resolve_game_ref(root,prototype).and_then(|path|fs::read(path).ok())
  .and_then(|bytes|{let assembly=e4p_assembly::parse(&bytes).ok()?;Some((assembly.body_model?,assembly.shine,e4p_assembly::default_animation(&bytes).unwrap_or_default()))})
  .ok_or("prototype names no model")?;
 let (path,mut mesh,skeleton)=read_model(root,&model_ref)?;
 let skeleton=skeleton.ok_or("the model has no bones")?;
 let found=animation_for(root,&model_ref,&skeleton,&mesh,&[&own_way(&usual,animation),animation]).ok_or("no such animation for the bones of the model")?;
 // A single pose lasts no time and is a cycle all the same, for those who divide by it.
 let mut cycle=(found.durations.iter().sum::<u32>() as f32/1000.0).max(0.001);
 let count=((cycle*POSES_A_SECOND).round() as usize).clamp(1,MOST_POSES);
 let hand=skeleton.bones.iter().position(|bone|bone.name.eq_ignore_ascii_case("hand_r"));
 let mut poses:Vec<Pose>=(0..count).filter_map(|i|{
  let frame=found.frame_at(cycle*i as f32/count as f32);
  Some((found.pose(frame,&skeleton,&mesh.vertices)?,hand.and_then(|hand|found.places(frame,&skeleton)?.get(hand).copied())))
 }).collect();
 let down=(animation==FALLS).then(||animation_for(root,&model_ref,&skeleton,&mesh,&[LIES])?.pose(0.0,&skeleton,&mesh.vertices)).flatten();
 if let Some((last,down))=poses.last().map(|pose|pose.0.clone()).zip(down) {
  for step in 1..=SETTLES {
   let part=step as f32/SETTLES as f32;
   let between=|a:[f32;3],b:[f32;3]|std::array::from_fn(|axis|a[axis]+(b[axis]-a[axis])*part);
   poses.push((last.iter().zip(&down).map(|(from,to)|Vertex{position:between(from.position,to.position),normal:between(from.normal,to.normal),..*from}).collect(),None));
  }
  cycle*=poses.len() as f32/count as f32;
 }
 find_textures(&path,&mut mesh,shine);
 Ok((mesh,poses,cycle))
}
/// Grounds that lead vehicles across what is closed to them.
pub const OPEN:[&str;3]=["Freely accessible","Road","RailCrossing"];
/// The kinds of ground that are closed to all vehicles on the road, and those that slow them down with the share of their
/// speed that is left, by their names in small letters.
#[derive(Clone,Debug,PartialEq)]
pub struct Grounds {closed:std::collections::HashSet<String>,rails:std::collections::HashSet<String>,afoot:std::collections::HashSet<String>,slow:std::collections::HashMap<String,[f32;3]>}
/// What a vehicle on the road is to the ground, as the `TerrainClass` of its prototype has it: the columns of
/// `Specs/terrain.xml` counted from 1. Hardly any of them is for rough ground.
const CLASSES:[&str;3]=["car","truck","offroad"];
pub const ROUGH:u32=3;
impl Default for Grounds {fn default()->Self{Grounds{closed:["barricade".to_string()].into(),rails:Default::default(),afoot:["barricade".to_string()].into(),slow:Default::default()}}}
impl Grounds {
 pub fn load(root:&Path)->Self{lookup_in_root(root,"Specs/terrain.xml").and_then(|file|read_text(&file).ok()).map(|text|Grounds::read(&text)).unwrap_or_default()}
 /// Reads how well each kind of vehicle gets on. What boats go on is water, which the liquids of a map tell better.
 // shortcut: what is closed to cars is closed to trucks; look at both once a map has ground for only one of them, which two mods name and no map uses.
 fn read(text:&str)->Self{
  let mut grounds=Grounds::default();
  for part in text.split("<terrain ").skip(1) {
   let part=format!("<terrain {part}");
   let share=|kind:&str|part.find(&format!("<{kind} ")).and_then(|at|attribute(&part,at,kind,"value")).and_then(|value|value.trim().parse::<f32>().ok());
   let Some(name)=attribute(&part,0,"terrain","name").map(str::to_lowercase) else{continue};
   // Who walks into water is told by how deep it is.
   if ["squad","civilian","boat"].into_iter().all(|kind|share(kind)==Some(0.0)){grounds.afoot.insert(name.clone());}
   if ["car","truck","offroad","boat"].into_iter().all(|kind|share(kind)==Some(0.0)){grounds.closed.insert(name);}
   else {
    // Water is closed by where it stands.
    if share("car")==Some(0.0)&&share("offroad").is_some_and(|share|share>0.0){grounds.rails.insert(name.clone());}
    let shares=CLASSES.map(|kind|share(kind).filter(|share|*share>0.0).unwrap_or(1.0));
    if shares.iter().any(|share|*share<1.0){grounds.slow.insert(name,shares);}
   }
  }
  grounds
 }
 pub fn bars(&self,area:&em4_formats::e4m::Area)->bool{self.closed.contains(&area.terrain.to_lowercase())}
 /// Whether nobody may walk there.
 pub fn afoot(&self,area:&em4_formats::e4m::Area)->bool{self.afoot.contains(&area.terrain.to_lowercase())}
 /// Whether only vehicles for rough ground may go there.
 pub fn rails(&self,area:&em4_formats::e4m::Area)->bool{self.rails.contains(&area.terrain.to_lowercase())}
 /// The share of its speed a vehicle of this class has here. A road over soft ground is a road.
 pub fn pace(&self,areas:&[em4_formats::e4m::Area],p:[f32;2],class:u32)->f32{
  if self.slow.is_empty(){return 1.0;}
  let mut pace=1.0f32;
  for area in areas.iter().filter(|area|(0..2).all(|i|(area.min[i]..=area.max[i]).contains(&p[i]))&&area.contains([p[0],p[1],area.min[2]])) {
   if OPEN.iter().any(|open|area.terrain.eq_ignore_ascii_case(open)){return 1.0;}
   pace=pace.min(self.slow.get(&area.terrain.to_lowercase()).map_or(1.0,|shares|shares[class.clamp(1,3) as usize-1]));
  }
  pace
 }
}
/// Reads a text file of the game: UTF-16 with a byte order mark, or one byte per character.
pub fn read_text(path:&Path)->std::io::Result<String>{
 let bytes=read(path)?;
 Ok(match bytes.as_slice() {
  [0xff,0xfe,rest@..]=>String::from_utf16_lossy(&rest.chunks_exact(2).map(|c|u16::from_le_bytes([c[0],c[1]])).collect::<Vec<_>>()),
  [0xef,0xbb,0xbf,rest@..]=>String::from_utf8_lossy(rest).into_owned(),
  // Latin-1 maps every byte to the code point of the same number.
  other=>other.iter().map(|&b|b as char).collect(),
 })
}
/// The value of attribute `name` in the first `<tag ...>` after byte `from`.
// shortcut: plain text search, good for the flat unit files; take an XML reader once nested files are read.
pub(crate) fn attribute<'a>(text:&'a str,from:usize,tag:&str,name:&str)->Option<&'a str>{
 let start=from+text[from..].find(&format!("<{tag} "))?;
 let element=&text[start..start+text[start..].find('>')?];
 // Many files put spaces around the sign.
 element.match_indices(name).find_map(|(at,_)|Some(element[at+name.len()..].trim_start().strip_prefix('=')?.trim_start().strip_prefix('"')?.split_once('"')?.0))
}
/// The script of the mission that `Specs/campaign.xml` plays on a map, by the name of the map's file.
pub fn mission_script(root:&Path,map:&str)->Option<PathBuf>{
 let text=read_text(&resolve_game_ref(root,"Specs/campaign.xml")?).ok()?;
 resolve_game_ref(root,script_of(&text,map)?)
}
fn script_of<'a>(text:&'a str,map:&str)->Option<&'a str>{
 let wanted=format!("/{map}.e4m").to_lowercase();
 let (at,_)=text.match_indices("<mission ").find(|&(at,_)|attribute(text,at,"mission","map").is_some_and(|file|file.to_lowercase().ends_with(&wanted)))?;
 attribute(text,at,"mission","script")
}
/// A mission of `Specs/campaign.xml`: the key of its title, the number its briefing goes by, its map as the file names it,
/// the money for the vehicles, 0 if it does not matter, and the film that comes before it.
#[derive(Clone,Debug,PartialEq)]
pub struct Mission{pub name:String,pub index:u32,pub map:String,pub tutorial:bool,
 /// Whether the campaign is over with it.
 pub last:bool,
 /// Whether it came with the Deluxe edition and has nothing to do with the city.
 pub extra:bool,pub budget:u32,pub video:Option<String>,
 /// The money for what comes with a transport plane, if the mission begins with one.
 pub airlift:Option<u32>}
/// The missions of the game or a mod in the order they are played.
pub fn campaign(root:&Path)->Vec<Mission>{
 let text=resolve_game_ref(root,"Specs/campaign.xml").and_then(|file|read_text(&file).ok()).unwrap_or_default();
 let mut found:Vec<(u32,Mission)>=text.match_indices("<mission ").filter_map(|(at,_)|{
  let field=|name|attribute(&text,at,"mission",name);
  let number=|name|field(name).and_then(|value|value.parse().ok()).unwrap_or(0);
  Some((number("order"),Mission{name:field("name")?.into(),index:number("index"),map:field("map")?.into(),tutorial:field("tutorial")==Some("1"),last:field("final")==Some("1"),extra:field("specialMission")==Some("1"),budget:number("budget"),video:field("video").map(str::to_owned),
   airlift:(field("transevac")==Some("1")).then(||number("transevacBudget"))}))
 }).collect();
 found.sort_by_key(|(order,_)|*order);
 found.into_iter().map(|(_,mission)|mission).collect()
}
/// Where the mission of this number is on the map of the region in the control display.
pub fn site(root:&Path,index:u32)->Option<[f32;2]>{
 let text=read_text(&resolve_game_ref(root,"Specs/missioninfos.xml")?).ok()?;
 let number=|at,name|attribute(&text,at,"mission",name).and_then(|value|value.parse::<f32>().ok());
 let (at,_)=text.match_indices("<mission ").find(|&(at,_)|number(at,"index")==Some(index as f32))?;
 Some([number(at,"pointx")?,number(at,"pointy")?])
}
/// The mission that is played on a map.
pub fn mission(root:&Path,map:&str)->Option<Mission>{
 campaign(root).into_iter().find(|mission|!mission.tutorial&&Path::new(&mission.map).file_stem().is_some_and(|stem|stem.to_string_lossy().eq_ignore_ascii_case(map)))
}
/// The animations of persons that `Specs/animationinfo.xml` gives the mode 0, in small letters: falling, sitting down, opening a door.
// shortcut: nothing says what the modes are; those of mode 0 end somewhere else than they begin, and those of mode 1 go round.
pub fn single_animations(root:&Path)->HashSet<String>{
 let text=resolve_game_ref(root,"Specs/animationinfo.xml").and_then(|file|read_text(&file).ok()).unwrap_or_default();
 single(&text)
}
fn single(text:&str)->HashSet<String>{
 text.match_indices("<animation ").filter(|&(at,_)|attribute(text,at,"animation","mode")==Some("0")).filter_map(|(at,_)|attribute(text,at,"animation","name")).map(str::to_lowercase).collect()
}
/// A kind of person: the id of its unit, the folder that is under, its prototypes for each level of training, and the
/// other one each of them comes as just as well.
pub struct School{id:String,group:String,ranks:Vec<String>,others:Vec<(String,String)>}
/// Who comes as somebody else half of the time, by the prototype in small letters: the doctor and the policeman of the game are women as well.
pub fn others(root:&Path)->HashMap<String,String>{schools(root).into_iter().flat_map(|school|school.others).map(|(one,other)|(one.to_lowercase(),other)).collect()}
pub fn schools(root:&Path)->Vec<School>{
 [Some(root.to_path_buf()),base_data(root)].into_iter().flatten().map(|data|sheets(&data,"Personnel").into_iter().filter_map(|(unit,text)|{
  let text=text?;
  let list=text.split_once("<prototypes>")?.1.split("</prototypes>").next()?;
  let ranks:Vec<String>=list.match_indices("<prototype ").filter_map(|(at,_)|attribute(list,at,"prototype","name")).map(str::to_string).collect();
  let others=list.match_indices("<prototype ").filter_map(|(at,_)|Some((attribute(list,at,"prototype","name")?.to_string(),attribute(list,at,"prototype","alternative").filter(|other|!other.is_empty())?.to_string()))).collect();
  Some(School{id:attribute(&text,0,"unit","id")?.into(),group:unit.parent()?.file_name()?.to_string_lossy().into_owned(),ranks,others})
 }).collect::<Vec<_>>()).find(|found|!found.is_empty()).unwrap_or_default()
}
/// The folders of the services that learn something together, by what the campaign calls them. All others are single units.
const TRAINED:[(&str,&str);4]=[("FIRE DEPT","Fire Department"),("AMBULANCE","Ambulance"),("POLICE","Police"),("THW","TEC")];
/// Has those who come with the vehicles be as well trained as their services are.
pub fn train(catalog:&mut [UnitSpec],schools:&[School],levels:&[(String,u32)]){
 let learned:Vec<(&School,Vec<u32>)>=schools.iter().map(|school|(school,levels.iter().filter(|(who,_)|who.eq_ignore_ascii_case(&school.id)
  ||TRAINED.iter().any(|(name,group)|name==who&&group.eq_ignore_ascii_case(&school.group))).map(|known|known.1).collect::<Vec<u32>>())).filter(|known|!known.1.is_empty()).collect();
 for UnitSpec{crew,choices,skills,..} in catalog {
  for prototype in crew.iter_mut().chain(choices.iter_mut().map(|choice|&mut choice.1)) {
   let Some((school,levels))=learned.iter().find(|(school,_)|school.ranks.iter().any(|rank|rank.eq_ignore_ascii_case(prototype))) else{continue};
   if let Some(rank)=levels.iter().max().and_then(|&level|school.ranks.get(level as usize)){prototype.clone_from(rank);}
   skills.insert(prototype.clone(),levels.clone());
  }
 }
}
/// A vehicle the player can call, as a unit file of the game describes it.
#[derive(Clone,Debug,Default,PartialEq)]
pub struct UnitSpec {pub name:String,
 /// What the game calls it in front of the player, or its name if no text says.
 pub label:String,
 /// The folder the unit is filed under, such as `Fire Department`.
 pub group:String,pub prototype:String,
 /// The prototypes of the persons it comes with, one for each seat.
 pub crew:Vec<String>,
 /// Who may ride in it: what the game calls them, their prototype and what one of them costs to send.
 pub choices:Vec<(String,String,i64)>,
 /// What it costs to send without anybody.
 pub price:i64,
 /// How many it seats and how many it carries besides them. The prototypes of the base game leave this to the unit file.
 pub places:[i64;2],
 /// How fast it drives or flies, in the steps the scripts of the game count in.
 pub speed:f64,
 /// The levels of training of those who ride in it, by their prototypes.
 pub skills:HashMap<String,Vec<u32>>,
 /// The prototype of the vehicle that rides on it, which the player does not call by itself, and the places of that.
 pub load:Option<(String,[i64;2])>}
impl UnitSpec {
 /// What it costs to send with this crew.
 pub fn sending(&self,crew:&[String])->i64{
  self.price+crew.iter().filter_map(|rider|self.choices.iter().find(|choice|choice.1==*rider)).map(|choice|choice.2).sum::<i64>()
 }
}
/// What the speed in a unit file, in kilometres an hour, is for each step of those of the scripts: the game says 14.814 of 120.
const SPEED:f64=8.1;
/// How fast these units are, by their prototypes in lower case.
pub fn speeds(units:&[UnitSpec])->HashMap<String,f64>{units.iter().filter(|unit|unit.speed>0.0).map(|unit|(unit.prototype.to_lowercase(),unit.speed)).collect()}
/// The vehicles under `Units/Vehicles/<group>/<unit>/unit.xml`, in the order of their folders.
/// A mod that brings units of its own replaces the ones of the base game.
pub fn units(root:&Path)->Vec<UnitSpec>{units_of(root,None)}
/// What the player reads for the persons and vehicles of the game, by the prototypes in lower case. A mod has names of its
/// own in its prototypes, down to the call signs of its vehicles.
pub fn labels(root:&Path)->HashMap<String,String>{
 if is_mod_root(root){return HashMap::new();}
 let mut labels:HashMap<String,String>=units(root).into_iter().flat_map(|unit|unit.choices.into_iter().map(|(label,prototype,_)|(prototype,label)).chain([(unit.prototype,unit.name)]))
  .map(|(prototype,label)|(prototype.to_lowercase(),label)).collect();
 // Whoever has learnt something looks different but is called the same.
 for school in schools(root) {
  let Some(label)=school.ranks.iter().find_map(|rank|labels.get(&rank.to_lowercase())).cloned() else{continue};
  for rank in school.ranks.iter().chain(school.others.iter().map(|other|&other.1)){labels.entry(rank.to_lowercase()).or_insert_with(||label.clone());}
 }
 labels
}
/// The vehicles that can be had in the mission of this number. A mod whose units know no missions offers all of them.
pub fn mission_units(root:&Path,index:u32)->Vec<UnitSpec>{
 let some=units_of(root,Some(index));
 if some.is_empty(){units(root)}else{some}
}
/// The ids of the vehicles that no mission of the campaign before that of this number had. In its first mission nothing is called new.
pub fn new_units(root:&Path,index:u32)->Vec<String>{
 let order:Vec<u32>=campaign(root).into_iter().filter(|mission|!mission.tutorial).map(|mission|mission.index).collect();
 let Some(before)=order.iter().position(|mission|*mission==index).map(|at|&order[..at]).filter(|before|!before.is_empty()) else{return Vec::new()};
 [Some(root.to_path_buf()),base_data(root).filter(|base|base!=root)].into_iter().flatten().map(|data|sheets(&data,"Vehicles")).find(|found|!found.is_empty()).into_iter().flatten().filter_map(|(_,text)|{
  let text=text?;
  chapter(&text,index).filter(|_|before.iter().all(|mission|chapter(&text,*mission).is_none()))?;
  attribute(&text,0,"unit","id").map(str::to_string)
 }).collect()
}
fn folders(dir:&Path)->Vec<PathBuf>{
 let mut found:Vec<PathBuf>=fs::read_dir(dir).into_iter().flatten().flatten().map(|e|e.path()).filter(|p|p.is_dir()).collect();
 found.sort_by_key(|p|p.file_name().map(|n|n.to_string_lossy().to_lowercase()));
 found
}
/// The units of a kind, each with its folder and what its file says.
fn sheets(data:&Path,kind:&str)->Vec<(PathBuf,Option<String>)>{
 let child=|dir:&Path,name:&str|folders(dir).into_iter().find(|p|p.file_name().is_some_and(|n|n.to_string_lossy().eq_ignore_ascii_case(name)));
 let Some(dir)=child(data,"Units").and_then(|units|child(&units,kind)) else{return Vec::new()};
 let units:Vec<PathBuf>=folders(&dir).iter().flat_map(|group|folders(group)).collect();
 // There are hundreds of these small files.
 let read=on_all_cores(&units,|unit|fs::read_dir(unit).into_iter().flatten().flatten().map(|e|e.path())
  .find(|p|p.file_name().is_some_and(|n|n.to_string_lossy().eq_ignore_ascii_case("unit.xml"))).and_then(|p|read_text(&p).ok()));
 units.into_iter().zip(read).collect()
}
/// What the player reads for a unit by its id.
fn unit_names(root:&Path)->impl Fn(&str)->String{
 let texts=[base_data(root),Some(root.to_path_buf())].into_iter().flatten().filter_map(|data|resolve_game_ref(&data,"Lang/de/infotexts.xml"))
  .filter_map(|file|read_text(&file).ok()).flat_map(|text|crate::scripts::strings(&text)).collect::<HashMap<_,_>>();
 move |id|texts.get(&format!("id_name_{}",id.to_lowercase())).cloned().unwrap_or_else(||id.to_string())
}
/// Where a unit file says what the unit is in the mission of this number, if it is there in it.
fn chapter(text:&str,mission:u32)->Option<usize>{
 let campaign=text.find("<freeplay").unwrap_or(text.len());
 text[..campaign].match_indices("<missions ").map(|(at,_)|at).find(|&at|attribute(text,at,"missions","value").is_some_and(|list|list.split_whitespace().any(|number|number.parse()==Ok(mission))))
}
/// The persons that can be had by themselves in the mission of this number. Each is all of its own crew.
pub fn mission_persons(root:&Path,mission:u32)->Vec<UnitSpec>{
 let label=unit_names(root);
 [Some(root.to_path_buf()),base_data(root).filter(|base|base!=root)].into_iter().flatten().map(|data|sheets(&data,"Personnel").into_iter().filter_map(|(folder,text)|{
  let text=text?;
  let from=chapter(&text,mission)?;
  let (name,prototype)=(attribute(&text,0,"unit","id")?,attribute(&text,from,"prototype","name")?.to_string());
  Some(UnitSpec{name:name.into(),label:label(name),group:folder.parent()?.file_name()?.to_string_lossy().into_owned(),crew:vec![prototype.clone()],prototype,price:count(&text[from..],"price"),..UnitSpec::default()})
 }).collect::<Vec<_>>()).find(|found|!found.is_empty()).unwrap_or_default()
}
/// How many of each unit `Specs/transaid.xml` has for the mission of this number.
pub fn airlift_counts(root:&Path,mission:u32)->Vec<(String,i32)>{
 let text=resolve_game_ref(root,"Specs/transaid.xml").and_then(|file|read_text(&file).ok()).unwrap_or_default();
 let Some(at)=text.match_indices("<mission ").map(|(at,_)|at).find(|&at|attribute(&text,at,"mission","id").and_then(|id|id.parse().ok())==Some(mission)) else{return Vec::new()};
 let part=text[at..].split("</mission>").next().unwrap_or("");
 ["vehicle","person"].into_iter().flat_map(|kind|part.match_indices(&format!("<{kind} ")).filter_map(|(at,_)|Some((attribute(part,at,kind,"id")?.to_string(),attribute(part,at,kind,"count")?.trim().parse().ok()?))).collect::<Vec<_>>()).collect()
}
fn units_of(root:&Path,mission:Option<u32>)->Vec<UnitSpec>{
 let label=unit_names(root);
 for data in [Some(root.to_path_buf()),base_data(root).filter(|base|base!=root)].into_iter().flatten() {
  let vehicles=sheets(&data,"Vehicles");
  let persons=sheets(&data,"Personnel").into_iter().filter_map(|(_,text)|{
   let text=text?;
   let freeplay=text.find("<freeplay").unwrap_or(0);
   Some((attribute(&text,0,"unit","id")?.to_string(),(attribute(&text,freeplay,"prototype","name")?.to_string(),count(&text[freeplay..],"price"))))
  }).collect::<HashMap<_,_>>();
  let mut found=Vec::new();
  for (unit,text) in vehicles {
   let (Some(text),Some(group))=(text,unit.parent()) else{continue};
   // Campaign and freeplay may name different prototypes and prices.
   let freeplay=text.find("<freeplay").unwrap_or(0);
   let from=match mission {
    None=>freeplay,
    Some(index)=>{let Some(at)=chapter(&text,index) else{continue};at},
   };
   if let (Some(name),Some(prototype))=(attribute(&text,0,"unit","id"),attribute(&text,from,"prototype","name")) {
    let (usual,all)=crew(&text[from..]);
    found.push(UnitSpec{name:name.to_string(),label:label(name),group:group.file_name().unwrap_or_default().to_string_lossy().into_owned(),prototype:prototype.to_string(),
     crew:usual.iter().filter_map(|id|Some(persons.get(*id)?.0.clone())).collect(),
     choices:all.iter().filter_map(|id|{let (prototype,price)=persons.get(*id)?.clone();Some((label(id),prototype,price))}).collect(),price:count(&text[from..],"price"),
     speed:count(&text[from..],"speed") as f64/SPEED,places:["space","loadspace"].map(|tag|count(&text[from..],tag)),skills:HashMap::new(),load:None});
   }
  }
  let mut kinds:Vec<Option<i64>>=on_all_cores(&found,|unit|resolve_game_ref(root,&unit.prototype).and_then(|file|fs::read(file).ok()).and_then(|bytes|e4p_assembly::task_type(&bytes)).map(i64::from));
  for (load,truck) in crate::scripts::RIDES {
   let find=|wanted:i64|kinds.iter().position(|kind|*kind==Some(wanted));
   if let (Some(load),Some(truck))=(find(load),find(truck)) {
    found[truck].load=Some((found[load].prototype.clone(),found[load].places));
    found.remove(load);
    kinds.remove(load);
   }
  }
  if !found.is_empty(){return found;}
 }
 Vec::new()
}
/// Who sits in a vehicle, by the ids of their units: those the file names with a `defaultcount`, in turn until every seat
/// is taken. And everybody the file names, for the player to choose from.
fn crew(text:&str)->(Vec<&str>,Vec<&str>){
 let Some(list)=text.find("<personnel>").and_then(|at|text[at..].split("</personnel>").next()) else{return Default::default()};
 let all=list.match_indices("<unit ").filter_map(|(at,_)|attribute(list,at,"unit","id")).collect();
 let usual:Vec<&str>=list.split("</unit>").filter_map(|entry|{
  let at=entry[..entry.find("<defaultcount")?].rfind("<unit ")?;
  attribute(entry,at,"unit","id")
 }).collect();
 (usual.iter().copied().cycle().take(if usual.is_empty(){0}else{count(text,"space") as usize}).collect(),all)
}
fn count(text:&str,tag:&str)->i64{attribute(text,0,tag,"value").and_then(|count|count.parse().ok()).unwrap_or(0).max(0)}
/// A child of a prototype that shines so, with the children it has itself in their resting pose. `above` are those it is a
/// part of: a tractor of the game names itself among its children.
fn load_child(root:&Path,child:&Attachment,shines:Shine,above:&[String])->Option<Mesh>{
 let bytes=fs::read(resolve_game_ref(root,&child.prototype)?).ok()?;
 let d=e4p_assembly::parse(&bytes).ok()?;
 // The doors of nearly every car that shines say they do not, and nobody would have built cars with dull doors.
 let shine=if child.category=="door"&&d.shine==Shine::None&&shines==Shine::Full{Shine::Full}else{d.shine};
 let mut part=load_part(root,&d.body_model?,e4p_assembly::default_animation(&bytes).as_deref(),shine).ok()?;
 let own=child.prototype.to_lowercase();
 if above.contains(&own){return Some(part);}
 let above=[above,&[own]].concat();
 for inner in d.attachments.iter().filter(|inner|!above.contains(&inner.prototype.to_lowercase())) {
  if let Some(mesh)=load_child(root,inner,d.shine,&above){append_model(&mut part,mesh,Some(inner),false);}
 }
 Some(part)
}
/// A prototype's body with its directly attached children in their closed, resting pose. Its wheels, its doors,
/// the children that have a name and what covers a house that can be entered come apart, each with where
/// it sits: wheels turn, doors open, scripts switch named children on and off, and the cover comes off.
pub fn load_parts(root:&Path,prototype:&str)->Result<(Mesh,Vec<(Attachment,Mesh)>),String>{
 let path=resolve_game_ref(root,prototype).ok_or("prototype file not found")?;
 let bytes=fs::read(&path).map_err(|e|e.to_string())?;
 let assembly=e4p_assembly::parse(&bytes).map_err(|e|e.to_string())?;
 let mut mesh=load_part(root,&assembly.body_model.ok_or("prototype names no model")?,e4p_assembly::default_animation(&bytes).as_deref(),assembly.shine)?;
 let mut wheels=Vec::new();
 for child in assembly.attachments {
  // A missing or unreadable child must not cost the whole object.
  let Some(mut part)=load_child(root,&child,assembly.shine,&[prototype.to_lowercase()]) else{continue};
  mesh.warnings.append(&mut part.warnings);
  if child.category=="wheel"||child.category=="ceiling"||child.door_axis.is_some()||!child.name.is_empty(){wheels.push((child,part));}else{append_model(&mut mesh,part,Some(&child),false);}
 }
 Ok((mesh,wheels))
}
/// A prototype as one mesh that does not move.
pub fn load_static(root:&Path,prototype:&str)->Result<Mesh,String>{
 let (mut mesh,wheels)=load_parts(root,prototype)?;
 for (place,wheel) in wheels{append_model(&mut mesh,wheel,Some(&place),false);}
 Ok(mesh)
}
/// What an object of a prototype looks like half burnt down, or with `full` burnt out, if it has a model for that.
pub fn load_burnt(root:&Path,prototype:&str,full:bool)->Result<Mesh,String>{
 let bytes=resolve_game_ref(root,prototype).and_then(|path|fs::read(path).ok()).ok_or("prototype file not found")?;
 load_part(root,&e4p_assembly::burnt_model(&bytes,full).ok_or("prototype names no burnt model")?,None,e4p_assembly::parse(&bytes).map(|assembly|assembly.shine).unwrap_or_default())
}
/// A prototype that does not move, and apart from it what covers it: the storeys above the floor of a house that
/// can be entered, placed as they sit on it, and the doors of such a house. All without the parts that are objects of their own.
pub type Covered=(Mesh,Option<Mesh>,Vec<(Attachment,Mesh)>);
pub fn load_covered(root:&Path,prototype:&str)->Result<Covered,String>{
 let (mut mesh,parts)=load_parts(root,prototype)?;
 let house=parts.iter().any(|(place,_)|place.category=="ceiling");
 let (mut cover,mut doors):(Option<Mesh>,_)=(None,Vec::new());
 for (place,part) in parts {
  if house&&place.door_axis.is_some()&&!place.own{doors.push((place,part));continue;}
  let onto=if place.category=="ceiling"{cover.get_or_insert_with(||Mesh{version:String::new(),vertices:Vec::new(),triangles:Vec::new(),surfaces:Vec::new(),warnings:Vec::new(),sways:Vec::new()})}else{&mut mesh};
  if !(place.own&&!place.name.is_empty()){append_model(onto,part,Some(&place),false);}
 }
 Ok((mesh,cover,doors))
}
/// The triangles one can stand on of the model a prototype is made of itself, without its children: the floor of a
/// house that can be entered. Its model has steps and the foot of its walls too.
pub fn level(root:&Path,prototype:&str)->Vec<[[f32;3];3]>{
 let model=resolve_game_ref(root,prototype).and_then(|path|e4p_assembly::parse_file(&path).ok()).and_then(|assembly|assembly.body_model);
 let Some((_,mesh,_))=model.and_then(|model|read_model(root,&model).ok()) else{return Vec::new()};
 mesh.triangles.iter().filter_map(|triangle|{
  let [a,b,c]=[0,1,2].map(|i|mesh.vertices.get(triangle.indices[i] as usize).map(|vertex|vertex.position));
  let (a,b,c)=(a?,b?,c?);
  let (u,v):([f32;3],[f32;3])=(std::array::from_fn(|i|b[i]-a[i]),std::array::from_fn(|i|c[i]-a[i]));
  let normal=[u[1]*v[2]-u[2]*v[1],u[2]*v[0]-u[0]*v[2],u[0]*v[1]-u[1]*v[0]];
  // No steeper than 45 degrees.
  (normal[2]*normal[2]>normal[0]*normal[0]+normal[1]*normal[1]).then_some([a,b,c])
 }).collect()
}
/// The ground the model of a prototype covers, without its children: the least and the greatest x and y.
pub fn extent(root:&Path,prototype:&str)->Option<[f64;4]>{
 bounds(root,prototype).map(|[low,high]|[low[0],low[1],high[0],high[1]])
}
/// Where the model of a prototype begins and ends, measured up from its origin.
pub fn heights(root:&Path,prototype:&str)->Option<(f64,f64)>{bounds(root,prototype).map(|[low,high]|(low[2],high[2]))}
/// The box around the model of a prototype, without its children: the least and the greatest of each axis.
pub fn bounds(root:&Path,prototype:&str)->Option<[[f64;3];2]>{
 let model=resolve_game_ref(root,prototype).and_then(|path|e4p_assembly::parse_file(&path).ok()).and_then(|assembly|assembly.body_model)?;
 let (_,mesh,_)=read_model(root,&model).ok()?;
 mesh.vertices.iter().map(|vertex|[vertex.position.map(f64::from);2])
  .reduce(|all,one|[std::array::from_fn(|i|all[0][i].min(one[0][i])),std::array::from_fn(|i|all[1][i].max(one[1][i]))])
}
/// The names of the parts of a prototype, in small letters.
pub fn part_names(root:&Path,prototype:&str)->Vec<String>{
 let assembly=resolve_game_ref(root,prototype).and_then(|path|e4p_assembly::parse_file(&path).ok());
 assembly.map_or(Vec::new(),|assembly|assembly.attachments.iter().map(|part|part.name.to_lowercase()).filter(|name|!name.is_empty()).collect())
}
/// A prototype without the parts of the names in `off`, which are in small letters, and with `apart` without those that are
/// objects of their own, for where they stand in the world as such.
pub fn load_less(root:&Path,prototype:&str,apart:bool,off:&[String])->Result<Mesh,String>{
 let (mut mesh,parts)=load_parts(root,prototype)?;
 for (place,part) in parts{if !(apart&&place.own&&!place.name.is_empty()||off.contains(&place.name.to_lowercase())){append_model(&mut mesh,part,Some(&place),false);}}
 Ok(mesh)
}
/// An animation the model of a prototype brings itself, a garage door that opens, and the vertices it moves: those of
/// `load_static`. Nothing for a model without that animation.
pub fn load_animation(root:&Path,prototype:&str,animation:&str)->Result<Option<(Vec<Vertex>,Vec<Frame>)>,String>{
 let model=resolve_game_ref(root,prototype).and_then(|path|e4p_assembly::parse_file(&path).ok()).and_then(|assembly|assembly.body_model)
  .and_then(|model|resolve_game_ref(root,&model)).ok_or("prototype names no model")?;
 let frames=fs::read(&model).ok().and_then(|bytes|v3o_mesh::frames(&bytes).ok()).unwrap_or_default();
 let frames=v3o_mesh::animation(frames,animation);
 if frames.is_empty(){return Ok(None);}
 // The body comes first in the mesh, so its vertices have the numbers the frames name.
 Ok(Some((load_static(root,prototype)?.vertices,frames)))
}

#[cfg(test)]
mod tests {
 #[test] fn a_campaign_names_the_script_of_a_map(){
  let text="<campaign><mission name=\"A\" map=\"mod:Maps/m01.e4m\" script=\"mod:Scripts/Game/Mission/1.script\"/><mission name=\"B\" map=\"mod:Maps/M10.e4m\" script=\"mod:Scripts/Game/Mission/10.script\"/></campaign>";
  assert_eq!([super::script_of(text,"m10"),super::script_of(text,"m1")],[Some("mod:Scripts/Game/Mission/10.script"),None]);
 }
 use super::*;
 #[test] fn training_puts_others_into_the_vehicles_of_a_service(){
  let school=|id:&str,group:&str|School{id:id.into(),group:group.into(),ranks:["plain","plain","coat","coat2"].map(|rank|format!("{id}_{rank}")).to_vec(),others:Vec::new()};
  let schools=[school("FM","Fire Department"),school("SHOOTER","Police")];
  let mut catalog=[UnitSpec{crew:vec!["FM_plain".into(),"dog".into()],choices:vec![("Mann".into(),"FM_plain".into(),5)],..UnitSpec::default()},UnitSpec{crew:vec!["SHOOTER_plain".into()],..UnitSpec::default()}];
  let learnt=[("FIRE DEPT".to_string(),1),("FIRE DEPT".to_string(),2)];
  // Nothing changes when it is done again.
  for _ in 0..2{train(&mut catalog,&schools,&learnt);}
  assert_eq!((&catalog[0].crew[..],catalog[0].choices[0].1.as_str()),(&["FM_coat".to_string(),"dog".to_string()][..],"FM_coat"));
  assert_eq!((catalog[0].skills.get("FM_coat"),catalog[1].crew[0].as_str()),(Some(&vec![1,2]),"SHOOTER_plain"));
  train(&mut catalog,&schools,&[("SHOOTER".to_string(),3)]);
  assert_eq!(catalog[1].crew[0],"SHOOTER_coat2");
 }
 /// Builds Data/ and Mods/Test/ trees in a temp folder.
 fn tree(name:&str)->PathBuf{
  let base=std::env::temp_dir().join(format!("openem4_assets_{name}_{}",std::process::id()));
  let _=fs::remove_dir_all(&base);
  for dir in ["Data/Models/Cars","Data/basedata","Mods/Test/Models/Cars"]{fs::create_dir_all(base.join(dir)).unwrap();}
  fs::write(base.join("Data/Models/Cars/car.dds"),b"base").unwrap();
  fs::write(base.join("Data/basedata/wall.dds"),b"wall").unwrap();
  fs::write(base.join("Mods/Test/Models/Cars/Car.DDS"),b"mod").unwrap();
  base
 }
 #[test] fn women_and_children_walk_their_own_way(){
  let ways=|usual|["walk","run","idle","walkequipped"].map(|animation|own_way(usual,animation));
  assert_eq!(ways("idleFemale"),["walkfemale","runfemale","idlefemale","walkequipped"]);
  assert_eq!(ways("idle_i"),["walk_i","run_i","idle_i","walkequipped"]);
  assert_eq!(ways("idle"),["walk","run","idle","walkequipped"]);
 }
 #[test] fn animations_of_mode_0_are_played_once(){
  let text="<adultset>\r\n<animation name=\"SitDown\" mode=\"0\" speed=\"1.0\" />\r\n<animation name=\"walk\" mode=\"1\" speed=\"1.0\" /></adultset>";
  assert_eq!(single(text),HashSet::from(["sitdown".to_string()]));
 }
 #[test] fn mod_overrides_base_and_falls_back(){
  let base=tree("refs");
  let (data,modded)=(base.join("Data"),base.join("Mods/Test"));
  assert_eq!(data_root(&modded.join("Maps/freeplay.e4m")).unwrap(),modded);
  assert_eq!(fs::read(resolve_game_ref(&modded,"mod:Models/Cars/car.dds").unwrap()).unwrap(),b"mod");
  for root in [&modded,&data]{assert_eq!(fs::read(resolve_game_ref(root,"base:Models/Cars/car.dds").unwrap()).unwrap(),b"base");}
  fs::remove_file(modded.join("Models/Cars/Car.DDS")).unwrap();
  assert_eq!(fs::read(resolve_game_ref(&modded,"mod:Models/Cars/car.dds").unwrap()).unwrap(),b"base");
  assert!(resolve_game_ref(&data,"mod:../secret").is_none());
  fs::remove_dir_all(base).unwrap();
 }
 #[test] fn surfaces_shine_as_the_prototype_says_and_stay_see_through_where_the_model_says(){
  let base=tree("shine");
  let data=base.join("Data");
  let model=b"[VNUM=1.43]\nSRF, body, 0, 0, 0, car.dds, 517, 0, 0, 0, , 0, 0\nSRF, glass, 0, 0, 0, car.dds, 517, 2, 0, 0, , 0, 0\nD,0,0,0,0,256,0,0,0\nD,100,0,0,0,256,0,1024,0\nD,0,100,0,0,256,0,0,1024\nP,3,1,2,3,0,0,0,0,1\n";
  fs::write(data.join("Models/Cars/car.v3o"),model).unwrap();
  let word=|text:&str|(text.len() as u32).to_le_bytes().into_iter().chain(text.encode_utf16().flat_map(u16::to_le_bytes)).collect::<Vec<u8>>();
  let field=|name:&str,value:u32|[word(name),1u32.to_le_bytes().to_vec(),value.to_le_bytes().to_vec()].concat();
  let found=[(0,0),(0,1),(1,0),(1,1)].map(|(full,alpha)|{
   let bytes=[word("ModelName"),4u32.to_le_bytes().to_vec(),word("mod:Models/Cars/car.v3o"),field("Reflection",full),field("AlphaReflection",alpha)].concat();
   fs::write(data.join("car.e4p"),bytes).unwrap();
   load_static(&data,"mod:car.e4p").unwrap().surfaces.iter().map(|surface|(surface.see_through,surface.shine)).collect::<Vec<_>>()
  });
  let alpha=[(false,Shine::Alpha),(true,Shine::None)];
  let place=["PosX","PosY","PosZ"].map(|axis|[word(axis),2u32.to_le_bytes().to_vec(),1f32.to_le_bytes().to_vec()].concat()).concat();
  let part=|name:&str|[word("Filename"),4u32.to_le_bytes().to_vec(),word(&format!("mod:{name}.e4p")),place.clone()].concat();
  let dull=[word("ModelName"),4u32.to_le_bytes().to_vec(),word("mod:Models/Cars/car.v3o")].concat();
  for name in ["car_door01","car_box"]{fs::write(data.join(format!("{name}.e4p")),&dull).unwrap();}
  fs::write(data.join("whole.e4p"),[part("car_door01"),part("car_box"),dull,field("Reflection",1)].concat()).unwrap();
  let whole:Vec<_>=load_static(&data,"mod:whole.e4p").unwrap().surfaces.iter().step_by(2).map(|surface|surface.shine).collect();
  assert_eq!(whole,[Shine::Full,Shine::Full,Shine::None]);
  assert_eq!(found,[[(true,Shine::None);2],alpha,[(false,Shine::Full),(true,Shine::Full)],alpha]);
  fs::remove_dir_all(base).unwrap();
 }
 #[test] fn a_default_animation_moves_a_model_and_what_is_attached_to_it(){
  let base=tree("wind");
  let data=base.join("Data");
  let model="[VNUM=1.43]\nSRF, cloth, 0, 0, 0, car.dds, 517, 0, 0, 0, , 0, 0\nD,0,0,0,0,256,0,0,0\nD,100,0,0,0,256,0,1024,0\nD,0,100,0,0,256,0,0,1024\nP,3,1,2,3,0,0,0,0,1\n";
  // A vertex the model does not have must not become one of the next part.
  let wind="M, wind0, 500\nM, wind1, 500\nA, 2, 300, 0, 0, 256, 0, 0\nA, 4, 300, 0, 0, 256, 0, 0\nM, wind2, 1\n";
  fs::write(data.join("Models/Cars/flag.v3o"),[model,wind].concat()).unwrap();
  let word=|text:&str|(text.len() as u32).to_le_bytes().into_iter().chain(text.encode_utf16().flat_map(u16::to_le_bytes)).collect::<Vec<u8>>();
  let text=|name:&str,value:&str|[word(name),4u32.to_le_bytes().to_vec(),word(value)].concat();
  let place=["PosX","PosY","PosZ"].map(|axis|[word(axis),2u32.to_le_bytes().to_vec(),1f32.to_le_bytes().to_vec()].concat()).concat();
  let flag=[text("ModelName","mod:Models/Cars/flag.v3o"),word("defanim"),vec![0;8],text("name","wind")].concat();
  fs::write(data.join("flag.e4p"),&flag).unwrap();
  fs::write(data.join("still.e4p"),text("ModelName","mod:Models/Cars/flag.v3o")).unwrap();
  // A house with a flag on it that is turned by a quarter.
  fs::write(data.join("house.e4p"),[text("Filename","mod:flag.e4p"),place,text("Rotation","0 -1 0 1 0 0 0 0 1"),text("ModelName","mod:Models/Cars/flag.v3o")].concat()).unwrap();
  assert!(load_static(&data,"mod:still.e4p").unwrap().sways.is_empty());
  assert_eq!(load_static(&data,"mod:flag.e4p").unwrap().sways[0][1].moved,[(1,[3.0,0.0,0.0],[1.0,0.0,0.0])]);
  let house=load_static(&data,"mod:house.e4p").unwrap();
  assert_eq!(house.sways.iter().map(|frames|frames[1].moved.clone()).collect::<Vec<_>>(),[[(4,[0.0,3.0,0.0],[0.0,1.0,0.0])]]);
  assert_eq!(house.vertices[4].position,[1.0,2.0,1.0]);
  let moving=[("rotate",""),("Slice",""),("open","A, 2, 300, 0, 0, 256, 0, 0\n")].map(|(name,last)|{
   // The first frame moves nothing, so only `last` can make an animation end elsewhere.
   fs::write(data.join("Models/Cars/fan.v3o"),[model,&wind.replace("wind",name),last].concat()).unwrap();
   fs::write(data.join("fan.e4p"),[text("ModelName","mod:Models/Cars/fan.v3o"),word("defanim"),vec![0;8],text("name",name)].concat()).unwrap();
   load_static(&data,"mod:fan.e4p").unwrap().sways.len()
  });
  assert_eq!(moving,[1,1,0]);
  fs::remove_dir_all(base).unwrap();
 }
 #[test] fn a_prototype_shows_without_the_parts_switched_off(){
  let base=tree("parts");
  let data=base.join("Data");
  let model="[VNUM=1.43]\nSRF, wood, 0, 0, 0, car.dds, 517, 0, 0, 0, , 0, 0\nD,0,0,0,0,256,0,0,0\nD,100,0,0,0,256,0,1024,0\nD,0,100,0,0,256,0,0,1024\nP,3,1,2,3,0,0,0,0,1\n";
  fs::write(data.join("Models/Cars/log.v3o"),model).unwrap();
  let word=|text:&str|(text.len() as u32).to_le_bytes().into_iter().chain(text.encode_utf16().flat_map(u16::to_le_bytes)).collect::<Vec<u8>>();
  let text=|name:&str,value:&str|[word(name),4u32.to_le_bytes().to_vec(),word(value)].concat();
  let part=|name:&str,x:f32|[text("Name",name),text("Filename","mod:log.e4p"),["PosX","PosY","PosZ"].map(|axis|[word(axis),2u32.to_le_bytes().to_vec(),x.to_le_bytes().to_vec()].concat()).concat()].concat();
  let log=text("ModelName","mod:Models/Cars/log.v3o");
  fs::write(data.join("log.e4p"),&log).unwrap();
  fs::write(data.join("tree.e4p"),[part("B1",1.0),part("S2",2.0),log].concat()).unwrap();
  assert_eq!(part_names(&data,"mod:tree.e4p"),["b1","s2"]);
  let left=|off:&[&str]|load_less(&data,"mod:tree.e4p",false,&off.iter().map(|name|name.to_string()).collect::<Vec<_>>()).unwrap().vertices.iter().step_by(3).map(|vertex|vertex.position[2]).collect::<Vec<_>>();
  assert_eq!((left(&[]),left(&["b1"]),left(&["b1","s2"])),(vec![0.0,1.0,2.0],vec![0.0,2.0],vec![0.0]));
  fs::remove_dir_all(base).unwrap();
 }
 #[test] fn bones_move_a_model_over_and_over_but_not_in_place_of_a_missing_animation(){
  let base=tree("bones");
  let data=base.join("Data");
  let bone=format!("K, lamp, 0, {}2, 1, 1024, 2, 1024\n","0, ".repeat(32));
  let model="[VNUM=1.43]\nSRF, glass, 0, 0, 0, car.dds, 517, 0, 0, 0, , 0, 0\nD,0,0,0,0,256,0,0,0\nD,100,0,0,0,256,0,0,0\nD,0,100,0,0,256,0,0,0\nP,3,1,2,3,0,0,0,0,1\n";
  fs::write(data.join("Models/Cars/lamp.v3o"),[model,&bone].concat()).unwrap();
  // Two frames of the one bone, the second turned by a quarter: x becomes y.
  let mut poses=b"VMOTC\x01".to_vec();
  poses.extend([1u16.to_le_bytes().to_vec(),2u32.to_le_bytes().to_vec(),1u32.to_le_bytes().to_vec(),b"rotate".to_vec(),vec![0;18],2u16.to_le_bytes().to_vec(),1u16.to_le_bytes().to_vec(),vec![0;48],500u32.to_le_bytes().to_vec(),1u32.to_le_bytes().to_vec(),vec![0;48],b"lamp\0".to_vec()].concat());
  for row in [[1.0f32,0.0,0.0,0.0],[0.0,1.0,0.0,0.0],[0.0,0.0,1.0,0.0],[0.0,0.0,0.0,1.0],[0.0,-1.0,0.0,0.0],[1.0,0.0,0.0,0.0],[0.0,0.0,1.0,0.0],[0.0,0.0,0.0,1.0]]{poses.extend(row.iter().flat_map(|v|v.to_le_bytes()));}
  fs::write(data.join("Models/Cars/lamp.vmo"),poses).unwrap();
  let word=|text:&str|(text.len() as u32).to_le_bytes().into_iter().chain(text.encode_utf16().flat_map(u16::to_le_bytes)).collect::<Vec<u8>>();
  let text=|name:&str,value:&str|[word(name),4u32.to_le_bytes().to_vec(),word(value)].concat();
  let sways=|animation:&str|{
   fs::write(data.join("lamp.e4p"),[text("ModelName","mod:Models/Cars/lamp.v3o"),word("defanim"),vec![0;8],text("name",animation)].concat()).unwrap();
   load_static(&data,"mod:lamp.e4p").unwrap().sways
  };
  let found=sways("rotate");
  assert_eq!((found.len(),found[0][0].lasts,found[0][0].moved.len()),(1,0.5,0));
  assert_eq!(found[0][1].moved[1],(1,[-1.0,1.0,0.0],[-1.0,0.0,0.0]));
  // The model stands in the first pose of its file then, which is no reason to play it.
  assert!(sways("blink").is_empty());
  fs::remove_dir_all(base).unwrap();
 }
 #[test] fn units_come_from_the_mod_if_it_has_any(){
  let base=tree("units");
  let unit=|at:&str,text:&[u8]|{fs::create_dir_all(base.join(at)).unwrap();fs::write(base.join(at).join("unit.xml"),text).unwrap();};
  let wide:Vec<u8>=[0xff,0xfe].into_iter().chain("<unit id=\"RTW\">\r\n<campaign><prototype name=\"mod:a/old.e4p\" /></campaign>\r\n<freeplay><prototype name=\"mod:a/rtw.e4p\" /></freeplay></unit>"
   .encode_utf16().flat_map(u16::to_le_bytes)).collect();
  unit("Data/Units/Vehicles/Ambulance/020RTW",&wide);
  unit("Data/Units/Vehicles/Ambulance/010NEF",b"<unit id=\"NEF\"><freeplay><prototype name=\"mod:a/nef.e4p\" /></freeplay></unit>");
  unit("Data/Units/Vehicles/Police/005SW",b"<unit id=\"SW\"><campaign><missions value = \"3 14\"><prototype name=\"mod:p/sw3.e4p\" /><price value=\"900\" /></missions></campaign><freeplay><prototype name=\"mod:p/sw.e4p\" /></freeplay></unit>");
  unit("Data/Units/Vehicles/Police/010STW",b"<unit id=\"STW\"><prototype name=\"mod:p/stw.e4p\" /></unit>");
  unit("Data/Units/Vehicles/Police/020Broken",b"<unit>");
  let spec=|name:&str,group:&str,prototype:&str|UnitSpec{name:name.into(),label:name.into(),group:group.into(),prototype:prototype.into(),..UnitSpec::default()};
  let stock=vec![spec("NEF","Ambulance","mod:a/nef.e4p"),spec("RTW","Ambulance","mod:a/rtw.e4p"),spec("SW","Police","mod:p/sw.e4p"),spec("STW","Police","mod:p/stw.e4p")];
  assert_eq!(mission_units(&base.join("Data"),14),[UnitSpec{price:900,..spec("SW","Police","mod:p/sw3.e4p")}]);
  assert_eq!(mission_units(&base.join("Data"),1),stock);
  assert_eq!(units(&base.join("Data")),stock);
  // A mod without units plays with the stock ones, a mod with units with its own only.
  assert_eq!(units(&base.join("Mods/Test")),stock);
  unit("Mods/Test/Units/Vehicles/Fire Department/01_HLF_1",b"<unit id=\"01_HLF_1\"><freeplay><prototype name=\"mod:f/hlf.e4p\" /></freeplay></unit>");
  assert_eq!(units(&base.join("Mods/Test")),vec![spec("01_HLF_1","Fire Department","mod:f/hlf.e4p")]);
  fs::remove_dir_all(base).unwrap();
 }
 #[test] fn a_vehicle_comes_with_somebody_on_every_seat(){
  let base=tree("crew");
  let unit=|at:&str,text:&str|{fs::create_dir_all(base.join(at)).unwrap();fs::write(base.join(at).join("unit.xml"),text).unwrap();};
  fs::create_dir_all(base.join("Data/Lang/de")).unwrap();
  fs::write(base.join("Data/Lang/de/infotexts.xml"),"<strings><string name=\"ID_NAME_ITW\">Intensivtransportwagen</string><string name=\"ID_NAME_DIVER\">Taucher</string></strings>").unwrap();
  for (id,file) in [("DOCTOR","doctor_m"),("PARAMEDICS","medic"),("DIVER","diver")] {
   unit(&format!("Data/Units/Personnel/Ambulance/{id}"),&format!("<unit id=\"{id}\"><freeplay><prototypes><prototype name=\"mod:p/{file}.e4p\" alternative=\"{}\" level=\"0\"/><prototype name=\"mod:p/up.e4p\" level=\"2\"/></prototypes><price value=\"25\"/></freeplay></unit>",if id=="DOCTOR"{"mod:p/doctor_f.e4p"}else{""}));
  }
  unit("Data/Units/Vehicles/Ambulance/040ITW","<unit id=\"ITW\"><freeplay><prototype name=\"mod:a/itw.e4p\" /><price value=\"6000\" /><space value=\"3\" /><loadspace value=\"9\" /><personnel>
    <unit id=\"DIVER\" /><unit id=\"DOCTOR\"><defaultcount value = \"1\" /></unit><unit id=\"PARAMEDICS\">\r\n<defaultcount value=\"1\" /></unit></personnel></freeplay></unit>");
  unit("Data/Units/Vehicles/Fire Department/090FLB","<unit id=\"FLB\"><freeplay><prototype name=\"mod:f/flb.e4p\" /><space value=\"0\" /><personnel /><equipment /></freeplay></unit>");
  let chosen=&units(&base.join("Data"))[0];
  let names:Vec<&str>=chosen.choices.iter().map(|(name,..)|name.as_str()).collect();
  assert_eq!((chosen.label.as_str(),names,chosen.choices[0].1.as_str()),("Intensivtransportwagen",vec!["Taucher","DOCTOR","PARAMEDICS"],"mod:p/diver.e4p"));
  assert_eq!(chosen.sending(&chosen.crew),6075);
  assert_eq!(units(&base.join("Data")).into_iter().map(|unit|(unit.crew,unit.places)).collect::<Vec<_>>(),
   [(["doctor_m","medic","doctor_m"].map(|file|format!("mod:p/{file}.e4p")).to_vec(),[3,9]),(vec![],[0,0])]);
  assert_eq!(others(&base.join("Data")),HashMap::from([("mod:p/doctor_m.e4p".to_string(),"mod:p/doctor_f.e4p".to_string())]));
  assert_eq!(labels(&base.join("Data")).get("mod:p/doctor_f.e4p").map(String::as_str),Some("DOCTOR"));
  fs::remove_dir_all(base).unwrap();
 }
 #[test] fn work_for_all_cores_comes_back_in_order(){
  let numbers:Vec<u32>=(0..1000).collect();
  assert_eq!(on_all_cores(&numbers,|n|n*2),numbers.iter().map(|n|n*2).collect::<Vec<_>>());
  assert!(on_all_cores(&[] as &[u32],|n|*n).is_empty());
 }
 #[test] fn a_packed_picture_looks_like_the_one_it_was_made_of(){
  for (kind,opaque) in [(1,true),(3,false)] {
   // Red rises where blue falls.
   let pixels:Vec<u8>=(0..16*8).flat_map(|at|[(at%16*16) as u8,90,240-(at%16*16) as u8,if opaque{255}else{40+(at%16*8+at/16) as u8}]).collect();
   let blocks=pack(16,8,pixels.clone(),opaque);
   assert_eq!((blocks.kind,blocks.levels.len()),(kind,5));
   // Read back by the decoder of the game's own pictures.
   let mut file=vec![0;128];
   for (at,bytes) in [(0,*b"DDS "),(4,124u32.to_le_bytes()),(12,8u32.to_le_bytes()),(16,16u32.to_le_bytes()),(76,32u32.to_le_bytes()),(80,4u32.to_le_bytes()),(84,if opaque{*b"DXT1"}else{*b"DXT5"})]{file[at..at+4].copy_from_slice(&bytes);}
   file.extend(&blocks.levels[0]);
   let back=dds::decode_dds(&file).unwrap().pixels;
   let off=back.iter().zip(&pixels).map(|(a,b)|a.abs_diff(*b)).max().unwrap();
   assert!(off<12,"{off}");
  }
 }
 #[test] fn packed_and_plain_files_read_the_same(){
  let base=tree("packed");
  // `Fire` as zlib stores it without making it smaller.
  let mut packed=[v3o_packed::MAGIC,1,4,0,0].map(u32::to_le_bytes).concat();
  packed.extend([0x78,0x01,0x01,4,0,0xfb,0xff]);
  packed.extend(b"Fire");
  for (name,bytes) in [("a.txt",packed.as_slice()),("b.txt",b"Fire")]{fs::write(base.join(name),bytes).unwrap();assert_eq!(read_text(&base.join(name)).unwrap(),"Fire");}
  fs::remove_dir_all(base).unwrap();
 }
 #[test] fn a_mod_without_german_texts_is_read_in_english(){
  let base=tree("lang");
  let mod_root=base.join("Mods/Test");
  for file in ["Data/Lang/de/gui.xml","Data/Lang/en/gui.xml","Mods/Test/Lang/en/gui.xml"]{let file=base.join(file);fs::create_dir_all(file.parent().unwrap()).unwrap();fs::write(file,"x").unwrap();}
  assert!(resolve_game_ref(&mod_root,"mod:Lang/de/gui.xml").unwrap().ends_with("Mods/Test/Lang/en/gui.xml"));
  assert!(resolve_game_ref(&mod_root,"base:Lang/de/gui.xml").unwrap().ends_with("Data/Lang/de/gui.xml"));
  fs::create_dir_all(mod_root.join("Lang/de")).unwrap();
  assert!(resolve_game_ref(&mod_root,"mod:Lang/de/gui.xml").unwrap().ends_with("Data/Lang/de/gui.xml"));
  fs::remove_dir_all(base).unwrap();
 }
 #[test] fn textures_resolve_next_to_the_model_then_in_basedata(){
  let base=tree("tex");
  let model=base.join("Mods/Test/Models/Cars/car.v3o");
  assert!(resolve_texture(&model,"car.dds").unwrap().starts_with(base.join("Mods")));
  assert!(resolve_texture(&model,"wall.dds").unwrap().ends_with("basedata/wall.dds"));
  fs::create_dir_all(base.join("Data/Models/Wheels")).unwrap();
  fs::write(base.join("Data/Models/Wheels/wheel.png"),b"wheel").unwrap();
  assert!(resolve_texture(&model,r"..\Wheels\wheel.png").unwrap().ends_with("Data/Models/Wheels/wheel.png"));
  assert!(resolve_texture(&model,"../../../../secret.png").is_none());
  assert!(resolve_texture(&model,"missing.dds").is_none());
  assert!(resolve_texture(&model,"").is_none());
  fs::remove_dir_all(base).unwrap();
 }
 #[test] fn grounds_say_where_nobody_drives(){
  let ground=|name:&str,[car,rough,boat]:[&str;3]|format!("<terrain name=\"{name}\">\n<car value=\"{car}\" /><truck value=\"0.0\" />\n<offroad value=\"{rough}\" /><boat value=\"{boat}\" /></terrain>\n");
  let grounds=Grounds::read(&format!("<terrains>{}{}{}{}</terrains>",ground("No vehicles",["0.0";3]),ground("Rails",["0.0","0.3","0.0"]),ground("Deep Water",["0.0","0.0","1.0"]),ground("Odd",["x","0.0","0.0"])));
  let bars=|terrain:&str|grounds.bars(&em4_formats::e4m::Area{name:String::new(),id:1,min:[0.0;3],max:[1.0;3],terrain:terrain.into(),points:Vec::new()});
  assert_eq!(["no Vehicles","Barricade","Rails","Deep Water","Odd","Road"].map(bars),[true,true,false,false,false,false]);
  let rails=|terrain:&str|grounds.rails(&em4_formats::e4m::Area{name:String::new(),id:1,min:[0.0;3],max:[1.0;3],terrain:terrain.into(),points:Vec::new()});
  assert_eq!(["No vehicles","rails","Deep Water"].map(rails),[false,true,false]);
  let tracks=Grounds::read("<terrain name=\"Rails\"><boat value=\"0.0\" /><civilian value=\"0.0\" /><squad value=\"0.0\" /></terrain><terrain name=\"Puddle\"><boat value=\"0.0\" /><civilian value=\"0.0\" /><squad value=\"1.0\" /></terrain>");
  let afoot=|terrain:&str|tracks.afoot(&em4_formats::e4m::Area{name:String::new(),id:1,min:[0.0;3],max:[1.0;3],terrain:terrain.into(),points:Vec::new()});
  assert_eq!(["Rails","Puddle","Barricade","Road"].map(afoot),[true,false,true,false]);
 }
 #[test] fn soft_ground_slows_down_but_for_the_roads_over_it(){
  let grounds=Grounds::read("<terrain name=\"Land\"><car value=\"0.5\" /><offroad value=\"0.8\" /></terrain><terrain name=\"Road\"><car value=\"1.0\" /></terrain>");
  let area=|terrain:&str,to:f32|em4_formats::e4m::Area{name:String::new(),id:1,min:[0.0;3],max:[to,to,1.0],terrain:terrain.into(),points:[[0.0,0.0,0.0],[to,0.0,0.0],[to,to,0.0],[0.0,to,0.0]].to_vec()};
  let areas=[area("LAND",90.0),area("No animals",90.0),area("Road",30.0)];
  assert_eq!([[60.0,60.0],[20.0,20.0],[95.0,20.0]].map(|p|grounds.pace(&areas,p,1)),[0.5,1.0,1.0]);
  assert_eq!([0,2,ROUGH].map(|class|grounds.pace(&areas,[60.0,60.0],class)),[0.5,1.0,0.8]);
 }
 #[test] fn a_child_brings_its_own_children(){
  let base=tree("nested");
  fs::create_dir_all(base.join("Data/Prototypes")).unwrap();
  fs::write(base.join("Data/Models/part.v3o"),b"[VNUM=1.43]\nSRF, body, 0,0,0,body.dds\nD,0,0,0,0,256,0,0,0\nD,100,0,0,0,256,0,1024,0\nD,0,100,0,0,256,0,0,1024\nP,3,1,2,3,0,0,0,0,1\n").unwrap();
  let wide=|text:&str|[(text.len() as u32).to_le_bytes().to_vec(),text.encode_utf16().flat_map(u16::to_le_bytes).collect()].concat();
  // A house with a post, that with a lamp, and the lamp names the house again.
  for (name,child,x) in [("house","post",10.0f32),("post","lamp",5.0),("lamp","house",1.0)] {
   let mut bytes=[wide("ModelName"),4u32.to_le_bytes().to_vec(),wide("mod:Models/part.v3o"),wide("Filename"),4u32.to_le_bytes().to_vec(),wide(&format!("mod:Prototypes/{child}.e4p"))].concat();
   for (field,value) in [("PosX",x),("PosY",0.0),("PosZ",0.0)]{bytes.extend([wide(field),2u32.to_le_bytes().to_vec(),value.to_le_bytes().to_vec()].concat());}
   fs::write(base.join(format!("Data/Prototypes/{name}.e4p")),bytes).unwrap();
  }
  let mesh=load_static(&base.join("Data"),"mod:Prototypes/house.e4p").unwrap();
  assert_eq!(mesh.vertices.iter().step_by(3).map(|vertex|vertex.position[0]).collect::<Vec<_>>(),[0.0,10.0,15.0]);
  fs::remove_dir_all(base).unwrap();
 }
}
