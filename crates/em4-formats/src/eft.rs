//! Read-only `.eft` floor texture reader: a grid of 512x512 BC1 (DXT1) tiles.
use std::io::{self,ErrorKind};

pub const TILE_SIZE:u32=512;
/// One 512x512 BC1 tile: 128x128 blocks of 8 bytes.
pub const TILE_BYTES:usize=131_072;
const HEADER:usize=16+256*4;

fn bad(s:&str)->io::Error{io::Error::new(ErrorKind::InvalidData,s.to_owned())}

pub struct FloorTexture {
 pub tiles_x:u32,
 pub tiles_y:u32,
 /// BC1 blocks of every tile in grid order, row by row.
 pub tiles:Vec<u8>,
}
pub fn parse(bytes:&[u8])->io::Result<FloorTexture>{
 if bytes.len()<HEADER{return Err(bad("truncated EFT header"));}
 let word=|i:usize|u32::from_le_bytes(bytes[i..i+4].try_into().unwrap());
 if word(0)!=0||word(4)!=0x101{return Err(bad("unsupported EFT header"));}
 let (tiles_x,tiles_y)=(word(8),word(12));
 let count=(tiles_x as usize)*(tiles_y as usize);
 if tiles_x==0||tiles_y==0||count>256{return Err(bad("implausible EFT tile grid"));}
 let data=&bytes[HEADER..];
 if data.len()<count*TILE_BYTES{return Err(bad("EFT is shorter than its tile grid"));}
 // The table maps each grid cell to a tile slot in the file.
 let mut tiles=Vec::with_capacity(count*TILE_BYTES);
 for cell in 0..count {
  let slot=word(16+cell*4) as usize;
  if slot>=count{return Err(bad("EFT tile table points outside the file"));}
  tiles.extend_from_slice(&data[slot*TILE_BYTES..(slot+1)*TILE_BYTES]);
 }
 Ok(FloorTexture{tiles_x,tiles_y,tiles})
}
#[cfg(test)]
mod tests {
 use super::*;
 fn sample(order:[u32;2])->Vec<u8>{
  let mut b=vec![0u8;HEADER];
  b[4..8].copy_from_slice(&0x101u32.to_le_bytes());
  b[8..12].copy_from_slice(&2u32.to_le_bytes());b[12..16].copy_from_slice(&1u32.to_le_bytes());
  for (i,slot) in order.iter().enumerate(){b[16+i*4..20+i*4].copy_from_slice(&slot.to_le_bytes());}
  b.extend(std::iter::repeat(1u8).take(TILE_BYTES));b.extend(std::iter::repeat(2u8).take(TILE_BYTES));
  b
 }
 #[test] fn tiles_follow_the_table(){
  let t=parse(&sample([1,0])).unwrap();
  assert_eq!((t.tiles_x,t.tiles_y,t.tiles.len()),(2,1,2*TILE_BYTES));
  assert_eq!((t.tiles[0],t.tiles[TILE_BYTES]),(2,1));
 }
 #[test] fn rejects_short_and_foreign_files(){
  let mut cut=sample([0,1]);cut.truncate(HEADER+TILE_BYTES);
  assert!(parse(&cut).is_err());
  assert!(parse(&sample([0,5])).is_err());
  assert!(parse(b"DDS ").is_err());
 }
}
