//! Skeletal models: the bones a V3O lists and the poses a VMO holds for them.
//! A skeletal V3O gives each vertex in the space of the bone that moves it, so the model is a
//! heap of parts until a pose puts the bones in place.
use std::{collections::HashMap,io::{self,ErrorKind}};
use crate::v3o_mesh::Vertex;

fn bad(s:&str)->io::Error{io::Error::new(ErrorKind::InvalidData,s.to_owned())}

#[derive(Debug,PartialEq)]
pub struct Bone {
 pub name:String,
 /// The bone this one hangs on; it stands earlier in the list.
 pub parent:Option<usize>,
 /// The vertices it moves, each with its share of 1.
 pub weights:Vec<(usize,f32)>,
}
/// Where a vertex lies for a further bone that moves it.
#[derive(Debug,PartialEq)]
pub struct Blend {pub vertex:usize,pub bone:usize,pub position:[f32;3],pub normal:[f32;3]}
#[derive(Debug,PartialEq)]
pub struct Skeleton {pub bones:Vec<Bone>,pub blends:Vec<Blend>}

/// The bones of a V3O; None for a model without any.
pub fn skeleton(bytes:&[u8])->io::Result<Option<Skeleton>>{
 let unpacked=crate::v3o_packed::unpack(bytes)?;
 let text=crate::v3o_mesh::text(&unpacked);
 let mut skeleton=Skeleton{bones:Vec::new(),blends:Vec::new()};
 for line in text.lines() {
  // Most lines are vertices and frames, and most models have no bones at all.
  if !line.trim_start().starts_with(['K','B']){continue;}
  let parts:Vec<&str>=line.split(',').map(str::trim).collect();
  let int=|i:usize|parts.get(i).and_then(|s|s.parse::<i32>().ok()).ok_or_else(||bad("invalid V3O bone record"));
  // Indices count from 1 in the file.
  let index=|i:usize|int(i).and_then(|n|usize::try_from(n-1).map_err(|_|bad("V3O bone index must be positive")));
  match parts[0] {
   "K"=>{
    let parent=match int(2)? {0=>None,_=>Some(index(2)?)};
    if parent.is_some_and(|p|p>=skeleton.bones.len()){return Err(bad("V3O bone hangs on a later one"));}
    // Three links, a box, a matrix and eight numbers stand before the list of vertices.
    let count=usize::try_from(int(35)?).map_err(|_|bad("invalid V3O bone record"))?;
    let weights=(0..count).map(|n|Ok((index(36+n*2)?,int(37+n*2)? as f32/1024.0))).collect::<io::Result<Vec<_>>>()?;
    skeleton.bones.push(Bone{name:parts.get(1).copied().unwrap_or_default().to_string(),parent,weights});
   },
   "BP"=>{
    let scaled=|from:usize,by:f32|Ok::<_,io::Error>([int(from)? as f32/by,int(from+1)? as f32/by,int(from+2)? as f32/by]);
    skeleton.blends.push(Blend{vertex:index(7)?,bone:index(8)?,position:scaled(1,100.0)?,normal:scaled(4,256.0)?});
   },
   _=>{},
  }
  if skeleton.bones.len()>1024||skeleton.blends.len()>2_000_000{return Err(bad("V3O skeleton exceeds safety limits"));}
 }
 Ok((!skeleton.bones.is_empty()).then_some(skeleton))
}

#[derive(Debug,PartialEq)]
pub struct Animation {
 pub name:String,
 /// Milliseconds each frame lasts.
 pub durations:Vec<u32>,
 /// For each bone its name and a matrix for each frame: 4x4 by rows, relative to the bone it hangs on.
 pub bones:Vec<(String,Vec<[f32;16]>)>,
}

/// The animation of that name in a VMO file, if it has one; an empty name asks for the first.
/// A file starts with `VMOTC`, a byte,
/// the number of animations, of all frames and of bones. Each animation is its name, 17 bytes,
/// the number of frames and bones, then for each frame a box, a duration and 24 bytes, then for
/// each bone its name and a matrix for each frame.
pub fn animation(bytes:&[u8],name:&str)->io::Result<Option<Animation>>{
 if bytes.get(..5)!=Some(b"VMOTC"){return Err(bad("not a VMO file"));}
 let take=|at:usize,n:usize|bytes.get(at..at.checked_add(n)?);
 let u16_at=|at:usize|take(at,2).map(|b|u16::from_le_bytes([b[0],b[1]]) as usize).ok_or_else(||bad("truncated VMO"));
 let text=|at:usize|{
  let length=bytes.get(at..).and_then(|rest|rest.iter().take(256).position(|&b|b==0)).ok_or_else(||bad("VMO name without end"))?;
  Ok::<_,io::Error>((bytes[at..at+length].iter().map(|&b|b as char).collect::<String>(),at+length+1))
 };
 let mut at=16;
 for _ in 0..u16_at(6)? {
  let (found,after)=text(at)?;
  let (frames,bones)=(u16_at(after+17)?,u16_at(after+19)?);
  let times=after+21+frames*24;
  at=times+frames*28;
  let wanted=name.is_empty()||found.eq_ignore_ascii_case(name);
  let mut read=Vec::new();
  for _ in 0..bones {
   let (bone,matrices)=text(at)?;
   at=matrices+frames*64;
   if !wanted{continue;}
   let floats=take(matrices,frames*64).ok_or_else(||bad("truncated VMO"))?;
   read.push((bone,floats.chunks_exact(64).map(|m|std::array::from_fn(|i|f32::from_le_bytes([m[i*4],m[i*4+1],m[i*4+2],m[i*4+3]]))).collect()));
  }
  if wanted {
   let durations=take(times,frames*4).ok_or_else(||bad("truncated VMO"))?.chunks_exact(4).map(|b|u32::from_le_bytes([b[0],b[1],b[2],b[3]])).collect();
   return Ok(Some(Animation{name:found,durations,bones:read}));
  }
 }
 Ok(None)
}

/// `a` after `b`: what `b` places is placed again by `a`.
fn chain(a:&[f32;16],b:&[f32;16])->[f32;16]{std::array::from_fn(|i|(0..4).map(|k|a[i/4*4+k]*b[k*4+i%4]).sum())}
/// A point or, with `w` 0, a direction as the matrix places it.
fn placed(m:&[f32;16],p:[f32;3],w:f32)->[f32;3]{std::array::from_fn(|row|m[row*4]*p[0]+m[row*4+1]*p[1]+m[row*4+2]*p[2]+m[row*4+3]*w)}

impl Animation {
 /// The frame shown after so many seconds, counted from the first; the part after the point says
 /// how far the animation is on its way to the next frame. It starts over after its last frame.
 pub fn frame_at(&self,seconds:f32)->f32{
  let total:u32=self.durations.iter().sum();
  if total==0{return 0.0;}
  let mut left=(seconds*1000.0).rem_euclid(total as f32);
  for (frame,&duration) in self.durations.iter().enumerate() {
   if left<duration as f32{return frame as f32+left/duration as f32;}
   left-=duration as f32;
  }
  0.0
 }
 /// Where a frame puts the bones of a skeletal model, or between two frames if `frame` has a part
 /// after the point: a matrix for each, 4x4 by rows. None if the animation is for other bones than
 /// the model has or has no such frame.
 pub fn places(&self,frame:f32,skeleton:&Skeleton)->Option<Vec<[f32;16]>>{
  let mut world:Vec<[f32;16]>=Vec::with_capacity(skeleton.bones.len());
  for bone in &skeleton.bones {
   let frames=&self.bones.iter().find(|(name,_)|name.eq_ignore_ascii_case(&bone.name))?.1;
   let from=frames.get(frame as usize)?;
   let to=frames.get(frame as usize+1).unwrap_or(from);
   // shortcut: the matrices are mixed number by number, which shears a limb between frames far apart; mix the turns as turns once that shows.
   let local:[f32;16]=std::array::from_fn(|i|from[i]+(to[i]-from[i])*frame.fract());
   world.push(match bone.parent{Some(parent)=>chain(&world[parent],&local),None=>local});
  }
  Some(world)
 }
 /// The vertices of a skeletal model as a frame places them; None where `places` has nothing.
 pub fn pose(&self,frame:f32,skeleton:&Skeleton,vertices:&[Vertex])->Option<Vec<Vertex>>{
  let world=self.places(frame,skeleton)?;
  let blends:HashMap<(usize,usize),&Blend>=skeleton.blends.iter().map(|b|((b.vertex,b.bone),b)).collect();
  let mut sums=vec![([0.0f32;3],[0.0f32;3],0.0f32);vertices.len()];
  for (index,bone) in skeleton.bones.iter().enumerate() {
   for &(vertex,weight) in &bone.weights {
    let (Some(sum),Some(own))=(sums.get_mut(vertex),vertices.get(vertex)) else{continue};
    let (position,normal)=blends.get(&(vertex,index)).map_or((own.position,own.normal),|b|(b.position,b.normal));
    let (p,n)=(placed(&world[index],position,1.0),placed(&world[index],normal,0.0));
    for i in 0..3{sum.0[i]+=p[i]*weight;sum.1[i]+=n[i]*weight;}
    sum.2+=weight;
   }
  }
  Some(vertices.iter().zip(sums).map(|(v,(p,n,weight))|{
   // A vertex no bone moves stays where it is.
   if weight<=0.0{return Vertex{position:v.position,normal:v.normal,uv:v.uv};}
   let length=(n[0]*n[0]+n[1]*n[1]+n[2]*n[2]).sqrt().max(1e-6);
   Vertex{position:p.map(|c|c/weight),normal:n.map(|c|c/length),uv:v.uv}
  }).collect())
 }
}

#[cfg(test)]
mod tests {
 use super::*;
 /// A VMO with one bone `arm` on `root` and two animations of one and two frames.
 fn vmo()->Vec<u8>{
  let identity=|x:f32,y:f32,z:f32|[1.0,0.0,0.0,x, 0.0,1.0,0.0,y, 0.0,0.0,1.0,z, 0.0,0.0,0.0,1.0f32];
  // A quarter turn about z: x becomes y.
  let turned=[0.0,-1.0,0.0,0.0, 1.0,0.0,0.0,0.0, 0.0,0.0,1.0,0.0, 0.0,0.0,0.0,1.0f32];
  let mut b=b"VMOTC\x01".to_vec();
  b.extend_from_slice(&2u16.to_le_bytes());b.extend_from_slice(&3u32.to_le_bytes());b.extend_from_slice(&2u32.to_le_bytes());
  for (name,durations,root,arm) in [("BindPose",vec![1u32],vec![identity(0.0,0.0,50.0)],vec![identity(10.0,0.0,0.0)]),
   ("wave",vec![100,200],vec![identity(0.0,0.0,50.0);2],vec![identity(10.0,0.0,0.0),turned])] {
   b.extend_from_slice(name.as_bytes());b.extend_from_slice(&[0;18]);
   b.extend_from_slice(&(durations.len() as u16).to_le_bytes());b.extend_from_slice(&2u16.to_le_bytes());
   b.extend(std::iter::repeat(0).take(durations.len()*24));
   for d in &durations{b.extend_from_slice(&d.to_le_bytes());}
   b.extend(std::iter::repeat(0).take(durations.len()*24));
   for (bone,frames) in [("root",root),("arm",arm)] {
    b.extend_from_slice(bone.as_bytes());b.push(0);
    for v in frames.iter().flatten(){b.extend_from_slice(&v.to_le_bytes());}
   }
  }
  b
 }
 #[test] fn reads_the_bones_of_a_model_and_one_animation_of_a_file(){
  let model=b"[VNUM=1.43]\nD,100,0,0,0,0,256,0,0\nD,200,0,0,0,0,256,0,0\nBP,-800,0,0,0,0,256,2,2\n\
   K, root, 0, 0, 2, 0,0,0,0,0,0, 16384,0,0,0,0,16384,0,0,0,0,16384,0,0,0,0,16384, 0,0,0,0,0,0,0,0, 2, 1, 1024, 2, 512\n\
   K, arm, 1, 0, 0, 0,0,0,0,0,0, 16384,0,0,0,0,16384,0,0,0,0,16384,0,0,0,0,16384, 0,0,0,0,0,0,0,0, 1, 2, 512\n";
  let skeleton=skeleton(model).unwrap().unwrap();
  assert_eq!(skeleton.bones,[Bone{name:"root".into(),parent:None,weights:vec![(0,1.0),(1,0.5)]},Bone{name:"arm".into(),parent:Some(0),weights:vec![(1,0.5)]}]);
  assert_eq!(skeleton.blends,[Blend{vertex:1,bone:1,position:[-8.0,0.0,0.0],normal:[0.0,0.0,1.0]}]);
  assert!(super::skeleton(b"[VNUM=1.43]\nD,0,0,0,0,0,256,0,0\n").unwrap().is_none());

  let file=vmo();
  let wave=animation(&file,"Wave").unwrap().unwrap();
  assert_eq!((wave.name.as_str(),wave.durations.clone(),wave.bones.len(),wave.bones[1].1.len()),("wave",vec![100,200],2,2));
  assert!(animation(&file,"run").unwrap().is_none()&&animation(b"VMOTC",  "run").is_err());
  assert_ne!(animation(&file,"").unwrap().unwrap().name,"wave");
  // The second vertex is half the root's and half the arm's, where it lies at -8: both put it at 2, 0, 50.
  let vertices:Vec<Vertex>=[1.0,2.0].map(|x|Vertex{position:[x,0.0,0.0],normal:[0.0,0.0,1.0],uv:[0.0;2]}).into();
  let posed=wave.pose(0.0,&skeleton,&vertices).unwrap();
  assert_eq!((posed[0].position,posed[1].position),([1.0,0.0,50.0],[2.0,0.0,50.0]));
  // With the arm turned its half lands at 0, -8, 50.
  assert_eq!(wave.pose(1.0,&skeleton,&vertices).unwrap()[1].position,[1.0,-4.0,50.0]);
  assert!(wave.pose(2.0,&skeleton,&vertices).is_none());
  // Something held in the arm goes along and turns with it.
  let arm=|frame|wave.places(frame,&skeleton).map(|bones|placed(&bones[1],[1.0,0.0,0.0],1.0));
  assert_eq!((arm(0.0),arm(1.0),arm(2.0)),(Some([11.0,0.0,50.0]),Some([0.0,1.0,50.0]),None));
  // The first frame lasts 100 ms, the second 200; then the animation starts over.
  assert_eq!([0.05,0.2,0.3,0.35].map(|seconds|wave.frame_at(seconds)),[0.5,1.5,0.0,0.5]);
  assert_eq!(wave.pose(0.5,&skeleton,&vertices).unwrap()[1].position,[1.5,-2.0,50.0]);
 }
}
