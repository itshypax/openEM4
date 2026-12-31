//! Changes what a map has besides its objects: the ground, its areas, triggers and paths, the weather and the first view.
//! Every other byte stays, as in `e4m_write`.
use std::{collections::HashSet,io};
use crate::{e4m::{self,bad_map,line_at,narrow_at,records,text_at,u32_at,Area,Course,Path,Sky,Trigger,View,RECORD},e4m_write::{floats,free_id,head,narrow,numbers,wide}};

const AREA:u32=64;
const PATH:u32=256;
const TRIGGER:u32=2048;
/// The lists behind the objects and the water in the order they stand in, each with its count in front. The two zeros
/// are numbers of another use: the second is 12 in maps nobody has drawn on yet, else both are 0.
const LISTS:[u32;8]=[AREA,PATH,128,0,0,TRIGGER,4096,16384];

#[derive(Debug,Clone,PartialEq)]
pub enum Shape {
 /// Who may be there, and how high it reaches.
 Area{terrain:String,height:f32},
 /// Whom it tells of, as `Trigger` has it, the name it may be bound to, and how high it reaches.
 Trigger{by:u32,only:String,height:f32},
 Path{course:Course,speed:f32},
}
#[derive(Debug,Clone,PartialEq)]
pub struct Line {
 /// None for one that is not on the map yet.
 pub id:Option<u32>,
 pub name:String,pub points:Vec<[f32;3]>,pub shape:Shape}
#[derive(Debug,Clone,Default,PartialEq)]
pub struct Drawing {
 /// The heights of the whole map, as `Map` has them.
 pub heights:Option<Vec<u16>>,
 /// New ones, and those that take the place of what has the same id.
 pub lines:Vec<Line>,
 pub erased:HashSet<u32>,
 /// With the picture that says how light it is at each hour.
 pub weather:Option<(Sky,String)>,
 pub view:Option<View>,
}

/// How far the box reaches above the highest point.
fn above(area:&Area)->f32{area.max[2]-area.points.iter().map(|p|p[2]).fold(f32::MIN,f32::max).max(area.min[2])}
impl From<&Area> for Line {fn from(area:&Area)->Self{Self{id:Some(area.id),name:area.name.clone(),points:area.points.clone(),shape:Shape::Area{terrain:area.terrain.clone(),height:above(area)}}}}
impl From<&Trigger> for Line {fn from(t:&Trigger)->Self{Self{id:Some(t.area.id),name:t.area.name.clone(),points:t.area.points.clone(),shape:Shape::Trigger{by:t.by,only:t.name.clone(),height:above(&t.area)}}}}
impl From<&Path> for Line {fn from(path:&Path)->Self{Self{id:Some(path.id),name:path.name.clone(),points:path.points.clone(),shape:Shape::Path{course:path.course,speed:path.speed}}}}
impl Line {
 fn kind(&self)->u32{match self.shape{Shape::Area{..}=>AREA,Shape::Trigger{..}=>TRIGGER,Shape::Path{..}=>PATH}}
 /// Lowest and highest corner of its points.
 fn bounds(&self)->[f32;6]{
  let by=|i:usize,pick:fn(f32,f32)->f32|self.points.iter().map(|p|p[i]).reduce(pick).unwrap_or(0.0);
  std::array::from_fn(|i|if i<3{by(i,f32::min)}else{by(i-3,f32::max)})
 }
 /// The record of this line. What is not understood comes from the one it replaces.
 fn write(&self,id:u32,old:Option<&[u8]>)->Option<Vec<u8>>{
  let bounds=self.bounds();
  let body=match old{Some(old)=>text_at(old,12)?.1+26,None=>0};
  let mut out=Vec::new();
  numbers(&[RECORD,self.kind(),id],&mut out);
  wide(&self.name,&mut out);
  // The points, their colour with a 1 in front where they close, and their box.
  let line=|closed:bool,colour:u8,at:Option<usize>,out:&mut Vec<u8>|{
   numbers(&[0x102,self.points.len() as u32],out);
   for point in &self.points{floats(point,out);}
   out.push(u8::from(closed));
   match at.and_then(|at|old?.get(at+9+u32_at(old?,at+4)? as usize*12..)?.get(..3)){Some(was)=>out.extend(was),None=>out.extend([colour;3])}
   floats(&bounds,out);
  };
  let rest=|at:Option<usize>|at.and_then(|at|line_at(old?,at)).map(|line|line.1);
  let reaching=|height:f32|{let mut bounds=bounds;bounds[5]+=height;bounds};
  match &self.shape {
   Shape::Area{terrain,height}=>{
    let at=match old{Some(old)=>Some(narrow_at(old,body+8)?.1),None=>None};
    floats(&reaching(*height),&mut out);
    numbers(&[0x104],&mut out);
    floats(&[*height],&mut out);
    narrow(terrain,&mut out);
    line(true,255,at,&mut out);
    match rest(at){Some(rest)=>out.extend(&old?[rest..]),None=>out.extend([0;8])}
   }
   Shape::Trigger{by,only,height}=>{
    let at=match old{Some(old)=>Some(text_at(old,body+12)?.1+2),None=>None};
    floats(&reaching(*height),&mut out);
    numbers(&[0x102],&mut out);
    floats(&[*height],&mut out);
    numbers(&[*by],&mut out);
    wide(only,&mut out);
    line(true,255,at,&mut out);
   }
   Shape::Path{course,speed}=>{
    let at=old.map(|_|body+4);
    floats(&[0.0;6],&mut out);
    numbers(&[0x105],&mut out);
    line(*course==Course::Circle,160,at,&mut out);
    numbers(&[match course{Course::Forward=>0,Course::Backward=>1,Course::Circle=>2,Course::Returns=>3}],&mut out);
    // How far to the right of each stretch it is followed; one that is new gets what the last one has.
    let was=rest(at).and_then(|rest|Some((rest,line_at(old?,at?)?.0.len().checked_sub(1)?*4)));
    let mut beside:Vec<u8>=was.and_then(|(rest,long)|old?.get(rest+4..rest+4+long)).unwrap_or_default().to_vec();
    let last:[u8;4]=beside.last_chunk().copied().unwrap_or_else(||if *speed>3.0{100.0f32}else{30.0}.to_le_bytes());
    beside.resize(self.points.len().saturating_sub(1)*4,0);
    for new in beside.chunks_exact_mut(4).skip(was.map_or(0,|was|was.1/4)){new.copy_from_slice(&last);}
    out.extend(beside);
    floats(&[*speed],&mut out);
    // The stretch from the end of a circle to its start stands behind the speed.
    if *course==Course::Circle {
     let closing=was.filter(|&(rest,_)|u32_at(old.unwrap_or_default(),rest)==Some(2)).and_then(|(rest,long)|old?.get(rest+8+long..rest+12+long));
     out.extend(closing.unwrap_or(&last));
    }
    out.push(old.and_then(|old|old.last().copied()).unwrap_or(1));
   }
  }
  Some(out)
 }
}

/// Where a list has its count, where each of its records starts with its id, and where the last one ends.
struct List {count:usize,starts:Vec<(u32,usize)>,end:usize}
fn heads(bytes:&[u8],from:usize,kind:u32)->Vec<(u32,usize)>{
 if kind==0{return Vec::new();}
 records(&bytes[from..],kind).into_iter().map(|(name,id,_,body)|(id,from+body-42-name.encode_utf16().count()*2)).collect()
}
/// The records do not say how long they are. The end of a list follows from the next one that is not empty, or from the weather
/// behind them all: between the two stand only the counts.
fn list(bytes:&[u8],from:usize,kind:u32)->Option<List>{
 let slot=LISTS.iter().position(|&known|known==kind)?;
 let starts=heads(bytes,from,kind);
 let (next,counts)=LISTS[slot+1..].iter().enumerate().find_map(|(i,&kind)|Some((heads(bytes,from,kind).first()?.1-4,i)))
  .or_else(||Some((from+e4m::sky_at(&bytes[from..])?-23,LISTS.len()-slot-1)))?;
 let end=next.checked_sub(counts*4)?;
 let count=starts.first().map_or(end,|start|start.1).checked_sub(4)?;
 let good=u32_at(bytes,count)? as usize==starts.len()&&(end..next).step_by(4).zip(&LISTS[slot+1..]).all(|(at,&kind)|kind==0||u32_at(bytes,at)==Some(0))&&starts.last().is_none_or(|last|last.1<end);
 good.then_some(List{count,starts,end})
}
pub fn redraw(bytes:&[u8],drawing:&Drawing)->io::Result<Vec<u8>>{
 let ([next,..],_,from)=head(bytes).ok_or_else(||bad_map("the start of this map could not be read"))?;
 let mut out=bytes.to_vec();
 // From the back to the front, so that what is still to come stays where it is.
 if let Some(view)=drawing.view {
  let at=from+e4m::view_place(&bytes[from..]).ok_or_else(||bad_map("the map has no first view"))?;
  let mut new=Vec::new();
  floats(&[view.eye[0],view.eye[1],view.eye[2],view.yaw,view.pitch],&mut new);
  out[at..at+20].copy_from_slice(&new);
 }
 if let Some((sky,light))=&drawing.weather {
  let at=from+e4m::sky_at(&bytes[from..]).ok_or_else(||bad_map("the map has no weather"))?;
  let mut new=Vec::new();
  floats(&[sky.rain,sky.fog,sky.storm,sky.snow,sky.flash],&mut new);
  new.extend(sky.fog_color);
  narrow(light,&mut new);
  let end=at+5+u32_at(bytes,at).unwrap_or(0) as usize;
  out.splice(at-23..end,new);
 }
 let mut free=free_id(bytes,next);
 for kind in [TRIGGER,PATH,AREA] {
  if !drawing.lines.iter().any(|line|line.kind()==kind)&&drawing.erased.is_empty(){continue;}
  let list=list(bytes,from,kind).ok_or_else(||bad_map("the areas and paths of this map could not be read"))?;
  let mut new=Vec::new();
  let mut count=0u32;
  let unread=||bad_map("an area or a path of this map could not be read");
  for (i,(id,start)) in list.starts.iter().enumerate() {
   if drawing.erased.contains(id){continue;}
   let old=&bytes[*start..list.starts.get(i+1).map_or(list.end,|next|next.1)];
   match drawing.lines.iter().find(|line|line.id==Some(*id)){Some(line)=>new.extend(line.write(*id,Some(old)).ok_or_else(unread)?),None=>new.extend(old)}
   count+=1;
  }
  for line in drawing.lines.iter().filter(|line|line.kind()==kind&&line.id.is_none()) {
   new.extend(line.write(free,None).ok_or_else(unread)?);
   (free,count)=(free+1,count+1);
  }
  out.splice(list.count..list.end,count.to_le_bytes().into_iter().chain(new));
 }
 if let Some(heights)=&drawing.heights {
  let there=next+12..next+12+heights.len()*2;
  if u32_at(bytes,next+4).zip(u32_at(bytes,next+8)).is_none_or(|(w,h)|w as usize*h as usize!=heights.len()){return Err(bad_map("the ground has another size"));}
  out[there].copy_from_slice(&heights.iter().flat_map(|h|h.to_le_bytes()).collect::<Vec<_>>());
 }
 out[next..next+4].copy_from_slice(&free.to_le_bytes());
 Ok(out)
}

#[cfg(test)]
mod tests {
 use super::*;
 /// A map with nothing on it but the lists, weather and a first view.
 fn bare()->Vec<u8>{
  let mut map=crate::e4m_write::empty();
  numbers(&[0;9],&mut map);
  floats(&[0.0,0.5,0.0,0.0,0.0],&mut map);
  map.extend([1,2,3]);
  narrow("Textures/a.tga",&mut map);
  map.extend([9;40]);
  floats(&[10.0,20.0,900.0,90.0,45.0,0.0],&mut map);
  numbers(&[0,0],&mut map);
  narrow("Default",&mut map);
  map
 }
 #[test] fn areas_paths_and_the_ground_are_drawn_changed_and_erased(){
  let square=vec![[0.0,0.0,5.0],[100.0,0.0,5.0],[100.0,100.0,5.0]];
  let line=|name:&str,shape:Shape|Line{id:None,name:name.into(),points:square.clone(),shape};
  let lines=vec![line("pond",Shape::Area{terrain:"Deep Water".into(),height:150.0}),line("lane",Shape::Path{course:Course::Forward,speed:6.0}),
   line("gate",Shape::Trigger{by:4,only:"mob".into(),height:200.0}),line("yard",Shape::Area{terrain:"Road".into(),height:10.0})];
  let full=redraw(&bare(),&Drawing{lines,..Drawing::default()}).unwrap();
  let map=e4m::parse(&full).unwrap();
  assert_eq!((map.areas.len(),map.paths.len(),map.triggers.len()),(2,1,1));
  assert_eq!((map.areas[0].terrain.as_str(),map.areas[0].max,map.areas[0].points==square),("Deep Water",[100.0,100.0,155.0],true));
  assert_eq!((map.paths[0].speed,map.triggers[0].by,map.triggers[0].name.as_str()),(6.0,4,"mob"));
  assert_eq!(redraw(&full,&Drawing::default()).unwrap(),full);

  // One is erased, the others get more points; what is written back as it was leaves the file as it was.
  let same=map.areas.iter().map(Line::from).chain(map.paths.iter().map(Line::from)).chain(map.triggers.iter().map(Line::from)).collect::<Vec<_>>();
  assert_eq!(redraw(&full,&Drawing{lines:same.clone(),..Drawing::default()}).unwrap(),full);
  let mut path=same[2].clone();
  path.points.push([0.0,100.0,5.0]);
  path.shape=Shape::Path{course:Course::Circle,speed:2.0};
  let (sky,view)=(Sky{rain:1.0,fog_color:[7,8,9],..Sky::default()},View{eye:[1.0,2.0,300.0],yaw:10.0,pitch:50.0});
  let changed=redraw(&full,&Drawing{heights:Some(vec![32512,32528,32512,32512]),lines:vec![path],erased:[map.areas[0].id].into(),weather:Some((sky,"Textures/longer.tga".into())),view:Some(view)}).unwrap();
  let map=e4m::parse(&changed).unwrap();
  assert_eq!((map.areas.iter().map(|area|area.name.as_str()).collect::<Vec<_>>(),map.paths[0].points.len(),map.paths[0].course,map.paths[0].speed,map.triggers.len()),(vec!["yard"],4,Course::Circle,2.0,1));
  assert_eq!(map.paths[0].beside,[100.0;4]);
  assert_eq!((map.heights[1],map.sky,map.light.as_str(),map.view),(32528,sky,"Textures/longer.tga",Some(view)));
 }
}
