//! Bounded DDS CPU decoder for preview tools: BC1/BC2/BC3 (DXT1/3/5) and uncompressed 24/32 bit.
use std::io::{self, ErrorKind};
#[derive(Debug,Clone)]
pub struct RgbaImage { pub width:u32,pub height:u32,pub pixels:Vec<u8> }
fn bad(message:&str)->io::Error { io::Error::new(ErrorKind::InvalidData,message.to_owned()) }
fn le16(b:&[u8])->u16 {u16::from_le_bytes([b[0],b[1]])}
fn le32(b:&[u8])->u32 {u32::from_le_bytes([b[0],b[1],b[2],b[3]])}
fn rgb565(c:u16)->[u8;3] {
 let r=((c>>11)&31) as u32;let g=((c>>5)&63) as u32;let b=(c&31) as u32;
 [((r*255+15)/31) as u8,((g*255+31)/63) as u8,((b*255+15)/31) as u8]
}
fn colors(block:&[u8], allow_transparent:bool)->[[u8;4];4] {
 let c0=le16(&block[0..2]);let c1=le16(&block[2..4]);
 let a=rgb565(c0);let b=rgb565(c1);
 let mut p=[[0;4];4];p[0]=[a[0],a[1],a[2],255];p[1]=[b[0],b[1],b[2],255];
 if c0>c1 || !allow_transparent {
  for i in 0..3 { p[2][i]=((2*a[i] as u16+b[i] as u16)/3) as u8;p[3][i]=((a[i] as u16+2*b[i] as u16)/3) as u8; }
  p[2][3]=255;p[3][3]=255;
 } else {
  for i in 0..3 {p[2][i]=((a[i] as u16+b[i] as u16)/2) as u8;}
  p[2][3]=255;
 }
 p
}
/// The blocks of a picture as a graphics card reads them: 1, 2 or 3 for BC1 to BC3, and every size from the whole down to one pixel.
#[derive(Debug,Clone,PartialEq)]
pub struct Blocks { pub width:u32,pub height:u32,pub kind:u8,pub levels:Vec<Vec<u8>> }
/// `None` for a picture that is not made of blocks or does not bring all of its sizes.
pub fn blocks(bytes:&[u8])->Option<Blocks> {
 if bytes.len()<128||!bytes.starts_with(b"DDS ")||le32(&bytes[80..84])&4==0 {return None;}
 let (height,width,brought)=(le32(&bytes[12..16]),le32(&bytes[16..20]),le32(&bytes[28..32]));
 let (kind,size)=match &bytes[84..88] {b"DXT1"=>(1,8usize),b"DXT3"=>(2,16),b"DXT5"=>(3,16),_=>return None};
 let count=32-width.max(height).leading_zeros();
 if width==0||height==0||width%4!=0||height%4!=0||width>16384||height>16384||brought<count {return None;}
 let mut at=128;
 let mut levels=Vec::new();
 for level in 0..count {
  let blocks=|side:u32|(side>>level).max(1).div_ceil(4) as usize;
  let length=blocks(width)*blocks(height)*size;
  levels.push(bytes.get(at..at+length)?.to_vec());
  at+=length;
 }
 Some(Blocks{width,height,kind,levels})
}
pub fn decode_dds(bytes:&[u8])->io::Result<RgbaImage> {
 if bytes.len()<128 || &bytes[..4]!=b"DDS " || le32(&bytes[4..8])!=124 || le32(&bytes[76..80])!=32 {
  return Err(bad("invalid DDS header"));
 }
 let height=le32(&bytes[12..16]);let width=le32(&bytes[16..20]);
 if width==0 || height==0 || width>16384 || height>16384 || (width as u64)*(height as u64)>16_777_216 {
  return Err(bad("DDS texture dimensions exceed preview limits"));
 }
 // DDPF_RGB without DDPF_FOURCC: plain pixels, as many mod textures are saved.
 let flags=le32(&bytes[80..84]);
 if flags&0x40!=0&&flags&4==0 {return uncompressed(bytes,width,height,flags&1!=0);}
 let fourcc=&bytes[84..88];
 let bytes_per_block=match fourcc {b"DXT1"=>8usize,b"DXT3"|b"DXT5"=>16usize,_=>return Err(bad("unsupported DDS FourCC (preview supports DXT1/3/5)"))};
 let bx=(width as usize).div_ceil(4);let by=(height as usize).div_ceil(4);
 let need=bx.checked_mul(by).and_then(|n|n.checked_mul(bytes_per_block)).and_then(|n|n.checked_add(128)).ok_or_else(||bad("overflow"))?;
 if bytes.len()<need {return Err(bad("truncated DDS pixel data"));}
 let mut pixels=vec![0u8;width as usize*height as usize*4];
 for yb in 0..by {for xb in 0..bx {
  let offset=128+(yb*bx+xb)*bytes_per_block;let block=&bytes[offset..offset+bytes_per_block];
  let cb=if bytes_per_block==8 {block} else {&block[8..]};
  let palette=colors(cb,fourcc==b"DXT1");
  let indices=le32(&cb[4..8]);
  let alpha_indices=if fourcc==b"DXT5" {
   let mut v=0u64;for i in 0..6 {v|=(block[2+i] as u64)<<(8*i);}v
  } else {0};
  let mut alpha=[255u8;8];
  if fourcc==b"DXT5" {
   alpha[0]=block[0];alpha[1]=block[1];
   if alpha[0]>alpha[1] {
    for i in 2..8 {alpha[i]=(((8-i) as u16*alpha[0] as u16+(i-1) as u16*alpha[1] as u16)/7) as u8;}
   } else {
    for i in 2..6 {alpha[i]=(((6-i) as u16*alpha[0] as u16+(i-1) as u16*alpha[1] as u16)/5) as u8;}
    alpha[6]=0;alpha[7]=255;
   }
  }
  for py in 0..4usize {for px in 0..4usize {
   let x=xb*4+px;let y=yb*4+py;if x>=width as usize || y>=height as usize {continue;}
   let pi=py*4+px;let mut color=palette[((indices>>(2*pi))&3) as usize];
   if fourcc==b"DXT3" {
    let bits=le16(&block[(py*2)..(py*2+2)]);
    color[3]=(((bits>>(px*4))&15) as u8)*17;
   } else if fourcc==b"DXT5" {
    color[3]=alpha[((alpha_indices>>(3*pi))&7) as usize];
   }
   let dest=(y*width as usize+x)*4;pixels[dest..dest+4].copy_from_slice(&color);
  }}
 }}
 Ok(RgbaImage {width,height,pixels})
}
fn uncompressed(bytes:&[u8],width:u32,height:u32,has_alpha:bool)->io::Result<RgbaImage> {
 let size=match le32(&bytes[88..92]) {24=>3usize,32=>4,_=>return Err(bad("unsupported uncompressed DDS bit depth"))};
 let mut shifts=[0u32;4];
 for (i,shift) in shifts.iter_mut().enumerate() {
  let mask=le32(&bytes[92+i*4..96+i*4]);
  let used=i<3||(has_alpha&&mask!=0);
  // Only whole-byte channels; 16 bit formats such as R5G6B5 do not occur in the game data.
  *shift=if !used {u32::MAX} else if mask.trailing_zeros()%8==0&&mask>>mask.trailing_zeros()==0xff {mask.trailing_zeros()}
   else {return Err(bad("unsupported uncompressed DDS channel layout"))};
 }
 let count=width as usize*height as usize;
 let data=bytes.get(128..128+count*size).ok_or_else(||bad("truncated DDS pixel data"))?;
 let mut pixels=Vec::with_capacity(count*4);
 for texel in data.chunks_exact(size) {
  let value=texel.iter().rev().fold(0u32,|v,&b|v<<8|b as u32);
  for shift in shifts {pixels.push(if shift==u32::MAX {255} else {(value>>shift) as u8});}
 }
 Ok(RgbaImage {width,height,pixels})
}
#[cfg(test)]
mod tests {
 use super::*;
 #[test] fn blocks_come_in_every_size_or_not_at_all() {
  let mut b=fixture(b"DXT1",48);
  b[12..16].copy_from_slice(&8u32.to_le_bytes());b[80..84].copy_from_slice(&4u32.to_le_bytes());
  // 4 x 8, 2 x 4, 1 x 2 and 1 x 1.
  b[28..32].copy_from_slice(&4u32.to_le_bytes());
  let all=blocks(&b).unwrap();
  assert_eq!((all.width,all.height,all.kind,all.levels.iter().map(Vec::len).collect::<Vec<_>>()),(4,8,1,vec![16,8,8,8]));
  b[28..32].copy_from_slice(&1u32.to_le_bytes());
  assert_eq!(blocks(&b),None);
 }
 #[test] fn uncompressed_bgr_and_bgra() {
  for (bits,flags,alpha) in [(24u32,0x40u32,255u8),(32,0x41,7)] {
   let mut b=fixture(&[0;4],16*bits as usize/8);
   b[80..84].copy_from_slice(&flags.to_le_bytes());b[88..92].copy_from_slice(&bits.to_le_bytes());
   for (i,mask) in [0xff0000u32,0xff00,0xff,if bits==32 {0xff000000} else {0}].iter().enumerate() {
    b[92+i*4..96+i*4].copy_from_slice(&mask.to_le_bytes());
   }
   b[128..131].copy_from_slice(&[30,20,10]);b[131]=7;
   assert_eq!(&decode_dds(&b).unwrap().pixels[..4],&[10,20,30,alpha]);
   b.truncate(b.len()-1);assert!(decode_dds(&b).is_err());
  }
 }
 fn fixture(fourcc:&[u8;4],size:usize)->Vec<u8>{
  let mut b=vec![0;128+size];b[0..4].copy_from_slice(b"DDS ");b[4..8].copy_from_slice(&124u32.to_le_bytes());
  b[12..16].copy_from_slice(&4u32.to_le_bytes());b[16..20].copy_from_slice(&4u32.to_le_bytes());
  b[76..80].copy_from_slice(&32u32.to_le_bytes());b[84..88].copy_from_slice(fourcc);b
 }
 #[test] fn bc1_red_block() {
  let mut b=fixture(b"DXT1",8);
  b[128..130].copy_from_slice(&0xf800u16.to_le_bytes());
  let out=decode_dds(&b).unwrap();assert_eq!(&out.pixels[..4], &[255,0,0,255]);
 }
 #[test] fn truncated_fails() {assert!(decode_dds(&fixture(b"DXT5",8)).is_err());}
 #[test] fn unsupported_fails() {assert!(decode_dds(&fixture(b"DX10",16)).is_err());}
}
