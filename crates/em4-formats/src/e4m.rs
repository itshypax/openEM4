//! Read-only `.e4m` map reader: header, heightmap, floor texture reference and object placements.
//! Layout learned from the map files of the game and of mods, checked against all of them.
use std::io::{self,ErrorKind};
use serde::{Deserialize,Serialize};
use crate::e4p_assembly::{FireChild,FireEffect};

/// World units between two heightmap samples.
pub const CELL:f32=64.0;
const MAX_GRID:usize=4097;

pub(crate) fn bad_map(s:&str)->io::Error{io::Error::new(ErrorKind::InvalidData,s.to_owned())}

#[derive(Debug,Clone,Serialize)]
pub struct Placement {
 /// The name the map gives the object, by which scripts find it; `Unnamed` for most.
 pub name:String,
 /// Unique within the map; 0 where the head of the record could not be read.
 pub id:u32,
 /// What the object is: 2 an object, 4 a house, 8 a vehicle, 16 a person, 8192 a house that can be entered.
 pub kind:u32,
 pub prototype:String,
 pub position:[f32;3],
 /// Row-major 3x3: world = rotation * local.
 pub rotation:[f32;9],
 /// Lowest and highest corner of what it covers.
 pub bounds:[f32;6],
 /// The commands the map gives this object on top of those of its prototype.
 pub commands:Vec<String>,
 /// The house that can be entered in which the object stands.
 pub house:Option<u32>,
 /// The animation it starts in, `none` for most.
 pub animation:String,
 pub condition:Condition,
}
/// The state an object is in when the map starts.
#[derive(Debug,Clone,Default,PartialEq,Serialize)]
pub struct Condition {
 /// What can be done with it, in the bits of the `Flags` of a prototype; the highest is set for a person that is trapped.
 pub flags:u32,
 /// How far it is burnt down: 1 not at all, 2 half, 4 down to its wreck.
 pub burnt:u32,
 /// The places that burn, by the `ID` of the `FireChild` of its prototype.
 pub burning:Vec<u32>,
 /// The lights of its prototype that are out, by their `id`.
 pub dark:Vec<u32>,
 /// The name of the person trapped in this vehicle or under this object.
 pub traps:String,
 /// The name of the path that a person or a vehicle is on.
 pub path:String,
 /// The group of `Talk` a person answers from, nothing for one that has nothing to say, or `None` for what the map has all others say.
 pub talk:Option<String>,
 pub person:Option<Health>,
}
#[derive(Debug,Clone,PartialEq,Serialize)]
pub struct Health {
 /// 0 well, 1 hurt, 3 dead.
 pub state:u32,
 pub health:f32,
 pub life:f32,
 /// Why it is hurt, by the numbers of the resistances of a prototype.
 pub reason:u32,
}
#[derive(Debug,Serialize)]
pub struct Map {
 pub version:u32,
 pub width:usize,
 pub height:usize,
 #[serde(skip)]
 pub heights:Vec<u16>,
 pub floor_texture:String,
 /// The outline of the part the player gets to see, which the picture for the overview map shows. Empty where the map has none.
 pub outline:Vec<[f32;2]>,
 /// Object count from the file header; absent in map versions older than 0x123.
 pub declared_objects:Option<u32>,
 pub objects:Vec<Placement>,
 /// The virtual objects: named boxes without a model, which mark places such as a parking spot.
 pub areas:Vec<Area>,
 pub triggers:Vec<Trigger>,
 pub liquids:Vec<Liquid>,
 pub paths:Vec<Path>,
 pub spawn_points:Vec<SpawnPoint>,
 pub bridge_points:Vec<BridgePoint>,
 pub landings:Vec<Landing>,
 /// Where called vehicles come onto the map and leave it.
 pub gates:Vec<Gate>,
 /// The time of day the map begins at, in hours, minutes and seconds.
 pub hour:Option<[u32;3]>,
 pub stops:Vec<Stop>,
 pub halts:Vec<Halt>,
 /// The places where the map itself can burn, such as a puddle of oil. `position` is on the map, the rest is as on a prototype.
 pub fires:Vec<FireChild>,
 /// Where the camera stands when the map starts; absent where the block of the cameras was not found.
 pub view:Option<View>,
 /// The cameras scenes fly to, by name.
 pub cameras:Vec<(String,View)>,
 pub talk:Talk,
 pub sky:Sky,
 /// Where which sound of the surroundings is heard.
 pub ambience:Vec<Ambience>,
 /// The picture with the colours of the light through the day, or nothing where none was found.
 pub light:String,
 /// What the result of a mission is reckoned by; maps without a mission have none.
 pub scoring:Option<Scoring>,
 pub warnings:Vec<String>,
}
/// For the persons hurt, the dead, the burnt houses, vehicles and other objects, the minutes and the money, in this order:
/// how much is still as good as it gets, how much is as bad as it gets, and what share it has in percent.
#[derive(Debug,Clone,Copy,PartialEq,Serialize,Deserialize)]
pub struct Scoring {pub rows:[[u32;3];7]}
/// A place for the camera and how it looks, in degrees: turned from +x towards +y, and down.
#[derive(Debug,Clone,Copy,Default,PartialEq,Serialize,Deserialize)]
pub struct View {pub eye:[f32;3],pub yaw:f32,pub pitch:f32}
/// The weather when the map starts, each from 0 to 1, and the colour of the fog.
#[derive(Debug,Clone,Copy,Default,PartialEq,Serialize,Deserialize)]
pub struct Sky {pub rain:f32,pub fog:f32,pub storm:f32,pub snow:f32,pub flash:f32,pub fog_color:[u8;3]}
#[derive(Debug,Clone,PartialEq,Serialize,Deserialize)]
pub struct Area {
 pub name:String,
 pub id:u32,
 pub min:[f32;3],
 pub max:[f32;3],
 /// Who may be there, such as `Barricade`, `Deep Water` or `Freely accessible`.
 pub terrain:String,
 /// The outline. A few areas of the game's own maps have none.
 pub points:Vec<[f32;3]>,
}
/// An area that tells the mission who is in it.
#[derive(Debug,Clone,PartialEq,Serialize)]
pub struct Trigger {
 pub area:Area,
 /// Whom it tells of: 1 objects, 2 vehicles, 4 persons, 8 only those of the name, 16 vehicles of the services, 32 their crews.
 /// Nobody at 0, where scripts only ask for it.
 pub by:u32,
 pub name:String,
}
impl Area {
 pub fn contains(&self,p:[f32;3])->bool{(self.min[2]..=self.max[2]).contains(&p[2])&&encloses(&self.points,[p[0],p[1]])}
}
/// A sound that is heard over and over where the camera looks at this part of the map.
#[derive(Debug,Clone,PartialEq,Serialize,Deserialize)]
pub struct Ambience {
 pub name:String,
 /// The file under `Audio/Ambient`.
 pub file:String,
 pub points:Vec<[f32;3]>,
}
impl Ambience {
 /// How far away a place is from the outline, and 0 within it.
 pub fn distance(&self,p:[f32;2])->f32{
  if encloses(&self.points,p){return 0.0;}
  self.points.iter().zip(self.points.iter().cycle().skip(1)).map(|(a,b)|{
   let along=[b[0]-a[0],b[1]-a[1]];
   let length=along[0]*along[0]+along[1]*along[1];
   let part=if length>0.0{(((p[0]-a[0])*along[0]+(p[1]-a[1])*along[1])/length).clamp(0.0,1.0)}else{0.0};
   (a[0]+along[0]*part-p[0]).hypot(a[1]+along[1]*part-p[1])
  }).fold(f32::INFINITY,f32::min)
 }
}
/// The water of a river, a lake or the sea. All points lie at the level of the water.
#[derive(Debug,Clone,PartialEq,Serialize)]
pub struct Liquid {
 pub name:String,
 pub id:u32,
 /// The outline of the water, or for a river the line of its course.
 pub points:Vec<[f32;3]>,
 /// How far the water of a river reaches to each side of its course; None for water with an outline.
 pub half_width:Option<f32>,
 /// The look of the water, such as `Liquid10` or `River2`.
 pub material:String,
}
impl Liquid {
 /// Whether the water lies over a point, whatever the ground does there.
 pub fn covers(&self,p:[f32;2])->bool{
  match self.half_width {
   Some(reach)=>self.points.windows(2).any(|s|{
    // How far the point is from this stretch of the river's course.
    let (d,v)=([s[1][0]-s[0][0],s[1][1]-s[0][1]],[p[0]-s[0][0],p[1]-s[0][1]]);
    let t=((v[0]*d[0]+v[1]*d[1])/(d[0]*d[0]+d[1]*d[1]).max(1e-6)).clamp(0.0,1.0);
    (v[0]-d[0]*t).hypot(v[1]-d[1]*t)<=reach
   }),
   None=>encloses(&self.points,p),
  }
 }
}
/// Whether a point lies within an outline, seen from above.
fn encloses(points:&[[f32;3]],p:[f32;2])->bool{
 // A line from the point to the right crosses the outline an odd number of times.
 (0..points.len()).filter(|&i|{
  let (a,b)=(points[i],points[(i+1)%points.len()]);
  (a[1]>p[1])!=(b[1]>p[1])&&p[0]<a[0]+(p[1]-a[1])/(b[1]-a[1])*(b[0]-a[0])
 }).count()%2==1
}
/// How a path is followed.
#[derive(Debug,Clone,Copy,Default,PartialEq,Serialize,Deserialize)]
pub enum Course {
 /// From its first point to its last, where who follows it is gone.
 #[default]
 Forward,
 /// The same from its last point to its first.
 Backward,
 /// Round and round.
 Circle,
 /// To the end, back, and so on.
 Returns,
}
/// What those who are asked can say: groups of keys of texts, and the name of the group for all who have none of their own.
#[derive(Debug,Clone,Default,PartialEq,Serialize,Deserialize)]
pub struct Talk {pub groups:Vec<(String,Vec<String>)>,pub default:String}
/// A line that vehicles or persons follow, such as a lane of the traffic.
#[derive(Debug,Clone,PartialEq,Serialize)]
pub struct Path {
 pub name:String,
 pub id:u32,
 pub points:Vec<[f32;3]>,
 pub course:Course,
 /// How far to the right of each stretch it is followed, in world units. A circle has one more, for the way back to its start.
 pub beside:Vec<f32>,
 /// How fast what follows it moves: 6 on the roads of the game, 2 where persons walk.
 pub speed:f32,
}
/// A place where vehicles or persons appear one after the other, to follow a path.
#[derive(Debug,Clone,PartialEq,Serialize)]
pub struct SpawnPoint {
 pub name:String,
 pub id:u32,
 /// Whether vehicles appear here; persons otherwise.
 pub vehicles:bool,
 /// Seconds from one to the next.
 pub interval:f32,
 /// The name of the path they follow; empty where they stay.
 pub path:String,
 pub position:[f32;3],
 /// What can appear, one of these each time.
 pub prototypes:Vec<String>,
 /// How often each of them does, compared with the others.
 pub chances:Vec<f32>,
 /// Whether those who appear take a taxi, or the bus, where their path passes a stop.
 pub taxi:Option<bool>,
}
/// A place where the bridge layer can put its bridge: a box from one bank to the other.
#[derive(Debug,Clone,PartialEq,Serialize,Deserialize)]
pub struct BridgePoint {
 pub id:u32,
 /// Half the length of the bridge, half its width and half the height of the box.
 pub half:[f32;3],
 pub position:[f32;3],
 pub rotation:[f32;9],
}
/// A place where a boat is let into the water or lies beside the bank. The maps have it as a waiting point of a kind of its own.
#[derive(Debug,Clone,PartialEq,Serialize)]
pub struct Landing {
 pub name:String,
 pub id:u32,
 /// Whether the truck that brings the boat can stand there, or only the boat.
 pub truck:bool,
 /// Where the water is, as a direction from the middle.
 pub towards:[f32;3],
 pub position:[f32;3],
 /// How far from the middle one can click.
 pub radius:f32,
}
/// What a gate is for.
#[derive(Debug,Clone,Copy,PartialEq,Eq,Serialize)]
pub enum Medium {Land,Water,Air}
/// A place where called vehicles come onto the map, or where they leave it.
#[derive(Debug,Clone,PartialEq,Serialize)]
pub struct Gate {
 pub leaves:bool,
 pub medium:Medium,
 pub position:[f32;3],
 /// Which way one comes in or goes out, as a direction.
 pub towards:[f32;3],
 /// How far they drive in to where they gather. Where they leave it may be anything.
 pub reach:f32,
 /// The kind of vehicle it is for, as `task_type` has it, or `EVERYONE`.
 pub kind:u32,
}
pub const EVERYONE:u32=500;
impl Gate {
 /// Where those who came in here gather.
 pub fn gathers(&self)->[f32;2]{
  let reach=if self.reach.is_finite(){self.reach.clamp(0.0,10_000.0)}else{0.0};
  [self.position[0]+self.towards[0]*reach,self.position[1]+self.towards[1]*reach]
 }
}
/// One of several by how often each is to come, for a random number. One without a chance of its own has 1.
pub fn lot(chances:&[f32],count:usize,random:u32)->usize{
 let chance=|i:usize|chances.get(i).copied().unwrap_or(1.0).max(0.0);
 let mut left=(0..count).map(chance).sum::<f32>()*(random>>16) as f32/65536.0;
 (0..count).find(|&i|{left-=chance(i);left<0.0}).unwrap_or(0)
}
/// Who stops at a waiting point. The last two are landing stages, for the truck with the boat and for the boat.
#[derive(Debug,Clone,Copy,PartialEq,Eq,Serialize)]
pub enum Waits {Anybody,Gangsters,Sitting,Truck,Boat}
impl Waits {
 /// With the numbers maps have for them.
 pub const ALL:[(Self,u32);5]=[(Self::Anybody,0),(Self::Gangsters,5),(Self::Sitting,8),(Self::Truck,LANDINGS[0]),(Self::Boat,LANDINGS[1])];
}
/// A place where somebody on a path stops for a while.
#[derive(Debug,Clone,PartialEq,Serialize)]
pub struct Stop {
 pub name:String,
 pub id:u32,
 pub waits:Waits,
 /// Where they look, as a direction.
 pub towards:[f32;3],
 pub position:[f32;3],
 /// How far from the middle a path may run for those on it to stop.
 pub reach:f32,
 /// How likely one who comes by stops, from 0 to 1.
 pub chance:f32,
 /// How long, and by how much that may differ.
 pub seconds:f32,
 pub spread:f32,
 /// How far from the middle of a landing stage one can click.
 pub radius:f32,
}
/// A place where buses or taxis stop for whoever waits there.
#[derive(Debug,Clone,PartialEq,Serialize)]
pub struct Halt {
 pub name:String,
 pub id:u32,
 pub taxi:bool,
 /// Where one waits, and where the vehicle stands.
 pub kerb:[f32;3],
 pub road:[f32;3],
}
pub fn height_to_z(h:u16)->f32{(h as f32-32512.0)/16.0}

impl Map {
 /// The lowest and the highest corner of the part the player gets to see.
 pub fn bounds(&self)->[[f32;2];2]{
  let half=self.half_extent();
  if self.outline.is_empty(){return [half.map(|v|-v),half];}
  self.outline.iter().fold([[f32::MAX;2],[f32::MIN;2]],|[low,high],p|[[low[0].min(p[0]),low[1].min(p[1])],[high[0].max(p[0]),high[1].max(p[1])]])
 }
 /// The grid is centred on the origin; rows run towards -y.
 pub fn half_extent(&self)->[f32;2]{[(self.width-1) as f32*CELL/2.0,(self.height-1) as f32*CELL/2.0]}
 pub fn vertex(&self,ix:usize,iy:usize)->[f32;3]{
  let half=self.half_extent();
  [ix as f32*CELL-half[0],half[1]-iy as f32*CELL,height_to_z(self.heights[iy*self.width+ix])]
 }
 /// Bilinear ground height, clamped to the map edge.
 pub fn ground_z(&self,x:f32,y:f32)->f32{ground_z(self.width,self.height,&self.heights,x,y)}
}
/// The ground height of a map given as its size in points and the height at each, for who keeps no more of the map.
pub fn ground_z(width:usize,height:usize,heights:&[u16],x:f32,y:f32)->f32{
 let half=[(width-1) as f32*CELL/2.0,(height-1) as f32*CELL/2.0];
 let gx=((x+half[0])/CELL).clamp(0.0,(width-1) as f32);
 let gy=((half[1]-y)/CELL).clamp(0.0,(height-1) as f32);
 let (ix,iy)=((gx as usize).min(width-2),(gy as usize).min(height-2));
 let (fx,fy)=(gx-ix as f32,gy-iy as f32);
 let h=|x:usize,y:usize|height_to_z(heights[y*width+x]);
 h(ix,iy)*(1.0-fx)*(1.0-fy)+h(ix+1,iy)*fx*(1.0-fy)+h(ix,iy+1)*(1.0-fx)*fy+h(ix+1,iy+1)*fx*fy
}

struct Reader<'a>{bytes:&'a [u8],at:usize}
impl Reader<'_> {
 fn take(&mut self,n:usize)->io::Result<&[u8]>{
  let end=self.at.checked_add(n).filter(|&e|e<=self.bytes.len()).ok_or_else(||bad_map("truncated E4M"))?;
  let slice=&self.bytes[self.at..end];self.at=end;Ok(slice)
 }
 fn u32(&mut self)->io::Result<u32>{Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))}
}

pub fn parse(bytes:&[u8])->io::Result<Map>{
 let mut r=Reader{bytes,at:0};
 if r.take(4)?!=b"EM3M"{return Err(bad_map("not an E4M map (missing EM3M magic)"));}
 let _container=r.u32()?;
 let version=r.u32()?;
 // 0x124 inserts one byte here and shifts everything after it.
 if version>=0x124{r.take(1)?;}
 let _next_id=r.u32()?;
 let (width,height)=(r.u32()? as usize,r.u32()? as usize);
 if !(2..=MAX_GRID).contains(&width)||!(2..=MAX_GRID).contains(&height){return Err(bad_map("implausible E4M heightmap size"));}
 let heights=r.take(width*height*2)?.chunks_exact(2).map(|c|u16::from_le_bytes([c[0],c[1]])).collect();
 let name_len=r.u32()? as usize;
 if name_len>512{return Err(bad_map("implausible E4M floor texture name"));}
 let floor_texture=r.take(name_len)?.iter().map(|&b|b as char).collect();
 let mut warnings=Vec::new();
 let mut outline=Vec::new();
 let declared_objects=if version>=0x123{declared_count(&mut r,&mut outline).ok()}else{None};
 let objects=scan_placements(&bytes[r.at.min(bytes.len())..]);
 let areas=scan_areas(&bytes[r.at.min(bytes.len())..]);
 let triggers=scan_triggers(&bytes[r.at.min(bytes.len())..]);
 let rest=&bytes[r.at.min(bytes.len())..];
 let (liquids,paths,spawn_points,bridge_points,stops,halts,fires)=(scan_liquids(rest),scan_paths(rest),scan_spawn_points(rest),scan_bridge_points(rest),scan_stops(rest),scan_halts(rest),scan_fires(rest));
 let (view,cameras,talk)=scan_cameras(rest).map_or((None,Vec::new(),Talk::default()),|(view,cameras,[at,_])|(Some(view),cameras,talk(rest,at).map(|talk|talk.0).unwrap_or_default()));
 if let Some(n)=declared_objects {
  if n as usize!=objects.len(){warnings.push(format!("header declares {n} objects, {} placements found",objects.len()));}
 }
 let start=gates_at(rest);
 let (hour,gates)=(start.and_then(|(at,_)|u32_at(rest,at).zip(u32_at(rest,at+4)).zip(u32_at(rest,at+8))).map(|((h,m),s)|[h,m,s]),start.map_or(Vec::new(),|(at,count)|scan_gates(rest,at+16,count)));
 let landings=stops.iter().filter(|stop|matches!(stop.waits,Waits::Truck|Waits::Boat)&&stop.radius>0.0)
  .map(|stop|Landing{name:stop.name.clone(),id:stop.id,truck:stop.waits==Waits::Truck,towards:stop.towards,position:stop.position,radius:stop.radius}).collect();
 let (sky,light)=scan_sky(rest).unwrap_or_default();
 Ok(Map{version,width,height,heights,floor_texture,outline,declared_objects,objects,areas,triggers,liquids,paths,spawn_points,bridge_points,landings,gates,hour,stops,halts,fires,view,cameras,talk,sky,ambience:scan_ambience(rest),light,scoring:scan_scoring(rest),warnings})
}

/// Reads past the string terminator and the boundary polygons that precede the object count. Of the two the maps have, the first
/// is the outline; the second runs 354 units within it.
fn declared_count(r:&mut Reader,outline:&mut Vec<[f32;2]>)->io::Result<u32>{
 r.take(1)?;
 loop {
  let tag=r.u32()?;
  if tag!=0x102{return Ok(tag);}
  let points=r.u32()? as usize;
  if points>4096{return Err(bad_map("implausible E4M boundary polygon"));}
  let line=r.take(points*12)?.chunks_exact(12).map(|p|[0,4].map(|at|f32::from_le_bytes(p[at..at+4].try_into().unwrap()))).collect();
  if outline.is_empty(){*outline=line;}
  r.take(4+24)?;
 }
}

// shortcut: placements are found by their shape (prototype path, small u32, position, orthonormal
// 3x3) instead of walking every object record, whose tail is not decoded yet. The result matches the
// header count on all 28 original maps and on AUBMP/AUBPlus. Walk the records once names, layers
// or object properties are needed.
fn scan_placements(bytes:&[u8])->Vec<Placement>{
 const SUFFIX:&[u8]=b".\0e\x004\0p\0\0\0";
 let mut out=Vec::new();
 let mut at=0;
 while let Some(found)=bytes[at..].windows(SUFFIX.len()).position(|w|w==SUFFIX){
  let end=at+found+SUFFIX.len();
  at=end;
  let Some(tail)=bytes.get(end..end+52)else{break};
  if u32::from_le_bytes(tail[..4].try_into().unwrap())>16{continue;}
  let mut f=[0f32;12];
  for (i,v) in f.iter_mut().enumerate(){*v=f32::from_le_bytes(tail[4+i*4..8+i*4].try_into().unwrap());}
  if !f.iter().all(|v|v.is_finite()&&v.abs()<1e6){continue;}
  if !(0..3).all(|row|(f[3+row*3..6+row*3].iter().map(|v|v*v).sum::<f32>()-1.0).abs()<0.05){continue;}
  let text_end=end-2;
  let mut start=text_end;
  while start>=2&&bytes[start-1]==0&&bytes[start-2]>=0x20{start-=2;}
  let chars=(text_end-start)/2;
  if start<4||u32::from_le_bytes(bytes[start-4..start].try_into().unwrap()) as usize!=chars{continue;}
  let prototype=bytes[start..text_end].chunks_exact(2).map(|c|c[0] as char).collect();
  let (name,id,kind,bounds)=head_before(bytes,start-4).unwrap_or_default();
  let (animation,commands,house,rest)=commands_after(bytes,end+52).unwrap_or((String::new(),Vec::new(),None,bytes.len()));
  let condition=condition(bytes,rest).unwrap_or_default();
  out.push(Placement{name,id,kind,prototype,position:[f[0],f[1],f[2]],rotation:f[3..12].try_into().unwrap(),bounds,commands,house,animation,condition});
 }
 out
}
/// The commands of an object, which stand behind its place: two numbers, the ids of the objects it is
/// linked with, a zero, the name of its animation, the commands and the id of the house it stands
/// in, -1 for none. These texts have one byte for a character and end in a zero. Says too where the record goes on.
fn commands_after(bytes:&[u8],at:usize)->Option<(String,Vec<String>,Option<u32>,usize)>{
 let narrow=|at:usize|{
  let chars=u32_at(bytes,at)? as usize;
  let text=bytes.get(at+4..at+4+chars)?;
  (chars<256&&text.iter().all(|b|(0x20..0x7f).contains(b))&&bytes.get(at+4+chars)==Some(&0)).then(||(String::from_utf8_lossy(text).into_owned(),at+5+chars))
 };
 let links=u32_at(bytes,at+8)? as usize;
 if links>256{return None;}
 let (animation,mut at)=narrow(at+16+links*4)?;
 let count=u32_at(bytes,at)?;
 if count>256{return None;}
 at+=4;
 let commands=(0..count).map(|_|{let (name,next)=narrow(at)?;at=next;Some(name)}).collect::<Option<_>>()?;
 Some((animation,commands,u32_at(bytes,at).filter(|&house|house!=u32::MAX),at+4))
}
/// The rest of the record of an object. Two lists of ids stand around how far it is burnt, what is in a house and what it is
/// tied to; then come its flags, the places that burn and whom it traps, and for a person how it is.
fn condition(bytes:&[u8],at:usize)->Option<Condition>{
 let ids=|at:usize|u32_at(bytes,at).filter(|&count|count<4096).map(|count|at+4+count as usize*4);
 let at=ids(at)?;
 let burnt=u32_at(bytes,at)?;
 let after=ids(at+4)?;
 let dark=(at+8..after).step_by(4).filter_map(|at|u32_at(bytes,at)).collect();
 let at=after;
 let flags=u32_at(bytes,at+1)?;
 let count=u32_at(bytes,at+10)? as usize;
 if count>64{return None;}
 let fires=at+14;
 let burning=(0..count).filter_map(|i|(bytes.get(fires+i*6+4)==Some(&1)).then(||u32_at(bytes,fires+i*6)).flatten()).collect();
 let (mut traps,at)=text_at(bytes,fires+count*6+2)?;
 let at=at+2;
 let (mut person,mut path,mut talk)=(None,String::new(),None);
 match u32_at(bytes,at)? {
  // A vehicle names whom it traps behind its path and one more text.
  VEHICLE_PART=>{
   let end;
   (path,end)=text_at(bytes,at+14)?;
   let (_,other)=text_at(bytes,end+2)?;
   traps=text_at(bytes,other+2)?.0;
  },
  PERSON_PART=>{
   person=Some(Health{state:u32_at(bytes,at+8)?,health:f32_at(bytes,at+12)?,life:f32_at(bytes,at+16)?,reason:u32_at(bytes,at+20)?});
   // Behind the path come ten bytes, two numbers that say what role it plays, and whether it says what all others say.
   if let Some((name,end))=text_at(bytes,at+124) {
    path=name;
    if bytes.get(end+21)==Some(&0){talk=narrow_at(bytes,end+22).map(|(group,_)|group);}
   }
  },
  _=>{},
 }
 Some(Condition{flags,burnt,burning,dark,traps,path,talk,person})
}

pub(crate) const RECORD:u32=0x103;
pub(crate) const VEHICLE_PART:u32=0x108;
pub(crate) const PERSON_PART:u32=0x10c;
const VIRTUAL:u32=64;
pub(crate) const FIRE:u32=128;
const TRIGGER:u32=2048;
pub(crate) const LIQUID:u32=32;
const PATH:u32=256;
const AMBIENCE:u32=0x20000;
const SPAWN_POINT:u32=16384;
pub(crate) const BRIDGE_POINT:u32=0x40000;
const WAITING_POINT:u32=65536;
pub(crate) const HALT:u32=0x80000;
/// The kinds of waiting points where boats land: with their truck, or on their own.
const LANDINGS:[u32;2]=[6,7];
pub(crate) fn u32_at(bytes:&[u8],at:usize)->Option<u32>{Some(u32::from_le_bytes(bytes.get(at..at+4)?.try_into().ok()?))}
pub(crate) fn f32_at(bytes:&[u8],at:usize)->Option<f32>{u32_at(bytes,at).map(f32::from_bits)}
fn wide_text(bytes:&[u8])->Option<String>{
 bytes.chunks_exact(2).map(|c|char::from_u32(u16::from_le_bytes([c[0],c[1]]) as u32).filter(|c|*c>=' ')).collect()
}
/// The string that ends right before `end`, with the offset of its length field.
fn string_before(bytes:&[u8],end:usize)->Option<(usize,String)>{
 if bytes.get(end.checked_sub(2)?..end)?!=[0,0]{return None;}
 (0..256).find_map(|chars|{
  let start=end.checked_sub(6+chars*2)?;
  if u32_at(bytes,start)? as usize!=chars{return None;}
  Some((start,wide_text(&bytes[start+4..end-2])?))
 })
}
/// Name, id, kind and box of the object whose prototype path starts at `path`. A record starts with
/// the mark 0x103, the kind, the id, the name and a bounding box; two numbers and the name of
/// the layer stand between the box and the path.
fn head_before(bytes:&[u8],path:usize)->Option<(String,u32,u32,[f32;6])>{
 let (layer,_)=string_before(bytes,path)?;
 let (name_at,name)=string_before(bytes,layer.checked_sub(32)?)?;
 let head=name_at.checked_sub(12)?;
 (u32_at(bytes,head)?==RECORD).then_some(())?;
 let mut bounds=[0.0;6];
 for (i,bound) in bounds.iter_mut().enumerate(){*bound=f32_at(bytes,layer-32+i*4)?;}
 Some((name,u32_at(bytes,head+8)?,u32_at(bytes,head+4)?,bounds))
}
/// The records of one kind, found by their head as the placements are by their shape: name, id,
/// bounding box and where the rest of the record starts.
pub(crate) fn records(bytes:&[u8],kind:u32)->Vec<(String,u32,[f32;6],usize)>{
 let mark=[RECORD.to_le_bytes(),kind.to_le_bytes()].concat();
 let mut out=Vec::new();
 let mut at=0;
 while let Some(found)=bytes[at..].windows(8).position(|w|w==mark){
  let head=at+found;
  at=head+8;
  out.extend((||{
   let chars=u32_at(bytes,head+12)? as usize;
   if chars>255{return None;}
   let text_end=head+16+chars*2;
   let name=wide_text(bytes.get(head+16..text_end)?)?;
   let mut f=[0f32;6];
   for (i,v) in f.iter_mut().enumerate(){*v=f32_at(bytes,text_end+2+i*4)?;}
   // A box whose corners are the wrong way round is a chance hit.
   (bytes[text_end..text_end+2]==[0,0]&&f.iter().all(|v|v.is_finite()&&v.abs()<1e6)&&(0..3).all(|i|f[i]<=f[i+3]))
    .then(||(name,u32_at(bytes,head+8).unwrap_or(0),f,text_end+26))
  })());
 }
 out
}
fn scan_areas(bytes:&[u8])->Vec<Area>{
 records(bytes,VIRTUAL).into_iter().map(|(name,id,f,body)|{
  // A number, the height and the terrain in single bytes stand before the outline.
  let (terrain,points)=(||{
   let start=body+12;
   let end=start+u32_at(bytes,body+8)? as usize;
   Some((String::from_utf8_lossy(bytes.get(start..end)?).into_owned(),line_at(bytes,end+1)?.0))
  })().unwrap_or_default();
  Area{name,id,min:[f[0],f[1],f[2]],max:[f[3],f[4],f[5]],terrain,points}
 }).collect()
}
fn scan_triggers(bytes:&[u8])->Vec<Trigger>{
 records(bytes,TRIGGER).into_iter().filter_map(|(name,id,f,body)|{
  // A number and the height stand before whom it is for.
  let by=u32_at(bytes,body+8)?;
  let (only,end)=text_at(bytes,body+12)?;
  let points=line_at(bytes,end+2)?.0;
  Some(Trigger{area:Area{name,id,min:[f[0],f[1],f[2]],max:[f[3],f[4],f[5]],terrain:String::new(),points},by,name:only})
 }).collect()
}
/// A string with its length in front, and where it ends.
pub(crate) fn text_at(bytes:&[u8],at:usize)->Option<(String,usize)>{
 let chars=u32_at(bytes,at)? as usize;
 if chars>1024{return None;}
 Some((wide_text(bytes.get(at+4..at+4+chars*2)?)?,at+4+chars*2))
}
/// The points of a line as a boundary polygon has them (mark, count, points, colour, box), and where the record goes on.
pub(crate) fn line_at(bytes:&[u8],at:usize)->Option<(Vec<[f32;3]>,usize)>{
 (u32_at(bytes,at)?==0x102).then_some(())?;
 let count=u32_at(bytes,at+4)? as usize;
 if count>4096{return None;}
 let point=|i:usize|Some([f32_at(bytes,at+8+i*12)?,f32_at(bytes,at+12+i*12)?,f32_at(bytes,at+16+i*12)?]);
 Some(((0..count).map(point).collect::<Option<Vec<_>>>()?,at+8+count*12+28))
}
/// The line that is followed, so far to the right of each stretch between these points, with a corner for each of them.
/// A circle has one more stretch than points in between.
pub fn right_of(points:&[[f64;3]],beside:&[f32])->Vec<[f64;3]>{
 let count=points.len();
 let circle=count>1&&beside.len()==count;
 let stretch=|i:usize|{let (from,to)=(points[i],points[(i+1)%count]);[to[0]-from[0],to[1]-from[1]]};
 // The way to the right of a stretch, and how far.
 let right=|i:usize|{let [x,y]=stretch(i);let long=x.hypot(y);(long>0.0).then(||([y/long,-x/long],f64::from(beside.get(i).copied().unwrap_or(0.0))))};
 let mut line:Vec<[f64;3]>=(0..count).map(|i|{
  let before=if i>0{right(i-1)}else if circle{right(count-1)}else{None};
  let after=if i+1<count||circle{right(i)}else{None};
  let ([x,y],far)=match (before,after) {
   (Some((a,near)),Some((b,far)))=>{
    let sum=[a[0]+b[0],a[1]+b[1]];
    let long=sum[0].hypot(sum[1]);
    // Where it turns back there is no middle between the two. A sharp corner is cut, or it would lie far outside.
    if long<0.2{(a,near)}else{let half=[sum[0]/long,sum[1]/long];(half,(near+far)/2.0/(half[0]*a[0]+half[1]*a[1]).max(0.6))}
   },
   (Some(only),None)|(None,Some(only))=>only,
   (None,None)=>([0.0;2],0.0),
  };
  [points[i][0]+x*far,points[i][1]+y*far,points[i][2]]
 }).collect();
 // Inside a narrow bend a short stretch would be driven backwards: its ends meet halfway.
 for i in 0..count.saturating_sub(1) {
  let ([x,y],(a,b))=(stretch(i),(line[i],line[i+1]));
  if (b[0]-a[0])*x+(b[1]-a[1])*y<0.0{for k in 0..2{let middle=(a[k]+b[k])/2.0;(line[i][k],line[i+1][k])=(middle,middle);}}
 }
 line
}
/// The numbers of the stretches in the order in which the line is followed from its last point to its first.
pub fn turned(beside:&[f32],points:usize)->Vec<f32>{
 let between=points.saturating_sub(1).min(beside.len());
 beside[..between].iter().rev().chain(&beside[between..]).copied().collect()
}
fn scan_paths(bytes:&[u8])->Vec<Path>{
 records(bytes,PATH).into_iter().filter_map(|(name,id,_,body)|{
  let (points,rest)=line_at(bytes,body+4)?;
  // The direction, a number for each stretch between two points, and the speed. A circle has the stretch back to its start behind that.
  let course=match u32_at(bytes,rest)?{1=>Course::Backward,2=>Course::Circle,3=>Course::Returns,_=>Course::Forward};
  let stretches=points.len().checked_sub(1)?;
  let speed=f32_at(bytes,rest+stretches*4+4)?;
  let last=(course==Course::Circle).then_some(stretches+1);
  let beside=(0..stretches).chain(last).map(|i|f32_at(bytes,rest+4+i*4)).collect::<Option<_>>()?;
  Some(Path{name,id,points,course,beside,speed})
 }).collect()
}
fn scan_spawn_points(bytes:&[u8])->Vec<SpawnPoint>{
 records(bytes,SPAWN_POINT).into_iter().filter_map(|(name,id,_,body)|{
  let (vehicles,interval)=(u32_at(bytes,body+4)?==1,f32_at(bytes,body+8)?);
  let (path,at)=text_at(bytes,body+18)?;
  let position=[f32_at(bytes,at+8)?,f32_at(bytes,at+12)?,f32_at(bytes,at+16)?];
  let count=u32_at(bytes,at+24)? as usize;
  if count>1024||!interval.is_finite(){return None;}
  let mut at=at+28;
  let (mut prototypes,mut chances)=(Vec::new(),Vec::new());
  for _ in 0..count {
   let (prototype,end)=text_at(bytes,at)?;
   prototypes.push(prototype);
   chances.push(f32_at(bytes,end+2).filter(|v|v.is_finite())?);
   at=end+6;
  }
  // How fast they walk comes first.
  let taxi=match u32_at(bytes,at+4){Some(3)=>Some(true),Some(4)=>Some(false),_=>None};
  Some(SpawnPoint{name,id,vehicles,interval,path,position,prototypes,chances,taxi})
 }).collect()
}
fn scan_bridge_points(bytes:&[u8])->Vec<BridgePoint>{
 records(bytes,BRIDGE_POINT).into_iter().filter_map(|(_,id,_,body)|{
  let mut at=[0f32;15];
  for (i,v) in at.iter_mut().enumerate(){*v=f32_at(bytes,body+i*4).filter(|v|v.is_finite())?;}
  let [half,position]=[0,3].map(|from|[at[from],at[from+1],at[from+2]]);
  let rotation=std::array::from_fn(|i|at[6+i]);
  (half[0]>0.0&&half[1]>0.0).then_some(BridgePoint{id,half,position,rotation})
 }).collect()
}
fn scan_stops(bytes:&[u8])->Vec<Stop>{
 records(bytes,WAITING_POINT).into_iter().filter_map(|(name,id,_,body)|{
  let kind=u32_at(bytes,body+33)?;
  let waits=Waits::ALL.iter().find(|known|known.1==kind)?.0;
  let mut at=[0f32;7];
  for (i,v) in at.iter_mut().enumerate(){*v=f32_at(bytes,body+4+i*4).filter(|v|v.is_finite())?;}
  let mut how=[0f32;4];
  for (i,v) in how.iter_mut().enumerate(){*v=f32_at(bytes,body+37+i*4).filter(|v|v.is_finite()&&*v>=0.0)?;}
  Some(Stop{name,id,waits,towards:[at[0],at[1],at[2]],position:[at[3],at[4],at[5]],reach:at[6],chance:how[0],seconds:how[1],spread:how[2],radius:how[3]})
 }).collect()
}
fn scan_halts(bytes:&[u8])->Vec<Halt>{
 records(bytes,HALT).into_iter().filter_map(|(name,id,_,body)|{
  let mut at=[0f32;6];
  for (i,v) in at.iter_mut().enumerate(){*v=f32_at(bytes,body+4+i*4).filter(|v|v.is_finite())?;}
  // A rotation, the outline of the zone with its colour and box, and a text come ahead of what stops there.
  let points=u32_at(bytes,body+68).filter(|&count|count<256)? as usize;
  let taxi=match u32_at(bytes,text_at(bytes,body+100+points*12)?.1+2)?{0=>false,1=>true,_=>return None};
  Some(Halt{name,id,taxi,kerb:[at[0],at[1],at[2]],road:[at[3],at[4],at[5]]})
 }).collect()
}
fn view_at(bytes:&[u8],at:usize)->Option<View>{
 let mut v=[0f32;6];
 for (i,v) in v.iter_mut().enumerate(){*v=f32_at(bytes,at+i*4).filter(|v|v.is_finite())?;}
 let [x,y,z,yaw,pitch,roll]=v;
 (x.abs()<40_000.0&&y.abs()<40_000.0&&z.abs()<40_000.0&&yaw.abs()<=360.0&&(1.0..=90.0).contains(&pitch)&&roll.abs()<1.0).then_some(View{eye:[x,y,z],yaw,pitch})
}
/// The start view and the cameras after it. The block has no mark of its own: a view, a count, that many names each with
/// a view, and the number of groups of texts with the name of the first one. One place in a map is like that, near its end.
/// Says too where those groups begin, and where the start view does.
fn scan_cameras(bytes:&[u8])->Option<(View,Vec<(String,View)>,[usize;2])>{
 let name=|at:usize|narrow_at(bytes,at).filter(|(name,_)|!name.is_empty());
 (24..bytes.len().saturating_sub(8)).rev().find_map(|at|{
  if bytes[at]>64||bytes[at+1..at+4]!=[0;3]{return None;}
  let view=view_at(bytes,at-24)?;
  let mut next=at+4;
  let mut cameras=Vec::new();
  for _ in 0..bytes[at]{let (own,end)=name(next)?;cameras.push((own,view_at(bytes,end)?));next=end+24;}
  u32_at(bytes,next).filter(|n|*n<=64)?;
  name(next+4).map(|_|(view,cameras,[next,at-24]))
 })
}
/// Where the start view stands, and where the cameras behind it end.
pub(crate) fn view_place(bytes:&[u8])->Option<[usize;2]>{scan_cameras(bytes).map(|(..,[end,at])|[at,end])}
/// A name of one byte for a character with its length in front and a zero behind, and where it ends.
pub(crate) fn narrow_at(bytes:&[u8],at:usize)->Option<(String,usize)>{
 let end=at+4+u32_at(bytes,at).filter(|&n|n<=64)? as usize;
 let text=bytes.get(at+4..end).filter(|text|text.iter().all(|&b|b>=32&&b!=127)&&bytes.get(end)==Some(&0))?;
 Some((text.iter().map(|&b|b as char).collect(),end+1))
}
/// Where the counts of the bridge points and of the halts stand, behind the last of the texts.
pub(crate) fn halts_at(bytes:&[u8])->Option<usize>{let (..,[at,_])=scan_cameras(bytes)?;Some(talk(bytes,at)?.1)}
/// The groups of texts behind the cameras: a count, each with its name, a count and the keys, then the name of the group for all others.
/// With where they end.
fn talk(bytes:&[u8],at:usize)->Option<(Talk,usize)>{
 let (count,mut at)=(u32_at(bytes,at)?,at+4);
 let mut groups=Vec::new();
 for _ in 0..count {
  let (name,next)=narrow_at(bytes,at)?;
  let texts=u32_at(bytes,next).filter(|&n|n<=1024)?;
  at=next+4;
  let mut keys=Vec::new();
  for _ in 0..texts{let (key,end)=text_at(bytes,at)?;keys.push(key);at=end+2;}
  groups.push((name,keys));
 }
 let (default,end)=narrow_at(bytes,at)?;
 Some((Talk{groups,default},end))
}
/// Where the picture stands that says how light it is at each hour, the only TGA a map names. The weather is ahead of it.
pub(crate) fn sky_at(bytes:&[u8])->Option<usize>{
 let end=bytes.windows(5).position(|w|w.eq_ignore_ascii_case(b".tga\0"))?+4;
 Some((4..256).map_while(|chars|end.checked_sub(chars+4).map(|at|(at,chars))).find(|&(at,chars)|u32_at(bytes,at)==Some(chars as u32))?.0)
}
pub(crate) const GATE_LONG:usize=44;
/// Where the time of day stands that a map begins at, ahead of the gates and the weather, and how many gates there are.
pub(crate) fn gates_at(bytes:&[u8])->Option<(usize,usize)>{
 let end=sky_at(bytes)?.checked_sub(23)?;
 // From the most on, since a last gate for vehicles of kind 0 looks like none at all.
 (0..256usize).rev().find_map(|count|{
  let at=end.checked_sub(count*GATE_LONG+16)?;
  let good=u32_at(bytes,at+12)? as usize==count&&u32_at(bytes,at)?<24&&u32_at(bytes,at+4)?<60&&u32_at(bytes,at+8)?<60&&(0..count).all(|i|u32_at(bytes,at+16+i*GATE_LONG)==Some(0x102));
  good.then_some((at,count))
 })
}
fn scan_gates(bytes:&[u8],from:usize,count:usize)->Vec<Gate>{
 (0..count).filter_map(|i|{
  let at=from+i*GATE_LONG;
  let mut v=[0f32;6];
  for (i,v) in v.iter_mut().enumerate(){*v=f32_at(bytes,at+12+i*4).filter(|v|v.is_finite())?;}
  let medium=*[Medium::Land,Medium::Water,Medium::Air].get(u32_at(bytes,at+8)? as usize)?;
  Some(Gate{leaves:u32_at(bytes,at+4)?!=0,medium,position:[v[0],v[1],v[2]],towards:[v[3],v[4],v[5]],reach:f32_at(bytes,at+36)?,kind:u32_at(bytes,at+40)?})
 }).collect()
}
fn scan_sky(bytes:&[u8])->Option<(Sky,String)>{
 let start=sky_at(bytes)?;
 let end=start+4+u32_at(bytes,start)? as usize;
 let fog_color=bytes.get(start.checked_sub(3)?..start)?.try_into().ok()?;
 let mut strength=[0.0;5];
 for (i,value) in strength.iter_mut().enumerate(){*value=f32_at(bytes,start.checked_sub(23)?+i*4).filter(|v|(0.0..=1.0).contains(v))?;}
 let [rain,fog,storm,snow,flash]=strength;
 Some((Sky{rain,fog,storm,snow,flash,fog_color},String::from_utf8_lossy(&bytes[start+4..end]).into_owned()))
}
/// The table stands near the end of the map, before a field of 256 x 256 bytes. How much is between them differs, but
/// no other place in the maps of the game has seven shares that make 100.
/// Where the table is that scores a mission, also on a map whose table is empty: it stands a fixed way before the grid of 256 x 256 bytes.
pub fn scoring_at(bytes:&[u8])->Option<usize>{
 let size=[0,1,0,0,0,1,0,0];
 let last=bytes.len().checked_sub(8+256*256+8)?;
 let grid=(last.saturating_sub(20_000)..=last).rev().find(|&at|bytes[at..at+8]==size)?;
 let at=grid.checked_sub(117)?;
 let mut rows=[[0;3];7];
 for (i,value) in rows.iter_mut().flatten().enumerate(){*value=u32_at(bytes,at+i*4)?;}
 let shares=rows.iter().fold(0u32,|sum,row|sum.saturating_add(row[2]));
 ([0,100].contains(&shares)&&rows.iter().all(|row|row[0]<=row[1])).then_some(at)
}
fn scan_scoring(bytes:&[u8])->Option<Scoring>{
 (bytes.len().saturating_sub(80_000)..bytes.len().saturating_sub(91)).find_map(|at|{
  let mut rows=[[0;3];7];
  for (i,value) in rows.iter_mut().flatten().enumerate(){*value=u32_at(bytes,at+i*4)?;}
  // The award of the mission, of which there are six, and the percent it asks for.
  let (award,least)=(u32_at(bytes,at+84)?,u32_at(bytes,at+88)?);
  let shares=rows.iter().fold(0u32,|sum,row|sum.saturating_add(row[2]));
  (shares==100&&rows.iter().all(|row|row[0]<=row[1])&&award<=6&&least<=100).then_some(Scoring{rows})
 })
}
/// A text of one byte a letter with its length before it and a zero behind it, and where it goes on after that.
fn narrow_text(bytes:&[u8],at:usize)->Option<(String,usize)>{
 let end=at+4+u32_at(bytes,at)? as usize;
 (end-at<=260&&bytes.get(end)==Some(&0)).then(||(bytes[at+4..end].iter().map(|&b|b as char).collect(),end+1))
}
pub(crate) fn scan_fires(bytes:&[u8])->Vec<FireChild>{
 records(bytes,FIRE).into_iter().filter_map(|(name,id,_,body)|{
  let float=|at:usize|f32_at(bytes,at);
  let place=|at:usize|Some([float(at)?,float(at+4)?,float(at+8)?]);
  let (material,after)=narrow_text(bytes,body+24)?;
  // A number that is 0 in all maps, then what the small and what the large fire shows.
  let (mut effects,mut at)=(Vec::new(),after+4);
  for large in [false,true] {
   let count=u32_at(bytes,at)?;
   at+=4;
   if count>64{return None;}
   for _ in 0..count {
    let (name,after)=narrow_text(bytes,at)?;
    effects.push(FireEffect{large,name,position:place(after)?,turn:float(after+12)?});
    at=after+24;
   }
  }
  Some(FireChild{name,id,position:place(body+4)?,reach:[float(body+16)?,float(body+20)?],unlinked:false,inside:false,material,effects})
 }).collect()
}
fn scan_ambience(bytes:&[u8])->Vec<Ambience>{
 records(bytes,AMBIENCE).into_iter().filter_map(|(name,_,_,body)|{
  let (points,rest)=line_at(bytes,body+4)?;
  Some(Ambience{name,file:text_at(bytes,rest)?.0,points})
 }).collect()
}
fn scan_liquids(bytes:&[u8])->Vec<Liquid>{
 records(bytes,LIQUID).into_iter().filter_map(|(name,id,_,body)|{
  let (points,rest)=line_at(bytes,body+4)?;
  // Two numbers, whether it is a river, and the look as plain text. For a river the first number is how far it reaches to each side.
  let river=u32_at(bytes,rest+8)?==1;
  let chars=u32_at(bytes,rest+12)? as usize;
  if chars>64{return None;}
  let material=bytes.get(rest+16..rest+16+chars)?.iter().map(|&b|b as char).collect();
  Some(Liquid{name,id,points,half_width:river.then_some(f32_at(bytes,rest)?),material})
 }).collect()
}

#[cfg(test)]
mod tests {
 use super::*;
 fn wide(s:&str,out:&mut Vec<u8>){
  out.extend_from_slice(&(s.len() as u32).to_le_bytes());
  for c in s.encode_utf16(){out.extend_from_slice(&c.to_le_bytes());}
  out.extend_from_slice(&[0,0]);
 }
 /// A 2x2 map with one boundary polygon and the given placements.
 fn sample(version:u32,objects:&[(&str,[f32;3])])->Vec<u8>{
  let mut b=b"EM3M".to_vec();
  b.extend_from_slice(&0x103u32.to_le_bytes());b.extend_from_slice(&version.to_le_bytes());
  if version>=0x124{b.push(0);}
  for v in [7u32,2,2]{b.extend_from_slice(&v.to_le_bytes());}
  for h in [32512u16,32528,32512,32512]{b.extend_from_slice(&h.to_le_bytes());}
  let name=b"mod:Maps/test.eft";
  b.extend_from_slice(&(name.len() as u32).to_le_bytes());b.extend_from_slice(name);b.push(0);
  b.extend_from_slice(&0x102u32.to_le_bytes());b.extend_from_slice(&2u32.to_le_bytes());
  for v in [-20.0f32,-10.0,5.0,24.0,16.0,5.0]{b.extend_from_slice(&v.to_le_bytes());}
  b.extend_from_slice(&[0;4+24]);
  b.extend_from_slice(&(objects.len() as u32).to_le_bytes());b.extend_from_slice(&1u32.to_le_bytes());
  wide("mod:Prototypes/table_entry.e4p",&mut b);
  for (prototype,position) in objects {
   for v in [RECORD,2,77]{b.extend_from_slice(&v.to_le_bytes());}
   wide("Hydrant 1",&mut b);b.extend_from_slice(&[0;24]);
   for v in [0x118u32,0]{b.extend_from_slice(&v.to_le_bytes());}
   wide("Street",&mut b);wide(prototype,&mut b);
   b.extend_from_slice(&0u32.to_le_bytes());
   for v in position.iter().chain(&[0.0,-1.0,0.0,1.0,0.0,0.0,0.0,0.0,1.0]){b.extend_from_slice(&v.to_le_bytes());}
   // Linked with one object, standing still, two commands.
   for v in [3u32,0,1,78,0]{b.extend_from_slice(&v.to_le_bytes());}
   for text in ["none","FoxToogle","FOXCM_Schicht"] {
    if text=="FoxToogle"{b.extend_from_slice(&2u32.to_le_bytes());}
    b.extend_from_slice(&(text.len() as u32).to_le_bytes());b.extend_from_slice(text.as_bytes());b.push(0);
   }
   b.extend_from_slice(&404u32.to_le_bytes());b.extend_from_slice(&[0xff;12]);
  }
  b
 }
 #[test] fn the_start_view_and_the_cameras_are_read(){
  let view=|v:[f32;6]|v.iter().flat_map(|v|v.to_le_bytes()).collect::<Vec<u8>>();
  let name=|text:&str|[(text.len() as u32).to_le_bytes().to_vec(),text.as_bytes().to_vec(),vec![0]].concat();
  let bytes=[vec![9;40],view([1.0,2.0,900.0,-90.0,47.0,0.0]),1u32.to_le_bytes().to_vec(),name("cs1"),view([5.0,6.0,700.0,10.0,40.0,0.0]),
   2u32.to_le_bytes().to_vec(),name("Civil"),vec![7;40]].concat();
  assert_eq!(scan_cameras(&bytes),Some((View{eye:[1.0,2.0,900.0],yaw:-90.0,pitch:47.0},vec![("cs1".to_string(),View{eye:[5.0,6.0,700.0],yaw:10.0,pitch:40.0})],[100,40])));
  assert_eq!(scan_cameras(&bytes[..80]),None);
 }
 #[test] fn the_answers_of_the_public_are_read(){
  let mut b=vec![9;3];
  let name=|text:&str,b:&mut Vec<u8>|{b.extend((text.len() as u32).to_le_bytes());b.extend(text.bytes());b.push(0);};
  b.extend(2u32.to_le_bytes());
  name("Civil",&mut b);b.extend(2u32.to_le_bytes());wide("M02_CIVIL01",&mut b);wide("M02_CIVIL02",&mut b);
  name("Mute",&mut b);b.extend(0u32.to_le_bytes());
  name("Civil",&mut b);
  let (told,end)=talk(&b,3).unwrap();
  assert_eq!(end,b.len());
  assert_eq!((told.groups,told.default),(vec![("Civil".to_string(),vec!["M02_CIVIL01".to_string(),"M02_CIVIL02".to_string()]),("Mute".to_string(),Vec::new())],"Civil".to_string()));
  assert_eq!(talk(&b[..30],3),None);
 }
 #[test] fn a_sound_of_the_surroundings_is_heard_within_its_outline(){
  let wide=|text:&str|[(text.len() as u32).to_le_bytes().to_vec(),text.encode_utf16().flat_map(u16::to_le_bytes).collect()].concat();
  let corners=[[0.0f32,0.0,5.0],[100.0,0.0,5.0],[100.0,50.0,5.0],[0.0,50.0,5.0]];
  let bytes=[vec![7;30],[RECORD,AMBIENCE,9].iter().flat_map(|v|v.to_le_bytes()).collect(),wide("rain"),vec![0;26],[0x101u32,0x102,4].iter().flat_map(|v|v.to_le_bytes()).collect(),
   corners.iter().flatten().flat_map(|v|v.to_le_bytes()).collect(),vec![0;28],wide("Rain02.wav")].concat();
  let [rain]=&scan_ambience(&bytes)[..] else{panic!("one sound")};
  assert_eq!((rain.name.as_str(),rain.file.as_str(),rain.points.len()),("rain","Rain02.wav",4));
  assert_eq!([[50.0,20.0],[50.0,80.0],[-30.0,-40.0],[-10.0,25.0]].map(|p|rain.distance(p)),[0.0,30.0,50.0,10.0]);
 }
 #[test] fn the_weather_is_read(){
  let numbers=[0.5f32,0.25,0.0,1.0,0.125].iter().flat_map(|v|v.to_le_bytes()).collect::<Vec<u8>>();
  let bytes=[vec![9;40],numbers,vec![120,170,160],22u32.to_le_bytes().to_vec(),b"Textures/time/grad.tga\0".to_vec(),vec![7;40]].concat();
  assert_eq!(scan_sky(&bytes),Some((Sky{rain:0.5,fog:0.25,storm:0.0,snow:1.0,flash:0.125,fog_color:[120,170,160]},"Textures/time/grad.tga".into())));
  assert_eq!(scan_sky(&bytes[50..]),None);
 }
 #[test] fn reads_both_header_versions(){
  for version in [0x123,0x124] {
   let map=parse(&sample(version,&[("mod:Prototypes/Objects/Street/hydrant01.e4p",[10.0,-20.0,3.0])])).unwrap();
   assert_eq!((map.width,map.height,map.floor_texture.as_str()),(2,2,"mod:Maps/test.eft"));
   assert_eq!(map.declared_objects,Some(1));
   assert_eq!(map.objects.len(),1);
   assert_eq!(map.objects[0].prototype,"mod:Prototypes/Objects/Street/hydrant01.e4p");
   assert_eq!(map.objects[0].position,[10.0,-20.0,3.0]);
   assert_eq!(map.objects[0].rotation[1],-1.0);
   assert_eq!((map.objects[0].name.as_str(),map.objects[0].id,map.objects[0].kind),("Hydrant 1",77,2));
   assert_eq!((&map.objects[0].commands[..],map.objects[0].house),(&["FoxToogle".to_string(),"FOXCM_Schicht".to_string()][..],Some(404)));
   assert!(map.warnings.is_empty());
  }
 }
 #[test] fn the_condition_of_an_object_says_what_burns_and_who_is_trapped(){
  let put=|b:&mut Vec<u8>,values:&[u32]|for v in values{b.extend_from_slice(&v.to_le_bytes());};
  // In it is one thing, it is unburnt, two of its lights are out; two places, one of which burns.
  let mut b=Vec::new();
  put(&mut b,&[1,99,1,2,5,7]);b.push(0);put(&mut b,&[0x20,u32::MAX]);b.push(1);
  put(&mut b,&[2,0x1396]);b.extend([1,1]);put(&mut b,&[0x1397]);b.extend([0,1]);
  let head=b.clone();
  b.extend([0,1]);wide("Hurt",&mut b);put(&mut b,&[0x101]);
  assert_eq!(condition(&b,0),Some(Condition{flags:0x20,burnt:1,burning:vec![0x1396],dark:vec![5,7],traps:"Hurt".into(),..Condition::default()}));
  let mut car=head.clone();
  car.extend([0,0]);wide("",&mut car);put(&mut car,&[VEHICLE_PART,0,0]);car.extend([0,1]);wide("Speedway",&mut car);wide("",&mut car);wide("driver",&mut car);
  let car=condition(&car,0).unwrap();
  assert_eq!((&car.traps[..],&car.path[..]),("driver","Speedway"));
  let mut man=head;
  man.extend([0,0]);wide("",&mut man);put(&mut man,&[PERSON_PART,0,3,0,650f32.to_bits(),4]);
  assert_eq!(condition(&man,0).unwrap().person,Some(Health{state:3,health:0.0,life:650.0,reason:4}));
  // Whether he says what all others say, or what he alone has to say.
  man.extend([0;100]);wide("Market",&mut man);man.extend([0;19]);
  man.push(1);put(&mut man,&[0]);man.push(0);
  let well=condition(&man,0).unwrap();
  assert_eq!((&well.path[..],well.talk),("Market",None));
  let end=man.len();
  man[end-6]=0;
  assert_eq!(condition(&man,0).unwrap().talk,Some(String::new()));
  assert_eq!(condition(&man[..20],0),None);
 }
 #[test] fn finds_what_a_mission_is_scored_by(){
  let rows=[[2,6,25],[0,2,35],[0,0,0],[0,3,10],[3,40,15],[5,15,10],[2950,7500,5]];
  let mut bytes=vec![255;11];
  for value in rows.iter().flatten().chain(&[2,90,0]){bytes.extend(u32::to_le_bytes(*value));}
  bytes.extend([255;70_000]);
  assert_eq!(scan_scoring(&bytes),Some(Scoring{rows}));
  bytes[11+8]=24;
  assert_eq!((scan_scoring(&bytes),scan_scoring(&[0;50])),(None,None));
 }
 #[test] fn reads_virtual_objects_by_the_head_of_their_record(){
  let mut bytes=sample(0x123,&[]);
  for v in [RECORD,VIRTUAL,9]{bytes.extend_from_slice(&v.to_le_bytes());}
  wide("1_RTW_1",&mut bytes);
  for v in [1.0f32,2.0,3.0,4.0,5.0,6.0]{bytes.extend_from_slice(&v.to_le_bytes());}
  let points=vec![[1.0f32,2.0,4.5],[4.0,2.0,4.5],[1.0,5.0,4.5]];
  for v in [260,3f32.to_bits(),5]{bytes.extend_from_slice(&v.to_le_bytes());}
  bytes.extend_from_slice(b"Rails\0");
  for v in [0x102u32,3]{bytes.extend_from_slice(&v.to_le_bytes());}
  for v in points.iter().flatten(){bytes.extend_from_slice(&v.to_le_bytes());}
  // A box whose corners are the wrong way round is a chance hit.
  for v in [RECORD,VIRTUAL,10]{bytes.extend_from_slice(&v.to_le_bytes());}
  wide("x",&mut bytes);
  for v in [9.0f32,2.0,3.0,4.0,5.0,6.0]{bytes.extend_from_slice(&v.to_le_bytes());}
  let areas=parse(&bytes).unwrap().areas;
  assert_eq!(areas,[Area{name:"1_RTW_1".into(),id:9,min:[1.0,2.0,3.0],max:[4.0,5.0,6.0],terrain:"Rails".into(),points}]);
  // Within the outline and its height, in the corner of the box beyond the outline, and above.
  assert_eq!([[2.0,3.0,4.0],[3.5,4.5,4.0],[2.0,3.0,7.0]].map(|p|areas[0].contains(p)),[true,false,false]);
 }
 #[test] fn reads_triggers_with_whom_they_are_for(){
  let mut bytes=sample(0x123,&[]);
  let put=|bytes:&mut Vec<u8>,all:&[u32]|for v in all{bytes.extend_from_slice(&v.to_le_bytes());};
  put(&mut bytes,&[RECORD,TRIGGER,9]);
  wide("tdealer1",&mut bytes);
  put(&mut bytes,&[1.0f32,2.0,3.0,4.0,5.0,6.0,].map(f32::to_bits));
  put(&mut bytes,&[0x102,3f32.to_bits(),12,8]);
  bytes.extend("customer".encode_utf16().flat_map(u16::to_le_bytes));
  bytes.extend([0,0]);
  let points=vec![[1.0f32,2.0,4.5],[4.0,2.0,4.5],[1.0,5.0,4.5]];
  put(&mut bytes,&[0x102,3]);
  put(&mut bytes,&points.iter().flatten().map(|v|v.to_bits()).collect::<Vec<_>>());
  let map=parse(&bytes).unwrap();
  let area=Area{name:"tdealer1".into(),id:9,min:[1.0,2.0,3.0],max:[4.0,5.0,6.0],terrain:String::new(),points};
  assert_eq!((map.areas,map.triggers),(vec![],vec![Trigger{area,by:12,name:"customer".into()}]));
 }
 #[test] fn reads_places_that_burn_with_what_they_show(){
  let mut bytes=sample(0x123,&[]);
  let text=|text:&str|[&(text.len() as u32).to_le_bytes()[..],text.as_bytes(),&[0]].concat();
  let floats=|all:&[f32]|all.iter().flat_map(|v|v.to_le_bytes()).collect::<Vec<u8>>();
  let puddle=|small:u32|{
   let mut puddle:Vec<u8>=[RECORD,FIRE,9].iter().flat_map(|v|v.to_le_bytes()).collect();
   wide("oil",&mut puddle);
   puddle.extend(floats(&[-1.0,-2.0,-3.0,1.0,2.0,3.0]));
   puddle.extend(0x104u32.to_le_bytes());
   puddle.extend([floats(&[10.0,20.0,-5.0,150.0,230.0]),text("Oilm04"),vec![0;4],small.to_le_bytes().to_vec(),text("smoke"),floats(&[1.0,2.0,3.0,90.0,0.0,0.0]),1u32.to_le_bytes().to_vec(),text("blaze"),floats(&[0.0;6])].concat());
   puddle
  };
  bytes.extend(puddle(1));
  // One that ends too early is none.
  bytes.extend(puddle(5000));
  let map=parse(&bytes).unwrap();
  assert_eq!(map.fires,vec![FireChild{name:"oil".into(),id:9,position:[10.0,20.0,-5.0],reach:[150.0,230.0],unlinked:false,inside:false,material:"Oilm04".into(),effects:vec![
   FireEffect{large:false,name:"smoke".into(),position:[1.0,2.0,3.0],turn:90.0},FireEffect{large:true,name:"blaze".into(),position:[0.0;3],turn:0.0}]}]);
 }
 #[test] fn reads_lakes_and_rivers(){
  let mut bytes=sample(0x123,&[]);
  for (id,name,points,numbers,river,look) in [(3u32,"Teich",vec![[0.0f32,0.0,-5.0],[8.0,0.0,-5.0],[8.0,8.0,-5.0]],[150.0f32,50.0],0u32,"Liquid10"),
   (4,"Bach",vec![[0.0,0.0,-9.0],[0.0,90.0,-9.0]],[40.0,1.0],1,"River2")] {
   for v in [RECORD,LIQUID,id]{bytes.extend_from_slice(&v.to_le_bytes());}
   wide(name,&mut bytes);bytes.extend_from_slice(&[0;24]);
   for v in [0x105u32,0x102,points.len() as u32]{bytes.extend_from_slice(&v.to_le_bytes());}
   for v in points.iter().flatten().chain(&[0.0;7]).chain(&numbers){bytes.extend_from_slice(&v.to_le_bytes());}
   for v in [river,look.len() as u32]{bytes.extend_from_slice(&v.to_le_bytes());}
   bytes.extend_from_slice(look.as_bytes());bytes.push(0);
  }
  let liquids=parse(&bytes).unwrap().liquids;
  assert_eq!(liquids.len(),2);
  assert_eq!((liquids[0].name.as_str(),liquids[0].id,liquids[0].points.len(),liquids[0].half_width,liquids[0].material.as_str()),("Teich",3,3,None,"Liquid10"));
  assert_eq!((liquids[1].points[1],liquids[1].half_width,liquids[1].material.as_str()),([0.0,90.0,-9.0],Some(40.0),"River2"));
 }
 #[test] fn a_path_is_followed_on_its_right(){
  let flat=|line:Vec<[f64;3]>|line.iter().map(|p|[p[0].round() as i32,p[1].round() as i32]).collect::<Vec<_>>();
  // East, then north: to the right lie the south and the east.
  let corner=[[0.0,0.0,1.0],[1000.0,0.0,1.0],[1000.0,900.0,1.0]];
  assert_eq!(flat(right_of(&corner,&[100.0,100.0])),[[0,-100],[1100,-100],[1100,900]]);
  let mut back=corner;
  back.reverse();
  assert_eq!(turned(&[50.0,100.0],3),[100.0,50.0]);
  assert_eq!(flat(right_of(&back,&[100.0,100.0])),[[900,900],[900,100],[0,100]]);
  // A circle has a corner at its start as well, and turns the other way with the same way back.
  assert_eq!(flat(right_of(&[[0.0,0.0,0.0],[1000.0,0.0,0.0],[1000.0,1000.0,0.0],[0.0,1000.0,0.0]],&[100.0;4])),[[-100,-100],[1100,-100],[1100,1100],[-100,1100]]);
  assert_eq!(turned(&[1.0,2.0,3.0],3),[2.0,1.0,3.0]);
  // The short stretch inside a bend is not driven backwards.
  let tight=flat(right_of(&[[0.0,0.0,0.0],[1000.0,0.0,0.0],[1050.0,-50.0,0.0],[1050.0,-1000.0,0.0]],&[300.0;3]));
  assert_eq!((tight[1],tight[0],tight[3]),(tight[2],[0,-300],[750,-1000]));
  assert_eq!(flat(right_of(&corner,&[])),[[0,0],[1000,0],[1000,900]]);
 }
 #[test] fn reads_paths_and_spawn_points(){
  let mut bytes=sample(0x123,&[]);
  for v in [RECORD,PATH,5]{bytes.extend_from_slice(&v.to_le_bytes());}
  wide("lane",&mut bytes);bytes.extend_from_slice(&[0;24]);
  for v in [0x105u32,0x102,3]{bytes.extend_from_slice(&v.to_le_bytes());}
  for v in [0.0f32,0.0,1.0, 50.0,0.0,1.0, 50.0,80.0,1.0].iter().chain(&[0.0;7]){bytes.extend_from_slice(&v.to_le_bytes());}
  bytes.extend_from_slice(&1u32.to_le_bytes());
  for v in [140.0f32,140.0,6.0]{bytes.extend_from_slice(&v.to_le_bytes());}
  bytes.push(1);
  for v in [RECORD,SPAWN_POINT,6]{bytes.extend_from_slice(&v.to_le_bytes());}
  wide("cars",&mut bytes);bytes.extend_from_slice(&[0;24]);
  for v in [0x103u32,1]{bytes.extend_from_slice(&v.to_le_bytes());}
  for v in [14.0f32,5.0]{bytes.extend_from_slice(&v.to_le_bytes());}
  bytes.extend_from_slice(&[1,1]);
  bytes.extend_from_slice(&4u32.to_le_bytes());
  for c in "lane".encode_utf16(){bytes.extend_from_slice(&c.to_le_bytes());}
  bytes.extend_from_slice(&[0;8]);
  for v in [48.0f32,90.0,1.0,100.0]{bytes.extend_from_slice(&v.to_le_bytes());}
  bytes.extend_from_slice(&2u32.to_le_bytes());
  for prototype in ["mod:a.e4p","mod:bus.e4p"] {
   bytes.extend_from_slice(&(prototype.len() as u32).to_le_bytes());
   for c in prototype.encode_utf16(){bytes.extend_from_slice(&c.to_le_bytes());}
   bytes.extend_from_slice(&[0,0]);bytes.extend_from_slice(&if prototype=="mod:a.e4p"{1.0f32}else{0.5}.to_le_bytes());
  }
  bytes.extend_from_slice(&2.0f32.to_le_bytes());bytes.extend_from_slice(&4u32.to_le_bytes());
  for v in [RECORD,BRIDGE_POINT,7]{bytes.extend_from_slice(&v.to_le_bytes());}
  wide("Unnamed",&mut bytes);bytes.extend_from_slice(&[0;24]);
  for v in [300.0f32,82.0,100.0, 5.0,6.0,7.0, 0.0,-1.0,0.0,1.0,0.0,0.0,0.0,0.0,1.0]{bytes.extend_from_slice(&v.to_le_bytes());}
  // A waiting point for persons and one for the truck with the boat.
  for (id,kind) in [(8u32,0u32),(9,6)] {
   for v in [RECORD,WAITING_POINT,id]{bytes.extend_from_slice(&v.to_le_bytes());}
   wide("pier",&mut bytes);bytes.extend_from_slice(&[0;24]);
   bytes.extend_from_slice(&260u32.to_le_bytes());
   for v in [0.0f32,-1.0,0.0, 10.0,20.0,30.0, 308.0]{bytes.extend_from_slice(&v.to_le_bytes());}
   bytes.push(1);bytes.extend_from_slice(&kind.to_le_bytes());
   for v in [1.0f32,5.0,3.0,350.0]{bytes.extend_from_slice(&v.to_le_bytes());}
  }
  for v in [RECORD,HALT,10]{bytes.extend_from_slice(&v.to_le_bytes());}
  wide("bus_town",&mut bytes);bytes.extend_from_slice(&[0;24]);
  bytes.extend_from_slice(&0x102u32.to_le_bytes());
  for v in [1.0f32,2.0,3.0, 4.0,5.0,6.0, 1.0,0.0,0.0,0.0,1.0,0.0,0.0,0.0,1.0]{bytes.extend_from_slice(&v.to_le_bytes());}
  for v in [0x102u32,4]{bytes.extend_from_slice(&v.to_le_bytes());}
  bytes.extend_from_slice(&[0;4*12+28]);
  wide("none",&mut bytes);bytes.extend_from_slice(&1u32.to_le_bytes());
  let map=parse(&bytes).unwrap();
  assert_eq!(map.halts,[Halt{name:"bus_town".into(),id:map.halts[0].id,taxi:true,kerb:[1.0,2.0,3.0],road:[4.0,5.0,6.0]}]);
  assert_eq!(map.landings,[Landing{name:"pier".into(),id:9,truck:true,towards:[0.0,-1.0,0.0],position:[10.0,20.0,30.0],radius:350.0}]);
  let stop=Stop{name:"pier".into(),id:8,waits:Waits::Anybody,towards:[0.0,-1.0,0.0],position:[10.0,20.0,30.0],reach:308.0,chance:1.0,seconds:5.0,spread:3.0,radius:350.0};
  assert_eq!(map.stops,[stop.clone(),Stop{id:9,waits:Waits::Truck,..stop}]);
  assert_eq!(map.bridge_points,[BridgePoint{id:7,half:[300.0,82.0,100.0],position:[5.0,6.0,7.0],rotation:[0.0,-1.0,0.0,1.0,0.0,0.0,0.0,0.0,1.0]}]);
  assert_eq!(map.paths,[Path{name:"lane".into(),id:5,points:vec![[0.0,0.0,1.0],[50.0,0.0,1.0],[50.0,80.0,1.0]],course:Course::Backward,beside:vec![140.0,140.0],speed:6.0}]);
  assert_eq!(map.spawn_points,[SpawnPoint{name:"cars".into(),id:6,vehicles:true,interval:14.0,path:"lane".into(),position:[48.0,90.0,1.0],
   prototypes:vec!["mod:a.e4p".into(),"mod:bus.e4p".into()],chances:vec![1.0,0.5],taxi:Some(false)}]);
  let drawn=(0..3000u32).filter(|i|lot(&map.spawn_points[0].chances,2,i.wrapping_mul(1431655)<<4)==1).count();
  assert!((900..1100).contains(&drawn),"{drawn}");
 }
 #[test] fn heights_and_grid_orientation(){
  let map=parse(&sample(0x123,&[])).unwrap();
  assert_eq!(map.vertex(0,0),[-32.0,32.0,0.0]);
  assert_eq!((map.outline.len(),map.bounds()),(2,[[-20.0,-10.0],[24.0,16.0]]));
  assert_eq!(map.vertex(1,0),[32.0,32.0,1.0]);
  assert_eq!(map.ground_z(32.0,32.0),1.0);
  assert_eq!(map.ground_z(0.0,32.0),0.5);
  assert_eq!(map.ground_z(9999.0,-9999.0),0.0);
 }
 #[test] fn count_mismatch_warns_and_garbage_fails(){
  let mut bytes=sample(0x123,&[("a.e4p",[0.0;3])]);
  // The file ends in the middle of the object's rotation.
  let cut=bytes.len()-105;bytes.truncate(cut);
  let map=parse(&bytes).unwrap();
  assert_eq!((map.objects.len(),map.warnings.len()),(0,1));
  assert!(parse(b"EM3Mshort").is_err());
  assert!(parse(b"not a map at all").is_err());
 }
}
