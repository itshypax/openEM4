//! Narrow, read-only extractor for observed Emergency 4 E4P child attachment records.
//! Does not claim complete E4P format coverage.
use serde::Serialize;
use crate::v3o_mesh::Shine;
use std::{fs,io::{self,ErrorKind},path::Path};
#[derive(Debug,Default,Clone,Serialize)]
pub struct Attachment {
 pub prototype:String,pub position:[f32;3],pub rotation:[f32;9],pub category:String,pub door_axis:Option<[f32;3]>,pub open_angle:Option<f32>,
 /// The name scripts switch the part by; empty for most.
 pub name:String,
 /// Whether a wheel turns with the steering.
 pub steering:bool,
 /// Whether the game makes it an object of its own, which scripts find by its name: the roof of a house, a bed.
 pub own:bool,
 /// Whether a door plays the animations `open` and `close` of its model; any other turns on its axis.
 pub played:bool,
 /// What a door is for, the way scripts count it (`ActionType`): 2 for persons, 3 for special use. 0 for most.
 pub purpose:u32,
 /// The samples a door plays when it opens and when it shuts, as the prototype names them (`OpenSound`, `CloseSound`); empty for nearly all.
 pub sounds:[String;2]
}
#[derive(Debug,Serialize)]
pub struct Assembly {
 pub shine:Shine,
 pub body_model:Option<String>,pub attachments:Vec<Attachment>,pub warnings:Vec<String>
}
fn invalid(s:&str)->io::Error {io::Error::new(ErrorKind::InvalidData,s)}
fn u32le(bytes:&[u8],offset:usize)->Option<u32>{
 Some(u32::from_le_bytes(bytes.get(offset..offset+4)?.try_into().ok()?))
}
fn word(bytes:&[u8],at:usize)->Option<(String,usize)> {
 let count=u32le(bytes,at)? as usize;
 if count==0||count>512{return None;}
 let end=at.checked_add(4+count*2)?;
 let data=bytes.get(at+4..end)?;
 let chars:Vec<u16>=data.chunks_exact(2).map(|b|u16::from_le_bytes([b[0],b[1]])).collect();
 let text=String::from_utf16(&chars).ok()?;
 if text.chars().any(|c|c.is_control()) {return None;}
 Some((text,end))
}
fn value_string(bytes:&[u8],end:usize)->Option<String>{
 if u32le(bytes,end)?!=4{return None;}
 word(bytes,end+4).map(|(s,_)|s)
}
fn value_float(bytes:&[u8],end:usize)->Option<f32>{
 if u32le(bytes,end)?!=2{return None;}
 let f=f32::from_bits(u32le(bytes,end+4)?);
 if f.is_finite(){Some(f)}else{None}
}
fn value_int(bytes:&[u8],end:usize)->Option<u32>{
 if u32le(bytes,end)?!=1{return None;}
 u32le(bytes,end+4)
}
fn scan(bytes:&[u8])->Vec<(usize,String,usize)>{
 let mut result=Vec::new();let mut at=0;
 while at+8<=bytes.len(){
  if let Some((name,end))=word(bytes,at){
   // only recognize known keys, so other bytes are not interpreted as values
   if matches!(name.as_str(),"ModelName"|"Filename"|"PosX"|"PosY"|"PosZ"|"Rotation"|"Child"|"Name"|"VehicleWheel"|"Steering"|"Doors"|"Wheels"|"Door"|"AxisX"|"AxisY"|"AxisZ"|"OpenAngle"|"Type"|"ActionType"|"OpenSound"|"CloseSound"|"Instantiate"|"Children"|"Ceiling"|"Walls"){
    result.push((at,name,end));at=end;continue;
   }
  }
  at+=1;
 }
 result
}
pub fn parse(bytes:&[u8])->io::Result<Assembly>{
 if bytes.len()>16*1024*1024{return Err(invalid("E4P exceeds 16 MiB"));}
 let tokens=scan(bytes);
 let body_model=tokens.iter().filter(|(_,k,_)|k=="ModelName")
  .filter_map(|(_,_,end)|value_string(bytes,*end))
  .find(|p|p.to_ascii_lowercase().ends_with(".v3o"));
 let mut attachments=Vec::new();
 for (i,(_,key,end)) in tokens.iter().enumerate(){
  if key!="Filename"{continue;}
  let Some(filename)=value_string(bytes,*end) else{continue};
  if !filename.to_ascii_lowercase().ends_with(".e4p"){continue;}
  // Attachment position lives in the fields immediately following Filename.
  let mut pos=[None;3];let mut rotation=None;let mut own=false;
  let stop=(i+8).min(tokens.len());
  for (_,k,e) in tokens.iter().take(stop).skip(i+1){
   if matches!(k.as_str(),"Filename"|"Child"|"ModelName"){break;}
   match k.as_str(){
    // The first place counts: that of the jump cushion of a house comes right behind its last door.
    "PosX"=>pos[0]=pos[0].or(value_float(bytes,*e)),
    "PosY"=>pos[1]=pos[1].or(value_float(bytes,*e)),
    "PosZ"=>pos[2]=pos[2].or(value_float(bytes,*e)),
    "Instantiate"=>own=value_int(bytes,*e)==Some(1),
    "Rotation"=>{
     if let Some(s)=value_string(bytes,*e){
      let a:Vec<f32>=s.split_whitespace().filter_map(|p|p.parse::<f32>().ok()).collect();
      if a.len()==9&&a.iter().all(|f|f.is_finite()) {rotation=Some(a.try_into().unwrap());}
     }
    },_=>{}
   }
  }
  if pos.iter().any(|p|p.is_none()) {continue;}
  // The record a file is named in says what it is; the name of a wheel's file need not.
  let wheel=tokens[..i].iter().rposition(|(_,k,_)|matches!(k.as_str(),"VehicleWheel"|"Child"|"Filename"|"Door"|"ModelName"))
   .filter(|&j|tokens[j].1=="VehicleWheel");
  let steering=wheel.is_some_and(|j|tokens[j+1..i].iter().any(|(_,k,e)|k=="Steering"&&value_int(bytes,*e)==Some(1)));
  // What covers a house that can be entered stands in a group of its own.
  let ceiling=tokens[..i].iter().rev().find(|(_,k,_)|matches!(k.as_str(),"Children"|"Ceiling"|"Walls"|"Doors")).is_some_and(|(_,k,_)|k=="Ceiling");
  let category=if wheel.is_some()||filename.to_ascii_lowercase().contains("wheel"){"wheel"}else if ceiling{"ceiling"}
   else if filename.to_ascii_lowercase().contains("door"){"door"}else{"child"};
  let mut door_axis=None;let mut open_angle=None;let mut played=None;let mut purpose=0;let mut sounds=<[String;2]>::default();
  if category=="door" {
   if let Some(j)=(0..i).rev().find(|&j|tokens[j].1=="Door") {
    let intervening=tokens[j+1..i].iter().any(|(_,key,_)|
      matches!(key.as_str(),"Filename"|"VehicleWheel"|"Wheels"|"Child"|"ModelName"));
    if !intervening && tokens[i].0.saturating_sub(tokens[j].0)<2048 {
     let mut axis=[None;3];
     for (_,key,end) in &tokens[j+1..i] {
      match key.as_str(){
       "AxisX"=>axis[0]=value_float(bytes,*end),
       "AxisY"=>axis[1]=value_float(bytes,*end),
       "AxisZ"=>axis[2]=value_float(bytes,*end),
       // The part the door is has a `Type` as well, after that of the door.
       "Type"=>played=played.or(value_int(bytes,*end)),
       "ActionType"=>purpose=value_int(bytes,*end).unwrap_or(0),
       "OpenSound"=>sounds[0]=value_string(bytes,*end).unwrap_or_default(),
       "CloseSound"=>sounds[1]=value_string(bytes,*end).unwrap_or_default(),
       "OpenAngle"=>open_angle=value_float(bytes,*end).filter(|v|v.abs()<=360.0),
       _=>{}
      }
     }
     if let [Some(x),Some(y),Some(z)]=axis {
      let len=(x*x+y*y+z*z).sqrt();
      if len>1e-5&&len.is_finite(){door_axis=Some([x/len,y/len,z/len]);}
     }
    }
   }
  }
  // A child's name stands right before its file.
  let name=i.checked_sub(1).filter(|&j|tokens[j].1=="Name").and_then(|j|value_string(bytes,tokens[j].2)).unwrap_or_default();
  attachments.push(Attachment{name,prototype:filename,
   position:[pos[0].unwrap(),pos[1].unwrap(),pos[2].unwrap()],
   rotation:rotation.unwrap_or([1.,0.,0.,0.,1.,0.,0.,0.,1.]),
   category:category.to_string(),door_axis,open_angle,steering,own,played:played==Some(1),purpose,sounds});
 }
 let mut warnings=Vec::new();
 if body_model.is_none(){warnings.push("Could not locate ModelName V3O reference".into());}
 if attachments.is_empty(){warnings.push("No positioned child attachments decoded".into());}
 let has=|field:&str|number(bytes,field)==Some(1);
 let shine=if has("AlphaReflection"){Shine::Alpha}else if has("Reflection"){Shine::Full}else{Shine::None};
 Ok(Assembly{shine,body_model,attachments,warnings})
}
/// What a prototype is to the game, as the number its `TaskType` field holds. For a vehicle it is
/// the type scripts compare with names such as `VT_AMBULANCE_RTW`.
pub fn task_type(bytes:&[u8])->Option<u32>{number(bytes,"TaskType")}
/// The number of the siren of a vehicle (`Sound`), -1 for none, and of a person whether it is a man, a woman, a child or an
/// animal (`Gender`, from 0) and the number of its voice (`Voice`), -1 for none.
pub fn sounds(bytes:&[u8])->[i32;3]{["Sound","Gender","Voice"].map(|name|number(bytes,name).map_or(-1,|number|number as i32))}
/// What a person is to the game: 1 a civilian, 2 one of the services, 3 a gangster, 5 an animal.
pub fn terrain(bytes:&[u8])->Option<u32>{number(bytes,"TerrainClass")}
pub fn role(bytes:&[u8])->Option<u32>{number(bytes,"Role")}
/// Whether an animal is one of the birds in the air: their `AnimalRole` is 7, 8 or 9, and they alone have an animation `flying`.
pub fn flies(bytes:&[u8])->bool{number(bytes,"AnimalRole").is_some_and(|role|(7..=9).contains(&role))}
/// How many persons a vehicle seats (`NumPassengers`) and how many it carries besides them (`NumTransports`).
pub fn seats(bytes:&[u8])->(u32,u32){(number(bytes,"NumPassengers").unwrap_or(0),number(bytes,"NumTransports").unwrap_or(0))}
/// A name as it stands in the file in front of its value.
fn key(name:&str)->Vec<u8>{(name.len() as u32).to_le_bytes().into_iter().chain(name.encode_utf16().flat_map(u16::to_le_bytes)).collect()}
/// What a prototype weighs, in kilograms, how it slides, bounces and rolls, what shape it has for that (1 a box, 2 a
/// ball, 3 and 4 a cylinder), and whether its objects can be knocked about from the start.
#[derive(Debug,Clone,Copy,Default,PartialEq)]
pub struct RigidBody {pub class:u32,pub mass:f32,pub friction:f32,pub bounce:f32,pub roll:f32,pub movable:bool}
pub fn body(bytes:&[u8])->Option<RigidBody>{
 let find=|from:usize,name:&str|{let key=key(name);bytes[from..].windows(key.len()).position(|window|window==key).map(|hit|from+hit+key.len())};
 let start=find(0,"RigidBody")?;
 let float=|name:&str|find(start,name).and_then(|end|value_float(bytes,end)).unwrap_or(0.0);
 let whole=|name:&str|find(start,name).and_then(|end|value_int(bytes,end)).unwrap_or(0);
 Some(RigidBody{class:whole("class"),mass:float("mass"),friction:float("friction"),bounce:float("bounce"),roll:float("rollfrict"),movable:whole("Enabled")==1})
}
/// Where the doors of a house that can be entered sit on it, those that lead outside (`Entrance` 1).
pub fn entrances(bytes:&[u8])->Vec<[f32;3]>{
 let find=|from:usize,name:&str|{let key=key(name);bytes.get(from..)?.windows(key.len()).position(|window|window==key).map(|hit|from+hit+key.len())};
 let (mut found,mut at)=(Vec::new(),0);
 while let Some(door)=find(at,"Entrance") {
  // The place of a door follows its record, with the file of its model.
  if value_int(bytes,door)==Some(1){found.extend((||Some([value_float(bytes,find(door,"PosX")?)?,value_float(bytes,find(door,"PosY")?)?,value_float(bytes,find(door,"PosZ")?)?]))());}
  at=door;
 }
 found
}
/// Where a jump cushion goes in front of a house that can be entered, if it has a place for one.
pub fn jump_target(bytes:&[u8])->Option<[f32;3]>{
 let find=|from:usize,name:&str|{let key=key(name);bytes.get(from..)?.windows(key.len()).position(|window|window==key).map(|hit|from+hit+key.len())};
 let at=find(0,"JumppadTarget")?;
 if value_int(bytes,find(at,"IsUsed")?)!=Some(1){return None;}
 Some([value_float(bytes,find(at,"PosX")?)?,value_float(bytes,find(at,"PosY")?)?,value_float(bytes,find(at,"PosZ")?)?])
}
/// What a person withstands of each kind of harm, in the order the game numbers the reasons for an injury:
/// the second is fire, and a firefighter has 3000 of it where a civilian has none.
pub fn resistances(bytes:&[u8])->Vec<f32>{
 let find=|from:usize,name:&str|{let key=key(name);bytes.get(from..)?.windows(key.len()).position(|window|window==key).map(|hit|from+hit+key.len())};
 let (mut found,mut at)=(Vec::new(),find(0,"Resistance"));
 while let Some(index)=at.and_then(|at|find(at,"index")).filter(|&index|value_int(bytes,index)==Some(found.len() as u32)) {
  at=find(index,"value");
  found.push(at.and_then(|value|value_float(bytes,value)).unwrap_or(0.0));
 }
 found
}
/// What the objects of a prototype are and have, as the bits of its `Flags` field.
pub fn flags(bytes:&[u8])->u32{number(bytes,"Flags").unwrap_or(0)}
/// The name a prototype gives itself, which scripts ask for and which is not the name of its file.
pub fn name(bytes:&[u8])->Option<String>{
 let key=key("Name");
 // Children and fires have names too and stand earlier in the file.
 let at=bytes.windows(key.len()).rposition(|window|window==key)?;
 value_string(bytes,at+key.len())
}
/// The material a prototype has for itself, as persons and vehicles do, besides those of the places where it burns.
pub fn material(bytes:&[u8])->Option<String>{
 let key=key("Material");
 // Fires name theirs too and stand earlier in the file.
 let at=bytes.windows(key.len()).rposition(|window|window==key)?;
 value_string(bytes,at+key.len())
}
/// The model an object of a prototype shows once it is half burnt down, or with `full` once it is burnt out. Few have one.
pub fn burnt_model(bytes:&[u8],full:bool)->Option<String>{
 let key=key(if full{"FullBurnedModelName"}else{"HalfBurnedModelName"});
 let at=bytes.windows(key.len()).position(|window|window==key)?;
 value_string(bytes,at+key.len()).filter(|model|!model.is_empty())
}
/// The emitter that objects of a prototype of particles show; such a prototype names it where others name their model.
pub fn particle(bytes:&[u8])->Option<String>{
 model(bytes).filter(|_|number(bytes,"isparticle")==Some(1))
}
/// The file of its own model. Those of its parts stand earlier.
pub fn model(bytes:&[u8])->Option<String>{
 let key=key("ModelName");
 let at=bytes.windows(key.len()).rposition(|window|window==key)?;
 value_string(bytes,at+key.len())
}
/// The emitter a vehicle shows when it blows up. It is named by a folder the game does not have, `Emitter`.
pub fn explosion(bytes:&[u8])->Option<String>{
 let find=|from:usize,name:&str|{let key=key(name);bytes.get(from..)?.windows(key.len()).position(|window|window==key).map(|hit|from+hit+key.len())};
 let file=value_string(bytes,find(find(0,"Explosion")?,"Emitter")?)?;
 let name=file.rsplit(['/','\\']).next()?;
 Some(name.strip_suffix(".xml").unwrap_or(name).to_string()).filter(|name|!name.is_empty())
}
fn number(bytes:&[u8],name:&str)->Option<u32>{
 let key=key(name);
 // Children are files of their own, so such a field stands once, near the end.
 let at=bytes.windows(key.len()).rposition(|window|window==key)?;
 value_int(bytes,at+key.len())
}
/// The `name` in every group of this key; `defanim` and `command` are groups of that one entry.
fn names(bytes:&[u8],name:&str)->Vec<String>{
 let key=key(name);
 let (mut found,mut at)=(Vec::new(),0);
 while let Some(hit)=bytes[at..].windows(key.len()).position(|window|window==key) {
  at+=hit+key.len();
  found.extend(word(bytes,at+8).filter(|(name,_)|name=="name").and_then(|(_,end)|value_string(bytes,end)));
 }
 found
}
/// The animation a prototype shows while nothing else is asked of it: the name in its `defanim` field.
pub fn default_animation(bytes:&[u8])->Option<String>{names(bytes,"defanim").into_iter().next()}
/// The commands the objects of a prototype have from the start.
pub fn commands(bytes:&[u8])->Vec<String>{names(bytes,"command")}
/// What a fire shows: the name of an emitter, where it sits on the model and how far it is turned about
/// the upright axis, in degrees. `large` ones belong to the fire at its height, the others to a small one.
#[derive(Debug,Clone,PartialEq,serde::Serialize)]
pub struct FireEffect {pub large:bool,pub name:String,pub position:[f32;3],pub turn:f32}
/// A place on a prototype where its objects can burn: its name for scripts, the `ID` by which maps call it, where it sits on the
/// model, the material that says how hot it gets, and what burning there looks like. `reach` is its
/// `InnerRadius` and its `OuterRadius`, `unlinked` whether its `Unlink` is set and `inside` whether its `Inhouse` is.
#[derive(Debug,Clone,PartialEq,serde::Serialize)]
pub struct FireChild {pub name:String,pub id:u32,pub position:[f32;3],pub reach:[f32;2],pub unlinked:bool,pub inside:bool,pub material:String,pub effects:Vec<FireEffect>}
/// The places where the objects of a prototype can burn.
pub fn fire_children(bytes:&[u8])->Vec<FireChild>{
 let find=|from:usize,name:&str|{let key=key(name);bytes.get(from..)?.windows(key.len()).position(|window|window==key).map(|hit|from+hit+key.len())};
 let (mut found,mut at)=(Vec::new(),0);
 while let Some(child)=find(at,"FireChild") {
  // The effects of the small and the large fire come first, each with a place of its own and no name.
  let Some(own)=find(child,"Name") else{break};
  let number=|from:usize,name:&str|find(from,name).and_then(|end|value_float(bytes,end)).unwrap_or(0.0);
  let set=|name:&str|find(own,name).and_then(|end|value_int(bytes,end))==Some(1);
  let (mut effects,mut from)=(Vec::new(),child);
  while let Some((entry,large))=[find(from,"SmallFire").map(|entry|(entry,false)),find(from,"LargeFire").map(|entry|(entry,true))].into_iter().flatten().filter(|entry|entry.0<own).min() {
   // shortcut: a few effects are tilted too (`RotY`, `RotZ`); turn them fully once one is seen to point wrong.
   effects.push(FireEffect{large,name:find(entry,"Effect").and_then(|end|value_string(bytes,end)).unwrap_or_default(),
    position:[number(entry,"PosX"),number(entry,"PosY"),number(entry,"PosZ")],turn:number(entry,"RotX")});
   from=entry;
  }
  found.push(FireChild{name:value_string(bytes,own).unwrap_or_default(),id:find(own,"ID").and_then(|end|value_int(bytes,end)).unwrap_or(0) as u32,position:[number(own,"PosX"),number(own,"PosY"),number(own,"PosZ")],
   reach:[number(own,"InnerRadius"),number(own,"OuterRadius")],unlinked:set("Unlink"),inside:set("Inhouse"),
   material:find(own,"Material").and_then(|end|value_string(bytes,end)).unwrap_or_default(),effects});
  at=own;
 }
 found
}
pub fn parse_file(path:&Path)->io::Result<Assembly>{
 if fs::metadata(path)?.len()>16*1024*1024{return Err(invalid("E4P exceeds 16 MiB"));}
 parse(&fs::read(path)?)
}
#[cfg(test)]
mod tests{
 use super::*;
 fn strfield(key:&str,val:&str,b:&mut Vec<u8>){
  for s in [key] {b.extend_from_slice(&(s.len() as u32).to_le_bytes());for c in s.encode_utf16(){b.extend_from_slice(&c.to_le_bytes());}}
  b.extend_from_slice(&4u32.to_le_bytes());
  b.extend_from_slice(&(val.len() as u32).to_le_bytes());
  for c in val.encode_utf16(){b.extend_from_slice(&c.to_le_bytes());}
 }
 #[test] fn the_doors_of_a_house_that_lead_outside_come_with_their_places_and_its_cover_as_such(){
  let mut b=Vec::new();
  strfield("ModelName","mod:Models/floor.v3o",&mut b);
  for (group,file,outside,x) in [("Children","mod:Prototypes/bed.e4p",None,1.0),("Ceiling","mod:Prototypes/roof.e4p",None,2.0),("Walls","mod:Prototypes/wall.e4p",None,3.0),
   ("Doors","mod:Prototypes/door01.e4p",Some(0u32),4.0),("Child","mod:Prototypes/door02.e4p",Some(1),5.0)] {
   b.extend(key(group));
   if let Some(outside)=outside{b.extend([key("Door"),vec![0;8],key("Entrance"),1u32.to_le_bytes().to_vec(),outside.to_le_bytes().to_vec()].concat());}
   strfield("Filename",file,&mut b);
   floatfield("PosX",x,&mut b);floatfield("PosY",-x,&mut b);floatfield("PosZ",0.5,&mut b);
  }
  b.extend(key("JumppadTarget"));
  for axis in ["PosX","PosY","PosZ"]{floatfield(axis,0.0,&mut b);}
  assert_eq!(parse(&b).unwrap().attachments[4].position,[5.0,-5.0,0.5]);
  assert_eq!(entrances(&b),[[5.0,-5.0,0.5]]);
  assert!(entrances(b"nothing").is_empty());
  assert_eq!(parse(&b).unwrap().attachments.iter().map(|part|part.category.as_str()).collect::<Vec<_>>(),["child","ceiling","child","door","door"]);
 }
 #[test] fn a_prototype_is_called_by_the_last_name_in_its_file(){
  let mut b=Vec::new();
  strfield("Name","r1",&mut b);strfield("ModelName","x.v3o",&mut b);strfield("Name","Garage 02 a",&mut b);floatfield("isparticle",0.0,&mut b);
  assert_eq!(name(&b).as_deref(),Some("Garage 02 a"));
  assert_eq!(name(b"nothing"),None);
 }
 #[test] fn a_vehicle_names_what_shows_when_it_blows_up(){
  let mut b=key("Explosion");
  assert_eq!(explosion(&b),None);
  strfield("Emitter","mod:/Emitter/explosioncar01.xml",&mut b);
  assert_eq!(explosion(&b).as_deref(),Some("explosioncar01"));
 }
 #[test] fn a_prototype_of_particles_names_its_emitter(){
  let mut b=Vec::new();
  strfield("Name","Use Extinguish",&mut b);
  b.extend([key("isparticle"),1u32.to_le_bytes().to_vec(),1u32.to_le_bytes().to_vec()].concat());
  strfield("ModelName","useextinguish",&mut b);
  assert_eq!(particle(&b).as_deref(),Some("useextinguish"));
  let mut b=Vec::new();
  b.extend([key("isparticle"),1u32.to_le_bytes().to_vec(),0u32.to_le_bytes().to_vec()].concat());
  strfield("ModelName","mod:Models/a.v3o",&mut b);
  assert_eq!(particle(&b),None);
 }
 #[test] fn a_person_withstands_what_its_prototype_lists_by_reason(){
  let mut b=key("Resistance");
  for (index,value) in [(0u32,0.0),(1,3000.0),(2,0.5)] {
   b.extend([key("Type"),key("index"),1u32.to_le_bytes().to_vec(),index.to_le_bytes().to_vec()].concat());
   floatfield("value",value,&mut b);
  }
  // A list of something else further on is not part of it.
  b.extend([key("index"),1u32.to_le_bytes().to_vec(),0u32.to_le_bytes().to_vec()].concat());
  floatfield("value",7.0,&mut b);
  assert_eq!(resistances(&b),[0.0,3000.0,0.5]);
  assert!(resistances(b"nothing").is_empty());
 }
 #[test] fn fire_children_come_with_name_place_material_and_effects(){
  let effects=|x:f32|vec![FireEffect{large:false,name:"smoke".into(),position:[x,0.0,9.0],turn:90.0},FireEffect{large:true,name:"blaze".into(),position:[x,0.0,8.0],turn:90.0}];
  let mut b=Vec::new();
  for (name,x) in [("engine",1.5),("NoEffect",-2.0)] {
   b.extend(key("FireChild"));
   for (kind,effect,z) in [("SmallFire","smoke",9.0),("LargeFire","blaze",8.0)] {
    b.extend(key(kind));strfield("Effect",effect,&mut b);
    floatfield("PosX",x,&mut b);floatfield("PosY",0.0,&mut b);floatfield("PosZ",z,&mut b);floatfield("RotX",90.0,&mut b);
   }
   strfield("Name",name,&mut b);
   floatfield("PosX",x,&mut b);floatfield("PosY",2.0,&mut b);floatfield("PosZ",3.0,&mut b);
   floatfield("InnerRadius",75.0,&mut b);floatfield("OuterRadius",190.0,&mut b);
   strfield("Material","Car",&mut b);
   b.extend(key("ID"));b.extend([1u32,7].into_iter().flat_map(u32::to_le_bytes));
   b.extend(key("Inhouse"));b.extend([1,u32::from(x>0.0)].into_iter().flat_map(u32::to_le_bytes));
   b.extend(key("Unlink"));b.extend([1,u32::from(x<0.0)].into_iter().flat_map(u32::to_le_bytes));
  }
  assert_eq!(fire_children(&b),vec![
   FireChild{name:"engine".into(),id:7,position:[1.5,2.0,3.0],reach:[75.0,190.0],unlinked:false,inside:true,material:"Car".into(),effects:effects(1.5)},
   FireChild{name:"NoEffect".into(),id:7,position:[-2.0,2.0,3.0],reach:[75.0,190.0],unlinked:true,inside:false,material:"Car".into(),effects:effects(-2.0)}]);
  let mut bare=key("FireChild");
  strfield("Name","spark",&mut bare);
  strfield("HalfBurnedModelName","",&mut bare);strfield("FullBurnedModelName","mod:Models/ash.V3O",&mut bare);
  assert_eq!((burnt_model(&bare,false),burnt_model(&bare,true),burnt_model(&b,true)),(None,Some("mod:Models/ash.V3O".into()),None));
  assert_eq!(fire_children(&bare),vec![FireChild{name:"spark".into(),id:0,position:[0.0;3],reach:[0.0;2],unlinked:false,inside:false,material:String::new(),effects:Vec::new()}]);
  assert!(fire_children(b"no fire here").is_empty());
 }
 fn floatfield(key:&str,val:f32,b:&mut Vec<u8>){
  b.extend_from_slice(&(key.len() as u32).to_le_bytes());for c in key.encode_utf16(){b.extend_from_slice(&c.to_le_bytes());}
  b.extend_from_slice(&2u32.to_le_bytes());b.extend_from_slice(&val.to_le_bytes());
 }
 #[test]fn a_body_is_read_behind_its_name(){
  let mut b=Vec::new();
  floatfield("mass",3.0,&mut b);b.extend(key("RigidBody"));b.extend([1,0,0,0,1,0,0,0]);b.extend(key("Geom"));b.extend([0,0,0,0,14,0,0,0]);
  for (name,value) in [("class",3u32),("Enabled",1)]{b.extend(key(name));b.extend(1u32.to_le_bytes());b.extend(value.to_le_bytes());}
  for (name,value) in [("mass",10.0),("friction",30.0),("bounce",0.2),("rollfrict",0.25)]{floatfield(name,value,&mut b);}
  assert_eq!(body(&b),Some(RigidBody{class:3,mass:10.0,friction:30.0,bounce:0.2,roll:0.25,movable:true}));
  assert_eq!(body(b"nothing"),None);
 }
 #[test]fn the_type_of_a_vehicle_is_its_task_type(){
  let mut b=Vec::new();strfield("ModelName","mod:Models/a.V3O",&mut b);
  for (key,value) in [("Gender",1u32),("TaskType",24),("NumPassengers",2)] {
   b.extend_from_slice(&(key.len() as u32).to_le_bytes());for c in key.encode_utf16(){b.extend_from_slice(&c.to_le_bytes());}
   b.extend_from_slice(&1u32.to_le_bytes());b.extend_from_slice(&value.to_le_bytes());
  }
  assert_eq!((task_type(&b),seats(&b)),(Some(24),(2,0)));
  assert_eq!(task_type(&b[..40]),None);
 }
 #[test]fn a_person_has_the_last_material_of_its_file(){
  let mut b=Vec::new();strfield("Material","Wood",&mut b);strfield("Material","EmPerson_02",&mut b);
  assert_eq!((material(&b).as_deref(),material(b"")),(Some("EmPerson_02"),None));
 }
 #[test]fn the_default_animation_is_the_name_in_its_group(){
  let mut b=Vec::new();strfield("ModelName","mod:Models/a.V3O",&mut b);
  b.extend_from_slice(&7u32.to_le_bytes());for c in "defanim".encode_utf16(){b.extend_from_slice(&c.to_le_bytes());}
  b.extend_from_slice(&0u32.to_le_bytes());b.extend_from_slice(&1u32.to_le_bytes());
  strfield("name","idle_i",&mut b);
  for command in ["MoveTo","VCmdBlue"] {
   b.extend_from_slice(&7u32.to_le_bytes());for c in "command".encode_utf16(){b.extend_from_slice(&c.to_le_bytes());}
   b.extend_from_slice(&0u32.to_le_bytes());b.extend_from_slice(&1u32.to_le_bytes());
   strfield("name",command,&mut b);
  }
  assert_eq!(default_animation(&b).as_deref(),Some("idle_i"));
  assert_eq!(default_animation(&b[..40]),None);
  assert_eq!(commands(&b),["MoveTo","VCmdBlue"]);
 }
 #[test]fn reads_door_axis_and_angle(){
  let mut b=Vec::new();strfield("ModelName","mod:Models/car.V3O",&mut b);
  b.extend_from_slice(&4u32.to_le_bytes());for c in "Door".encode_utf16(){b.extend_from_slice(&c.to_le_bytes());}
  b.extend_from_slice(&0u32.to_le_bytes());
  floatfield("AxisX",0.,&mut b);floatfield("AxisY",1.,&mut b);
  floatfield("AxisZ",0.,&mut b);floatfield("OpenAngle",-125.,&mut b);
  // The first `Type` is the door's, the second that of the part it is.
  for (name,value) in [("Type",1u32),("ActionType",3),("Type",0)]{b.extend([key(name),1u32.to_le_bytes().to_vec(),value.to_le_bytes().to_vec()].concat());}
  strfield("OpenSound","tuer_auf",&mut b);
  strfield("Filename","mod:Prototypes/car_door.e4p",&mut b);
  floatfield("PosX",1.,&mut b);floatfield("PosY",2.,&mut b);floatfield("PosZ",3.,&mut b);
  let result=parse(&b).unwrap();
  assert_eq!(result.attachments[0].door_axis,Some([0.,1.,0.]));
  assert_eq!(result.attachments[0].sounds,["tuer_auf",""]);
  assert_eq!((result.attachments[0].played,result.attachments[0].purpose),(true,3));
  assert_eq!(result.attachments[0].open_angle,Some(-125.));
 }
 #[test]fn a_wheel_is_known_by_its_record_and_says_whether_it_steers(){
  let mut b=Vec::new();strfield("ModelName","mod:Models/a.V3O",&mut b);
  for steers in [1u32,0] {
   b.extend_from_slice(&12u32.to_le_bytes());for c in "VehicleWheel".encode_utf16(){b.extend_from_slice(&c.to_le_bytes());}
   b.extend_from_slice(&0u32.to_le_bytes());
   b.extend_from_slice(&8u32.to_le_bytes());for c in "Steering".encode_utf16(){b.extend_from_slice(&c.to_le_bytes());}
   b.extend_from_slice(&1u32.to_le_bytes());b.extend_from_slice(&steers.to_le_bytes());
   strfield("Filename","mod:Prototypes/a_rad.e4p",&mut b);
   floatfield("PosX",1.,&mut b);floatfield("PosY",2.,&mut b);floatfield("PosZ",3.,&mut b);
  }
  strfield("Name","adi",&mut b);strfield("Filename","mod:Prototypes/mark.e4p",&mut b);
  floatfield("PosX",1.,&mut b);floatfield("PosY",2.,&mut b);floatfield("PosZ",3.,&mut b);
  let a=parse(&b).unwrap();
  assert_eq!(a.attachments.iter().map(|w|w.name.as_str()).collect::<Vec<_>>(),["","","adi"]);
  let a=Assembly{attachments:a.attachments[..2].to_vec(),..a};
  assert_eq!(a.attachments.iter().map(|w|(w.category.as_str(),w.steering)).collect::<Vec<_>>(),[("wheel",true),("wheel",false)]);
 }
 #[test]fn reads_attachment(){
  let mut b=Vec::new();strfield("ModelName","mod:Models/a.V3O",&mut b);
  strfield("Filename","mod:Prototypes/a_wheel.e4p",&mut b);
  floatfield("PosX",2.,&mut b);floatfield("PosY",3.,&mut b);floatfield("PosZ",4.,&mut b);
  strfield("Rotation","1 0 0 0 1 0 0 0 1",&mut b);
  let a=parse(&b).unwrap();assert_eq!(a.attachments.len(),1);assert_eq!(a.attachments[0].position,[2.,3.,4.]);
 }
 #[test]fn a_child_says_whether_it_is_an_object_of_its_own(){
  let mut b=Vec::new();strfield("ModelName","mod:Models/house.V3O",&mut b);
  for (name,own) in [("roof1",1u32),("lamp",0)] {
   strfield("Name",name,&mut b);strfield("Filename","mod:Prototypes/part.e4p",&mut b);
   floatfield("PosX",1.,&mut b);floatfield("PosY",2.,&mut b);floatfield("PosZ",3.,&mut b);
   strfield("Rotation","1 0 0 0 1 0 0 0 1",&mut b);
   b.extend(key("Instantiate"));b.extend_from_slice(&1u32.to_le_bytes());b.extend_from_slice(&own.to_le_bytes());
  }
  let a=parse(&b).unwrap();
  assert_eq!(a.attachments.iter().map(|part|(part.name.as_str(),part.own)).collect::<Vec<_>>(),[("roof1",true),("lamp",false)]);
 }
}
