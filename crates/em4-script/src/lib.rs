//! Reads the scripts of EMERGENCY 4: the game's own under `Data/Scripts` and those of mods.
//! They are written in the part of C++ that the game's interpreter takes.
pub mod ast;
pub mod interp;
pub mod lex;
pub mod parse;

#[derive(Debug,Clone,PartialEq)]
pub struct Error {pub line:u32,pub message:String}
impl std::fmt::Display for Error {
 fn fmt(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{write!(f,"line {}: {}",self.line,self.message)}
}
impl std::error::Error for Error {}

/// The text of a script file. Scripts are stored one byte per character. Some mods put a short
/// binary header in front, which starts with the byte 0x12 and ends with the last control byte
/// before the text; `None` is returned for files that are not text at all, such as packed ones.
pub fn source(bytes:&[u8])->Option<String>{
 let start=if let Some(start)=read_before(bytes){start}else if bytes.first()==Some(&0x12){bytes.iter().take(256).rposition(|&b|b<9).map_or(0,|i|i+1)}else{0};
 let body=&bytes[start..];
 if body.iter().any(|&b|b<9||(14..32).contains(&b)){return None;}
 Some(body.iter().map(|&b|b as char).collect())
}

/// Where the text starts in a script the game has read once: ahead of it are a checksum, the file it came from and its
/// namespace, each with its length, and the length of the text, which is wrong in scripts
/// a mod changed afterwards.
fn read_before(bytes:&[u8])->Option<usize>{
 let word=|at:usize|Some(u32::from_le_bytes(bytes.get(at..at+4)?.try_into().ok()?) as usize);
 let mut at=4;
 for _ in 0..2{at+=4+word(at).filter(|length|*length<512)?;}
 word(at).map(|_|at+4)
}

/// A script as read: its declarations in the order they are written, and what could not be read.
#[derive(Debug)]
pub struct Script {
 pub items:Vec<ast::Item>,
 /// One entry for each declaration that was passed over and each function whose body is `Broken`.
 pub warnings:Vec<Error>,
}

/// Reads a script. Only text that cannot be split into tokens at all is an error; a declaration
/// that makes no sense is passed over with a warning, as the game does until it is used.
pub fn parse(source:&str)->Result<Script,Error>{
 let mut parser=parse::Parser::new(lex::tokens(source)?);
 let items=parser.file();
 Ok(Script{items,warnings:parser.warnings})
}

#[cfg(test)]
mod tests {
 use super::*;
 #[test] fn a_header_is_skipped_and_packed_files_are_refused(){
  let mut bytes=b"\x12\x12\x12\x12\x12\0\0\0[longpath]d1\0\0\0_Aimd1\x12\0\0".to_vec();
  bytes.extend_from_slice(b"namespace Aim { }");
  assert_eq!(source(&bytes).as_deref(),Some("namespace Aim { }"));
  assert_eq!(source(b"int a;\r\n").as_deref(),Some("int a;\r\n"));
  assert_eq!(source(&[0xd3,0xc0,0x01,0x02,0x7f]),None);
  let mut kept=vec![0xf7,3,14,1];
  for part in ["mod:a.script6b14","_a6b14","int a;"]{kept.extend((part.len() as u32).to_le_bytes());kept.extend(part.bytes());}
  assert_eq!(source(&kept).as_deref(),Some("int a;"));
  kept.push(b' ');
  assert_eq!(source(&kept).as_deref(),Some("int a; "));
  kept.truncate(20);
  assert_eq!(source(&kept),None);
 }
}
