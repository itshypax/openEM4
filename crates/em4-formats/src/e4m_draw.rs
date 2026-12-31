//! Changes what a map has besides its objects: the ground, its areas, triggers and paths, the weather and the first view.
//! Every other byte stays, as in `e4m_write`.
use std::{collections::HashSet,io};
use crate::{e4m::{self,bad_map,f32_at,line_at,narrow_at,records,text_at,u32_at,Area,Course,Gate,Halt,Liquid,Medium,Path,Sky,SpawnPoint,Stop,Trigger,View,Waits,BRIDGE_POINT,FIRE,GATE_LONG,HALT,LIQUID,RECORD},e4p_assembly::{FireChild,FireEffect},e4m_write::{floats,free_id,head,narrow,numbers,wide}};

const AREA:u32=64;
const PATH:u32=256;
const TRIGGER:u32=2048;
const SPAWN:u32=16384;
const WAITING:u32=65536;
const AMBIENCE:u32=0x20000;
/// Stands in for the cameras, which have no kind of their own.
const CAMERAS:u32=u32::MAX;
/// How long the record of a waiting point is behind its box.
const WAITING_LONG:usize=53;
/// The same for a bridge point.
const BRIDGE_LONG:usize=94;
/// The lists behind the objects and the water in the order they stand in, each with its count in front. The two zeros
/// are numbers of another use: the second is 12 in maps nobody has drawn on yet, else both are 0.
const LISTS:[u32;9]=[LIQUID,AREA,PATH,FIRE,0,0,TRIGGER,4096,SPAWN];

#[derive(Debug,Clone,PartialEq)]
pub enum Shape {
 /// Who may be there, and how high it reaches.
 Area{terrain:String,height:f32},
 /// Whom it tells of, as `Trigger` has it, the name it may be bound to, and how high it reaches.
 Trigger{by:u32,only:String,height:f32},
 /// How far to the right of each stretch it is followed, as `Path` has it.
 Path{course:Course,speed:f32,beside:Vec<f32>},
 /// One point. What appears there with how often each does, on which path, and every how many seconds.
 Spawn{vehicles:bool,every:f32,path:String,cast:Vec<(String,f32)>,taxi:Option<bool>},
 /// Two points: the place, and one in the direction they look.
 Wait{waits:Waits,reach:f32,chance:f32,seconds:f32,spread:f32,radius:f32},
 /// The outline of a lake, or the course of a river with how far it reaches to each side. All points lie at the level of the water.
 Water{level:f32,half_width:Option<f32>,look:String},
 /// One point: a place that can burn by itself. It is hottest up to `reach[0]` and warms what is nearer than `reach[1]`.
 Fire{reach:[f32;2],material:String,effects:Vec<FireEffect>},
 /// Two points: where people wait for the bus or the taxi, and where it stands.
 Halt{taxi:bool},
 /// Two points: the place, and one the way they drive. Goes to `Drawing::gates`, for the map has these without an id.
 Gate{leaves:bool,medium:Medium,reach:f32,kind:u32},
}
/// Where the trigger zone of a halt lies, with the people in the middle and the vehicle at [0,-250].
const ZONE:[[f32;3];4]=[[-500.0,-375.0,0.0],[-500.0,-125.0,0.0],[500.0,-125.0,0.0],[500.0,-375.0,0.0]];
/// How long the record of a halt is behind its box, up to its zone.
const HALT_HEAD:usize=72;
#[derive(Debug,Clone,PartialEq)]
pub struct Line {
 /// None for one that is not on the map yet.
 pub id:Option<u32>,
 pub name:String,pub points:Vec<[f32;3]>,pub shape:Shape}
#[derive(Debug,Clone,Default,PartialEq)]
pub struct Drawing {
 /// The file of the floor texture, as in `mod:Maps/m01.eft`.
 pub floor:Option<String>,
 /// The heights of the whole map, as `Map` has them.
 pub heights:Option<Vec<u16>>,
 /// New ones, and those that take the place of what has the same id.
 pub lines:Vec<Line>,
 pub erased:HashSet<u32>,
 /// All gates of the map, in place of those it has.
 pub gates:Option<Vec<Gate>>,
 pub hour:Option<[u32;3]>,
 /// What the result of the mission is reckoned by. A table of noughts takes the scoring away.
 pub scoring:Option<[[u32;3];7]>,
 /// With the picture that says how light it is at each hour.
 pub weather:Option<(Sky,String)>,
 pub view:Option<View>,
 /// All cameras of the map, in place of those it has. Their names are of ASCII and not empty.
 pub cameras:Option<Vec<(String,View)>>,
}

/// How far the box reaches above the highest point.
fn above(area:&Area)->f32{area.max[2]-area.points.iter().map(|p|p[2]).fold(f32::MIN,f32::max).max(area.min[2])}
impl From<&Area> for Line {fn from(area:&Area)->Self{Self{id:Some(area.id),name:area.name.clone(),points:area.points.clone(),shape:Shape::Area{terrain:area.terrain.clone(),height:above(area)}}}}
impl From<&Trigger> for Line {fn from(t:&Trigger)->Self{Self{id:Some(t.area.id),name:t.area.name.clone(),points:t.area.points.clone(),shape:Shape::Trigger{by:t.by,only:t.name.clone(),height:above(&t.area)}}}}
impl From<&Path> for Line {fn from(path:&Path)->Self{Self{id:Some(path.id),name:path.name.clone(),points:path.points.clone(),shape:Shape::Path{course:path.course,speed:path.speed,beside:path.beside.clone()}}}}
impl From<&SpawnPoint> for Line {fn from(point:&SpawnPoint)->Self{Self{id:Some(point.id),name:point.name.clone(),points:vec![point.position],
 shape:Shape::Spawn{vehicles:point.vehicles,every:point.interval,path:point.path.clone(),cast:point.prototypes.iter().cloned().zip(point.chances.iter().copied()).collect(),taxi:point.taxi}}}}
impl From<&Stop> for Line {fn from(stop:&Stop)->Self{Self{id:Some(stop.id),name:stop.name.clone(),points:vec![stop.position,std::array::from_fn(|i|stop.position[i]+stop.towards[i]*stop.reach)],
 shape:Shape::Wait{waits:stop.waits,reach:stop.reach,chance:stop.chance,seconds:stop.seconds,spread:stop.spread,radius:stop.radius}}}}
impl From<&Liquid> for Line {fn from(water:&Liquid)->Self{Self{id:Some(water.id),name:water.name.clone(),points:water.points.clone(),
 shape:Shape::Water{level:water.points.first().map_or(0.0,|p|p[2]),half_width:water.half_width,look:water.material.clone()}}}}
impl From<&FireChild> for Line {fn from(fire:&FireChild)->Self{Self{id:Some(fire.id),name:fire.name.clone(),points:vec![fire.position],
 shape:Shape::Fire{reach:fire.reach,material:fire.material.clone(),effects:fire.effects.clone()}}}}
impl From<&Halt> for Line {fn from(halt:&Halt)->Self{Self{id:Some(halt.id),name:halt.name.clone(),points:vec![halt.kerb,halt.road],shape:Shape::Halt{taxi:halt.taxi}}}}
impl From<&Gate> for Line {fn from(gate:&Gate)->Self{
 let shape=Shape::Gate{leaves:gate.leaves,medium:gate.medium,reach:gate.reach,kind:gate.kind};
 let mut line=Self{id:None,name:String::new(),points:vec![gate.position],shape};
 let far=line.ahead().unwrap_or(0.0);
 line.points.push(std::array::from_fn(|i|gate.position[i]+gate.towards[i]*far));
 line
}}
/// The direction from one place to another.
fn towards(from:[f32;3],to:[f32;3])->[f32;3]{
 let to:[f32;3]=std::array::from_fn(|i|to[i]-from[i]);
 let far=to.iter().map(|v|v*v).sum::<f32>().sqrt();
 if far>0.0{to.map(|v|v/far)}else{[1.0,0.0,0.0]}
}
impl Line {
 /// How far off the second point is where it only says which way things go.
 pub fn ahead(&self)->Option<f32>{
  match self.shape {
   Shape::Wait{reach,..}=>Some(reach),
   Shape::Halt{..}=>Some(250.0),
   // What a map has for a gate one leaves by is of no use and may be anything.
   Shape::Gate{leaves,reach,..}=>Some(if leaves||!reach.is_finite(){300.0}else{reach.clamp(50.0,10_000.0)}),
   _=>None,
  }
 }
 pub fn gate(&self)->Option<Gate>{
  let (Shape::Gate{leaves,medium,reach,kind},&[position,to])=(&self.shape,&self.points[..]) else{return None};
  Some(Gate{leaves:*leaves,medium:*medium,position,towards:towards(position,to),reach:*reach,kind:*kind})
 }
 pub fn liquid(&self)->Option<Liquid>{
  let Shape::Water{half_width,look,..}=&self.shape else{return None};
  Some(Liquid{name:self.name.clone(),id:self.id.unwrap_or(0),points:self.points.clone(),half_width:*half_width,material:look.clone()})
 }
 fn kind(&self)->u32{match self.shape{Shape::Area{..}=>AREA,Shape::Trigger{..}=>TRIGGER,Shape::Path{..}=>PATH,Shape::Spawn{..}=>SPAWN,Shape::Wait{..}=>WAITING,Shape::Water{..}=>LIQUID,Shape::Fire{..}=>FIRE,Shape::Halt{..}=>HALT,Shape::Gate{..}=>0}}
 /// How many points it has at least.
 pub fn least(&self)->usize{match self.shape{Shape::Spawn{..}|Shape::Fire{..}=>1,Shape::Water{half_width:Some(_),..}|Shape::Path{..}|Shape::Wait{..}|Shape::Halt{..}|Shape::Gate{..}=>2,_=>3}}
 /// Whether its points can be more or fewer.
 pub fn grows(&self)->bool{!matches!(self.shape,Shape::Spawn{..}|Shape::Fire{..}|Shape::Wait{..}|Shape::Halt{..}|Shape::Gate{..})}
 /// Sets another point. The stretch it divides is followed as far to the right as before on both sides of it.
 pub fn insert(&mut self,at:usize,point:[f32;3]){
  if let Shape::Path{beside,..}=&mut self.shape{if let Some(&same)=beside.get(at.saturating_sub(1)).or(beside.last()){beside.insert(at.min(beside.len()),same);}}
  self.points.insert(at,point);
 }
 pub fn remove(&mut self,at:usize){
  if let Shape::Path{beside,..}=&mut self.shape{if !beside.is_empty(){beside.remove(at.min(beside.len()-1));}}
  self.points.remove(at);
 }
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
   Shape::Path{course,speed,beside}=>{
    let at=old.map(|_|body+4);
    floats(&[0.0;6],&mut out);
    numbers(&[0x105],&mut out);
    line(*course==Course::Circle,160,at,&mut out);
    numbers(&[match course{Course::Forward=>0,Course::Backward=>1,Course::Circle=>2,Course::Returns=>3}],&mut out);
    let right=|i:usize|beside.get(i).or(beside.last()).copied().unwrap_or(if *speed>3.0{100.0}else{30.0});
    let stretches=self.points.len().saturating_sub(1);
    for i in 0..stretches{floats(&[right(i)],&mut out);}
    floats(&[*speed],&mut out);
    // The stretch from the end of a circle to its start stands behind the speed.
    if *course==Course::Circle{floats(&[right(stretches)],&mut out);}
    out.push(old.and_then(|old|old.last().copied()).unwrap_or(1));
   }
   Shape::Spawn{vehicles,every,path,cast,taxi}=>{
    floats(&[0.0;6],&mut out);
    numbers(&[0x103,u32::from(*vehicles)],&mut out);
    floats(&[*every],&mut out);
    match old{Some(old)=>out.extend(old.get(body+12..body+18)?),None=>{floats(&[5.0],&mut out);out.extend([1,1]);}}
    wide(path,&mut out);
    out.extend([0;6]);
    floats(&self.points[0],&mut out);
    floats(&[100.0],&mut out);
    numbers(&[cast.len() as u32],&mut out);
    for (prototype,chance) in cast{wide(prototype,&mut out);floats(&[*chance],&mut out);}
    // Their pace, and what they ride.
    let was=old.and_then(|old|old.last_chunk::<8>());
    match was{Some(was)=>out.extend(&was[..4]),None=>floats(&[if *vehicles{6.0}else{2.0}],&mut out)}
    numbers(&[match taxi{Some(true)=>3,Some(false)=>4,None=>was.and_then(|was|u32_at(was,4)).filter(|ride|!matches!(ride,3|4)).unwrap_or(0)}],&mut out);
   }
   Shape::Wait{waits,reach,chance,seconds,spread,radius}=>{
    let [at,ahead]=self.points[..].try_into().ok()?;
    let long=reach.max(*radius);
    floats(&at.map(|v|v-long),&mut out);
    floats(&at.map(|v|v+long),&mut out);
    numbers(&[0x104],&mut out);
    let to=towards(at,ahead);
    // A direction nobody changed keeps its last digits.
    let was=old.and_then(|old|old.get(body+4..body+16)).filter(|was|(0..3).all(|i|(f32::from_bits(u32_at(was,i*4).unwrap_or(0))-to[i]).abs()<1e-3));
    match was{Some(was)=>out.extend(was),None=>floats(&to,&mut out)}
    floats(&at,&mut out);
    floats(&[*reach],&mut out);
    out.push(1);
    numbers(&[Waits::ALL.iter().find(|known|known.0==*waits)?.1],&mut out);
    floats(&[*chance,*seconds,*spread,*radius],&mut out);
   }
   Shape::Halt{taxi}=>{
    let [kerb,road]=self.points[..].try_into().ok()?;
    let zone=match old{Some(old)=>u32_at(old,body+HALT_HEAD-4)? as usize,None=>ZONE.len()};
    let behind=body+HALT_HEAD+zone*12+28;
    let three=|old:&[u8],at:usize|->Option<[f32;3]>{Some([f32_at(old,at)?,f32_at(old,at+4)?,f32_at(old,at+8)?])};
    if let Some(old)=old.filter(|old|three(old,body+4)==Some(kerb)&&three(old,body+16)==Some(road)){out.extend(old.get(body-24..behind)?);}
    else {
     let [x,y,_]=towards(kerb,[road[0],road[1],kerb[2]]);
     let turn=[-y,-x,0.0,x,-y,0.0,0.0,0.0,1.0];
     // The zone keeps the form it has, wherever the halt goes.
     let mut own=ZONE.to_vec();
     if let Some(old)=old {
      let from=three(old,body+4)?;
      let was=[f32_at(old,body+28)?,f32_at(old,body+32)?,f32_at(old,body+40)?,f32_at(old,body+44)?];
      own=(0..zone).map(|i|{let p=three(old,body+HALT_HEAD+i*12)?;let [x,y]=[p[0]-from[0],p[1]-from[1]];Some([was[0]*x+was[2]*y,was[1]*x+was[3]*y,p[2]-from[2]])}).collect::<Option<_>>()?;
     }
     let points:Vec<[f32;3]>=own.iter().map(|p|[kerb[0]+turn[0]*p[0]+turn[1]*p[1],kerb[1]+turn[3]*p[0]+turn[4]*p[1],kerb[2]+p[2]]).collect();
     floats(&[0.0;6],&mut out);
     numbers(&[0x102],&mut out);
     for part in [&kerb[..],&road,&turn]{floats(part,&mut out);}
     numbers(&[0x102,points.len() as u32],&mut out);
     for point in &points{floats(point,&mut out);}
     out.extend([1,255,255,255]);
     for pick in [f32::min as fn(f32,f32)->f32,f32::max]{floats(&std::array::from_fn::<f32,3,_>(|i|points.iter().map(|p|p[i]).reduce(pick).unwrap_or(0.0)),&mut out);}
    }
    // Who gets out here, which the game has for no bus and no taxi.
    match old{Some(old)=>out.extend(old.get(behind..text_at(old,behind)?.1+2)?),None=>wide("none",&mut out)}
    numbers(&[u32::from(*taxi)],&mut out);
    out.push(old.and_then(|old|old.last().copied()).unwrap_or(1));
   }
   Shape::Fire{reach,material,effects}=>{
    let at=self.points[0];
    floats(&std::array::from_fn::<f32,6,_>(|i|if i<3{at[i]-reach[0]}else{at[i-3]+reach[0]}),&mut out);
    numbers(&[0x104],&mut out);
    floats(&at,&mut out);
    floats(reach,&mut out);
    narrow(material,&mut out);
    // Effects can be tilted in ways that are not read, so those that stay are taken as they were.
    if let Some(was)=old.and_then(|old|e4m::scan_fires(old).pop()).filter(|was|was.effects==*effects) {
     out.extend(old?.get(body+24+4+was.material.len()+1..)?);
    }else{
     numbers(&[0],&mut out);
     for large in [false,true] {
      let shown:Vec<&FireEffect>=effects.iter().filter(|effect|effect.large==large).collect();
      numbers(&[shown.len() as u32],&mut out);
      for effect in shown{narrow(&effect.name,&mut out);floats(&effect.position,&mut out);floats(&[effect.turn,0.0,0.0],&mut out);}
     }
    }
   }
   Shape::Water{half_width,look,..}=>{
    let at=old.map(|_|body+4);
    floats(&bounds,&mut out);
    numbers(&[0x105],&mut out);
    line(half_width.is_none(),255,at,&mut out);
    // Of a lake the first number is 150 in most maps, and the second 50. What they say is not known.
    let (first,second)=match rest(at){Some(rest)=>(f32_at(old?,rest)?,f32_at(old?,rest+4)?),None=>(150.0,50.0)};
    floats(&[half_width.unwrap_or(first),second],&mut out);
    numbers(&[u32::from(half_width.is_some())],&mut out);
    narrow(look,&mut out);
    out.extend(old.and_then(|old|old.last_chunk::<6>()).unwrap_or(&[1,200,0,0,0,1]));
   }
   Shape::Gate{..}=>return None,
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
/// The records do not say how long they are. The end of a list follows from the next one that is not empty, or from the time
/// of day behind them all: between the two stand only the counts.
fn list(bytes:&[u8],from:usize,kind:u32)->Option<List>{
 // Waiting points stand far behind the others, ahead of the sounds of the surroundings.
 if kind==WAITING {
  let starts=heads(bytes,from,kind);
  let end=match starts.last(){Some(last)=>text_at(bytes,last.1+12)?.1+26+WAITING_LONG,None=>heads(bytes,from,AMBIENCE).first()?.1-4};
  let count=starts.first().map_or(end,|start|start.1).checked_sub(4)?;
  return (u32_at(bytes,count)? as usize==starts.len()).then_some(List{count,starts,end});
 }
 // The halts stand behind the bridge points, and those behind all texts.
 if kind==HALT {
  let starts=heads(bytes,from,kind);
  let count=match starts.first() {
   Some(first)=>first.1-4,
   None=>match heads(bytes,from,BRIDGE_POINT).last(){Some(last)=>text_at(bytes,last.1+12)?.1+26+BRIDGE_LONG,None=>from+e4m::halts_at(&bytes[from..])?+4},
  };
  let end=match starts.last(){Some(last)=>{let body=text_at(bytes,last.1+12)?.1+26;let zone=u32_at(bytes,body+HALT_HEAD-4)? as usize;text_at(bytes,body+HALT_HEAD+zone*12+28)?.1+7},None=>count+4};
  return (u32_at(bytes,count)? as usize==starts.len()&&end<=bytes.len()).then_some(List{count,starts,end});
 }
 let slot=LISTS.iter().position(|&known|known==kind)?;
 let starts=heads(bytes,from,kind);
 let (next,counts)=LISTS[slot+1..].iter().enumerate().find_map(|(i,&kind)|Some((heads(bytes,from,kind).first()?.1-4,i)))
  .or_else(||Some((from+e4m::gates_at(&bytes[from..])?.0,LISTS.len()-slot-1)))?;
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
  let at=from+e4m::view_place(&bytes[from..]).ok_or_else(||bad_map("the map has no first view"))?[0];
  let mut new=Vec::new();
  floats(&[view.eye[0],view.eye[1],view.eye[2],view.yaw,view.pitch],&mut new);
  out[at..at+20].copy_from_slice(&new);
 }
 let weather=|out:&mut Vec<u8>|->io::Result<()>{
  let Some((sky,light))=&drawing.weather else{return Ok(())};
  let at=from+e4m::sky_at(&bytes[from..]).ok_or_else(||bad_map("the map has no weather"))?;
  let mut new=Vec::new();
  floats(&[sky.rain,sky.fog,sky.storm,sky.snow,sky.flash],&mut new);
  new.extend(sky.fog_color);
  narrow(light,&mut new);
  let end=at+5+u32_at(bytes,at).unwrap_or(0) as usize;
  out.splice(at-23..end,new);
  Ok(())
 };
 let gates=|out:&mut Vec<u8>|->io::Result<()>{
  if drawing.gates.is_none()&&drawing.hour.is_none(){return Ok(());}
  let (at,count)=e4m::gates_at(&bytes[from..]).map(|(at,count)|(from+at,count)).ok_or_else(||bad_map("the map has no gates and no time of day"))?;
  if let Some(gates)=&drawing.gates {
   let mut new=Vec::new();
   numbers(&[gates.len() as u32],&mut new);
   for gate in gates {
    numbers(&[0x102,u32::from(gate.leaves),gate.medium as u32],&mut new);
    for part in [&gate.position[..],&gate.towards,&[gate.reach]]{floats(part,&mut new);}
    numbers(&[gate.kind],&mut new);
   }
   out.splice(at+12..at+16+count*GATE_LONG,new);
  }
  if let Some(hour)=drawing.hour{out[at..at+12].copy_from_slice(&hour.iter().flat_map(|part|part.to_le_bytes()).collect::<Vec<_>>());}
  Ok(())
 };
 let cameras=|out:&mut Vec<u8>|->io::Result<()>{
  let Some(cameras)=&drawing.cameras else{return Ok(())};
  let [view,end]=e4m::view_place(&bytes[from..]).ok_or_else(||bad_map("the map has no first view"))?;
  if cameras.len()>64||cameras.iter().any(|(name,_)|name.is_empty()||name.len()>64||!name.bytes().all(|c|(32..127).contains(&c))){return Err(bad_map("a camera has a name that cannot be written"));}
  let mut new=Vec::new();
  numbers(&[cameras.len() as u32],&mut new);
  for (name,view) in cameras{narrow(name,&mut new);floats(&[view.eye[0],view.eye[1],view.eye[2],view.yaw,view.pitch,0.0],&mut new);}
  out.splice(from+view+24..from+end,new);
  Ok(())
 };
 let mut free=free_id(bytes,next);
 for kind in [HALT,CAMERAS,WAITING,0,SPAWN,TRIGGER,FIRE,PATH,AREA,LIQUID] {
  if kind==CAMERAS{cameras(&mut out)?;continue;}
  if kind==0{weather(&mut out)?;gates(&mut out)?;continue;}
  if !drawing.lines.iter().any(|line|line.kind()==kind)&&(drawing.erased.is_empty()||!heads(bytes,from,kind).iter().any(|head|drawing.erased.contains(&head.0))){continue;}
  let list=list(bytes,from,kind).ok_or_else(||bad_map(if matches!(kind,WAITING|HALT){"this map has no place for waiting points and halts"}else{"the areas and paths of this map could not be read"}))?;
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
 if let Some(rows)=drawing.scoring {
  if rows!=[[0;3];7]&&(rows.iter().map(|row|u64::from(row[2])).sum::<u64>()!=100||rows.iter().any(|row|row[0]>row[1])){return Err(bad_map("the shares of the scoring do not make 100"));}
  let at=e4m::scoring_at(&out).ok_or_else(||bad_map("this map has no place for a scoring"))?;
  out[at..at+84].copy_from_slice(&rows.iter().flatten().flat_map(|value|value.to_le_bytes()).collect::<Vec<_>>());
 }
 if let Some(heights)=&drawing.heights {
  let there=next+12..next+12+heights.len()*2;
  if u32_at(bytes,next+4).zip(u32_at(bytes,next+8)).is_none_or(|(w,h)|w as usize*h as usize!=heights.len()){return Err(bad_map("the ground has another size"));}
  out[there].copy_from_slice(&heights.iter().flat_map(|h|h.to_le_bytes()).collect::<Vec<_>>());
 }
 if let Some(floor)=&drawing.floor {
  if floor.len()>255||!floor.bytes().all(|c|(32..127).contains(&c)){return Err(bad_map("the floor has a name that cannot be written"));}
  let there=u32_at(bytes,next+4).zip(u32_at(bytes,next+8)).map(|(w,h)|next+12+w as usize*h as usize*2).ok_or_else(||bad_map("the ground has no size"))?;
  let mut new=Vec::new();
  narrow(floor,&mut new);
  out.splice(there..there+5+u32_at(bytes,there).unwrap_or(0) as usize,new);
 }
 out[next..next+4].copy_from_slice(&free.to_le_bytes());
 Ok(out)
}

#[cfg(test)]
mod tests {
 use super::*;
 use crate::e4m::{Gate,Medium};
 /// A map with nothing on it but the lists, weather and a first view.
 fn bare()->Vec<u8>{
  let mut map=crate::e4m_write::empty();
  numbers(&[0;9],&mut map);
  // It begins at half past seven, with one gate for bulldozers.
  numbers(&[7,30,0,1,0x102,0,0],&mut map);
  floats(&[5.0,6.0,7.0,1.0,0.0,0.0,1400.0],&mut map);
  numbers(&[0],&mut map);
  floats(&[0.0,0.5,0.0,0.0,0.0],&mut map);
  map.extend([1,2,3]);
  narrow("Textures/a.tga",&mut map);
  map.extend([9;40]);
  // No waiting points, and one sound of the surroundings.
  numbers(&[0,1,RECORD,AMBIENCE,1],&mut map);
  wide("birds",&mut map);
  map.extend([0;40]);
  floats(&[10.0,20.0,900.0,90.0,45.0,0.0],&mut map);
  numbers(&[0,0],&mut map);
  narrow("Default",&mut map);
  // No bridge points and no halts.
  numbers(&[0,0],&mut map);
  map.extend([0;40]);
  map
 }
 #[test] fn areas_paths_and_the_ground_are_drawn_changed_and_erased(){
  let square=vec![[0.0,0.0,5.0],[100.0,0.0,5.0],[100.0,100.0,5.0]];
  let line=|name:&str,shape:Shape|Line{id:None,name:name.into(),points:square.clone(),shape};
  let lines=vec![line("pond",Shape::Area{terrain:"Deep Water".into(),height:150.0}),line("lane",Shape::Path{course:Course::Forward,speed:6.0,beside:Vec::new()}),
   line("gate",Shape::Trigger{by:4,only:"mob".into(),height:200.0}),line("yard",Shape::Area{terrain:"Road".into(),height:10.0})];
  let full=redraw(&bare(),&Drawing{lines,..Drawing::default()}).unwrap();
  let map=e4m::parse(&full).unwrap();
  assert_eq!((map.areas.len(),map.paths.len(),map.triggers.len()),(2,1,1));
  assert_eq!((map.hour,&map.gates[..]),(Some([7,30,0]),&[Gate{leaves:false,medium:Medium::Land,position:[5.0,6.0,7.0],towards:[1.0,0.0,0.0],reach:1400.0,kind:0}][..]));
  assert_eq!((map.areas[0].terrain.as_str(),map.areas[0].max,map.areas[0].points==square),("Deep Water",[100.0,100.0,155.0],true));
  assert_eq!((map.paths[0].speed,map.triggers[0].by,map.triggers[0].name.as_str()),(6.0,4,"mob"));
  assert_eq!(redraw(&full,&Drawing::default()).unwrap(),full);

  // One is erased, the others get more points; what is written back as it was leaves the file as it was.
  let same=map.areas.iter().map(Line::from).chain(map.paths.iter().map(Line::from)).chain(map.triggers.iter().map(Line::from)).collect::<Vec<_>>();
  assert_eq!(redraw(&full,&Drawing{lines:same.clone(),..Drawing::default()}).unwrap(),full);
  let mut path=same[2].clone();
  path.points.push([0.0,100.0,5.0]);
  path.shape=Shape::Path{course:Course::Circle,speed:2.0,beside:vec![100.0,100.0,40.0]};
  let (sky,view)=(Sky{rain:1.0,fog_color:[7,8,9],..Sky::default()},View{eye:[1.0,2.0,300.0],yaw:10.0,pitch:50.0});
  let changed=redraw(&full,&Drawing{heights:Some(vec![32512,32528,32512,32512]),lines:vec![path],erased:[map.areas[0].id].into(),weather:Some((sky,"Textures/longer.tga".into())),view:Some(view),..Drawing::default()}).unwrap();
  let map=e4m::parse(&changed).unwrap();
  assert_eq!((map.areas.iter().map(|area|area.name.as_str()).collect::<Vec<_>>(),map.paths[0].points.len(),map.paths[0].course,map.paths[0].speed,map.triggers.len()),(vec!["yard"],4,Course::Circle,2.0,1));
  assert_eq!(map.paths[0].beside,[100.0,100.0,40.0,40.0]);
  assert_eq!((map.heights[1],map.sky,map.light.as_str(),map.view),(32528,sky,"Textures/longer.tga",Some(view)));
 }
 #[test] fn spawn_and_waiting_points_are_set_changed_and_taken_away(){
  let point=|shape:Shape,points:&[[f32;3]]|Line{id:None,name:"corner".into(),points:points.to_vec(),shape};
  let spawn=Shape::Spawn{vehicles:true,every:14.0,path:"lane".into(),cast:vec![("mod:a.e4p".into(),1.0),("mod:b.e4p".into(),0.5)],taxi:None};
  let wait=Shape::Wait{waits:Waits::Sitting,reach:50.0,chance:0.4,seconds:5.0,spread:3.0,radius:100.0};
  let full=redraw(&bare(),&Drawing{lines:vec![point(spawn,&[[1.0,2.0,3.0]]),point(wait,&[[4.0,5.0,6.0],[4.0,9.0,6.0]])],..Drawing::default()}).unwrap();
  let map=e4m::parse(&full).unwrap();
  let (from,stop)=(&map.spawn_points[0],&map.stops[0]);
  assert_eq!((from.interval,from.path.as_str(),from.position,&from.chances[..],from.prototypes[1].as_str()),(14.0,"lane",[1.0,2.0,3.0],&[1.0,0.5][..],"mod:b.e4p"));
  assert_eq!((stop.waits,stop.towards,stop.position,stop.chance,stop.radius),(Waits::Sitting,[0.0,1.0,0.0],[4.0,5.0,6.0],0.4,100.0));
  let (mut from,stop)=(Line::from(from),Line::from(stop));
  assert_eq!(redraw(&full,&Drawing{lines:vec![from.clone(),stop.clone()],..Drawing::default()}).unwrap(),full);
  if let Shape::Spawn{cast,taxi,..}=&mut from.shape{cast.pop();*taxi=Some(true);}
  let less=e4m::parse(&redraw(&full,&Drawing{lines:vec![from],erased:[stop.id.unwrap()].into(),..Drawing::default()}).unwrap()).unwrap();
  assert_eq!((less.stops.len(),less.spawn_points[0].prototypes.len(),less.spawn_points[0].taxi),(0,1,Some(true)));
 }
 #[test] fn the_floor_is_exchanged_and_nothing_behind_it_moves(){
  let old=e4m::parse(&bare()).unwrap();
  let new=redraw(&bare(),&Drawing{floor:Some("mod:Maps/another floor.eft".into()),..Drawing::default()}).unwrap();
  let map=e4m::parse(&new).unwrap();
  assert_eq!((map.floor_texture.as_str(),map.objects.len(),map.hour,map.view),("mod:Maps/another floor.eft",old.objects.len(),old.hour,old.view));
  assert_eq!(redraw(&new,&Drawing{floor:Some(old.floor_texture),..Drawing::default()}).unwrap(),redraw(&bare(),&Drawing::default()).unwrap());
  assert!(redraw(&new,&Drawing{floor:Some("Maps/Süd.eft".into()),..Drawing::default()}).is_err());
 }
 #[test] fn cameras_are_set_and_taken_away(){
  let eye=|z:f32|View{eye:[1.0,2.0,z],yaw:10.0,pitch:40.0};
  // One below the height 0 is found again as well.
  let cameras=vec![("cs1".to_string(),eye(-90.0)),("film".to_string(),eye(900.0))];
  let full=redraw(&bare(),&Drawing{cameras:Some(cameras.clone()),view:Some(eye(-20.0)),..Drawing::default()}).unwrap();
  let map=e4m::parse(&full).unwrap();
  assert_eq!((&map.cameras,map.view,map.talk.default.as_str()),(&cameras,Some(eye(-20.0)),"Default"));
  assert_eq!(redraw(&full,&Drawing{cameras:Some(cameras),..Drawing::default()}).unwrap(),full);
  assert!(e4m::parse(&redraw(&full,&Drawing{cameras:Some(Vec::new()),..Drawing::default()}).unwrap()).unwrap().cameras.is_empty());
  assert!(redraw(&full,&Drawing{cameras:Some(vec![(String::new(),eye(9.0))]),..Drawing::default()}).is_err());
 }
 #[test] fn a_new_map_takes_every_kind_of_line_and_a_scoring(){
  use crate::e4m_write::blank;
  let map=blank();
  let lines=vec![
   Line{id:None,name:"kaz1".into(),points:vec![[1.0,2.0,3.0]],shape:Shape::Fire{reach:[100.0,250.0],material:"kazonka".into(),effects:Vec::new()}},
   Line{id:None,name:"stop".into(),points:vec![[1.0,2.0,3.0],[9.0,2.0,3.0]],shape:Shape::Halt{taxi:false}},
  ];
  let rows=[[0,10,25],[0,5,35],[0,1,5],[0,2,5],[0,10,5],[10,30,15],[10_000,20_000,10]];
  let full=redraw(&map,&Drawing{lines,scoring:Some(rows),hour:Some([8,0,0]),cameras:Some(Vec::new()),..Drawing::default()}).unwrap();
  let read=e4m::parse(&full).unwrap();
  assert_eq!((read.warnings.len(),read.fires.len(),read.halts.len(),read.hour,read.scoring.map(|scoring|scoring.rows)),(0,1,1,Some([8,0,0]),Some(rows)));
  let mut wrong=rows;
  wrong[0][2]=26;
  assert!(redraw(&full,&Drawing{scoring:Some(wrong),..Drawing::default()}).is_err());
  assert_eq!(redraw(&redraw(&map,&Drawing{scoring:Some(rows),..Drawing::default()}).unwrap(),&Drawing{scoring:Some([[0;3];7]),..Drawing::default()}).unwrap(),map);
 }
 #[test] fn fires_are_set_changed_and_taken_away(){
  let flame=|large:bool,name:&str|FireEffect{large,name:name.into(),position:[1.0,2.0,3.0],turn:30.0};
  let line=|material:&str,effects:Vec<FireEffect>|Line{id:None,name:"kaz1".into(),points:vec![[10.0,20.0,30.0]],shape:Shape::Fire{reach:[100.0,250.0],material:material.into(),effects}};
  let full=redraw(&bare(),&Drawing{lines:vec![line("kazonka",Vec::new()),line("Oilm04",vec![flame(false,"small"),flame(true,"big")])],..Drawing::default()}).unwrap();
  let map=e4m::parse(&full).unwrap();
  assert_eq!(map.fires.iter().map(|fire|(fire.material.as_str(),fire.reach,fire.position,fire.effects.len())).collect::<Vec<_>>(),[("kazonka",[100.0,250.0],[10.0,20.0,30.0],0),("Oilm04",[100.0,250.0],[10.0,20.0,30.0],2)]);
  let mut same:Vec<Line>=map.fires.iter().map(Line::from).collect();
  assert_eq!(redraw(&full,&Drawing{lines:same.clone(),..Drawing::default()}).unwrap(),full);
  same[1].shape=Shape::Fire{reach:[50.0,60.0],material:"Car".into(),effects:vec![flame(true,"smoke")]};
  let less=e4m::parse(&redraw(&full,&Drawing{lines:vec![same.remove(1)],erased:[map.fires[0].id].into(),..Drawing::default()}).unwrap()).unwrap();
  assert_eq!(less.fires,[FireChild{material:"Car".into(),reach:[50.0,60.0],effects:vec![flame(true,"smoke")],..map.fires[1].clone()}]);
 }
 #[test] fn water_is_drawn_changed_and_taken_away(){
  let water=|points:&[[f32;3]],half_width:Option<f32>,look:&str|Line{id:None,name:"wet".into(),points:points.to_vec(),shape:Shape::Water{level:-5.0,half_width,look:look.into()}};
  let lake=water(&[[0.0,0.0,-5.0],[90.0,0.0,-5.0],[90.0,90.0,-5.0]],None,"Liquid10");
  let river=water(&[[0.0,0.0,-5.0],[900.0,0.0,-5.0]],Some(300.0),"River2");
  let full=redraw(&bare(),&Drawing{lines:vec![lake,river],..Drawing::default()}).unwrap();
  let map=e4m::parse(&full).unwrap();
  assert_eq!(map.liquids.iter().map(|water|(water.points.len(),water.half_width,water.material.as_str())).collect::<Vec<_>>(),[(3,None,"Liquid10"),(2,Some(300.0),"River2")]);
  let same:Vec<Line>=map.liquids.iter().map(Line::from).collect();
  assert_eq!(redraw(&full,&Drawing{lines:same.clone(),..Drawing::default()}).unwrap(),full);
  let mut wide=same[1].clone();
  wide.points.push([900.0,900.0,-5.0]);
  wide.shape=Shape::Water{level:-5.0,half_width:Some(80.0),look:"River4".into()};
  let less=e4m::parse(&redraw(&full,&Drawing{lines:vec![wide],erased:[map.liquids[0].id].into(),..Drawing::default()}).unwrap()).unwrap();
  assert_eq!((less.liquids.len(),less.liquids[0].points.len(),less.liquids[0].half_width,less.liquids[0].material.as_str()),(1,3,Some(80.0),"River4"));
 }
 #[test] fn halts_gates_and_the_hour_are_set_changed_and_taken_away(){
  let halt=Line{id:None,name:"bus".into(),points:vec![[10.0,20.0,3.0],[260.0,20.0,3.0]],shape:Shape::Halt{taxi:false}};
  let full=redraw(&bare(),&Drawing{lines:vec![halt.clone(),halt],..Drawing::default()}).unwrap();
  let map=e4m::parse(&full).unwrap();
  assert_eq!((map.halts.len(),map.halts[0].taxi,map.halts[0].kerb,map.halts[0].road),(2,false,[10.0,20.0,3.0],[260.0,20.0,3.0]));
  let mut own=Line::from(&map.halts[0]);
  assert_eq!(redraw(&full,&Drawing{lines:vec![own.clone()],..Drawing::default()}).unwrap(),full);
  // Turned and back again its zone is where it was, on the side of the vehicle.
  own.points[1]=[10.0,270.0,3.0];
  own.shape=Shape::Halt{taxi:true};
  let turned=redraw(&full,&Drawing{lines:vec![own.clone()],erased:[map.halts[1].id].into(),..Drawing::default()}).unwrap();
  let map=e4m::parse(&turned).unwrap();
  assert_eq!((map.halts.len(),map.halts[0].taxi,map.halts[0].road),(1,true,[10.0,270.0,3.0]));
  let zone=|bytes:&[u8]|{let at=bytes.windows(4).rposition(|w|w==[1,255,255,255]).unwrap()+4;[0,1,3,4].map(|i|f32_at(bytes,at+i*4).unwrap())};
  assert_eq!((zone(&full),zone(&turned)),([135.0,-480.0,385.0,520.0],[-490.0,145.0,510.0,395.0]));

  let mut gate=Line::from(&map.gates[0]);
  assert_eq!((gate.points[1],gate.gate().as_ref()),([1405.0,6.0,7.0],Some(&map.gates[0])));
  gate.points[1]=[5.0,-94.0,7.0];
  let gates=vec![map.gates[0].clone(),gate.gate().unwrap()];
  let more=e4m::parse(&redraw(&full,&Drawing{gates:Some(gates.clone()),hour:Some([22,5,0]),..Drawing::default()}).unwrap()).unwrap();
  assert_eq!((&more.gates,more.gates[1].towards,more.hour,more.halts.len(),more.sky),(&gates,[0.0,-1.0,0.0],Some([22,5,0]),2,map.sky));
  let none=e4m::parse(&redraw(&full,&Drawing{gates:Some(Vec::new()),..Drawing::default()}).unwrap()).unwrap();
  assert_eq!((none.gates.len(),none.hour),(0,Some([7,30,0])));
 }
 #[test] fn a_point_more_or_less_leaves_the_other_stretches_where_they_were(){
  let mut path=Line{id:None,name:String::new(),points:vec![[0.0;3];3],shape:Shape::Path{course:Course::Forward,speed:6.0,beside:vec![10.0,20.0]}};
  let beside=|path:&Line|if let Shape::Path{beside,..}=&path.shape{beside.clone()}else{Vec::new()};
  path.insert(1,[1.0;3]);
  assert_eq!(beside(&path),[10.0,10.0,20.0]);
  path.remove(1);
  assert_eq!((beside(&path),path.points.len()),(vec![10.0,20.0],3));
 }
}
