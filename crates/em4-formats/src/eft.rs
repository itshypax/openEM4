//! `.eft` floor textures: a grid of 512x512 BC1 (DXT1) tiles. Pictures can be made into one.
use std::io::{self,ErrorKind};

pub const TILE_SIZE:u32=512;
/// One 512x512 BC1 tile: 128x128 blocks of 8 bytes.
pub const TILE_BYTES:usize=131_072;
/// How many tiles a map of the usual size has to each side. A floor of fewer lies in its middle and is repeated around that.
pub const CELLS:usize=16;
const HEADER:usize=16+CELLS*CELLS*4;

fn bad(s:&str)->io::Error{io::Error::new(ErrorKind::InvalidData,s.to_owned())}

#[derive(Clone,Debug,PartialEq)]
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
impl FloorTexture {
 /// The tiles at half their size, at a quarter and so on down to one block, for what is seen from far away. The files have none of these.
 pub fn smaller(&self)->Vec<Vec<u8>>{
  let mut out:Vec<Vec<u8>>=Vec::new();
  let mut across=TILE_SIZE as usize/4;
  while across>1 {
   let next=halved(out.last().unwrap_or(&self.tiles),across);
   out.push(next);
   across/=2;
  }
  out
 }
}
/// Tiles of so many blocks across, each at half its size.
fn halved(tiles:&[u8],across:usize)->Vec<u8>{
 let (whole,half)=(across*across*8,across/2);
 let mut out=vec![0u8;tiles.len()/4];
 let count=tiles.len()/whole;
 let share=count.div_ceil(std::thread::available_parallelism().map_or(1,usize::from)).max(1);
 std::thread::scope(|scope|for (from,to) in tiles.chunks(share*whole).zip(out.chunks_mut(share*whole/4)) {
  scope.spawn(move||for (tile,small) in from.chunks_exact(whole).zip(to.chunks_exact_mut(whole/4)) {
   for (at,block) in small.chunks_exact_mut(8).enumerate() {
    let (x,y)=(at%half*2,at/half*2);
    let quarters=[(x,y),(x+1,y),(x,y+1),(x+1,y+1)].map(|(x,y)|quarter(tile[(y*across+x)*8..][..8].try_into().unwrap()));
    block.copy_from_slice(&squeezed(std::array::from_fn(|i|quarters[i/8*2+i%4/2][i/4%2*2+i%2])));
   }
  });
 });
 out
}
/// The colours of a block, four pixels made into one.
fn quarter(block:[u8;8])->[[f32;3];4]{
 let [a,b]=[0,2].map(|at|u16::from_le_bytes([block[at],block[at+1]]));
 let [from,to]=[a,b].map(full);
 let mix=|part:f32|std::array::from_fn(|c|from[c]+(to[c]-from[c])*part);
 let colours:[[f32;3];4]=[from,to,mix(if a>b{1.0/3.0}else{0.5}),if a>b{mix(2.0/3.0)}else{[0.0;3]}];
 let steps=u32::from_le_bytes([block[4],block[5],block[6],block[7]]);
 std::array::from_fn(|n|{
  let corner=n/2*8+n%2*2;
  let four=[0,1,4,5].map(|by|colours[(steps>>((corner+by)*2)&3) as usize]);
  std::array::from_fn(|c|four.iter().map(|colour|colour[c]).sum::<f32>()/4.0)
 })
}
fn full(v:u16)->[f32;3]{[f32::from(v>>11)*255.0/31.0,f32::from(v>>5&63)*255.0/63.0,f32::from(v&31)*255.0/31.0]}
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
/// The largest side of a picture the game takes.
pub const LARGEST:u32=8192;
/// Makes a picture of RGBA pixels, its first row in the north, into the bytes of a floor texture.
pub fn from_picture(width:u32,height:u32,pixels:&[u8])->io::Result<Vec<u8>>{
 let fits=|side:u32|side>0&&side<=LARGEST&&side%TILE_SIZE==0;
 if !fits(width)||!fits(height)||pixels.len()!=width as usize*height as usize*4{return Err(bad("the sides of the picture have to be multiples of 512 and at most 8192 pixels long"));}
 let (tiles_x,tiles_y,side)=((width/TILE_SIZE) as usize,(height/TILE_SIZE) as usize,TILE_SIZE as usize);
 let count=tiles_x*tiles_y;
 let mut out=vec![0u8;HEADER+count*TILE_BYTES];
 for (at,word) in [0,0x101,tiles_x as u32,tiles_y as u32].into_iter().chain((0..CELLS*CELLS).map(|cell|tile_on(cell,CELLS,tiles_x,tiles_y))).enumerate(){out[at*4..at*4+4].copy_from_slice(&word.to_le_bytes());}
 let tile=|number:usize,out:&mut [u8]|for (at,block) in out.chunks_exact_mut(8).enumerate() {
  let (x,y)=(number%tiles_x*side+at%(side/4)*4,number/tiles_x*side+at/(side/4)*4);
  block.copy_from_slice(&squeezed(std::array::from_fn(|i|{
   let from=((y+i/4)*width as usize+x+i%4)*4;
   [pixels[from],pixels[from+1],pixels[from+2]].map(f32::from)
  })));
 };
 let share=count.div_ceil(std::thread::available_parallelism().map_or(1,usize::from));
 std::thread::scope(|scope|for (part,tiles) in out[HEADER..].chunks_mut(share*TILE_BYTES).enumerate() {
  let tile=&tile;
  scope.spawn(move||for (i,out) in tiles.chunks_exact_mut(TILE_BYTES).enumerate(){tile(part*share+i,out);});
 });
 Ok(out)
}
/// One block of 4x4 pixels: the two ends of the line their colours lie along, and for each pixel the nearest of four steps on it.
fn squeezed(pixels:[[f32;3];16])->[u8;8]{
 let middle:[f32;3]=std::array::from_fn(|c|pixels.iter().map(|p|p[c]).sum::<f32>()/16.0);
 let off=pixels.map(|p|[p[0]-middle[0],p[1]-middle[1],p[2]-middle[2]]);
 let dot=|a:&[f32;3],b:&[f32;3]|a[0]*b[0]+a[1]*b[1]+a[2]*b[2];
 // The direction they spread in most, found by letting a first guess drift towards it.
 let mut along=off.iter().copied().max_by(|a,b|dot(a,a).total_cmp(&dot(b,b))).unwrap_or_default();
 for _ in 0..4 {
  let next=off.iter().fold([0.0;3],|sum:[f32;3],p|{let part=dot(p,&along);std::array::from_fn(|c|sum[c]+p[c]*part)});
  let long=dot(&next,&next).sqrt();
  if long<1e-6{break;}
  along=next.map(|v|v/long);
 }
 let long=dot(&along,&along).sqrt();
 if long>1e-6{along=along.map(|v|v/long);}
 let (low,high)=off.iter().map(|p|dot(p,&along)).fold((0.0f32,0.0f32),|(low,high),at|(low.min(at),high.max(at)));
 let end=|at:f32|{
  let [r,g,b]:[u16;3]=std::array::from_fn(|c|((middle[c]+along[c]*at).clamp(0.0,255.0)*if c==1{63.0}else{31.0}/255.0).round() as u16);
  r<<11|g<<5|b
 };
 // The higher number has to come first: the other way round the fourth step is black.
 let (a,b)=(end(high),end(low));
 let (first,second)=(a.max(b),a.min(b));
 let mut out=[0;8];
 out[..2].copy_from_slice(&first.to_le_bytes());
 out[2..4].copy_from_slice(&second.to_le_bytes());
 if first==second{return out;}
 let (from,to)=(full(first),full(second));
 let line:[f32;3]=std::array::from_fn(|c|to[c]-from[c]);
 let steps=pixels.iter().enumerate().fold(0u32,|steps,(i,p)|{
  let part=dot(&[p[0]-from[0],p[1]-from[1],p[2]-from[2]],&line)/dot(&line,&line);
  steps|[0,2,3,1][(part*3.0).round().clamp(0.0,3.0) as usize]<<(i*2)
 });
 out[4..].copy_from_slice(&steps.to_le_bytes());
 out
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
 #[test] fn a_picture_becomes_a_floor_that_looks_like_it(){
  let (width,height)=(1024u32,512u32);
  // Red grows to the east and green to the south, with a hard blue edge through the middle of blocks.
  let pixels:Vec<u8>=(0..height).flat_map(|y|(0..width).flat_map(move |x|[(x/4) as u8,(y/2) as u8,if x%8<4{0}else{200},255])).collect();
  let floor=parse(&from_picture(width,height,&pixels).unwrap()).unwrap();
  assert_eq!((floor.tiles_x,floor.tiles_y),(2,1));
  let mut worst=0;
  for y in (0..512).step_by(7){for x in (0..1024).step_by(5) {
   // Seven cells lie west of a floor of two tiles, seven and a half north of one.
   let tile=&floor.tiles[floor.cells[7*CELLS+7+x/512] as usize*TILE_BYTES..];
   let block=&tile[(y/4*128+x%512/4)*8..][..8];
   let colour=|v:u16|[(v>>11) as i32*255/31,(v>>5&63) as i32*255/63,(v&31) as i32*255/31];
   let (a,b)=(colour(u16::from_le_bytes([block[0],block[1]])),colour(u16::from_le_bytes([block[2],block[3]])));
   let step=u32::from_le_bytes(block[4..].try_into().unwrap())>>((y%4*4+x%4)*2)&3;
   for c in 0..3 {
    let shown=[a[c],b[c],(2*a[c]+b[c])/3,(a[c]+2*b[c])/3][step as usize];
    worst=worst.max((shown-i32::from(pixels[(y*1024+x)*4+c])).abs());
   }
  }}
  assert!(worst<=8,"{worst}");
  assert!(from_picture(500,512,&[0;500*512*4]).is_err());
  assert!(from_picture(512,512,&[0;9]).is_err());
 }
 #[test] fn tiles_get_smaller_and_keep_their_colours(){
  // The western half is dark and the eastern one light, with a chequered row between north and south.
  let pixels:Vec<u8>=(0..512u32).flat_map(|y|(0..512u32).flat_map(move |x|if (254..258).contains(&y){[if (x+y)%2==0{0}else{200};4]}else{[if x<256{40}else{200};4]})).collect();
  let floor=parse(&from_picture(512,512,&pixels).unwrap()).unwrap();
  let levels=floor.smaller();
  assert_eq!(levels.iter().map(Vec::len).collect::<Vec<_>>(),[TILE_BYTES/4,TILE_BYTES/16,TILE_BYTES/64,TILE_BYTES/256,TILE_BYTES/1024,TILE_BYTES/4096,8]);
  let red=|level:usize,x:usize,y:usize|{let across=64>>level;quarter(levels[level][(y*across+x)*8..][..8].try_into().unwrap())[0][0]};
  for level in 0..4{let last=(64>>level)-1;assert!((red(level,0,0)-40.0).abs()<8.0&&(red(level,last,0)-200.0).abs()<8.0&&(red(level,last,last)-200.0).abs()<8.0);}
  // The chequers are one grey once they are smaller than a pixel, here with as much of the dark beside them.
  assert!((quarter(levels[0][(31*64+10)*8..][..8].try_into().unwrap())[2][0]-70.0).abs()<12.0);
 }
 #[test] fn rejects_short_and_foreign_files(){
  let mut cut=sample(0,1);cut.truncate(HEADER+TILE_BYTES);
  assert!(parse(&cut).is_err());
  assert_eq!(parse(&sample(200,u32::MAX)).unwrap().cells[200],1);
  assert!(parse(b"DDS ").is_err());
 }
}
