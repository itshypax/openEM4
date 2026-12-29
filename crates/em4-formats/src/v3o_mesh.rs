//! Geometry decoder for unpacked V3O 1.43 text, including packed sources.
//! Coordinates and UV normalization are experimental; no rendering claim.
use std::io::{self,ErrorKind};
use serde::Serialize;
fn bad(s:&str)->io::Error {io::Error::new(ErrorKind::InvalidData,s.to_owned())}
#[derive(Clone,Debug,Serialize)]
pub struct Vertex {pub position:[f32;3],pub normal:[f32;3],pub uv:[f32;2]}
/// How the sky shows on a surface. The prototype says so, a model alone does not.
#[derive(Clone,Copy,Debug,Default,PartialEq,Serialize)]
pub enum Shine {#[default] None,
 /// As much as the alpha of the texture says (`AlphaReflection`).
 Alpha,
 /// Everywhere (`Reflection`).
 Full}
#[derive(Debug,Serialize)]
pub struct Surface {pub name:String,pub texture:String,pub shine:Shine,
 /// Whether the alpha of the texture is how much one sees of the surface. A file marks most of those that are, but not all.
 pub see_through:bool}
#[derive(Debug,Serialize)]
pub struct Triangle {pub indices:[u32;3],pub surface_index:usize}
#[derive(Debug,Serialize)]
pub struct Mesh {pub version:String,pub vertices:Vec<Vertex>,pub triangles:Vec<Triangle>,pub surfaces:Vec<Surface>,pub warnings:Vec<String>,
 /// What moves of it all the time: the frames of each model it is made of that has some for that.
 pub sways:Vec<Vec<Frame>>}
fn number(s:&str)->io::Result<i32>{s.trim().parse().map_err(|_|bad("invalid V3O integer"))}
fn count(s:&str,tag:&str)->Option<usize>{
 s.trim().strip_prefix(tag)?.strip_suffix(']')?.parse().ok()
}
/// Mod exporters write Latin-1 names; the records themselves are ASCII.
pub(crate) fn text(unpacked:&[u8])->std::borrow::Cow<'_,str>{
 match std::str::from_utf8(unpacked){Ok(s)=>s.into(),Err(_)=>unpacked.iter().map(|&b|b as char).collect::<String>().into()}
}
pub fn parse(bytes:&[u8])->io::Result<Mesh>{
 let unpacked=crate::v3o_packed::unpack(bytes)?;
 let s=text(&unpacked);
 let mut version=String::new();
 let (mut nv,mut np,mut ns)=(None,None,None);
 let (mut vertices,mut triangles,mut surfaces)=(Vec::new(),Vec::new(),Vec::new());
 let mut parts:Vec<&str>=Vec::new();
 for line in s.lines() {
  let line=line.trim();
  // The frames of animations are most of a large file and nothing to read here.
  if !line.starts_with(['[','S','D','P']){continue;}
  if let Some(v)=line.strip_prefix("[VNUM=").and_then(|x|x.strip_suffix(']')){version=v.into();}
  if let Some(n)=count(line,"[NUMVERTICES="){nv=Some(n);}
  if let Some(n)=count(line,"[NUMPOLYGONS="){np=Some(n);}
  if let Some(n)=count(line,"[NUMSURFACES="){ns=Some(n);}
  if !matches!(line.split(',').next(),Some("D"|"P"|"SRF")){continue;}
  parts.clear();
  parts.extend(line.split(',').map(str::trim));
  match parts[0] {
   "SRF"=>{
    if parts.len()<6{return Err(bad("truncated V3O surface"));}
    surfaces.push(Surface{name:parts[1].into(),texture:parts[5].into(),shine:Shine::None,see_through:parts.get(7).is_some_and(|kind|*kind=="2")});
   },
   "D"=>{
    if parts.len()<9{return Err(bad("truncated V3O vertex"));}
    let mut n=[0i32;8];for (i,v) in n.iter_mut().enumerate(){*v=number(parts[i+1])?;}
    vertices.push(Vertex{position:[n[0] as f32/100.0,n[1] as f32/100.0,n[2] as f32/100.0],
     normal:[n[3] as f32/256.0,n[4] as f32/256.0,n[5] as f32/256.0],
     uv:[n[6] as f32/1024.0,n[7] as f32/1024.0]});
   },
   "P"=>{
    if parts.len()<10{return Err(bad("truncated V3O polygon"));}
    let size=number(parts[1])?;
    if size!=3{return Err(bad("only V3O triangular polygons supported"));}
    let mut indices=[0u32;3];
    for (i,index) in indices.iter_mut().enumerate(){
     let n=number(parts[i+2])?;
     if n<=0{return Err(bad("V3O indices must be 1-based positive"));}
     *index=(n-1) as u32;
    }
    let mat=number(parts[9])?;
    if mat<=0{return Err(bad("invalid V3O surface index"));}
    triangles.push(Triangle{indices,surface_index:(mat-1) as usize});
   },_=>{}
  }
  if vertices.len()>2_000_000 || triangles.len()>2_000_000 || surfaces.len()>1024 {
   return Err(bad("V3O geometry exceeds safety limits"));
  }
 }
 if version.is_empty()&&vertices.is_empty(){return Err(bad("no V3O version or geometry"));}
 // The game loads models whose header counts are missing (1.41) or stale, so these only warn.
 let mut warnings=Vec::new();
 for (name,declared,actual) in [("vertices",nv,vertices.len()),("polygons",np,triangles.len()),("surfaces",ns,surfaces.len())] {
  if let Some(n)=declared {if n!=actual {warnings.push(format!("header declares {n} {name}, file has {actual}"));}}
 }
 if triangles.iter().any(|t|t.indices.iter().any(|&i|i as usize>=vertices.len())||t.surface_index>=surfaces.len()){
  return Err(bad("V3O face references invalid vertex or surface"));
 }
 Ok(Mesh{version,vertices,triangles,surfaces,warnings,sways:Vec::new()})
}
/// One frame of an animation a model brings itself, as doors and gates do: the vertices it moves, each with how far
/// from where the model has it and with the normal it has there. `lasts` is the seconds to the next frame.
#[derive(Debug,Serialize)]
pub struct Frame {pub name:String,pub lasts:f32,pub moved:Vec<(usize,[f32;3],[f32;3])>}
/// The frames of a model in the order of its file. They are named after their animation and numbered: `open0`, `open1`, `opened0`.
pub fn frames(bytes:&[u8])->io::Result<Vec<Frame>>{
 let unpacked=crate::v3o_packed::unpack(bytes)?;
 let s=text(&unpacked);
 let mut frames:Vec<Frame>=Vec::new();
 for line in s.lines() {
  if !line.trim_start().starts_with(['M','A']){continue;}
  let parts:Vec<_>=line.split(',').map(str::trim).collect();
  match parts[0] {
   "M" if parts.len()>=2=>frames.push(Frame{name:parts[1].into(),lasts:parts.get(2).and_then(|ms|ms.parse::<f32>().ok()).unwrap_or(0.0)/1000.0,moved:Vec::new()}),
   "A" if parts.len()>=8=>{
    let mut n=[0i32;7];for (i,v) in n.iter_mut().enumerate(){*v=number(parts[i+1])?;}
    if n[0]<=0{return Err(bad("V3O indices must be 1-based positive"));}
    let Some(frame)=frames.last_mut() else{return Err(bad("V3O vertex moved outside a frame"))};
    frame.moved.push(((n[0]-1) as usize,[n[1],n[2],n[3]].map(|v|v as f32/100.0),[n[4],n[5],n[6]].map(|v|v as f32/256.0)));
   },
   _=>{},
  }
 }
 Ok(frames)
}
/// The frames of one animation. Some models leave the number off where there is only one.
pub fn animation(mut frames:Vec<Frame>,name:&str)->Vec<Frame>{
 frames.retain(|frame|frame.name.get(..name.len()).is_some_and(|start|start.eq_ignore_ascii_case(name))
  &&frame.name[name.len()..].bytes().all(|b|b.is_ascii_digit()));
 frames
}
/// Seconds from the first frame of an animation to its last.
pub fn duration(frames:&[Frame])->f32{frames.iter().rev().skip(1).map(|frame|frame.lasts).sum()}
/// The vertices of a model so many seconds into an animation: on the straight line from one frame to the next, and at
/// the end in the last one. `still` is how the model has them.
pub fn pose(still:&[Vertex],frames:&[Frame],mut seconds:f32)->Vec<Vertex>{
 let mut vertices=still.to_vec();
 let mut at=0;
 while at+1<frames.len()&&seconds>=frames[at].lasts{seconds-=frames[at].lasts;at+=1;}
 let part=if at+1<frames.len(){seconds/frames[at].lasts}else{0.0};
 for (frame,weight) in frames.iter().skip(at).zip([1.0-part,part]) {
  for &(i,by,normal) in &frame.moved {
   let Some((vertex,still))=vertices.get_mut(i).zip(still.get(i)) else{continue};
   for axis in 0..3 {
    vertex.position[axis]+=by[axis]*weight;
    vertex.normal[axis]+=(normal[axis]-still.normal[axis])*weight;
   }
  }
 }
 vertices
}
#[cfg(test)]
mod tests {
 use super::*;
 #[test] fn a_door_swings_from_frame_to_frame_and_stays_in_the_last(){
  let s=b"[VNUM=1.43]\nM, open0, 500\nM, open1, 250\nA, 1, 100, 0, 50, 0, 0, 256\nM, open2, 9000\nA, 1, 200, 0, 50, 256, 0, 0\nM, opened, 250\nA, 1, 200, 0, 75, 256, 0, 0\nM, close0, 250\n";
  let of=|name|animation(frames(s).unwrap(),name);
  let still=[Vertex{position:[10.0,0.0,0.0],normal:[0.0,0.0,1.0],uv:[0.0,0.0]},Vertex{position:[7.0;3],normal:[0.0,0.0,1.0],uv:[0.0,0.0]}];
  let open=of("OPEN");
  assert_eq!((open.len(),duration(&open),of("opened").len(),of("ope").len(),of("shut").len()),(3,0.75,1,0,0));
  let at=|seconds|{let v=&pose(&still,&open,seconds)[0];(v.position,v.normal)};
  assert_eq!(at(0.0),([10.0,0.0,0.0],[0.0,0.0,1.0]));
  assert_eq!(at(0.25),([10.5,0.0,0.25],[0.0,0.0,1.0]));
  assert_eq!(at(0.625),([11.5,0.0,0.5],[0.5,0.0,0.5]));
  assert_eq!((at(0.75),at(99.0)),(([12.0,0.0,0.5],[1.0,0.0,0.0]),at(0.75)));
  assert_eq!(pose(&still,&open,0.625)[1].position,[7.0;3]);
  assert_eq!(pose(&still,&of("opened"),0.0)[0].position,[12.0,0.0,0.75]);
  assert!(super::frames(b"A, 1, 0, 0, 0, 0, 0, 0\n").is_err());
 }
 #[test] fn parses_triangle(){
  let s=b"[VNUM=1.43]\n[NUMSURFACES=1]\n[NUMVERTICES=3]\n[NUMPOLYGONS=1]\nSRF, body, 0,0,0,body.dds\nD,0,0,0,0,256,0,0,0\nD,100,0,0,0,256,0,1024,0\nD,0,100,0,0,256,0,0,1024\nP,3,1,2,3,0,0,0,0,1\n";
  let m=parse(s).unwrap();assert_eq!(m.triangles[0].indices,[0,1,2]);assert_eq!(m.vertices[1].position[0],1.0);
 }
 #[test] fn stale_header_count_warns(){
  let s=b"[VNUM=1.43]\n[NUMSURFACES=0]\n[NUMVERTICES=1]\n[NUMPOLYGONS=0]\n";
  assert_eq!(parse(s).unwrap().warnings.len(),1);
 }
 #[test] fn banner_latin1_and_missing_counts(){
  let s=b"[Exporter=Blender2v3o]\n[VNUM=1.41]\nSRF, T\xfcr, 0,0,0,body.dds\nD,0,0,0,0,256,0,0,0\nD,100,0,0,0,256,0,1024,0\nD,0,100,0,0,256,0,0,1024\nP,3,1,2,3,0,0,0,0,1\n";
  let m=parse(s).unwrap();
  assert_eq!((m.version.as_str(),m.triangles.len(),m.surfaces[0].name.as_str()),("1.41",1,"T\u{fc}r"));
  assert!(m.warnings.is_empty());
 }
 #[test] fn a_surface_says_whether_it_is_see_through(){
  let s=b"[VNUM=1.43]\nSRF, wall, 0, 0, 0, wall.dds, 517, 0, 0, 0, , 0, 0\nSRF, glass, 0, 0, 0, glass.dds, 517, 2, 0, 0, , 0, 1\nSRF, old, 0, 0, 0, old.dds\n";
  assert_eq!(parse(s).unwrap().surfaces.iter().map(|surface|surface.see_through).collect::<Vec<_>>(),[false,true,false]);
 }
 #[test] fn rejects_non_model_text(){assert!(parse(b"just some text\n").is_err());}
}
