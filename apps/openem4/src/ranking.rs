//! The best results of the challenge, kept for each map on this computer.
use std::{fs,io,path::{Path,PathBuf}};
use serde::{Deserialize,Serialize};
use crate::menu;

/// How many the window of the game has rows for.
const ROWS:usize=10;
#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
pub struct Rank {pub name:String,pub points:i64,pub seconds:u32,pub day:String}
#[derive(Default)]
pub struct Ranks {file:Option<PathBuf>,pub best:Vec<Rank>}
impl Ranks {
 pub fn of(map:&Path)->Ranks{Ranks::read(menu::shelf(map).map(|(folder,name)|folder.join(format!("{name}.ranks"))))}
 fn read(file:Option<PathBuf>)->Ranks{
  let best=file.as_ref().and_then(|file|serde_json::from_slice(&fs::read(file).ok()?).ok()).unwrap_or_default();
  Ranks{file,best}
 }
 /// Which row a result gets, if it is good enough for one. Of two that are alike the first stays ahead.
 pub fn place(&self,points:i64)->Option<usize>{Some(self.best.iter().filter(|rank|rank.points>=points).count()).filter(|&row|points>0&&row<ROWS)}
 pub fn enter(&mut self,rank:Rank)->io::Result<Option<usize>>{
  let Some(row)=self.place(rank.points) else{return Ok(None)};
  self.best.insert(row,rank);
  self.best.truncate(ROWS);
  if let Some(file)=&self.file {
   if let Some(folder)=file.parent(){fs::create_dir_all(folder)?;}
   fs::write(file,serde_json::to_vec(&self.best)?)?;
  }
  Ok(Some(row))
 }
}

#[cfg(test)]
mod tests {
 use super::*;
 #[test] fn the_ten_best_are_kept_in_order(){
  let file=std::env::temp_dir().join(format!("openem4-ranks-{}",std::process::id())).join("freeplay.ranks");
  let rank=|name:&str,points|Rank{name:name.into(),points,seconds:61,day:"01.01.2027".into()};
  let mut ranks=Ranks::read(Some(file.clone()));
  assert_eq!((ranks.place(0),ranks.enter(rank("a",50)).unwrap(),ranks.enter(rank("b",90)).unwrap(),ranks.enter(rank("c",50)).unwrap()),(None,Some(0),Some(0),Some(2)));
  for more in 0..8{ranks.enter(rank("d",60+more)).unwrap();}
  let kept=Ranks::read(Some(file.clone()));
  assert_eq!((kept.best.len(),kept.best[0].name.as_str(),kept.best[9].name.as_str(),kept.place(50),kept.place(51)),(10,"b","a",None,Some(9)));
  assert_eq!(kept.best,ranks.best);
  fs::remove_dir_all(file.parent().unwrap()).unwrap();
 }
}
