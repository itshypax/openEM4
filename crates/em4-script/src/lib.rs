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
/// before the text; `None` is returned for files that are not text at all, such as the game's
/// packed `.pscript` files.
pub fn source(bytes:&[u8])->Option<String>{
 let start=if bytes.first()==Some(&0x12){bytes.iter().take(256).rposition(|&b|b<9).map_or(0,|i|i+1)}else{0};
 let body=&bytes[start..];
 if body.iter().any(|&b|b<9||(14..32).contains(&b)){return None;}
 Some(body.iter().map(|&b|b as char).collect())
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
 }
}
