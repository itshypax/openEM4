//! Playing together: the host has the game run and tells the others over TCP what changes, they send what they want done.
//! Every message is its length in four bytes and a value in MessagePack.
use std::{collections::{hash_map::RandomState,BTreeSet},hash::{BuildHasher,Hasher},io::{self,Read,Write},net::{Shutdown,TcpListener,TcpStream,ToSocketAddrs},path::{Path,PathBuf},sync::{mpsc::{self,Receiver,Sender,SyncSender,TrySendError},Arc},thread,time::{Duration,Instant}};
use serde::{de::DeserializeOwned,Deserialize,Serialize};
use crate::scripts::{shared::{Mirror,News,Shown},Change,Outcome,Scripts,Stage};

/// Where a game is found if nobody says otherwise.
pub const PORT:u16=24004;
/// Both have to speak the same: it goes up whenever the messages or what is saved of a game change.
const VERSION:u32=3;
/// Where a program that is started finds the word a game is guarded with. Other programs could read it among the arguments.
pub const PASSWORD:&str="OPENEM4_PASSWORD";
/// Most who play along, and how long the names of these and all they ask for may be, in bytes.
const GUESTS:usize=7;
const NAME:usize=24;
const ASKED:usize=64<<10;
/// Most a host sends at once. A whole free play map takes about a tenth of it.
const TOLD:usize=256<<20;
/// Seconds between two news, and how many messages may wait for a guest before he counts as lost.
const PACE:f32=0.1;
const BACKLOG:usize=600;
/// How long to wait for somebody who does not answer.
const PATIENCE:Duration=Duration::from_secs(10);
/// How long a host may take to load his map, how often he says that he is there if nothing else is to be said, and after
/// what silence he counts as gone.
const LOADING:Duration=Duration::from_secs(120);
const BEAT:Duration=Duration::from_secs(2);
const SILENCE:Duration=Duration::from_secs(30);
/// How often and after what pause somebody who lost the host looks for him again.
const TRIES:usize=60;
const PAUSE:Duration=Duration::from_secs(3);

/// Where others in the same network may reach this computer. Nothing is sent to find that out. The way to the internet alone
/// does not tell, as it may lead through a tunnel nobody else is in.
pub fn addresses()->Vec<String>{
 let mut all:Vec<String>=std::env::var("COMPUTERNAME").ok().and_then(|name|(name,0).to_socket_addrs().ok()).into_iter().flatten()
  .map(|address|address.ip()).filter(|ip|ip.is_ipv4()&&!ip.is_loopback()).map(|ip|ip.to_string()).collect();
 all.extend(std::net::UdpSocket::bind("0.0.0.0:0").and_then(|socket|{socket.connect("192.0.2.1:9")?;socket.local_addr()}).map(|address|address.ip().to_string()));
 all.sort();
 all.dedup();
 all
}
/// The map a game is played on: the folder of the game or mod, its file, and what tells it from another version of it.
#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
pub struct Ground {pub mark:String,pub sum:[u8;32]}
impl Ground {
 pub fn of(map:&Path)->io::Result<Self>{
  let mark=crate::menu::mark(map).ok_or(io::ErrorKind::NotFound)?;
  Ok(Self{mark,sum:*blake3::hash(&std::fs::read(map)?).as_bytes()})
 }
}
/// What only the window of the host knows of a vehicle: its name in the list, the incident it was sent to, where it came
/// into service and where it drives.
#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
pub struct Post {pub thing:u64,pub name:String,pub job:Option<[f32;2]>,pub home:[f32;2],pub goal:Option<[f32;2]>}
/// What somebody who plays along asks for.
#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
pub enum Wish {
 /// Which map it is, then that one knows the word, and to join under a name.
 Look(u32),
 Prove([u8;32]),
 Join(String),
 /// These are selected now, and the host is to say what they can do.
 Choose(Vec<u64>),
 /// A command that needs no target, and a click on the map with one or without.
 Order{who:Vec<u64>,command:String},
 Click{who:Vec<u64>,command:Option<String>,vehicles:Vec<u64>,other:Option<u64>,at:[f32;3]},
 /// A vehicle of the catalog by its name and prototype, with its crew, near a place and on to another.
 Call{name:String,prototype:String,crew:Vec<String>,near:[f32;2],to:Option<[f32;2]>},
 Drive{who:u64,to:[f32;2]},
 /// Buys or sells a vehicle of the catalog.
 Trade{name:String,prototype:String,buy:bool},
 /// Somebody is to get out of the vehicle he sits in.
 Out(u64),
}
/// What the host says.
#[derive(Clone,Debug,Serialize,Deserialize)]
pub enum Word {
 /// The map, and what the word is to be mixed with, so that what is sent proves it only this once.
 Ground(Ground,[u8;32]),
 Open,
 Refused(String),
 /// The game as it is saved, then all that belongs to it and after that what changes.
 #[serde(with="bytes")]
 Game(Vec<u8>),
 News(News),
 Posts(Vec<Post>),
 Offers(Vec<u64>,Vec<(String,bool)>),
 Told(String),
 Held(bool),
 Ended(Option<Outcome>),
}
/// A saved game is written as one piece, not number by number.
mod bytes {
 use serde::{Deserializer,Serializer};
 pub fn serialize<S:Serializer>(bytes:&[u8],to:S)->Result<S::Ok,S::Error>{to.serialize_bytes(bytes)}
 pub fn deserialize<'de,D:Deserializer<'de>>(from:D)->Result<Vec<u8>,D::Error>{
  struct Bytes;
  impl serde::de::Visitor<'_> for Bytes {
   type Value=Vec<u8>;
   fn expecting(&self,to:&mut std::fmt::Formatter)->std::fmt::Result{to.write_str("bytes")}
   fn visit_bytes<E>(self,bytes:&[u8])->Result<Vec<u8>,E>{Ok(bytes.to_vec())}
   fn visit_byte_buf<E>(self,bytes:Vec<u8>)->Result<Vec<u8>,E>{Ok(bytes)}
  }
  from.deserialize_byte_buf(Bytes)
 }
}

fn packed(value:&impl Serialize)->io::Result<Arc<[u8]>>{
 let bytes=rmp_serde::to_vec(value).map_err(io::Error::other)?;
 let long=u32::try_from(bytes.len()).map_err(io::Error::other)?;
 Ok([&long.to_be_bytes()[..],&bytes].concat().into())
}
fn receive<T:DeserializeOwned>(from:&mut impl Read,most:usize)->io::Result<T>{
 let mut long=[0;4];
 from.read_exact(&mut long)?;
 let long=u32::from_be_bytes(long) as usize;
 if long>most{return Err(io::Error::other(format!("a message of {long} bytes is too long")));}
 // Read as it comes: who only says it is long does not get the room for it.
 let mut bytes=Vec::new();
 if from.take(long as u64).read_to_end(&mut bytes)?<long{return Err(io::ErrorKind::UnexpectedEof.into());}
 rmp_serde::from_slice(&bytes).map_err(io::Error::other)
}
/// The name of a player as the others read it.
fn plain(name:&str)->String{
 let name:String=name.trim().chars().filter(|c|!c.is_control()).take(NAME).collect();
 if name.is_empty(){"Mitspieler".into()}else{name}
}

/// What proves that somebody knows the word without saying it.
fn proof(salt:&[u8;32],word:&str)->blake3::Hash{blake3::keyed_hash(salt,word.trim().as_bytes())}
fn salt()->[u8;32]{
 let mut mixed=blake3::Hasher::new();
 for _ in 0..4{mixed.update(&RandomState::new().build_hasher().finish().to_le_bytes());}
 *mixed.finalize().as_bytes()
}

enum Heard {Joined(String,SyncSender<Arc<[u8]>>,TcpStream),Said(Wish),Left}
/// Answers one who has connected until he leaves.
// shortcut: a wrong word costs a second, but nothing keeps anybody from trying many at once, and what is played can be read on the way; encrypt it if games are open to the internet for long.
fn attend(mut stream:TcpStream,number:u32,ground:&Ground,word:&str,to:&Sender<(u32,Heard)>)->io::Result<()>{
 stream.set_nodelay(true)?;
 stream.set_read_timeout(Some(PATIENCE))?;
 stream.set_write_timeout(Some(PATIENCE))?;
 let Wish::Look(version)=receive(&mut stream,ASKED)? else{return Ok(())};
 if version!=VERSION{return stream.write_all(&packed(&Word::Refused("Der Gastgeber hat eine andere Version von openEM4.".into()))?);}
 let salt=salt();
 stream.write_all(&packed(&Word::Ground(ground.clone(),salt))?)?;
 let Wish::Prove(proven)=receive(&mut stream,ASKED)? else{return Ok(())};
 if !word.trim().is_empty()&&proof(&salt,word)!=blake3::Hash::from(proven) {
  thread::sleep(Duration::from_secs(1));
  return stream.write_all(&packed(&Word::Refused("Das Passwort fehlt oder stimmt nicht.".into()))?);
 }
 stream.write_all(&packed(&Word::Open)?)?;
 // Who only looks which map it is leaves here.
 let Ok(Wish::Join(name))=receive(&mut stream,ASKED) else{return Ok(())};
 stream.set_read_timeout(None)?;
 let (out,messages)=mpsc::sync_channel::<Arc<[u8]>>(BACKLOG);
 let mut writer=stream.try_clone()?;
 thread::spawn(move ||{
  for message in messages{if writer.write_all(&message).is_err(){break;}}
  let _=writer.shutdown(Shutdown::Both);
 });
 if to.send((number,Heard::Joined(plain(&name),out,stream.try_clone()?))).is_err(){return Ok(());}
 let ended=loop{match receive(&mut stream,ASKED){Ok(wish)=>if to.send((number,Heard::Said(wish))).is_err(){break Ok(());},Err(error)=>break Err(error)}};
 let _=to.send((number,Heard::Left));
 ended
}

struct Guest {number:u32,name:String,out:SyncSender<Arc<[u8]>>,stream:TcpStream,chosen:Vec<u64>,offered:Option<(Vec<u64>,Vec<(String,bool)>)>}
/// The game others can join.
pub struct Host {pub port:u16,pub word:String,from:Receiver<(u32,Heard)>,guests:Vec<Guest>,shown:Shown,since:Instant,posts:Vec<Post>,held:bool,ended:Option<Outcome>,
 /// Those who are to get all there is with the next news.
 fresh:BTreeSet<u32>,asked:Instant,beat:Instant}
impl Host {
 /// Without a word whoever reaches the port may join.
 pub fn open(map:&Path,port:u16,word:&str)->io::Result<Self>{
  let ground=Ground::of(map)?;
  let listener=TcpListener::bind(("0.0.0.0",port))?;
  let port=listener.local_addr()?.port();
  let (to,from)=mpsc::channel();
  let asked=word.to_string();
  thread::spawn(move ||{
   let mut number=0;
   for stream in listener.incoming().flatten() {
    number+=1;
    let (to,ground,word)=(to.clone(),ground.clone(),asked.clone());
    thread::spawn(move ||if let Err(error)=attend(stream,number,&ground,&word,&to){log::info!("guest {number}: {error}");});
   }
  });
  Ok(Self{port,word:word.into(),from,guests:Vec::new(),shown:Shown::default(),since:Instant::now(),posts:Vec::new(),held:false,ended:None,fresh:BTreeSet::new(),asked:Instant::now(),beat:Instant::now()})
 }
 pub fn names(&self)->Vec<&str>{self.guests.iter().map(|guest|guest.name.as_str()).collect()}
 /// Takes note of what the world is about to be told.
 pub fn hear(&mut self,changes:&[Change]){if !self.guests.is_empty(){self.shown.hear(changes);}}
 /// Sends to one or to all; who does not keep up is let go.
 fn tell(&mut self,to:Option<u32>,word:&Word){
  let Ok(message)=packed(word).inspect_err(|error|log::warn!("cannot be sent: {error}")) else{return};
  for guest in self.guests.iter().filter(|guest|to.is_none_or(|to|guest.number==to)) {
   if let Err(TrySendError::Full(_))=guest.out.try_send(message.clone()){let _=guest.stream.shutdown(Shutdown::Both);}
  }
 }
 /// What the player and the guests are told.
 pub fn say(&mut self,text:&str){self.tell(None,&Word::Told(text.into()));}
 /// What guests want done since this was last asked, each with who wants it. Those who come and go are told of in `said`.
 pub fn wishes(&mut self,scripts:&Scripts,said:&mut Vec<String>)->Vec<Wish>{
  let mut wishes=Vec::new();
  while let Ok((number,heard))=self.from.try_recv() {
   match heard {
    Heard::Joined(name,out,stream)=>{
     if self.guests.len()>=GUESTS {
      let _=packed(&Word::Refused("Das Spiel ist voll.".into())).map(|word|out.try_send(word));
      continue;
     }
     // Nobody took note of what changed while there was no guest.
     if self.guests.is_empty(){self.shown=Shown::default();}
     self.guests.push(Guest{number,name:name.clone(),out,stream,chosen:Vec::new(),offered:None});
     match scripts.save(Vec::new(),None) {
      Ok(game)=>{
       self.tell(Some(number),&Word::Game(game));
       self.fresh.insert(number);
       said.push(format!("{name} spielt mit."));
      },
      Err(error)=>{
       self.tell(Some(number),&Word::Refused(format!("Dem Spiel lässt sich gerade nicht beitreten ({error}).")));
       self.guests.pop();
      },
     }
    },
    Heard::Left=>if let Some(at)=self.guests.iter().position(|guest|guest.number==number){said.push(format!("{} hat das Spiel verlassen.",self.guests.remove(at).name));self.fresh.remove(&number);},
    Heard::Said(Wish::Choose(chosen))=>if let Some(guest)=self.guests.iter_mut().find(|guest|guest.number==number){(guest.chosen,guest.offered)=(chosen,None);self.asked-=Duration::from_secs(1);},
    Heard::Said(wish)=>if self.guests.iter().any(|guest|guest.number==number){wishes.push(wish);},
   }
  }
  wishes
 }
 /// Tells the guests how the game stands, ten times a second.
 pub fn tick(&mut self,scripts:&mut Scripts,posts:impl FnOnce()->Vec<Post>,held:bool){
  if self.guests.is_empty()||self.since.elapsed().as_secs_f32()<PACE{return;}
  self.since=Instant::now();
  let news=self.shown.news(scripts.stage());
  let fresh=std::mem::take(&mut self.fresh);
  if fresh.len()<self.guests.len()&&news!=News::default() {
   let old:Vec<u32>=self.guests.iter().map(|guest|guest.number).filter(|number|!fresh.contains(number)).collect();
   let word=Word::News(news);
   if fresh.is_empty(){self.tell(None,&word);}else{for number in old{self.tell(Some(number),&word);}}
  }
  if !fresh.is_empty(){let whole=Word::News(self.shown.whole());for &number in &fresh{self.tell(Some(number),&whole);}}
  let posts=posts();
  if posts!=self.posts||!fresh.is_empty(){self.tell(None,&Word::Posts(posts.clone()));self.posts=posts;}
  if held!=self.held||!fresh.is_empty()||self.beat.elapsed()>BEAT{(self.held,self.beat)=(held,Instant::now());self.tell(None,&Word::Held(held));}
  if scripts.outcome!=self.ended||!fresh.is_empty(){self.ended=scripts.outcome.clone();self.tell(None,&Word::Ended(self.ended.clone()));}
  if self.asked.elapsed().as_secs_f32()<0.5{return;}
  self.asked=Instant::now();
  for i in 0..self.guests.len() {
   let chosen=self.guests[i].chosen.clone();
   let offers=chosen.last().map_or(Vec::new(),|&id|scripts.offers(id));
   let offered=Some((chosen,offers));
   if self.guests[i].offered!=offered {
    let (number,(chosen,offers))=(self.guests[i].number,offered.clone().unwrap_or_default());
    self.guests[i].offered=offered;
    self.tell(Some(number),&Word::Offers(chosen,offers));
   }
  }
 }
}

fn connect(host:&str,word:&str)->Result<(TcpStream,Ground),String>{
 let host=host.trim();
 let lost=|error:io::Error|format!("{host} ist nicht zu erreichen ({error}).");
 let addresses=host.to_socket_addrs().or_else(|_|(host,PORT).to_socket_addrs()).map_err(lost)?;
 let mut last=io::Error::from(io::ErrorKind::NotFound);
 for address in addresses {
  let mut stream=match TcpStream::connect_timeout(&address,PATIENCE/2){Ok(stream)=>stream,Err(error)=>{last=error;continue}};
  let ground=(||{
   stream.set_nodelay(true)?;
   stream.set_read_timeout(Some(PATIENCE))?;
   stream.set_write_timeout(Some(PATIENCE))?;
   stream.write_all(&packed(&Wish::Look(VERSION))?)?;
   let Word::Ground(ground,salt)=receive(&mut stream,ASKED)? else{return Ok(None)};
   stream.write_all(&packed(&Wish::Prove(*proof(&salt,word).as_bytes()))?)?;
   receive::<Word>(&mut stream,ASKED).map(|word|Some((ground,word)))
  })().map_err(lost)?;
  return match ground {
   Some((ground,Word::Open))=>Ok((stream,ground)),
   Some((_,Word::Refused(why)))=>Err(why),
   _=>Err(format!("{host} hat ein anderes openEM4 oder keins.")),
  };
 }
 Err(lost(last))
}
/// The map a host plays on, among those that are here.
pub fn look(host:&str,word:&str,maps:impl IntoIterator<Item=PathBuf>)->Result<PathBuf,String>{
 let (_,ground)=connect(host,word)?;
 let map=maps.into_iter().find(|map|crate::menu::mark(map).as_ref()==Some(&ground.mark)).ok_or_else(||format!("Die Karte {} des Gastgebers gibt es hier nicht.",ground.mark))?;
 if Ground::of(&map).map_err(|error|error.to_string())?!=ground{return Err(format!("Der Gastgeber hat eine andere Fassung der Karte {}.",ground.mark));}
 Ok(map)
}

/// A game somebody else has running.
pub struct Joined {host:String,pub name:String,pub word:String,stream:TcpStream,from:Receiver<Result<Word,String>>,mirror:Mirror,chosen:Vec<u64>,
 pub offers:(Vec<u64>,Vec<(String,bool)>),pub posts:Vec<Post>,pub held:bool,
 /// Set once the host is gone, after which nothing goes on.
 pub lost:bool}
impl Joined {
 /// Joins the game and gives it as it stands, for `Scripts::restore`.
 pub fn join(host:&str,name:&str,word:&str,map:&Path)->Result<(Self,Vec<u8>),String>{
  let (mut stream,ground)=connect(host,word)?;
  if Ground::of(map).map_err(|error|error.to_string())?!=ground{return Err("Der Gastgeber spielt eine andere Karte.".into());}
  // The host only answers once his own map is loaded.
  stream.set_read_timeout(Some(LOADING)).and_then(|()|stream.write_all(&packed(&Wish::Join(name.into()))?)).map_err(|error|error.to_string())?;
  let game=match receive(&mut stream,TOLD).map_err(|error|error.to_string())?{Word::Game(game)=>game,Word::Refused(why)=>return Err(why),_=>return Err("Der Gastgeber schickt kein Spiel.".into())};
  stream.set_read_timeout(Some(SILENCE)).map_err(|error|error.to_string())?;
  let mut reader=stream.try_clone().map_err(|error|error.to_string())?;
  let (to,from)=mpsc::channel();
  thread::spawn(move ||loop {
   let word=receive::<Word>(&mut reader,TOLD).map_err(|error|error.to_string());
   let over=word.is_err();
   if to.send(word).is_err()||over{break;}
  });
  Ok((Self{host:host.into(),name:name.into(),word:word.into(),stream,from,mirror:Mirror::default(),chosen:Vec::new(),offers:Default::default(),posts:Vec::new(),held:false,lost:false},game))
 }
 pub fn host(&self)->&str{&self.host}
 /// Looks for a host that was lost until he is there again with the same map, or gives up.
 pub fn seek(&self,map:&Path)->Receiver<Result<(),String>>{
  let (host,word,map)=(self.host.clone(),self.word.clone(),map.to_path_buf());
  let (to,from)=mpsc::channel();
  thread::spawn(move ||{
   let mut last=Ok(());
   for _ in 0..TRIES {
    thread::sleep(PAUSE);
    last=look(&host,&word,[map.clone()]).map(|_|());
    if last.is_ok(){break;}
   }
   let _=to.send(last);
  });
  from
 }
 pub fn ask(&mut self,wish:&Wish){
  if let Err(error)=packed(wish).and_then(|wish|self.stream.write_all(&wish)){log::warn!("the host does not hear: {error}");let _=self.stream.shutdown(Shutdown::Both);}
 }
 /// Tells the host who is selected, if somebody else is than before.
 pub fn choose(&mut self,chosen:&[u64]){if self.chosen!=chosen{self.chosen=chosen.to_vec();self.ask(&Wish::Choose(self.chosen.clone()));}}
 /// Has the stage be as the host last said, and moves it on for a frame. An error ends the game.
 pub fn follow(&mut self,scripts:&mut Scripts,said:&mut Vec<String>,dt:f32)->Result<(),String>{
  while let Ok(word)=self.from.try_recv() {
   match word.inspect_err(|_|(self.held,self.lost)=(true,true))? {
    Word::News(news)=>self.mirror.apply(scripts.stage(),news)?,
    Word::Posts(posts)=>self.posts=posts,
    Word::Offers(who,offers)=>self.offers=(who,offers),
    Word::Told(text)=>said.push(text),
    Word::Held(held)=>self.held=held,
    Word::Ended(outcome)=>scripts.outcome=outcome,
    Word::Refused(why)=>return Err(why),
    Word::Ground(..)|Word::Open|Word::Game(_)=>{},
   }
  }
  if !self.held{self.mirror.glide(scripts.stage(),dt);}
  Ok(())
 }
 /// How fast one is under way, if it moves at all.
 pub fn speed(&self,id:u64)->Option<f32>{self.mirror.speed(id).filter(|_|!self.held)}
}
/// Those of these a guest may give orders: the units of the player, each once.
pub fn units(stage:&mut Stage,who:&[u64])->Vec<u64>{
 who.iter().take(64).copied().collect::<BTreeSet<u64>>().into_iter().filter(|&id|stage.unit(id)).collect()
}

#[cfg(test)]
mod tests {
 use super::*;
 #[test] fn a_message_comes_whole_or_not_at_all(){
  let wish=Wish::Click{who:vec![3],command:None,vehicles:vec![],other:Some(9),at:[1.0,2.0,3.0]};
  let bytes=packed(&wish).unwrap();
  assert_eq!(receive::<Wish>(&mut &bytes[..],ASKED).unwrap(),wish);
  assert!(receive::<Wish>(&mut &bytes[..bytes.len()-1],ASKED).is_err());
  assert!(receive::<Wish>(&mut &bytes[..],4).is_err());
  assert!(receive::<Wish>(&mut &[0,0,0,2,0xff,0xff][..],ASKED).is_err());
  assert_eq!([plain(" Jo\n"),plain(""),plain(&"x".repeat(90))],["Jo".to_string(),"Mitspieler".into(),"x".repeat(NAME)]);
 }
 #[test] fn somebody_joins_and_leaves(){
  let folder=std::env::temp_dir().join(format!("openem4-coop-{}",std::process::id()));
  for (file,text) in [("Data/Maps/m01.e4m","map"),("Data/Specs/x.xml",""),("Data/Maps/m02.e4m","other")]{std::fs::create_dir_all(folder.join(file).parent().unwrap()).unwrap();std::fs::write(folder.join(file),text).unwrap();}
  let maps=["m02","m01"].map(|map|folder.join(format!("Data/Maps/{map}.e4m")));
  let mut scripts=Scripts::new(Stage::default());
  let mut host=Host::open(&maps[1],0,"Rose").unwrap();
  let address=format!("127.0.0.1:{}",host.port);
  assert_eq!(look(&address," Rose",maps.clone()),Ok(maps[1].clone()));
  assert!(look(&address,"Rose",[maps[0].clone()]).is_err());
  assert!(["","rose"].iter().all(|word|look(&address,word,maps.clone()).is_err_and(|why|why.contains("Passwort"))));
  let own=maps[1].clone();
  let joining=thread::spawn(move ||Joined::join(&address,"Eva","Rose",&own));
  let (mut said,since)=(Vec::new(),Instant::now());
  while said.is_empty()&&since.elapsed()<PATIENCE{host.wishes(&scripts,&mut said);thread::sleep(Duration::from_millis(5));}
  let (mut guest,game)=joining.join().unwrap().unwrap();
  assert_eq!((said.as_slice(),host.names()),(&["Eva spielt mit.".to_string()][..],vec!["Eva"]));
  let mut theirs=Scripts::new(Stage::default());
  theirs.restore(&game).unwrap();
  guest.ask(&Wish::Drive{who:4,to:[1.0,2.0]});
  let mut wishes=Vec::new();
  while (wishes.is_empty()||!guest.held)&&since.elapsed()<PATIENCE {
   wishes.extend(host.wishes(&scripts,&mut said));
   host.tick(&mut scripts,Vec::new,true);
   guest.follow(&mut theirs,&mut Vec::new(),0.01).unwrap();
   thread::sleep(Duration::from_millis(5));
  }
  assert_eq!((wishes,guest.held),(vec![Wish::Drive{who:4,to:[1.0,2.0]}],true));
  drop(guest.stream.shutdown(Shutdown::Both));
  while said.len()<2&&since.elapsed()<PATIENCE{host.wishes(&scripts,&mut said);thread::sleep(Duration::from_millis(5));}
  assert!(said[1].contains("verlassen")&&host.names().is_empty());
  std::fs::remove_dir_all(folder).unwrap();
 }
}
