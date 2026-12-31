//! Writes an `.e4m` map anew with objects moved, taken away and added. Everything else is copied byte for byte, so what the
//! reader does not understand is kept.
use std::{collections::{HashMap,HashSet},io::{self,ErrorKind}};
use crate::e4m::{bad_map,narrow_at,text_at,u32_at,f32_at,PERSON_PART,RECORD,VEHICLE_PART};

const NOBODY:u32=u32::MAX;
const OBJECT_PART:u32=0x101;
/// How a person begins who is well, as nearly all persons of the maps do; it ends ahead of the path.
const WELL:[u8;124]=[
 12,1,0,0,0,0,0,0,0,0,0,0,0,0,122,68,0,0,122,68,0,0,0,0,3,0,0,0,0,0,0,0,0,1,0,0,0,0,2,0,0,0,0,8,0,0,0,0,0,0,0,0,0,
 0,0,1,0,0,0,0,0,0,0,2,0,0,0,0,0,0,0,3,0,0,0,0,0,0,0,4,0,0,0,0,0,0,0,5,0,0,0,0,0,0,0,6,0,0,0,0,0,0,0,7,0,0,0,0,0,
 0,0,0,0,0,64,0,0,0,64,0,0,32,65,0,
];
/// The kinds that stand in the list of objects: object, house, vehicle, person and house that can be entered.
const LISTED:[u32;5]=[2,4,8,16,8192];

#[derive(Debug,Clone,PartialEq)]
pub struct Moved {pub id:u32,pub position:[f32;3],
 /// Row-major 3x3: world = rotation * local.
 pub rotation:[f32;9]}
#[derive(Debug,Clone,PartialEq)]
pub struct Added {pub kind:u32,pub name:String,pub prototype:String,pub position:[f32;3],pub rotation:[f32;9],
 /// Lowest and highest corner of what it covers in the world.
 pub bounds:[f32;6],
 /// `TerrainClass`, `Flags` and `Role` of its prototype, the animation it starts in, and the `ID` of each place where it burns.
 pub terrain:u32,pub flags:u32,pub role:u32,pub animation:String,pub fires:Vec<u32>,
 /// Those of these places that burn from the start.
 pub burning:Vec<u32>}
#[derive(Debug,Clone,Default,PartialEq)]
pub struct Edit {pub moved:Vec<Moved>,pub gone:HashSet<u32>,pub added:Vec<Added>,
 /// Other names for objects that are there.
 pub named:HashMap<u32,String>,
 /// The places of objects that burn from the start; all others of these objects do not.
 pub burning:HashMap<u32,Vec<u32>>}

/// Where the parts of a record are that change. All counted from the start of the file.
struct Record {start:usize,id:u32,bounds:usize,position:usize,
 /// The three lists of ids that name other objects, and the house it stands in.
 lists:[usize;3],house:usize,
 /// The count of the places where it can burn, each with its id and two bytes.
 fires:usize,
 /// Where the record ends, as far as its kind says that itself.
 end:Option<usize>}

pub(crate) fn wide(text:&str,out:&mut Vec<u8>){
 let units:Vec<u16>=text.encode_utf16().collect();
 out.extend((units.len() as u32).to_le_bytes());
 for unit in units.into_iter().chain([0]){out.extend(unit.to_le_bytes());}
}
pub(crate) fn narrow(text:&str,out:&mut Vec<u8>){out.extend((text.len() as u32).to_le_bytes());out.extend(text.bytes());out.push(0);}
pub(crate) fn floats(values:&[f32],out:&mut Vec<u8>){for value in values{out.extend(value.to_le_bytes());}}
pub(crate) fn numbers(values:&[u32],out:&mut Vec<u8>){for value in values{out.extend(value.to_le_bytes());}}
fn overwrite(out:&mut [u8],at:usize,values:&[f32]){for (i,value) in values.iter().enumerate(){out[at+i*4..at+i*4+4].copy_from_slice(&value.to_le_bytes());}}

/// The smallest map there is: flat, without a floor texture and without objects.
pub fn empty()->Vec<u8>{
 let mut out=b"EM3M".to_vec();
 numbers(&[0x103,0x123,1,2,2],&mut out);
 for _ in 0..4{out.extend(32512u16.to_le_bytes());}
 narrow("",&mut out);
 numbers(&[0,0],&mut out);
 out
}
/// A flat map of the usual size to begin a new one with. Its lists are empty, it is noon and the camera stands over the middle.
pub fn blank()->Vec<u8>{
 let mut out=b"EM3M".to_vec();
 numbers(&[0x103,0x124],&mut out);
 out.push(0);
 numbers(&[1,513,513],&mut out);
 out.extend(32512u16.to_le_bytes().repeat(513*513));
 narrow("base:/maps/default/default.eft",&mut out);
 for _ in 0..2 {
  numbers(&[0x102,0],&mut out);
  out.extend([1,255,255,255]);
  floats(&[1e30,1e30,1e30,-1e30,-1e30,-1e30],&mut out);
 }
 // No objects and nothing in the lists behind them, then noon and no gates.
 numbers(&[0;11],&mut out);
 numbers(&[12,0,0,0],&mut out);
 floats(&[0.0;5],&mut out);
 out.extend([255;3]);
 narrow("Textures/Timegradients/timegradient.tga",&mut out);
 numbers(&[0;3],&mut out);
 floats(&[-1500.0,0.0,1800.0,0.0,50.0,0.0],&mut out);
 numbers(&[0,0],&mut out);
 narrow("Default",&mut out);
 // From here on much is not known by its meaning, and stands as in the maps nobody has touched.
 numbers(&[0,0],&mut out);
 floats(&[219.0,70.0],&mut out);
 numbers(&[0,0,3,0,0,0,0,0],&mut out);
 out.push(0);
 // The table that scores, the award and what follows on it.
 numbers(&[0;24],&mut out);
 out.push(0);
 floats(&[0.2,-0.15,2.6,0.6],&mut out);
 numbers(&[1,256,256],&mut out);
 out.extend([254u8;256*256]);
 numbers(&[0],&mut out);
 floats(&[1.0,0.0,0.0,1.0,1.0,0.0,0.0,0.0,1200.0],&mut out);
 numbers(&[26,26,0,256,0,89,153],&mut out);
 out
}
/// The offsets of the next free id, the number of objects and the table of prototypes, that table, and where the objects start.
pub(crate) fn head(bytes:&[u8])->Option<([usize;3],Vec<String>,usize)>{
 let version=u32_at(bytes,8)?;
 let next=12+usize::from(version>=0x124);
 let (width,height)=(u32_at(bytes,next+4)? as usize,u32_at(bytes,next+8)? as usize);
 let floor=next+12+width.checked_mul(height)?.checked_mul(2)?;
 let mut at=floor+5+u32_at(bytes,floor)? as usize;
 while u32_at(bytes,at)?==0x102{at+=8+u32_at(bytes,at+4)? as usize*12+28;}
 let (count,table)=(at,at+4);
 at+=8;
 let mut names=Vec::new();
 for _ in 0..u32_at(bytes,table)?{let (name,end)=text_at(bytes,at)?;names.push(name);at=end+2;}
 Some(([next,count,table],names,at))
}
/// The first id nothing on the map has. All records have ids, which are found by their heads.
pub(crate) fn free_id(bytes:&[u8],next:usize)->u32{
 let highest=bytes.windows(12).filter(|w|w[..4]==RECORD.to_le_bytes()&&u32_at(w,4).is_some_and(|kind|kind.is_power_of_two())).filter_map(|w|u32_at(w,8)).filter(|&id|id<1<<30).max().unwrap_or(0);
 u32_at(bytes,next).unwrap_or(0).max(highest+1)
}
/// Reads the record whose number of its kind, which stands ahead of it once more, is at `start`.
fn record(bytes:&[u8],start:usize)->Option<Record>{
 let id=u32_at(bytes,start+12)?;
 let (_,name)=text_at(bytes,start+16)?;
 let bounds=name+2;
 let (_,layer)=text_at(bytes,bounds+32)?;
 let (_,prototype)=text_at(bytes,layer+2)?;
 let position=prototype+6;
 let list=|at:usize|u32_at(bytes,at).filter(|&count|count<65536).map(|count|at+4+count as usize*4);
 let links=position+56;
 let (_,mut at)=narrow_at(bytes,list(links)?+4)?;
 for _ in 0..u32_at(bytes,at).filter(|&count|count<256)?{at=narrow_at(bytes,at+4)?.1-4;}
 let house=at+4;
 let inside=house+4;
 let tied=list(inside)?+4;
 let flags=list(tied)?;
 let fires=u32_at(bytes,flags+10)? as usize;
 let part=text_at(bytes,flags+16+fires*6)?.1+2;
 let end=match u32_at(bytes,part)? {
  OBJECT_PART=>Some(part+4),
  VEHICLE_PART=>{
   let path=text_at(bytes,part+14)?.1;
   let other=text_at(bytes,path+2)?.1;
   Some(text_at(bytes,other+2)?.1+10)
  },
  PERSON_PART=>None,
  _=>return None,
 };
 Some(Record{start,id,bounds,position,lists:[links,inside,tied],house,fires:flags+10,end})
}
/// All objects of a map. They are found by their heads, since the end of a person is not understood for every role.
fn records(bytes:&[u8],from:usize,count:usize)->Option<Vec<Record>>{
 let mut out=Vec::with_capacity(count);
 let mut at=from;
 while out.len()<count {
  let kind=u32_at(bytes,at)?;
  if LISTED.contains(&kind)&&u32_at(bytes,at+4)?==RECORD&&u32_at(bytes,at+8)?==kind {
   if let Some(record)=record(bytes,at) {
    at=record.end.unwrap_or(record.house);
    out.push(record);
    continue;
   }
  }
  at+=1;
 }
 (out.first().is_none_or(|first|first.start==from)).then_some(out)
}
/// The box of a turned box, which only grows.
pub fn turned(bounds:[f32;6],before:([f32;3],[f32;9]),after:([f32;3],[f32;9]))->[f32;6]{
 if bounds.iter().any(|v|v.abs()>1e6){return bounds;}
 let mut out=[f32::MAX,f32::MAX,f32::MAX,f32::MIN,f32::MIN,f32::MIN];
 for corner in 0..8 {
  let from:[f32;3]=std::array::from_fn(|i|bounds[if corner>>i&1==1{i+3}else{i}]-before.0[i]);
  let own:[f32;3]=std::array::from_fn(|i|(0..3).map(|k|before.1[k*3+i]*from[k]).sum());
  for i in 0..3 {
   let v=(0..3).map(|k|after.1[i*3+k]*own[k]).sum::<f32>()+after.0[i];
   (out[i],out[i+3])=(out[i].min(v),out[i+3].max(v));
  }
 }
 out
}
/// The bytes of a new object in the state most objects of the maps have: whole, tied to nothing, and a person well and silent.
fn fresh(new:&Added,id:u32)->Vec<u8>{
 let mut out=Vec::new();
 numbers(&[new.kind,RECORD,new.kind,id],&mut out);
 wide(&new.name,&mut out);
 floats(&new.bounds,&mut out);
 let group=match new.kind{16=>1,4=>2,8=>3,8192=>5,_=>0};
 numbers(&[0x118,group],&mut out);
 wide(if new.kind==8192{""}else{new.prototype.rsplit('/').nth(1).unwrap_or("")},&mut out);
 wide(&new.prototype,&mut out);
 numbers(&[if new.kind==16{8|new.role}else{new.terrain}],&mut out);
 floats(&new.position,&mut out);
 floats(&new.rotation,&mut out);
 // Stands free, at this height.
 numbers(&[0],&mut out);
 floats(&[new.position[2]],&mut out);
 numbers(&[0,0],&mut out);
 narrow(&new.animation,&mut out);
 numbers(&[0,NOBODY,0,1,0],&mut out);
 out.push(0);
 numbers(&[new.flags,NOBODY],&mut out);
 out.push(1);
 numbers(&[new.fires.len() as u32],&mut out);
 for &fire in &new.fires{numbers(&[fire],&mut out);out.extend([u8::from(new.burning.contains(&fire));2]);}
 out.extend([0,0]);
 wide("",&mut out);
 match new.kind {
  8=>{
   numbers(&[VEHICLE_PART],&mut out);
   floats(&[5000.0,5000.0],&mut out);
   out.extend([0,1]);
   for _ in 0..3{wide("",&mut out);}
   out.extend([0;4]);
   floats(&[1.5],&mut out);
  },
  16=>{
   out.extend(WELL);
   // The path one walks and the path one flees on.
   for _ in 0..2{wide("",&mut out);}
   out.extend([1,1,0,0]);
   numbers(&[new.role],&mut out);
   out.push(0);
   match new.role {
    // What a gangster has of his own, as mission d01 gives it to its rebels.
    3=>{
     floats(&[40.0,25.0,20.0,50.0],&mut out);
     numbers(&[2000],&mut out);
     floats(&[180.0],&mut out);
     numbers(&[8],&mut out);
     floats(&[20.0],&mut out);
     out.extend([0;15]);
    },
    4=>out.extend([0;15]),
    // He answers what everybody on the map answers.
    _=>{out.extend([0,0,0,0,1]);out.extend([0;14]);},
   }
  },
  _=>numbers(&[OBJECT_PART],&mut out),
 }
 out
}
/// The map with these changes. The new objects get ids of their own, which come back in the order they were given.
pub fn rewrite(bytes:&[u8],edit:&Edit)->io::Result<(Vec<u8>,Vec<u32>)>{
 let unread=||bad_map("the objects of this map could not be read");
 let ([next,count,table],names,first)=head(bytes).ok_or_else(unread)?;
 let all=records(bytes,first,u32_at(bytes,count).ok_or_else(unread)? as usize).ok_or_else(unread)?;
 let known:HashSet<u32>=all.iter().map(|record|record.id).collect();
 if let Some(id)=edit.moved.iter().map(|moved|&moved.id).chain(&edit.gone).chain(edit.named.keys()).chain(edit.burning.keys()).find(|id|!known.contains(id)){return Err(bad_map(&format!("the map has no object {id}")));}
 let mut free=free_id(bytes,next);

 let mut out=bytes[..count].to_vec();
 let used:Vec<&String>=edit.added.iter().map(|new|&new.prototype).collect();
 let mut fresh_names:Vec<&String>=Vec::new();
 for name in used{if !names.contains(name)&&!fresh_names.contains(&name){fresh_names.push(name);}}
 numbers(&[(all.len()-edit.gone.len()+edit.added.len()) as u32,(names.len()+fresh_names.len()) as u32],&mut out);
 out.extend(&bytes[table+4..first]);
 for name in fresh_names{wide(name,&mut out);}
 let ids:Vec<u32>=edit.added.iter().map(|new|{
  out.extend(fresh(new,free));
  free+=1;
  free-1
 }).collect();
 for (i,record) in all.iter().enumerate() {
  // With the last one goes whatever else the map has.
  let end=all.get(i+1).map(|after|after.start);
  if edit.gone.contains(&record.id) {
   // shortcut: where a person ends is only known from the one behind; read the last part by its role once this comes up.
   if end.is_none(){out.extend(&bytes[record.end.ok_or_else(||io::Error::new(ErrorKind::Unsupported,"the last person of the map cannot be taken away"))?..]);}
   continue;
  }
  let end=end.unwrap_or(bytes.len());
  let (mut begin,mut from)=(out.len(),record.start);
  // Nobody may be tied to what is gone.
  for list in record.lists {
   let listed=u32_at(bytes,list).ok_or_else(unread)? as usize;
   let kept:Vec<u32>=(0..listed).filter_map(|i|u32_at(bytes,list+4+i*4)).filter(|id|!edit.gone.contains(id)).collect();
   if list==record.lists[1] {
    out.extend(&bytes[from..record.house]);
    from=record.house+4;
    numbers(&[u32_at(bytes,record.house).filter(|house|!edit.gone.contains(house)).unwrap_or(NOBODY)],&mut out);
   }
   out.extend(&bytes[from..list]);
   numbers(&[kept.len() as u32],&mut out);
   numbers(&kept,&mut out);
   from=list+4+listed*4;
  }
  out.extend(&bytes[from..end]);
  if let Some(burning)=edit.burning.get(&record.id) {
   for place in (0..u32_at(bytes,record.fires).unwrap_or(0) as usize).map(|i|record.fires+4+i*6) {
    let there=out.len()-(end-place)+4;
    out[there..there+2].fill(u8::from(u32_at(bytes,place).is_some_and(|id|burning.contains(&id))));
   }
  }
  if let Some(name)=edit.named.get(&record.id) {
   // Behind the kind twice, 0x103 and the id, up to the box.
   let mut new=Vec::new();
   wide(name,&mut new);
   let grown=new.len()+record.start+16;
   out.splice(begin+16..begin+record.bounds-record.start,new);
   // What follows is counted from where the record would have begun with the old name.
   begin=begin+grown-record.bounds;
  }
  let Some(moved)=edit.moved.iter().find(|moved|moved.id==record.id) else{continue};
  let read=|at:usize|f32_at(bytes,at).unwrap_or(0.0);
  let (was,turn):([f32;3],[f32;9])=(std::array::from_fn(|i|read(record.position+i*4)),std::array::from_fn(|i|read(record.position+12+i*4)));
  let bounds=turned(std::array::from_fn(|i|read(record.bounds+i*4)),(was,turn),(moved.position,moved.rotation));
  let at=|there:usize|begin+there-record.start;
  overwrite(&mut out,at(record.bounds),&bounds);
  overwrite(&mut out,at(record.position),&moved.position);
  overwrite(&mut out,at(record.position+12),&moved.rotation);
  // One that stands free has its height there once more.
  if (read(record.position+52)-was[2]).abs()<0.1{overwrite(&mut out,at(record.position+52),&moved.position[2..]);}
 }
 if all.is_empty(){out.extend(&bytes[first..]);}
 out[next..next+4].copy_from_slice(&free.to_le_bytes());
 Ok((out,ids))
}

#[cfg(test)]
mod tests {
 use super::*;
 use crate::e4m;
 const TURN:[f32;9]=[0.0,-1.0,0.0,1.0,0.0,0.0,0.0,0.0,1.0];
 fn new(kind:u32,role:u32)->Added{
  Added{kind,name:format!("new{kind}"),prototype:format!("mod:Prototypes/Folder/Group/{kind}.e4p"),position:[1.0,2.0,3.0],rotation:TURN,bounds:[0.0,0.0,3.0,10.0,20.0,8.0],terrain:1,flags:6,role,animation:"idle".into(),fires:vec![3,4],burning:if kind==4{vec![4]}else{Vec::new()}}
 }
 #[test] fn objects_are_added_moved_and_taken_away_and_the_rest_stays(){
  // What the reader does not know, behind the objects.
  let map=[empty(),vec![7;50]].concat();
  assert_eq!(rewrite(&map,&Edit::default()).unwrap().0,map);
  let (full,ids)=rewrite(&map,&Edit{added:[(2,0),(4,0),(16,3),(8,0),(16,1),(8192,0),(2,0)].map(|(kind,role)|new(kind,role)).to_vec(),..Edit::default()}).unwrap();
  assert_eq!((ids,&full[full.len()-50..]),((1..8).collect::<Vec<u32>>(),&[7;50][..]));
  let read=e4m::parse(&full).unwrap();
  assert!(read.warnings.is_empty()&&read.objects.iter().map(|object|object.kind).eq([2,4,16,8,16,8192,2]));
  assert!(read.objects.iter().all(|object|object.condition.burning==if object.kind==4{vec![4]}else{vec![]}));
  assert!(read.objects.iter().all(|object|object.condition.flags==6&&object.condition.burnt==1&&object.animation=="idle"&&object.house.is_none()));
  assert_eq!(rewrite(&full,&Edit::default()).unwrap().0,full);

  let edit=Edit{moved:vec![Moved{id:4,position:[101.0,2.0,3.0],rotation:TURN}],gone:[3,7].into(),named:[(4,"a longer name".into()),(5,String::new())].into(),burning:[(2,vec![]),(4,vec![3])].into(),..Edit::default()};
  let (changed,_)=rewrite(&full,&edit).unwrap();
  let read=e4m::parse(&changed).unwrap();
  assert!(read.warnings.is_empty()&&read.objects.iter().map(|object|object.id).eq([1,2,4,5,6]));
  assert_eq!(read.objects.iter().map(|object|object.condition.burning.clone()).collect::<Vec<_>>(),[vec![],vec![],vec![3],vec![],vec![]]);
  assert_eq!([&read.objects[2].name,&read.objects[3].name,&read.objects[4].name],["a longer name","","new8192"]);
  assert_eq!((read.objects[2].position,read.objects[2].bounds,&changed[changed.len()-50..]),([101.0,2.0,3.0],[100.0,0.0,3.0,110.0,20.0,8.0],&[7;50][..]));
  assert!(rewrite(&full,&Edit{gone:[99].into(),..Edit::default()}).is_err());
 }
 #[test] fn a_new_map_is_empty_and_takes_objects(){
  let map=e4m::parse(&blank()).unwrap();
  assert_eq!((map.warnings.len(),map.width,map.height,map.objects.len(),map.hour,map.gates.len(),map.cameras.len(),map.scoring),(0,513,513,0,Some([12,0,0]),0,0,None));
  assert_eq!((map.view.map(|view|(view.eye,view.pitch)),map.light.as_str(),map.talk.default.as_str()),(Some(([-1500.0,0.0,1800.0],50.0)),"Textures/Timegradients/timegradient.tga","Default"));
  let (full,_)=rewrite(&blank(),&Edit{added:vec![new(2,0),new(4,0)],..Edit::default()}).unwrap();
  assert_eq!(e4m::parse(&full).unwrap().objects.len(),2);
 }
}
