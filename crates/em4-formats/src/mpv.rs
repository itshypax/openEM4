//! The pictures of a film: MPEG-1 video as ISO 11172-2 describes it. The films of the game are all of that kind.
use std::sync::OnceLock;

/// A code of a table as its bits, with what it means.
type Codes=&'static [(&'static str,i32)];
/// How many macroblocks further the next one is.
const STEPS:Codes=&[("1",1),("011",2),("010",3),("0011",4),("0010",5),("00011",6),("00010",7),("0000111",8),("0000110",9),("00001011",10),
 ("00001010",11),("00001001",12),("00001000",13),("00000111",14),("00000110",15),("0000010111",16),("0000010110",17),("0000010101",18),
 ("0000010100",19),("0000010011",20),("0000010010",21),("00000100011",22),("00000100010",23),("00000100001",24),("00000100000",25),
 ("00000011111",26),("00000011110",27),("00000011101",28),("00000011100",29),("00000011011",30),("00000011010",31),("00000011001",32),
 ("00000011000",33),("00000001111",STUFFING),("00000001000",ESCAPE)];
const STUFFING:i32=34;
const ESCAPE:i32=35;
/// What a macroblock has: a step of its own for its coarseness, what it takes from the picture before and after, which of
/// its blocks are given, and whether it stands for itself.
const QUANT:i32=1;
const BEFORE:i32=2;
const AFTER:i32=4;
const PATTERN:i32=8;
const WHOLE:i32=16;
const KINDS:[Codes;3]=[&[("1",WHOLE),("01",WHOLE|QUANT)],
 &[("1",BEFORE|PATTERN),("01",PATTERN),("001",BEFORE),("00011",WHOLE),("00010",BEFORE|PATTERN|QUANT),("00001",PATTERN|QUANT),("000001",WHOLE|QUANT)],
 &[("10",BEFORE|AFTER),("11",BEFORE|AFTER|PATTERN),("010",AFTER),("011",AFTER|PATTERN),("0010",BEFORE),("0011",BEFORE|PATTERN),("00011",WHOLE),
  ("00010",BEFORE|AFTER|PATTERN|QUANT),("000011",BEFORE|PATTERN|QUANT),("000010",AFTER|PATTERN|QUANT),("000001",WHOLE|QUANT)]];
/// Which of the six blocks of a macroblock are given, the first as the highest bit.
const PATTERNS:Codes=&[("111",60),("1101",4),("1100",8),("1011",16),("1010",32),("10011",12),("10010",48),("10001",20),("10000",40),("01111",28),
 ("01110",44),("01101",52),("01100",56),("01011",1),("01010",61),("01001",2),("01000",62),("001111",24),("001110",36),("001101",3),("001100",63),
 ("0010111",5),("0010110",9),("0010101",17),("0010100",33),("0010011",6),("0010010",10),("0010001",18),("0010000",34),("00011111",7),("00011110",11),
 ("00011101",19),("00011100",35),("00011011",13),("00011010",49),("00011001",21),("00011000",41),("00010111",14),("00010110",50),("00010101",22),
 ("00010100",42),("00010011",15),("00010010",51),("00010001",23),("00010000",43),("00001111",25),("00001110",37),("00001101",26),("00001100",38),
 ("00001011",29),("00001010",45),("00001001",53),("00001000",57),("00000111",30),("00000110",46),("00000101",54),("00000100",58),("000000111",31),
 ("000000110",47),("000000101",55),("000000100",59),("000000011",27),("000000010",39)];
/// How far a movement differs from the one before; the sign follows.
const MOVES:Codes=&[("1",0),("01",1),("001",2),("0001",3),("000011",4),("0000101",5),("0000100",6),("0000011",7),("000001011",8),("000001010",9),
 ("000001001",10),("0000010001",11),("0000010000",12),("0000001111",13),("0000001110",14),("0000001101",15),("0000001100",16)];
/// How many bits the difference in brightness and in colour of a block takes.
const SIZES:[Codes;2]=[&[("100",0),("00",1),("01",2),("101",3),("110",4),("1110",5),("11110",6),("111110",7),("1111110",8)],
 &[("00",0),("01",1),("10",2),("110",3),("1110",4),("11110",5),("111110",6),("1111110",7),("11111110",8)]];
/// How many coefficients are nothing before the next and how large that is, as run * 64 + level; the sign follows.
const RUNS:&[(&str,i32,i32)]=&[("11",0,1),("011",1,1),("0100",0,2),("0101",2,1),("00101",0,3),("00111",3,1),("00110",4,1),("000110",1,2),
 ("000111",5,1),("000101",6,1),("000100",7,1),("0000110",0,4),("0000100",2,2),("0000111",8,1),("0000101",9,1),("00100110",0,5),("00100001",0,6),
 ("00100101",1,3),("00100100",3,2),("00100111",10,1),("00100011",11,1),("00100010",12,1),("00100000",13,1),("0000001010",0,7),("0000001100",1,4),
 ("0000001011",2,3),("0000001111",4,2),("0000001001",5,2),("0000001110",14,1),("0000001101",15,1),("0000001000",16,1),("000000011101",0,8),
 ("000000011000",0,9),("000000010011",0,10),("000000010000",0,11),("000000011011",1,5),("000000010100",2,4),("000000011100",3,3),
 ("000000010010",4,3),("000000011110",6,2),("000000010101",7,2),("000000010001",8,2),("000000011111",17,1),("000000011010",18,1),
 ("000000011001",19,1),("000000010111",20,1),("000000010110",21,1),("0000000011010",0,12),("0000000011001",0,13),("0000000011000",0,14),
 ("0000000010111",0,15),("0000000010110",1,6),("0000000010101",1,7),("0000000010100",2,5),("0000000010011",3,4),("0000000010010",5,3),
 ("0000000010001",9,2),("0000000010000",10,2),("0000000011111",22,1),("0000000011110",23,1),("0000000011101",24,1),("0000000011100",25,1),
 ("0000000011011",26,1),("00000000011111",0,16),("00000000011110",0,17),("00000000011101",0,18),("00000000011100",0,19),("00000000011011",0,20),
 ("00000000011010",0,21),("00000000011001",0,22),("00000000011000",0,23),("00000000010111",0,24),("00000000010110",0,25),("00000000010101",0,26),
 ("00000000010100",0,27),("00000000010011",0,28),("00000000010010",0,29),("00000000010001",0,30),("00000000010000",0,31),("000000000011000",0,32),
 ("000000000010111",0,33),("000000000010110",0,34),("000000000010101",0,35),("000000000010100",0,36),("000000000010011",0,37),("000000000010010",0,38),
 ("000000000010001",0,39),("000000000010000",0,40),("000000000011111",1,8),("000000000011110",1,9),("000000000011101",1,10),("000000000011100",1,11),
 ("000000000011011",1,12),("000000000011010",1,13),("000000000011001",1,14),("0000000000010011",1,15),("0000000000010010",1,16),("0000000000010001",1,17),
 ("0000000000010000",1,18),("0000000000010100",6,3),("0000000000011010",11,2),("0000000000011001",12,2),("0000000000011000",13,2),("0000000000010111",14,2),
 ("0000000000010110",15,2),("0000000000010101",16,2),("0000000000011111",27,1),("0000000000011110",28,1),("0000000000011101",29,1),("0000000000011100",30,1),
 ("0000000000011011",31,1)];
/// Two codes without a sign: the end of a block, and a run and level written out.
const DONE:i32=-1;
const SPELT:i32=-2;

const ZIGZAG:[usize;64]=[0,1,8,16,9,2,3,10,17,24,32,25,18,11,4,5,12,19,26,33,40,48,41,34,27,20,13,6,7,14,21,28,35,42,49,56,57,50,43,36,29,22,15,23,30,37,
 44,51,58,59,52,45,38,31,39,46,53,60,61,54,47,55,62,63];
const COARSENESS:[u8;64]=[8,16,19,22,26,27,29,34,16,16,22,24,27,29,34,37,19,22,26,27,29,34,34,38,22,22,26,27,29,34,37,40,22,26,27,29,32,35,40,48,26,27,29,32,35,
 40,48,58,26,27,29,34,38,46,56,69,27,29,35,38,46,56,69,83];
/// Pictures a second, by their number in the head of the film.
const RATES:[f64;8]=[24000.0/1001.0,24.0,25.0,30000.0/1001.0,30.0,50.0,60000.0/1001.0,60.0];

/// The meaning and the length of each code by the bits that follow.
struct Table {bits:u32,entries:Vec<(i16,u8)>}
impl Table {
 fn new<'a>(codes:impl Iterator<Item=(&'a str,i32)>+Clone)->Self{
  let bits=codes.clone().map(|(code,_)|code.len()).max().unwrap_or(0) as u32;
  let mut entries=vec![(0,0);1<<bits];
  for (code,meaning) in codes {
   let rest=bits-code.len() as u32;
   let first=(u32::from_str_radix(code,2).expect("a table of codes")<<rest) as usize;
   entries[first..first+(1<<rest)].fill((meaning as i16,code.len() as u8));
  }
  Self{bits,entries}
 }
}
struct Tables {steps:Table,kinds:[Table;3],patterns:Table,moves:Table,sizes:[Table;2],runs:Table,waves:[[f32;8];8]}
fn tables()->&'static Tables{
 static TABLES:OnceLock<Tables>=OnceLock::new();
 TABLES.get_or_init(||{
  let table=|codes:Codes|Table::new(codes.iter().copied());
  Tables{steps:table(STEPS),kinds:KINDS.map(table),patterns:table(PATTERNS),moves:table(MOVES),sizes:SIZES.map(table),
   runs:Table::new(RUNS.iter().map(|&(code,run,level)|(code,run*64+level)).chain([("10",DONE),("000001",SPELT)])),
   waves:std::array::from_fn(|x|std::array::from_fn(|u|{
    let half=if u==0{0.5f32.sqrt()}else{1.0};
    half/2.0*((2*x+1) as f32*u as f32*std::f32::consts::PI/16.0).cos()
   }))}
 })
}

struct Bits {bytes:Vec<u8>,at:usize}
impl Bits {
 /// The next bits without taking them, 24 at most. Behind the end all is nothing.
 fn peek(&self,count:u32)->u32{
  let from=self.at/8;
  let four=self.bytes.get(from..from+4).map_or_else(||std::array::from_fn(|i|self.bytes.get(from+i).copied().unwrap_or(0)),|four|[four[0],four[1],four[2],four[3]]);
  if count==0{0}else{u32::from_be_bytes(four)<<(self.at%8)>>(32-count)}
 }
 fn take(&mut self,count:u32)->u32{let bits=self.peek(count);self.at+=count as usize;bits}
 fn code(&mut self,table:&Table)->Option<i32>{
  let (meaning,length)=table.entries[self.peek(table.bits) as usize];
  self.at+=usize::from(length);
  (length>0).then_some(meaning.into())
 }
 /// Goes to the next start code and gives its number.
 fn start(&mut self)->Option<u8>{
  let from=self.at.div_ceil(8);
  let found=from+self.bytes.get(from..)?.windows(3).position(|three|three==[0,0,1])?+3;
  self.at=(found+1)*8;
  self.bytes.get(found).copied()
 }
}

/// A picture as brightness and two colours, those of half the size, all in whole macroblocks.
#[derive(Clone,Default)]
struct Planes {planes:[Vec<u8>;3],widths:[usize;3]}
impl Planes {
 fn new(across:usize,down:usize)->Self{
  Self{planes:[vec![0;across*down*256],vec![128;across*down*64],vec![128;across*down*64]],widths:[across*16,across*8,across*8]}
 }
}

/// A film that is played picture by picture.
pub struct Film {bits:Bits,pub width:usize,pub height:usize,pub rate:f64,
 across:usize,down:usize,coarse:[[u8;64];2],
 /// The two pictures others are made from, the older first, and one nothing is made from.
 pictures:[Planes;3],
 /// Which of them is to be seen, how many of the first two are there, and whether the last one was handed out.
 shown:usize,ready:usize,over:bool,
 /// The number of a start code that was read but belongs to what comes next.
 ahead:Option<u8>}
/// Where the parts of a macroblock come from: the movement of the picture before and after, in halves of a pixel.
#[derive(Clone,Copy,Default)]
struct Moves {of:[[i32;2];2],from:i32}

impl Film {
 /// Takes the track of pictures of a film.
 pub fn new(track:Vec<u8>)->Option<Self>{
  let mut film=Self{bits:Bits{bytes:track,at:0},width:0,height:0,rate:0.0,across:0,down:0,coarse:[COARSENESS,[16;64]],pictures:Default::default(),shown:0,ready:0,over:false,ahead:None};
  while film.bits.start()?!=0xb3{}
  film.head()?;
  Some(film)
 }
 fn head(&mut self)->Option<()>{
  let (width,height)=(self.bits.take(12) as usize,self.bits.take(12) as usize);
  self.bits.take(4);
  self.rate=*RATES.get((self.bits.take(4) as usize).checked_sub(1)?)?;
  self.bits.take(18+1);
  self.bits.take(10+1);
  for (which,usual) in [COARSENESS,[16;64]].into_iter().enumerate() {
   self.coarse[which]=usual;
   if self.bits.take(1)==1{for at in ZIGZAG{self.coarse[which][at]=self.bits.take(8) as u8;}}
  }
  if width==0||height==0{return None;}
  if (width,height)!=(self.width,self.height) {
   (self.width,self.height,self.across,self.down)=(width,height,width.div_ceil(16),height.div_ceil(16));
   self.pictures=std::array::from_fn(|_|Planes::new(self.across,self.down));
   self.ready=0;
  }
  Some(())
 }
 /// Goes on to the next picture. Without one the film is over, and the last picture stays.
 pub fn next(&mut self)->bool{
  while let Some(code)=self.ahead.take().or_else(||self.bits.start()) {
   match code {
    0xb3=>if self.head().is_none(){break;},
    0=>{
     self.bits.take(10);
     let kind=self.bits.take(3) as usize;
     self.bits.take(16);
     let mut reach=[(false,1);2];
     for reach in reach.iter_mut().take(kind.saturating_sub(1)){*reach=(self.bits.take(1)==1,self.bits.take(3));}
     // One that others are made from is kept back until those between it and the one before have been shown.
     let into=match kind {
      1|2=>{self.pictures.swap(0,1);self.ready=(self.ready+1).min(2);1},
      3 if self.ready==2=>2,
      _=>continue,
     };
     let mut picture=std::mem::take(&mut self.pictures[into]);
     if picture.planes[0].is_empty(){picture=Planes::new(self.across,self.down);}
     loop {
      let Some(code)=self.bits.start() else{break};
      if (1..=0xaf).contains(&code){self.slice(&mut picture,usize::from(code)-1,kind,&reach);}
      else if code!=0xb2&&code!=0xb5{self.ahead=Some(code);break;}
     }
     self.pictures[into]=picture;
     if kind==3{self.shown=2;return true;}
     if self.ready==2{self.shown=0;return true;}
    },
    _=>{},
   }
  }
  let left=!self.over&&self.ready>0;
  if left{(self.over,self.shown)=(true,1);}
  left
 }
 /// A band of macroblocks. What is damaged ends it, and the next one starts afresh.
 fn slice(&mut self,picture:&mut Planes,row:usize,kind:usize,reach:&[(bool,u32);2])->Option<()>{
  let tables=tables();
  let mut coarse=self.bits.take(5) as i32;
  while self.bits.take(1)==1{self.bits.take(8);}
  let (mut at,mut first)=((row*self.across) as i64-1,true);
  let (mut moves,mut flat)=(Moves::default(),[1024;3]);
  while self.bits.peek(23)!=0 {
   let mut step=0;
   loop {
    match self.bits.code(&tables.steps)? {STUFFING=>{},ESCAPE=>step+=33,more=>{step+=more;break;}}
   }
   // Those left out are as the picture before or, between two pictures, move as the one before them.
   if !first&&step>1 {
    flat=[1024;3];
    if kind==2{moves=Moves::default();}
    let as_before=if kind==2{Moves{from:BEFORE,..moves}}else{moves};
    for left_out in 1..step{self.borrow(picture,usize::try_from(at+i64::from(left_out)).ok()?,&as_before,reach)?;}
   }
   first=false;
   at+=i64::from(step);
   let place=usize::try_from(at).ok().filter(|&place|place<self.across*self.down)?;
   let has=self.bits.code(tables.kinds.get(kind.checked_sub(1)?)?)?;
   if has&QUANT!=0{coarse=self.bits.take(5) as i32;}
   for (side,&(_,range)) in reach.iter().enumerate().filter(|(side,_)|has&BEFORE<<side!=0) {
    for axis in 0..2{moves.of[side][axis]=self.moved(moves.of[side][axis],range)?;}
   }
   let given=if has&PATTERN!=0{self.bits.code(&tables.patterns)?}else if has&WHOLE!=0{63}else{0};
   if has&WHOLE!=0{moves=Moves::default();}else {
    flat=[1024;3];
    if kind==2&&has&BEFORE==0{moves=Moves::default();}
    moves.from=if kind==2{BEFORE}else{has&(BEFORE|AFTER)};
    self.borrow(picture,place,&moves,reach)?;
   }
   for block in (0..6).filter(|block|given&32>>block!=0) {
    let plane=if block<4{0}else{block-3};
    let values=self.block((has&WHOLE!=0).then_some(&mut flat[plane]),plane,coarse)?;
    let width=picture.widths[plane];
    let (x,y)=(place%self.across,place/self.across);
    let corner=if block<4{(y*16+block/2*8)*width+x*16+block%2*8}else{y*8*width+x*8};
    for (line,values) in values.chunks_exact(8).enumerate() {
     for (pixel,&value) in picture.planes[plane][corner+line*width..][..8].iter_mut().zip(values) {
      let under=if has&WHOLE!=0{0.0}else{f32::from(*pixel)};
      *pixel=(under+value).round_ties_even() as u8;
     }
    }
   }
  }
  Some(())
 }
 /// One direction of a movement, from what it was before and how far it reaches.
 fn moved(&mut self,before:i32,range:u32)->Option<i32>{
  let far=self.bits.code(&tables().moves)?;
  if far==0{return Some(before);}
  let back=self.bits.take(1)==1;
  let fine=range.checked_sub(1)?;
  let by=((far-1)<<fine)+self.bits.take(fine) as i32+1;
  let turn=16<<fine;
  Some((before+if back{-by}else{by}+turn).rem_euclid(2*turn)-turn)
 }
 /// The 64 values of a block. `flat` is the evenness of the one before, for a block that stands for itself.
 fn block(&mut self,flat:Option<&mut i32>,plane:usize,coarse:i32)->Option<[f32;64]>{
  let tables=tables();
  let whole=flat.is_some();
  let mut waves=[0.0f32;64];
  let mut at=0;
  if let Some(flat)=flat {
   let size=self.bits.code(&tables.sizes[plane.min(1)])? as u32;
   if size>0 {
    let by=self.bits.take(size) as i32;
    *flat+=8*if by>>(size-1)==1{by}else{by+1-(1<<size)};
   }
   waves[0]=*flat as f32;
   at=1;
  }
  loop {
   // The first of a block that does not stand for itself cannot be the end, which frees a shorter code.
   let code=if at==0&&self.bits.peek(1)==1{self.bits.take(1);1}else{self.bits.code(&tables.runs)?};
   let (run,level)=match code {
    DONE=>break,
    SPELT=>{
     let run=self.bits.take(6);
     let level=match self.bits.take(8) as u8 as i8 {0=>self.bits.take(8) as i32,-128=>self.bits.take(8) as i32-256,level=>level.into()};
     (run as usize,level)
    },
    code=>((code/64) as usize,if self.bits.take(1)==1{-(code%64)}else{code%64}),
   };
   at+=run;
   let &place=ZIGZAG.get(at)?;
   at+=1;
   let value=(2*level+if whole{0}else{level.signum()})*coarse*i32::from(self.coarse[usize::from(!whole)][place])/16;
   // All are made odd, towards nothing, so that no two decoders drift apart.
   waves[place]=(if value%2==0{value-value.signum()}else{value}).clamp(-2048,2047) as f32;
  }
  Some(unfold(&waves,&tables.waves))
 }
 /// Fills a macroblock from the pictures it is made from.
 fn borrow(&self,picture:&mut Planes,place:usize,moves:&Moves,reach:&[(bool,u32);2])->Option<()>{
  if place>=self.across*self.down{return None;}
  let mut mixed=false;
  // The newer of the two kept is the one after, unless a picture is made that will itself be kept.
  let sides:[&Planes;2]=if self.pictures[1].planes[0].is_empty(){[&self.pictures[0],&self.pictures[0]]}else{[&self.pictures[0],&self.pictures[1]]};
  for side in (0..2).filter(|side|moves.from&BEFORE<<side!=0) {
   let by=moves.of[side].map(|by|if reach[side].0{by*2}else{by});
   for plane in 0..3 {
    let (size,by)=if plane==0{(16,by)}else{(8,by.map(|by|by/2))};
    let width=picture.widths[plane];
    let (from,into)=(&sides[side].planes[plane],&mut picture.planes[plane]);
    let height=from.len()/width.max(1);
    let (x,y)=((place%self.across*size) as i32,(place/self.across*size) as i32);
    // A picture of a single macroblock has no pixel to go halfway to.
    let (half_x,half_y)=(((by[0]&1) as usize).min(width-size),((by[1]&1) as usize).min(height-size));
    let left=(x+(by[0]>>1)).clamp(0,(width-size-half_x) as i32) as usize;
    let top=(y+(by[1]>>1)).clamp(0,(height-size-half_y) as i32) as usize;
    for line in 0..size {
     let row=&from[(top+line)*width+left..][..size+half_x];
     let below=&from[(top+line+half_y)*width+left..][..size+half_x];
     let into=&mut into[(y as usize+line)*width+x as usize..][..size];
     for (i,pixel) in into.iter_mut().enumerate() {
      let four=|row:&[u8]|u16::from(row[i])+u16::from(row[i+half_x]);
      let value=match (half_x,half_y) {(0,0)=>u16::from(row[i]),(1,1)=>(four(row)+four(below)+2)/4,_=>(u16::from(row[i])+u16::from(below[i+half_x])+1)/2};
      *pixel=if mixed{((u16::from(*pixel)+value+1)/2) as u8}else{value as u8};
     }
    }
   }
   mixed=true;
  }
  Some(())
 }
 /// The picture to be seen, as red, green, blue and opacity.
 pub fn rgba(&self)->Vec<u8>{
  let Planes{planes:[light,blue,red],widths}=&self.pictures[self.shown];
  let mut pixels=Vec::with_capacity(self.width*self.height*4);
  for y in 0..self.height {
   for x in 0..self.width {
    let colour=|plane:&[u8]|f32::from(plane[y/2*widths[1]+x/2])-128.0;
    let (light,blue,red)=((f32::from(light[y*widths[0]+x])-16.0)*255.0/219.0,colour(blue),colour(red));
    pixels.extend([light+1.596*red,light-0.392*blue-0.813*red,light+2.017*blue].map(|value|value.round() as u8));
    pixels.push(255);
   }
  }
  pixels
 }
}
/// The values a block of waves stands for.
fn unfold(waves:&[f32;64],shape:&[[f32;8];8])->[f32;64]{
 let (mut across,mut values)=([0.0f32;64],[0.0f32;64]);
 for v in (0..8).filter(|v|waves[v*8..v*8+8].iter().any(|&wave|wave!=0.0)) {
  for x in 0..8{across[v*8+x]=(0..8).map(|u|waves[v*8+u]*shape[x][u]).sum();}
 }
 for y in 0..8 {
  for v in 0..8{for x in 0..8{values[y*8+x]+=across[v*8+x]*shape[y][v];}}
 }
 values
}

#[cfg(test)]
mod tests {
 use super::*;
 /// A start code and the bits behind it, filled up to whole bytes.
 fn part(code:u8,bits:&str)->Vec<u8>{
  let bits:Vec<u8>=bits.bytes().filter(|bit|*bit!=b' ').map(|bit|bit-b'0').collect();
  [0,0,1,code].into_iter().chain(bits.chunks(8).map(|eight|eight.iter().enumerate().fold(0,|byte,(i,bit)|byte|bit<<(7-i)))).collect()
 }
 #[test] fn pictures_are_made_from_those_before_and_after(){
  // Two macroblocks, 25 pictures a second.
  let head=part(0xb3,&format!("{:012b} {:012b} 0001 0011 {} 1 {} 0 0 0",32,16,"1".repeat(18),"0".repeat(10)));
  let picture=|kind:u8,reach:&str|part(0,&format!("0000000000 {kind:03b} {} {reach} 0","1".repeat(16)));
  // Brightness 144 on the left and 128 on the right, without colour.
  let whole=part(1,"00001 0  1 1 1110 10000 10 100 10 100 10 100 10 00 10 00 10  1 1 1110 01111 10 100 10 100 10 100 10 00 10 00 10");
  // The left one comes from 4 pixels further to the right, the right one stays.
  let moved=part(1,"00001 0  1 001 000001011 0 1  1 001 000001011 1 1");
  // Halfway between the two.
  let mixed=part(1,"00001 0  1 10 1 1 1 1  1 10 1 1 1 1");
  let track=[head,picture(1,""),whole,picture(2,"0 001"),moved,picture(3,"0 001 0 001"),mixed,part(0xb7,"")].concat();
  let mut film=Film::new(track.clone()).unwrap();
  assert_eq!((film.width,film.height,film.rate),(32,16,25.0));
  let mut seen=Vec::new();
  while film.next(){let pixels=film.rgba();seen.push([0,11,12,16,31].map(|x|pixels[(5*32+x)*4]));}
  assert_eq!(seen,[[149,149,149,130,130],[149,149,140,130,130],[149,149,130,130,130]]);
  // Whatever is broken in it, it comes to an end.
  for at in 12..track.len(){for bit in 0..8 {
   let mut broken=track.clone();
   broken[at]^=1<<bit;
   if let Some(mut film)=Film::new(broken){while film.next(){film.rgba();}}
  }}
 }
}
