//! `.eft` floor textures: a grid of 512x512 BC1 (DXT1) tiles.
use std::io::{self,ErrorKind};

pub const TILE_SIZE:u32=512;
/// One 512x512 BC1 tile: 128x128 blocks of 8 bytes.
pub const TILE_BYTES:usize=131_072;
/// How many tiles a map of the usual size has to each side. A floor of fewer lies in its middle and is repeated around that.
pub const CELLS:usize=16;
const HEADER:usize=16+CELLS*CELLS*4;

fn bad(s:&str)->io::Error{io::Error::new(ErrorKind::InvalidData,s.to_owned())}

pub struct FloorTexture {
 pub tiles_x:u32,
 pub tiles_y:u32,
 /// How many cells the map has to each side: 16, or 32 on the two largest maps.
 pub side:usize,
 /// Which tile lies on each of these cells, row by row from the north-west.
 pub cells:Vec<u32>,
 /// BC1 blocks of every tile as the file has them.
 pub tiles:Vec<u8>,
}
pub fn parse(bytes:&[u8])->io::Result<FloorTexture>{
 if bytes.len()<HEADER{return Err(bad("truncated EFT header"));}
 let word=|i:usize|u32::from_le_bytes(bytes[i..i+4].try_into().unwrap());
 if word(0)!=0||word(4)!=0x101{return Err(bad("unsupported EFT header"));}
 let (tiles_x,tiles_y)=(word(8),word(12));
 let count=(tiles_x as usize)*(tiles_y as usize);
 if tiles_x==0||tiles_y==0||tiles_x>32||tiles_y>32{return Err(bad("implausible EFT tile grid"));}
 let data=&bytes[HEADER..];
 if data.len()<count*TILE_BYTES{return Err(bad("EFT is shorter than its tile grid"));}
 // A larger floor has a table for its first 256 cells only. Some tables hold negative numbers outside the middle.
 let side=CELLS.max(tiles_x.max(tiles_y) as usize);
 let cells=(0..side*side).map(|cell|Some(word(16+cell%(CELLS*CELLS)*4)).filter(|&tile|side==CELLS&&(tile as usize)<count).unwrap_or_else(||tile_on(cell,side,tiles_x as usize,tiles_y as usize))).collect();
 Ok(FloorTexture{tiles_x,tiles_y,side,cells,tiles:data[..count*TILE_BYTES].to_vec()})
}
/// Which tile of a floor lies on a cell of the map.
fn tile_on(cell:usize,side:usize,tiles_x:usize,tiles_y:usize)->u32{
 let along=|at:usize,tiles:usize|(at+tiles-(side-tiles)/2%tiles)%tiles;
 (along(cell/side,tiles_y)*tiles_x+along(cell%side,tiles_x)) as u32
}
#[cfg(test)]
mod tests {
 use super::*;
 fn sample(cell:usize,tile:u32)->Vec<u8>{
  let mut b=vec![0u8;HEADER];
  b[4..8].copy_from_slice(&0x101u32.to_le_bytes());
  b[8..12].copy_from_slice(&2u32.to_le_bytes());b[12..16].copy_from_slice(&1u32.to_le_bytes());
  b[16+cell*4..20+cell*4].copy_from_slice(&tile.to_le_bytes());
  b.extend(std::iter::repeat(1u8).take(TILE_BYTES));b.extend(std::iter::repeat(2u8).take(TILE_BYTES));
  b
 }
 #[test] fn the_table_says_what_lies_on_each_cell_of_the_map(){
  let t=parse(&sample(255,1)).unwrap();
  assert_eq!((t.tiles_x,t.tiles_y,t.tiles.len(),t.cells.len()),(2,1,2*TILE_BYTES,256));
  assert_eq!((t.cells[0],t.cells[255],t.tiles[0],t.tiles[TILE_BYTES]),(0,1,1,2));
 }
 /// The first cells of the tables of the first demo map and of missions 1 and 3.
 #[test] fn a_small_floor_lies_in_the_middle_of_the_map(){
  let row=|row:usize,x:usize,y:usize|(0..4).map(|column|tile_on(row*CELLS+column,CELLS,x,y)).collect::<Vec<_>>();
  assert_eq!((row(0,10,8),row(4,10,8)),(vec![47,48,49,40],vec![7,8,9,0]));
  assert_eq!((row(0,5,5),row(4,5,5)),(vec![0,1,2,3],vec![20,21,22,23]));
  assert_eq!(row(15,16,16),[240,241,242,243]);
 }
 #[test] fn rejects_short_and_foreign_files(){
  let mut cut=sample(0,1);cut.truncate(HEADER+TILE_BYTES);
  assert!(parse(&cut).is_err());
  assert_eq!(parse(&sample(200,u32::MAX)).unwrap().cells[200],1);
  assert!(parse(b"DDS ").is_err());
 }
}
