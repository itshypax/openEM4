//! A map that loads behind the menu. It is a program of its own whose window stays hidden until the menu wants it. The two
//! talk over a line on this computer: the map says how far it is, the menu says once that it may show itself.
use std::{env,io::{self,ErrorKind,Read,Write},net::{Ipv4Addr,TcpListener,TcpStream},path::{Path,PathBuf},process::{Child,Command}};

/// The side of the menu.
pub struct Behind {pub map:PathBuf,pub game:Option<PathBuf>,pub challenge:bool,
 /// Whether it is the game of somebody else.
 pub joins:bool,child:Child,listener:TcpListener,line:Option<TcpStream>,shown:bool,
 /// How much of it is loaded, in percent.
 pub far:u8}
impl Behind {
 /// Starts to load a map, with a saved game of it if there is one, and what comes with a transport plane. `joins` has the address of
 /// a host, the name of the player and the password.
 pub fn load(map:&Path,game:Option<&Path>,challenge:bool,cargo:Option<&[String]>,joins:Option<[&str;3]>)->io::Result<Self>{
  let listener=TcpListener::bind((Ipv4Addr::LOCALHOST,0))?;
  listener.set_nonblocking(true)?;
  let port=listener.local_addr()?.port().to_string();
  let child=Command::new(env::current_exe()?).args(crate::menu::arguments(env::args().skip(1),Some(map),game)).args(["--held",&port]).args(challenge.then_some("--challenge"))
   .args(joins.into_iter().flat_map(|[address,name,_]|["--join",address,"--name",name])).envs(joins.map(|[_,_,word]|(crate::coop::PASSWORD,word)))
   .args(cargo.into_iter().flat_map(|cargo|["--cargo".to_string(),cargo.join(",")])).spawn()?;
  Ok(Behind{map:map.into(),game:game.map(Path::to_path_buf),challenge,joins:joins.is_some(),child,listener,line:None,shown:false,far:0})
 }
 /// Shows the map if it is loaded. An error means that it never will be.
 pub fn show(&mut self)->io::Result<bool>{
  let over=self.child.try_wait()?;
  if self.line.is_none(){self.line=answered(self.listener.accept().and_then(|(line,_)|line.set_nonblocking(true).map(|()|line)))?;}
  if let Some(line)=&mut self.line {
   let mut said=[0;512];
   if let Some(count)=answered(line.read(&mut said))? {
    let said=&said[..count];
    if let Some(at)=said.iter().position(|&byte|byte==REFUSED){return Err(io::Error::other(String::from_utf8_lossy(&said[at+1..]).into_owned()));}
    self.far=said.last().copied().unwrap_or(self.far);
   }
   if self.far>=DONE&&over.is_none(){line.write_all(&[1])?;self.shown=true;}
  }
  if let Some(status)=over{return Err(io::Error::other(status.to_string()));}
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

/// What the map says once all of it is there.
const DONE:u8=100;
/// What comes before the reason why there will be none.
const REFUSED:u8=101;
/// The side of the map.
pub struct Held(TcpStream);
impl Held {
 /// Calls the menu at this port.
 pub fn new(port:u16)->io::Result<Self>{
  let line=TcpStream::connect((Ipv4Addr::LOCALHOST,port))?;
  line.set_nodelay(true)?;
  Ok(Held(line))
 }
 /// Tells the menu why the map does not open.
 pub fn refuse(mut self,why:&str)->io::Result<()>{self.0.write_all(&[&[REFUSED],why.as_bytes()].concat())}
 /// Gives what tells the menu how much is loaded, from 0 to 1.
 pub fn teller(&self)->io::Result<impl FnMut(f32)+Send>{
  let (mut line,mut told)=(self.0.try_clone()?,0);
  Ok(move |share:f32|{
   let far=((share*100.0) as u8).min(DONE-1);
   // Nobody is there to read it any more once the menu is gone, which `wanted` finds out.
   if far>told{told=far;let _=line.write_all(&[far]);}
  })
 }
 /// Tells the menu that the map is loaded.
 pub fn loaded(mut self)->io::Result<Self>{
  self.0.write_all(&[DONE])?;
  self.0.set_nonblocking(true)?;
  Ok(self)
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
   let map=Held::new(menu.local_addr().unwrap().port()).unwrap();
   let mut tell=map.teller().unwrap();
   for share in [0.0,0.3,0.301,1.0]{tell(share);}
   let mut map=map.loaded().unwrap();
   let (mut line,_)=menu.accept().unwrap();
   let mut said=[0;3];
   line.read_exact(&mut said).unwrap();
   assert_eq!(said,[30,99,DONE]);
   assert_eq!(map.wanted(),None);
   if wanted{line.write_all(&[1]).unwrap();}
   drop(line);
   let since=Instant::now();
   let said=loop {if let Some(said)=map.wanted(){break said;}assert!(since.elapsed()<Duration::from_secs(10));thread::sleep(Duration::from_millis(1));};
   assert_eq!(said,wanted);
  }
 }
}
