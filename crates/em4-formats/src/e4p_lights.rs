//! Observed binary E4P light records (read-only, incomplete format coverage).
use serde::Serialize;
#[derive(Debug,Clone,Serialize)]
pub struct Light {
 pub points:Vec<[f32;3]>,pub position:[f32;3],pub has_offset:bool,
 pub corona_texture:String,pub flash_frequency:f32,pub flash_offset:f32,
 pub corona_size:f32,pub light_type:u32,pub color:u32,
 /// Whether the light shows a corona, the glow drawn towards the camera.
 pub corona:bool,
}
/// The `lighttype` of blue lights and other warning beacons.
pub const BEACON:u32=2;
fn u32_at(b:&[u8],i:usize)->Option<u32>{Some(u32::from_le_bytes(b.get(i..i+4)?.try_into().ok()?))}
fn field(b:&[u8],at:usize)->Option<(String,usize)>{
 let n=u32_at(b,at)? as usize;if n==0||n>80{return None}
 let end=at.checked_add(4+n*2)?;
 let data=b.get(at+4..end)?;
 let chars=data.chunks_exact(2).map(|c|u16::from_le_bytes([c[0],c[1]])).collect::<Vec<_>>();
 let s=String::from_utf16(&chars).ok()?;
 if !s.chars().all(|c|!c.is_control()){return None}Some((s,end))
}
fn value(b:&[u8],end:usize)->Option<(u32,usize)>{
 let typ=u32_at(b,end)?;
 let next=end+8;
 match typ {
  0=>Some((0,end+4)),
  1|2=>{u32_at(b,end+4)?;Some((typ,next))},
  4=>{let n=u32_at(b,end+4)? as usize;if n>2048||end+8+n*2>b.len(){None}else{Some((typ,end+8+n*2))}},
  _=>None
 }
}

/// A provisional visualisation of each individual E4P light's flash frequency
/// and phase. Exact original-game time units are not yet verified.
/// Invalid or non-positive frequencies mean an always-on light.
pub fn preview_flash_on(seconds:f32,frequency:f32,offset:f32)->bool{
 if !seconds.is_finite()||!frequency.is_finite()||frequency<=0.0{return true}
 let phase=if offset.is_finite(){offset}else{0.0};
 (seconds*frequency.min(20.0)+phase).rem_euclid(1.0)<0.5
}

pub fn parse(bytes:&[u8])->Vec<Light>{
 let mut out=Vec::new();let mut at=0;
 while at+12<bytes.len(){
  let Some((name,end))=field(bytes,at)else{at+=1;continue};
  if name!="light" || u32_at(bytes,end)!=Some(2) {at+=1;continue}
  let mut light=Light{points:Vec::new(),position:[0.;3],has_offset:false,corona_texture:String::new(),
   flash_frequency:0.,flash_offset:0.,corona_size:0.,light_type:0,color:0xffffffff,corona:false};
  let mut pos=[None,None,None];
  let mut cursor=end+8;let limit=(cursor+4096).min(bytes.len());
  while cursor+12<limit {
   let Some((key,kend))=field(bytes,cursor)else{cursor+=1;continue};
   if key=="light" && u32_at(bytes,kend)==Some(2){break}
   // Do not drift into another top-level section when encountering unrelated records.
   if matches!(key.as_str(),"Filename"|"Child"|"Wheels"|"Doors"|"ModelName"|"VehicleWheel"|"VirtualObject"|"SuperStruct"|"Lights"){break}
   let Some((typ,next))=value(bytes,kend)else{cursor+=1;continue};
   if typ==2 {
    if let Some(bits)=u32_at(bytes,kend+4) {
     let v=f32::from_bits(bits);
     if v.is_finite(){match key.as_str(){
      "x"=>pos[0]=Some(v),"y"=>pos[1]=Some(v),"z"=>{pos[2]=Some(v);
       if let [Some(x),Some(y),Some(z)]=pos {light.points.push([x,y,z]);}
       pos=[None,None,None];},
      "flashfreq"=>light.flash_frequency=v,"flashoffs"=>light.flash_offset=v,
      "coronasize"=>light.corona_size=v,_=>{}
     }}
    }
   }else if typ==1 {let v=u32_at(bytes,kend+4).unwrap_or(0);match key.as_str(){
     "lighttype"=>light.light_type=v,"color"=>light.color=v,"corona"=>light.corona=v==1,_=>{}
   }}else if typ==4 {
    if let Some((v,_))=field(bytes,kend+4){
     if key=="coronatex"{light.corona_texture=v;}
     else if key=="offset" {
      let nums:Vec<f32>=v.split(',').filter_map(|x|x.trim().parse::<f32>().ok()).collect();
      if nums.len()==3&&nums.iter().all(|x|x.is_finite()) {
       light.position=[nums[0],nums[1],nums[2]];
       light.has_offset=true;
      }
     }
    }
   }
   cursor=next;
  }
  // A light's offset is its transform anchor; the point array is local polygon data.
  // Do not reinterpret its polygon vertices as world-space light positions.
  if light.has_offset {out.push(light);}
  // Resume at the next boundary candidate, never from the beginning of this record.
  at=cursor.max(at+1);
 }
 out
}
#[cfg(test)] mod tests{
 use super::*;
 fn key(b:&mut Vec<u8>,s:&str){b.extend((s.len() as u32).to_le_bytes());for c in s.encode_utf16(){b.extend(c.to_le_bytes());}}
 #[test] fn reads_where_a_light_sits_and_whether_it_has_a_corona(){
  let mut b=Vec::new();
  key(&mut b,"light");b.extend(2u32.to_le_bytes());b.extend(1u32.to_le_bytes());
  key(&mut b,"corona");b.extend(1u32.to_le_bytes());b.extend(1u32.to_le_bytes());
  key(&mut b,"offset");b.extend(4u32.to_le_bytes());key(&mut b,"25, 24, 124");
  key(&mut b,"lighttype");b.extend(1u32.to_le_bytes());b.extend(BEACON.to_le_bytes());
  b.extend([0u8;16]);
  let lights=parse(&b);
  assert_eq!(lights.len(),1);
  assert!(lights[0].corona&&lights[0].light_type==BEACON&&lights[0].position==[25.0,24.0,124.0]);
 }
 #[test] fn ignores_empty(){assert!(parse(b"not an E4P").is_empty());}
 #[test] fn flash_phase_is_per_light(){
  assert!(preview_flash_on(0.0,2.0,0.0));
  assert!(!preview_flash_on(0.0,2.0,0.5));
  assert!(!preview_flash_on(0.3,1.0,0.5));
  assert!(preview_flash_on(12.0,0.0,0.9));
 }
 #[test] fn flash_handles_invalid_values(){
  assert!(preview_flash_on(0.0,f32::NAN,0.0));
  assert!(preview_flash_on(0.0,-1.0,0.0));
 }
}
