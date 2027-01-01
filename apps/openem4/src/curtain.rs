//! A map that loads behind the menu. It is a program of its own whose window stays hidden until the menu wants it. The two
//! talk over a line on this computer: the map says once that it is loaded, the menu says once that it may show itself.
use std::{env,io::{self,ErrorKind,Read,Write},net::{Ipv4Addr,TcpListener,TcpStream},path::{Path,PathBuf},process::{Child,Command}};

/// The side of the menu.
pub struct Behind {pub map:PathBuf,pub game:Option<PathBuf>,pub challenge:bool,child:Child,listener:TcpListener,line:Option<TcpStream>,shown:bool}
impl Behind {
 /// Starts to load a map, with a saved game of it if there is one, and what comes with a transport plane.
 pub fn load(map:&Path,game:Option<&Path>,challenge:bool,cargo:Option<&[String]>)->io::Result<Self>{
  let listener=TcpListener::bind((Ipv4Addr::LOCALHOST,0))?;
  listener.set_nonblocking(true)?;
  let port=listener.local_addr()?.port().to_string();
  let child=Command::new(env::current_exe()?).args(crate::menu::arguments(env::args().skip(1),Some(map),game)).args(["--held",&port]).args(challenge.then_some("--challenge"))
   .args(cargo.into_iter().flat_map(|cargo|["--cargo".to_string(),cargo.join(",")])).spawn()?;
  Ok(Behind{map:map.into(),game:game.map(Path::to_path_buf),challenge,child,listener,line:None,shown:false})
 }
 /// Shows the map if it is loaded. An error means that it never will be.
 pub fn show(&mut self)->io::Result<bool>{
  if let Some(status)=self.child.try_wait()?{return Err(io::Error::other(status.to_string()));}
  if self.line.is_none(){self.line=answered(self.listener.accept().map(|(line,_)|line))?;}
  if let Some(line)=&mut self.line{line.write_all(&[1])?;self.shown=true;}
  Ok(self.shown)
 }
}
impl Drop for Behind {
 fn drop(&mut self){if !self.shown{let _=self.child.kill();let _=self.child.wait();}}
}
/// What came, or nothing if nothing has come yet.
fn answered<T>(came:io::Result<T>)->io::Result<Option<T>>{
 match came {Ok(came)=>Ok(Some(came)),Err(error) if error.kind()==ErrorKind::WouldBlock=>Ok(None),Err(error)=>Err(error)}
}

/// The side of the map.
pub struct Held(TcpStream);
impl Held {
 /// Tells the menu at this port that the map is loaded.
 pub fn loaded(port:u16)->io::Result<Self>{
  let line=TcpStream::connect((Ipv4Addr::LOCALHOST,port))?;
  line.set_nonblocking(true)?;
  Ok(Held(line))
 }
 /// Whether the menu wants to see the map. Nothing while it has not said so, and no once it is gone.
 pub fn wanted(&mut self)->Option<bool>{
  match answered(self.0.read(&mut [0])) {Ok(None)=>None,Ok(Some(count))=>Some(count>0),Err(_)=>Some(false)}
 }
}

#[cfg(test)]
mod tests {
 use super::*;
 use std::{thread,time::{Duration,Instant}};
 #[test] fn a_held_map_waits_until_it_is_wanted_or_the_menu_is_gone(){
  for wanted in [true,false] {
   let menu=TcpListener::bind((Ipv4Addr::LOCALHOST,0)).unwrap();
   let mut map=Held::loaded(menu.local_addr().unwrap().port()).unwrap();
   let (mut line,_)=menu.accept().unwrap();
   assert_eq!(map.wanted(),None);
   if wanted{line.write_all(&[1]).unwrap();}
   drop(line);
   let since=Instant::now();
   let said=loop {if let Some(said)=map.wanted(){break said;}assert!(since.elapsed()<Duration::from_secs(10));thread::sleep(Duration::from_millis(1));};
   assert_eq!(said,wanted);
  }
 }
}
