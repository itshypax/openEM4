//! The films of the game (`.mpg`): MPEG program streams with one track of pictures and one of sound.

/// The number of the track of sound.
pub const SOUND:u8=0xc0;
/// The number of the track of pictures, for [`crate::mpv`].
pub const PICTURES:u8=0xe0;
const PACK:u8=0xba;
const END:u8=0xb9;

/// One track of a film, put together from its packets. What is cut off at the end is left out.
pub fn track(film:&[u8],number:u8)->Vec<u8>{
 let (mut found,mut at)=(Vec::new(),0);
 while let Some(start)=film[at..].windows(3).position(|three|three==[0,0,1]).map(|start|at+start+3) {
  let Some(&code)=film.get(start) else{break};
  at=start+1;
  if code==PACK{continue;}
  if code==END{break;}
  let Some(size)=film.get(at..at+2).map(|size|usize::from(u16::from_be_bytes([size[0],size[1]]))) else{break};
  let Some(packet)=film.get(at+2..at+2+size) else{break};
  at+=2+size;
  if code==number{found.extend_from_slice(&packet[header(packet).min(size)..]);}
 }
 found
}
/// How many bytes of a packet come before what it carries.
fn header(packet:&[u8])->usize{
 let byte=|at:usize|packet.get(at).copied().unwrap_or_default();
 // MPEG-2 says how long the rest of its header is.
 if byte(0)>>6==2{return 3+usize::from(byte(2));}
 // MPEG-1 fills up, may name the size of a buffer, and then gives up to two times.
 let mut at=packet.iter().take_while(|&&byte|byte==0xff).count();
 if byte(at)>>6==1{at+=2;}
 at+match byte(at)>>4{2=>5,3=>10,_=>1}
}

#[cfg(test)]
mod tests {
 use super::*;
 #[test] fn a_track_is_what_its_packets_carry(){
  let packet=|code:u8,body:&[u8]|[&[0,0,1,code,0,body.len() as u8][..],body].concat();
  let film=[&[0,0,1,PACK,0x21,0,1,0,1,0x80,0,1][..],
   &packet(SOUND,&[0xff,0xff,0x40,0x20,0x21,0,1,0,1,1,2]),
   // Pictures, even where they look like the start of something.
   &packet(0xe0,&[0x0f,0,0,1,SOUND,0,1,9]),
   &packet(SOUND,&[0x31,0,1,0,1,0x11,0,1,0,1,3]),&packet(SOUND,&[0x0f,4]),&packet(SOUND,&[0x80,0x80,2,0,0,5]),
   &[0,0,1,SOUND,0,9,0x0f,6]].concat();
  assert_eq!(track(&film,SOUND),[1,2,3,4,5]);
  assert!(track(b"no film",SOUND).is_empty()&&track(&[0,0,1],SOUND).is_empty());
 }
}
