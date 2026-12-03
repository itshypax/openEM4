//! Locating and loading game assets below `Data/` or `Mods/<name>/`. Never writes.
use std::{fs,path::{Path,PathBuf}};
use em4_formats::{e4p_assembly::{self,Attachment},skeletal,v3o_mesh::{self,Mesh}};

fn is_mod_root(root:&Path)->bool{
 root.parent().and_then(|p|p.file_name()).is_some_and(|n|n.to_string_lossy().eq_ignore_ascii_case("Mods"))
}
/// The original game's `Data` directory that a mod falls back to.
pub fn base_data(root:&Path)->Option<PathBuf>{
 if !is_mod_root(root){return Some(root.to_path_buf());}
 let base=root.parent()?.parent()?.join("Data");
 base.is_dir().then_some(base)
}
pub fn data_root(path:&Path)->Result<PathBuf,String>{
 // Standalone games use Data/, while mods live under Mods/<mod name>/.
 for ancestor in path.ancestors(){
  let Some(name)=ancestor.file_name()else{continue};
  if name.to_string_lossy().eq_ignore_ascii_case("Data"){return Ok(ancestor.to_path_buf());}
  if is_mod_root(ancestor){return Ok(ancestor.to_path_buf());}
 }
 Err("file must be inside Data/ or Mods/<mod name>/".into())
}
pub fn lookup_in_root(root:&Path,relative:&str)->Option<PathBuf>{
 if relative.split('/').any(|c|c==".."||c.contains(':')){return None;}
 // Exact spelling is the common case and skips one directory listing per path component.
 let direct=root.join(relative);
 if direct.is_file(){return Some(direct);}
 let mut current=root.to_path_buf();
 for component in relative.split('/'){
  if component.is_empty()||component=="."{continue;}
  current=fs::read_dir(&current).ok()?.flatten().find(|e|
   e.file_name().to_string_lossy().eq_ignore_ascii_case(component))?.path();
 }
 current.is_file().then_some(current)
}
pub fn resolve_game_ref(root:&Path,reference:&str)->Option<PathBuf>{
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
pub fn decode_image(path:&Path)->Result<(u32,u32,Vec<u8>),String>{
 let bytes=fs::read(path).map_err(|e|e.to_string())?;
 if path.extension().is_some_and(|e|e.to_string_lossy().eq_ignore_ascii_case("dds")){
  em4_formats::dds::decode_dds(&bytes).map(|im|(im.width,im.height,im.pixels)).map_err(|e|e.to_string())
 }else{
  // TGA has no signature to guess from, so the extension decides first.
  let decoded=match image::ImageFormat::from_path(path){
   Ok(format)=>image::load_from_memory_with_format(&bytes,format).or_else(|_|image::load_from_memory(&bytes)),
   Err(_)=>image::load_from_memory(&bytes),
  };
  decoded.map(|im|{let rgba=im.to_rgba8();(rgba.width(),rgba.height(),rgba.into_raw())}).map_err(|e|e.to_string())
 }
}

pub fn append_model(target:&mut Mesh,source:Mesh,attachment:Option<&Attachment>,transpose_rotation:bool){
 let vertex_start=target.vertices.len() as u32;
 let surface_start=target.surfaces.len();
 let mut verts=source.vertices;
 if let Some(a)=attachment {
  for v in &mut verts {
   let p=v.position;let r=&a.rotation;
   let matrix=|row:usize,col:usize|if transpose_rotation{r[col*3+row]}else{r[row*3+col]};
   // V3O coordinates are already converted in v3o_mesh; E4P attachment
   // offsets are in the same working coordinate units and must not be divided again.
   v.position=[
    matrix(0,0)*p[0]+matrix(0,1)*p[1]+matrix(0,2)*p[2]+a.position[0],
    matrix(1,0)*p[0]+matrix(1,1)*p[1]+matrix(1,2)*p[2]+a.position[1],
    matrix(2,0)*p[0]+matrix(2,1)*p[1]+matrix(2,2)*p[2]+a.position[2],
   ];
   let n=v.normal;
   v.normal=[matrix(0,0)*n[0]+matrix(0,1)*n[1]+matrix(0,2)*n[2],
    matrix(1,0)*n[0]+matrix(1,1)*n[1]+matrix(1,2)*n[2],
    matrix(2,0)*n[0]+matrix(2,1)*n[1]+matrix(2,2)*n[2]];
  }
 }
 target.vertices.extend(verts);
 target.surfaces.extend(source.surfaces);
 for mut t in source.triangles{
  for i in &mut t.indices{*i+=vertex_start;}
  t.surface_index+=surface_start;
  target.triangles.push(t);
 }
}

/// The poses all grown persons share; a model's own file has little more than its bind pose.
const SHARED_POSES:&str="mod:Models/Persons/adult_anim.vmo";
/// Puts the vertices of a skeletal model where the first frame of an animation has them: of the one
/// named, or else of the bind pose. The model's own poses go before the shared ones.
fn stand(root:&Path,model_ref:&str,skeleton:&skeletal::Skeleton,mesh:&mut Mesh,animation:Option<&str>)->Result<(),String>{
 // A mod that brings its own model may leave the poses to the game.
 let own=model_ref.rsplit_once('.').and_then(|(stem,_)|resolve_game_ref(root,&format!("{stem}.vmo")));
 let files:Vec<Vec<u8>>=own.into_iter().chain(resolve_game_ref(root,SHARED_POSES)).filter_map(|path|fs::read(path).ok()).collect();
 // Some models have no `BindPose`; the first animation of their file starts with one.
 for name in animation.into_iter().chain(["BindPose",""]) {
  for file in &files {
   let posed=skeletal::animation(file,name).ok().flatten().and_then(|animation|animation.pose(0,skeleton,&mesh.vertices));
   if let Some(vertices)=posed{mesh.vertices=vertices;return Ok(());}
  }
 }
 Err("no pose for the bones of the model".into())
}
/// A model with every surface texture replaced by its resolved absolute path, or empty if missing.
/// A skeletal model stands as the first frame of `animation` has it.
fn load_part(root:&Path,model_ref:&str,animation:Option<&str>)->Result<Mesh,String>{
 let path=resolve_game_ref(root,model_ref).ok_or_else(||format!("model not found: {model_ref}"))?;
 let bytes=fs::read(&path).map_err(|e|format!("{}: {e}",path.display()))?;
 let mut mesh=v3o_mesh::parse(&bytes).map_err(|e|format!("{}: {e}",path.display()))?;
 if let Some(skeleton)=skeletal::skeleton(&bytes).map_err(|e|format!("{}: {e}",path.display()))? {
  stand(root,model_ref,&skeleton,&mut mesh,animation).map_err(|e|format!("{}: {e}",path.display()))?;
 }
 for surface in &mut mesh.surfaces {
  let found=resolve_texture(&path,&surface.texture);
  if found.is_none()&&!surface.texture.trim().is_empty(){mesh.warnings.push(format!("texture not found: {}",surface.texture));}
  surface.texture=found.map(|p|p.to_string_lossy().into_owned()).unwrap_or_default();
 }
 Ok(mesh)
}
/// Reads a text file of the game: UTF-16 with a byte order mark, or one byte per character.
pub fn read_text(path:&Path)->std::io::Result<String>{
 let bytes=fs::read(path)?;
 Ok(match bytes.as_slice() {
  [0xff,0xfe,rest@..]=>String::from_utf16_lossy(&rest.chunks_exact(2).map(|c|u16::from_le_bytes([c[0],c[1]])).collect::<Vec<_>>()),
  [0xef,0xbb,0xbf,rest@..]=>String::from_utf8_lossy(rest).into_owned(),
  // Latin-1 maps every byte to the code point of the same number.
  other=>other.iter().map(|&b|b as char).collect(),
 })
}
/// The value of attribute `name` in the first `<tag ...>` after byte `from`.
// shortcut: plain text search, good for the flat unit files; take an XML reader once nested files are read.
fn attribute<'a>(text:&'a str,from:usize,tag:&str,name:&str)->Option<&'a str>{
 let start=from+text[from..].find(&format!("<{tag} "))?;
 let element=&text[start..start+text[start..].find('>')?];
 let value=&element[element.find(&format!("{name}=\""))?+name.len()+2..];
 Some(&value[..value.find('"')?])
}
/// A vehicle the player can call, as a unit file of the game describes it.
#[derive(Clone,Debug,PartialEq)]
pub struct UnitSpec {pub name:String,
 /// The folder the unit is filed under, such as `Fire Department`.
 pub group:String,pub prototype:String}
/// The vehicles under `Units/Vehicles/<group>/<unit>/unit.xml`, in the order of their folders.
/// A mod that brings units of its own replaces the ones of the base game.
pub fn units(root:&Path)->Vec<UnitSpec>{
 fn folders(dir:&Path)->Vec<PathBuf>{
  let mut found:Vec<PathBuf>=fs::read_dir(dir).into_iter().flatten().flatten().map(|e|e.path()).filter(|p|p.is_dir()).collect();
  found.sort_by_key(|p|p.file_name().map(|n|n.to_string_lossy().to_lowercase()));
  found
 }
 let child=|dir:&Path,name:&str|folders(dir).into_iter().find(|p|p.file_name().is_some_and(|n|n.to_string_lossy().eq_ignore_ascii_case(name)));
 for data in [Some(root.to_path_buf()),base_data(root).filter(|base|base!=root)].into_iter().flatten() {
  let Some(vehicles)=child(&data,"Units").and_then(|units|child(&units,"Vehicles")) else{continue};
  let mut found=Vec::new();
  for group in folders(&vehicles) {
   for unit in folders(&group) {
    let Some(text)=fs::read_dir(&unit).into_iter().flatten().flatten().map(|e|e.path())
     .find(|p|p.file_name().is_some_and(|n|n.to_string_lossy().eq_ignore_ascii_case("unit.xml"))).and_then(|p|read_text(&p).ok()) else{continue};
    // Campaign and freeplay may name different prototypes; this is freeplay.
    let freeplay=text.find("<freeplay").unwrap_or(0);
    if let (Some(name),Some(prototype))=(attribute(&text,0,"unit","id"),attribute(&text,freeplay,"prototype","name")) {
     found.push(UnitSpec{name:name.to_string(),group:group.file_name().unwrap_or_default().to_string_lossy().into_owned(),prototype:prototype.to_string()});
    }
   }
  }
  if !found.is_empty(){return found;}
 }
 Vec::new()
}
/// A prototype's body with its directly attached children in their closed, resting pose. Its wheels
/// and the children that have a name come apart, each with where it sits: wheels turn, and scripts
/// switch named children on and off.
pub fn load_parts(root:&Path,prototype:&str)->Result<(Mesh,Vec<(Attachment,Mesh)>),String>{
 let path=resolve_game_ref(root,prototype).ok_or("prototype file not found")?;
 let bytes=fs::read(&path).map_err(|e|e.to_string())?;
 let assembly=e4p_assembly::parse(&bytes).map_err(|e|e.to_string())?;
 let mut mesh=load_part(root,&assembly.body_model.ok_or("prototype names no model")?,e4p_assembly::default_animation(&bytes).as_deref())?;
 let mut wheels=Vec::new();
 for child in assembly.attachments {
  // A missing or unreadable child must not cost the whole object.
  let part=resolve_game_ref(root,&child.prototype).and_then(|p|e4p_assembly::parse_file(&p).ok())
   .and_then(|d|d.body_model).and_then(|m|load_part(root,&m,None).ok());
  let Some(mut part)=part else{continue};
  mesh.warnings.append(&mut part.warnings);
  if child.category=="wheel"||!child.name.is_empty(){wheels.push((child,part));}else{append_model(&mut mesh,part,Some(&child),false);}
 }
 Ok((mesh,wheels))
}
/// A prototype as one mesh that does not move.
pub fn load_static(root:&Path,prototype:&str)->Result<Mesh,String>{
 let (mut mesh,wheels)=load_parts(root,prototype)?;
 for (place,wheel) in wheels{append_model(&mut mesh,wheel,Some(&place),false);}
 Ok(mesh)
}

#[cfg(test)]
mod tests {
 use super::*;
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
 #[test] fn mod_overrides_base_and_falls_back(){
  let base=tree("refs");
  let (data,modded)=(base.join("Data"),base.join("Mods/Test"));
  assert_eq!(data_root(&modded.join("Maps/freeplay.e4m")).unwrap(),modded);
  assert_eq!(fs::read(resolve_game_ref(&modded,"mod:Models/Cars/car.dds").unwrap()).unwrap(),b"mod");
  fs::remove_file(modded.join("Models/Cars/Car.DDS")).unwrap();
  assert_eq!(fs::read(resolve_game_ref(&modded,"mod:Models/Cars/car.dds").unwrap()).unwrap(),b"base");
  assert!(resolve_game_ref(&data,"mod:../secret").is_none());
  fs::remove_dir_all(base).unwrap();
 }
 #[test] fn units_come_from_the_mod_if_it_has_any(){
  let base=tree("units");
  let unit=|at:&str,text:&[u8]|{fs::create_dir_all(base.join(at)).unwrap();fs::write(base.join(at).join("unit.xml"),text).unwrap();};
  let wide:Vec<u8>=[0xff,0xfe].into_iter().chain("<unit id=\"RTW\">\r\n<campaign><prototype name=\"mod:a/old.e4p\" /></campaign>\r\n<freeplay><prototype name=\"mod:a/rtw.e4p\" /></freeplay></unit>"
   .encode_utf16().flat_map(u16::to_le_bytes)).collect();
  unit("Data/Units/Vehicles/Ambulance/020RTW",&wide);
  unit("Data/Units/Vehicles/Ambulance/010NEF",b"<unit id=\"NEF\"><freeplay><prototype name=\"mod:a/nef.e4p\" /></freeplay></unit>");
  unit("Data/Units/Vehicles/Police/010STW",b"<unit id=\"STW\"><prototype name=\"mod:p/stw.e4p\" /></unit>");
  unit("Data/Units/Vehicles/Police/020Broken",b"<unit>");
  let spec=|name:&str,group:&str,prototype:&str|UnitSpec{name:name.into(),group:group.into(),prototype:prototype.into()};
  let stock=vec![spec("NEF","Ambulance","mod:a/nef.e4p"),spec("RTW","Ambulance","mod:a/rtw.e4p"),spec("STW","Police","mod:p/stw.e4p")];
  assert_eq!(units(&base.join("Data")),stock);
  // A mod without units plays with the stock ones, a mod with units with its own only.
  assert_eq!(units(&base.join("Mods/Test")),stock);
  unit("Mods/Test/Units/Vehicles/Fire Department/01_HLF_1",b"<unit id=\"01_HLF_1\"><freeplay><prototype name=\"mod:f/hlf.e4p\" /></freeplay></unit>");
  assert_eq!(units(&base.join("Mods/Test")),vec![spec("01_HLF_1","Fire Department","mod:f/hlf.e4p")]);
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
}
