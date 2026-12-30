//! The game as several players share it. One of them, the host, has it run; the others are told what has changed since
//! they last heard of it and show that. Things and the stage are written down as for a saved game and compared field by
//! field, so that nothing here has to know what a field means.
use super::*;

/// A value as it is written down.
#[derive(Clone,Debug,PartialEq)]
pub struct Piece(Vec<u8>);
impl Serialize for Piece {
 fn serialize<S:serde::Serializer>(&self,to:S)->Result<S::Ok,S::Error>{to.serialize_bytes(&self.0)}
}
impl<'de> Deserialize<'de> for Piece {
 fn deserialize<D:serde::Deserializer<'de>>(from:D)->Result<Self,D::Error>{
  struct Bytes;
  impl serde::de::Visitor<'_> for Bytes {
   type Value=Piece;
   fn expecting(&self,to:&mut std::fmt::Formatter)->std::fmt::Result{to.write_str("bytes")}
   fn visit_bytes<E>(self,bytes:&[u8])->Result<Piece,E>{Ok(Piece(bytes.to_vec()))}
   fn visit_byte_buf<E>(self,bytes:Vec<u8>)->Result<Piece,E>{Ok(Piece(bytes))}
  }
  from.deserialize_byte_buf(Bytes)
 }
}

/// How many bytes the value at the start of these takes in MessagePack, if it is whole.
fn size(bytes:&[u8])->Option<usize>{
 let number=|at:usize,wide:usize|Some(bytes.get(at..at+wide)?.iter().fold(0usize,|sum,byte|sum<<8|*byte as usize));
 let (mut at,mut left)=(0usize,1usize);
 while left>0 {
  left-=1;
  // The length without what is in it, and how many values are.
  let (long,inside)=match *bytes.get(at)? {
   0x00..=0x7f|0xe0..=0xff|0xc0..=0xc3=>(1,0),
   head @ 0x80..=0x8f=>(1,(head as usize&15)*2),
   head @ 0x90..=0x9f=>(1,head as usize&15),
   head @ 0xa0..=0xbf=>(1+(head as usize&31),0),
   0xc4|0xd9=>(2+number(at+1,1)?,0),
   0xc5|0xda=>(3+number(at+1,2)?,0),
   0xc6|0xdb=>(5+number(at+1,4)?,0),
   0xc7=>(3+number(at+1,1)?,0),
   0xc8=>(4+number(at+1,2)?,0),
   0xc9=>(6+number(at+1,4)?,0),
   0xcc|0xd0=>(2,0),
   0xcd|0xd1=>(3,0),
   0xca|0xce|0xd2=>(5,0),
   0xcb|0xcf|0xd3=>(9,0),
   head @ 0xd4..=0xd8=>(2+(1<<(head-0xd4)),0),
   0xdc=>(3,number(at+1,2)?),
   0xdd=>(5,number(at+1,4)?),
   0xde=>(3,number(at+1,2)?*2),
   0xdf=>(5,number(at+1,4)?*2),
  };
  at=at.checked_add(long).filter(|&at|at<=bytes.len())?;
  left=left.checked_add(inside)?;
 }
 Some(at)
}
/// The values in a list or a map at the start of these bytes.
fn split(bytes:&[u8])->Vec<Piece>{
 let (mut at,count)=match bytes.first() {
  Some(head @ 0x80..=0x8f)=>(1,(*head as usize&15)*2),
  Some(head @ 0x90..=0x9f)=>(1,*head as usize&15),
  Some(0xdc)=>(3,u16::from_be_bytes([bytes[1],bytes[2]]) as usize),
  Some(0xde)=>(3,u16::from_be_bytes([bytes[1],bytes[2]]) as usize*2),
  _=>return Vec::new(),
 };
 (0..count).map_while(|_|{let long=size(&bytes[at..])?;at+=long;Some(Piece(bytes[at-long..at].to_vec()))}).collect()
}
fn written(value:&impl Serialize)->Vec<Piece>{rmp_serde::to_vec(value).map(|bytes|split(&bytes)).unwrap_or_default()}
fn read<T:serde::de::DeserializeOwned>(pieces:&[Piece])->Result<T,String>{
 let mut bytes=vec![0xdc];
 bytes.extend((pieces.len() as u16).to_be_bytes());
 for piece in pieces{bytes.extend(&piece.0);}
 rmp_serde::from_slice(&bytes).map_err(|error|error.to_string())
}
/// The places of these fields among those that are written down.
fn fields(value:&impl Serialize,names:&[&str])->Vec<usize>{
 let named=rmp_serde::to_vec_named(value).map(|bytes|split(&bytes)).unwrap_or_default();
 let keys:Vec<String>=named.iter().step_by(2).filter_map(|key|rmp_serde::from_slice(&key.0).ok()).collect();
 names.iter().filter_map(|name|keys.iter().position(|key|key==name)).collect()
}
/// The fields of a value that are not as they were written down before.
fn differ(before:&mut Vec<u8>,value:&impl Serialize,but:&[usize])->Vec<(u16,Piece)>{
 let now=rmp_serde::to_vec(value).unwrap_or_default();
 if now==*before{return Vec::new();}
 let known=split(before);
 let new=split(&now).into_iter().enumerate().filter(|(i,piece)|!but.contains(i)&&known.get(*i)!=Some(piece)).map(|(i,piece)|(i as u16,piece)).collect();
 *before=now;
 new
}

/// Where a vehicle or person is and which way it faces.
type Spot=([f32;3],f32);
/// What has changed since the news before.
#[derive(Clone,Debug,Default,PartialEq,Serialize,Deserialize)]
pub struct News {
 /// Of the stage and of its things.
 rest:Vec<(u16,Piece)>,
 play:Vec<(u16,Piece)>,
 things:Vec<(u64,Vec<(u16,Piece)>)>,
 gone:Vec<u64>,
 /// Those that only move are many and get by with this.
 places:Vec<(u64,Spot)>,
 /// The areas vehicles may now drive over or no longer, and whether waters came or went.
 ground:Vec<u64>,
 water:bool,
}
/// What belongs to each player alone, only matters where the game runs, or is sent in another way.
const OWN:[&str;11]=["things","by_id","selected","desk","messages","freeplay","sources","passers","crossings","heated","watched"];
/// The place of one that stands upright, while it is written down: that is told in `News::places`.
const ELSEWHERE:[f64;3]=[f64::NAN;3];
/// In how many rounds all those things are looked at that nobody said have changed.
const ROUNDS:usize=20;
/// What the host has told the others so far.
#[derive(Default)]
pub struct Shown {rest:Vec<u8>,play:Vec<u8>,things:HashMap<u64,Vec<u8>>,places:HashMap<u64,Spot>,own:Vec<usize>,round:usize,
 /// What the world was told of since the last news.
 heard:Vec<Change>}
/// Where one is that stands upright, which all persons and most vehicles do.
fn spot(thing:&Thing)->Option<Spot>{
 let r=&thing.rotation;
 let upright=r[8]>0.99999&&[2,5,6,7].iter().all(|&i|r[i].abs()<1e-4);
 ((thing.kind==VEHICLE||thing.kind==PERSON)&&upright).then(||(thing.position.map(|v|v as f32),r[3].atan2(r[0]) as f32))
}
impl Shown {
 /// Takes note of what the world is about to be told.
 pub fn hear(&mut self,changes:&[Change]){self.heard.extend(changes);}
 /// What has changed since this was last asked.
 pub fn news(&mut self,stage:&mut Stage)->News{
  let mut news=News::default();
  let mut touched=BTreeSet::new();
  for change in self.heard.drain(..) {
   match change {
    Change::Water=>news.water=true,
    Change::Ground(id)=>news.ground.push(id),
    Change::Created(id)|Change::Moved(id)|Change::Child(id)|Change::Hidden(id)|Change::Deleted(id)|Change::Sent(id)=>{touched.insert(id);},
   }
  }
  if self.own.is_empty(){self.own=fields(&Stage::default(),&OWN);}
  self.round=(self.round+1)%ROUNDS;
  for (i,thing) in stage.things.iter_mut().enumerate() {
   let known=self.things.get(&thing.id);
   if known.is_some()&&i%ROUNDS!=self.round&&!touched.contains(&thing.id)&&thing.kind!=VEHICLE&&thing.kind!=PERSON{continue;}
   let before=self.things.entry(thing.id).or_default();
   let at=spot(thing);
   let real=(thing.position,thing.rotation,thing.rolled);
   if at.is_some(){(thing.position,thing.rotation,thing.rolled)=(ELSEWHERE,[0.0;9],Default::default());}
   let changed=differ(before,thing,&[]);
   (thing.position,thing.rotation,thing.rolled)=real;
   if !changed.is_empty(){news.things.push((thing.id,changed));}
   if let Some(at)=at{if self.places.insert(thing.id,at)!=Some(at){news.places.push((thing.id,at));}}else{self.places.remove(&thing.id);}
  }
  self.things.retain(|id,_|stage.by_id.contains_key(id)||{news.gone.push(*id);self.places.remove(id);false});
  // Without its things there is not much of the stage.
  let (things,by_id,play)=(std::mem::take(&mut stage.things),std::mem::take(&mut stage.by_id),std::mem::take(&mut stage.freeplay));
  news.rest=differ(&mut self.rest,stage,&self.own);
  news.play=differ(&mut self.play,&play,&[]);
  (stage.things,stage.by_id,stage.freeplay)=(things,by_id,play);
  news
 }
 /// All there is to tell somebody who has heard nothing yet.
 pub fn whole(&self)->News{
  let all=|bytes:&[u8]|split(bytes).into_iter().enumerate().map(|(i,piece)|(i as u16,piece)).collect::<Vec<_>>();
  let rest=all(&self.rest).into_iter().filter(|(i,_)|!self.own.contains(&(*i as usize))).collect();
  News{rest,play:all(&self.play),things:self.things.iter().map(|(id,pieces)|(*id,all(pieces))).collect(),places:self.places.iter().map(|(id,at)|(*id,*at)).collect(),..News::default()}
 }
}

/// How long one that moves takes from one of its places to the next, in seconds: a bit longer than the news do, so that it
/// does not stand still in between. And from how far it is not seen on its way there.
const GLIDE:f32=0.14;
const LEAP:f32=400.0;
/// How one gets from place to place, and how fast it is.
struct Track {from:Spot,to:Spot,past:f32,speed:f32}
/// What somebody who plays along has heard so far.
#[derive(Default)]
pub struct Mirror {rest:Vec<Piece>,play:Vec<Piece>,things:HashMap<u64,Vec<Piece>>,tracks:HashMap<u64,Track>}
fn patch(known:&mut Vec<Piece>,new:Vec<(u16,Piece)>){
 for (i,piece) in new {
  let i=i as usize;
  if i>=known.len(){known.resize(i+1,Piece(vec![0xc0]));}
  known[i]=piece;
 }
}
/// The same as turned about the upright axis.
fn turned(heading:f32)->[f64;9]{let (s,c)=f64::from(heading).sin_cos();[c,-s,0.0,s,c,0.0,0.0,0.0,1.0]}
impl Mirror {
 /// Has the stage know what the news say. The world hears of it as of anything scripts do.
 pub fn apply(&mut self,stage:&mut Stage,news:News)->Result<(),String>{
  let first=self.rest.is_empty();
  if !news.rest.is_empty() {
   if first{self.rest=written(&Stage::default());}
   patch(&mut self.rest,news.rest);
   let mut now:Stage=read(&self.rest)?;
   // A flame would flicker if the seconds went back and forth with every message.
   let ahead=stage.seconds-now.seconds;
   if ahead.abs()<0.5{now.seconds+=ahead*0.9;}
   let mut before=std::mem::replace(stage,now);
   stage.keep_read(&mut before);
   macro_rules! own{($($field:ident)*)=>{$(std::mem::swap(&mut stage.$field,&mut before.$field);)*}}
   own!(things by_id selected desk messages freeplay changes log cinema keys);
  }
  if !news.play.is_empty(){patch(&mut self.play,news.play);stage.freeplay=read(&self.play)?;}
  for (id,new) in news.things {
   let known=self.things.entry(id).or_default();
   patch(known,new);
   let mut thing:Thing=read(known)?;
   if thing.id!=id{return Err(format!("thing {id} calls itself {}",thing.id));}
   let mut placed=!thing.position[0].is_nan();
   if placed{self.tracks.remove(&id);}
   match stage.by_id.get(&id) {
    Some(&at)=>{
     let old=&mut stage.things[at];
     if placed{placed=(thing.position,thing.rotation)!=(old.position,old.rotation);}else{(thing.position,thing.rotation)=(old.position,old.rotation);}
     *old=thing;
     stage.changes.push(if placed{Change::Moved(id)}else{Change::Child(id)});
    },
    None=>{if !placed{(thing.position,thing.rotation)=(ELSEWHERE,turned(0.0));}stage.by_id.insert(id,stage.things.len());stage.things.push(thing);stage.changes.push(Change::Created(id));},
   }
  }
  if first {
   // What the map or the saved game had here and the host has not.
   for id in stage.by_id.keys().copied().filter(|id|!self.things.contains_key(id)).collect::<Vec<_>>(){stage.drive_out(id);stage.changes.push(Change::Deleted(id));}
  }
  for id in news.gone{self.things.remove(&id);self.tracks.remove(&id);stage.drive_out(id);stage.changes.push(Change::Deleted(id));}
  for (id,to) in news.places {
   if !to.0.iter().chain([&to.1]).all(|v|v.is_finite()){continue;}
   let Some(thing)=stage.thing_mut(id) else{continue};
   let from=(thing.position.map(|v|v as f32),thing.rotation[3].atan2(thing.rotation[0]) as f32);
   let far=(to.0[0]-from.0[0]).hypot(to.0[1]-from.0[1]);
   if first||far>LEAP||!far.is_finite() {
    (thing.position,thing.rotation)=(to.0.map(f64::from),turned(to.1));
    self.tracks.remove(&id);
    stage.changes.push(Change::Moved(id));
   }else if self.tracks.insert(id,Track{from,to,past:0.0,speed:far/GLIDE}).is_none(){stage.changes.push(Change::Child(id));}
  }
  stage.changes.extend(news.ground.into_iter().map(Change::Ground));
  if news.water{stage.changes.push(Change::Water);}
  Ok(())
 }
 /// Moves everybody on for a frame.
 pub fn glide(&mut self,stage:&mut Stage,dt:f32){
  stage.seconds+=f64::from(dt);
  self.tracks.retain(|id,track|{
   let Some(thing)=stage.thing_mut(*id) else{return false};
   track.past+=dt;
   let part=(track.past/GLIDE).min(1.0);
   let turn=(track.to.1-track.from.1+std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)-std::f32::consts::PI;
   thing.position=std::array::from_fn(|i|f64::from(track.from.0[i]+(track.to.0[i]-track.from.0[i])*part));
   thing.rotation=turned(track.from.1+turn*part);
   track.past<GLIDE*2.0
  });
 }
 /// How fast one is under way, 0 for one that only turns, if it does either.
 pub fn speed(&self,id:u64)->Option<f32>{self.tracks.get(&id).map(|track|track.speed)}
}

#[cfg(test)]
mod tests {
 use super::*;
 fn stage()->Stage{
  let mut stage=Stage::default();
  stage.add(Thing::new(1,"house","house",HOUSE,[0.0;3]));
  stage.add(Thing::new(2,"walker","walker",PERSON,[10.0,0.0,0.0]));
  stage
 }
 #[test] fn a_value_is_as_long_as_it_is_written(){
  let value=(1u8,-3i64,"ä".repeat(40),vec![1.5f64;20],HashMap::from([(7u64,"x")]),Some(f64::INFINITY),vec![0u32;70_000]);
  let mut bytes=rmp_serde::to_vec(&value).unwrap();
  let whole=bytes.len();
  assert_eq!(split(&bytes).len(),7);
  bytes.extend([1,2,3]);
  assert_eq!((size(&bytes),size(&bytes[..whole-1]),size(&[]),size(&[0xdd,255,255,255,255]),size(&[0xc6,255,255,255,255])),(Some(whole),None,None,None,None));
 }
 #[test] fn who_plays_along_sees_what_the_host_has(){
  let (mut host,mut guest)=(stage(),stage());
  guest.add(Thing::new(9,"old","old",OBJECT,[0.0;3]));
  let (mut shown,mut mirror)=(Shown::default(),Mirror::default());
  shown.news(&mut host);
  mirror.apply(&mut guest,shown.whole()).unwrap();
  assert!(guest.thing(9).is_none()&&guest.changes.contains(&Change::Deleted(9)));
  guest.changes.clear();
  assert_eq!(shown.news(&mut host),News::default());
  // One walks, one catches fire, one comes and one goes.
  host.place(2,[40.0,30.0,0.0],turned(1.0));
  host.thing_mut(1).unwrap().burnt=1;
  host.seconds=20.0;
  let id=host.drive_in("lane","car",[5.0;3]);
  shown.hear(&[Change::Child(1),Change::Water]);
  let news=shown.news(&mut host);
  assert_eq!((news.places.len(),news.things.len(),news.gone.len()),(2,2,0));
  let news:News=rmp_serde::from_slice(&rmp_serde::to_vec(&news).unwrap()).unwrap();
  mirror.apply(&mut guest,news).unwrap();
  assert_eq!((guest.thing(1).unwrap().burnt,guest.seconds,guest.thing(id).unwrap().position),(1,20.0,[5.0;3]));
  assert!([Change::Child(1),Change::Created(id),Change::Water].iter().all(|change|guest.changes.contains(change)));
  // It is seen on its way.
  mirror.glide(&mut guest,GLIDE/2.0);
  assert!((guest.thing(2).unwrap().position[0]-25.0).abs()<0.01&&mirror.speed(2).unwrap()>100.0);
  mirror.glide(&mut guest,GLIDE);
  assert!((guest.thing(2).unwrap().position[1]-30.0).abs()<0.01);
  mirror.glide(&mut guest,GLIDE);
  assert_eq!(mirror.speed(2),None);
  host.drive_out(id);
  mirror.apply(&mut guest,shown.news(&mut host)).unwrap();
  assert!(guest.thing(id).is_none()&&guest.things.len()==2);
 }
}
