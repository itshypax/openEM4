//! Playing together: the host has the game run and tells the others over TCP what changes, they send what they want done.
//! Every message is its length in four bytes and a value in MessagePack.
use std::{collections::{hash_map::RandomState,BTreeMap,BTreeSet},hash::{BuildHasher,Hasher},io::{self,Read,Write},net::{Shutdown,TcpListener,TcpStream,ToSocketAddrs,UdpSocket},path::{Path,PathBuf},sync::{mpsc::{self,Receiver,Sender,SyncSender,TrySendError},Arc,Mutex},thread,time::{Duration,Instant}};
use serde::{de::DeserializeOwned,Deserialize,Serialize};
use crate::scripts::{shared::{Mirror,News,Shown},Change,Outcome,Scripts,Stage};

/// Where a game is found if nobody says otherwise.
pub const PORT:u16=24004;
/// Both have to speak the same: it goes up whenever the messages or what is saved of a game change.
const VERSION:u32=5;
/// Where a program that is started finds the word a game is guarded with. Other programs could read it among the arguments.
pub const PASSWORD:&str="OPENEM4_PASSWORD";
/// Most who play along, and how long the names of these and all they ask for may be, in bytes.
const GUESTS:usize=3;
/// How long one has to call a vehicle when it is his turn, and when he is told that it ends.
// shortcut: the game's texts only tell of the last 60 seconds, `freeplayparameters.xml` has the whole turn. What one thing done counts is a guess: the same file has a score for each kind of event, take those once the ranking knows what was solved.
const TURN:f32=60.0;
const LAST:f32=60.0;
const JOB:u32=10000;
const NAME:usize=24;
const ASKED:usize=64<<10;
/// The longest thing somebody can write to the others, in characters.
pub const LINE:usize=200;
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
/// What a program sends into its network to find the games there, answered by whoever hosts one.
const CALL:&[u8]=b"openEM4?";
/// A game in the same network: where it is, who has it, the map, how many play and whether it takes a password.
#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
pub struct Found {#[serde(skip)] pub address:String,id:u64,pub name:String,pub map:String,pub players:usize,pub most:usize,pub locked:bool,pub runs:bool,
 /// How many thousandths of a second it took to answer.
 #[serde(skip)] pub ping:u32}
/// Answers those who look for games. Only within the own network, so that nobody elsewhere has it send to a third.
fn answer(socket:UdpSocket,port:u16,about:Arc<Mutex<Found>>){
 let mut asked=[0;CALL.len()+1];
 loop {
  let Ok((length,from))=socket.recv_from(&mut asked) else{thread::sleep(Duration::from_millis(100));continue};
  let near=matches!(from.ip(),std::net::IpAddr::V4(ip) if ip.is_private()||ip.is_loopback()||ip.is_link_local());
  if !near||&asked[..length]!=CALL{continue;}
  if let Ok(about)=rmp_serde::to_vec(&(port,about.lock().unwrap_or_else(|broken|broken.into_inner()).clone())){let _=socket.send_to(&about,from);}
 }
}
/// Looks for the games in the networks this computer is in, for about a second.
pub fn find()->Vec<Found>{find_at(addresses().into_iter().map(|own|(own,(std::net::Ipv4Addr::BROADCAST,PORT).into())))}
fn find_at(ways:impl IntoIterator<Item=(String,std::net::SocketAddr)>)->Vec<Found>{
 // Each way out has to be asked by itself: a call to all leaves by only one of them.
 let sockets:Vec<UdpSocket>=ways.into_iter().filter_map(|(own,to)|{
  let socket=UdpSocket::bind((own.as_str(),0)).ok()?;
  socket.set_broadcast(true).and_then(|()|socket.set_read_timeout(Some(Duration::from_millis(50)))).and_then(|()|socket.send_to(CALL,to)).ok()?;
  Some(socket)
 }).collect();
 let (mut found,since)=(Vec::<Found>::new(),Instant::now());
 while !sockets.is_empty()&&since.elapsed()<Duration::from_secs(1) {
  for socket in &sockets {
   let mut told=[0;1024];
   let Ok((length,from))=socket.recv_from(&mut told) else{continue};
   let Ok((port,about))=rmp_serde::from_slice::<(u16,Found)>(&told[..length]) else{continue};
   let game=Found{address:format!("{}:{port}",from.ip()),name:plain(&about.name),map:line(&about.map),ping:since.elapsed().as_millis() as u32,..about};
   // One who is in two networks with this computer answers twice.
   if !found.iter().any(|other|other.id==game.id){found.push(game);}
  }
 }
 found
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
/// What a game is played with besides its map: the folders with its rules, and what tells each from another version of it.
type Files=Vec<(String,[u8;32])>;
/// Those of a map, for a mod with the ones of the game below it. Scripts and rules count by what is in them, the thousands of prototypes only
/// by their names and sizes, as reading them all would keep a slow disk busy for seconds.
fn files(map:&Path)->Files{
 let Ok(root)=crate::assets::data_root(map) else{return Vec::new()};
 let roots:BTreeSet<PathBuf>=crate::assets::base_data(&root).into_iter().chain([root]).collect();
 roots.iter().flat_map(|root|["Scripts","Prototypes","Specs"].map(|folder|{
  let (mut open,mut found)=(vec![root.join(folder)],Vec::new());
  while let Some(next)=open.pop() {
   for entry in std::fs::read_dir(next).into_iter().flatten().flatten() {
    let Ok(about)=entry.metadata() else{continue};
    if about.is_dir(){open.push(entry.path());}else{found.push((entry.path(),about.len()));}
   }
  }
  let mut found:Vec<_>=found.into_iter().map(|(file,size)|(file.strip_prefix(root).unwrap_or(&file).to_string_lossy().to_lowercase().replace('\\',"/"),size,file)).collect();
  found.sort();
  let mut sum=blake3::Hasher::new();
  for (name,size,file) in found {
   sum.update(name.as_bytes()).update(&[0]).update(&size.to_le_bytes());
   if folder!="Prototypes"{sum.update(&std::fs::read(file).unwrap_or_default());}
  }
  (format!("{}/{folder}",root.file_name().unwrap_or_default().to_string_lossy()),*sum.finalize().as_bytes())
 })).collect()
}
/// What the player is told of the folders that are not as those of the host.
fn odd(here:&Files,there:&Files)->Option<String>{
 let odd:Vec<&str>=there.iter().filter(|folder|!here.contains(folder)).map(|folder|folder.0.as_str()).collect();
 (!odd.is_empty()).then(||format!("Andere Dateien als beim Gastgeber: {}. Das Spiel kann anders aussehen als bei ihm.",odd.join(", ")))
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
 /// Ready for the game to begin or not yet, and no vehicle to be called this time.
 Ready(bool),
 Pass,
 /// Something for everybody to read.
 Say(String),
}
/// One of the players, the host before all others.
#[derive(Clone,Debug,Default,PartialEq,Serialize,Deserialize)]
pub struct Seat {pub name:String,pub ready:bool,pub stars:u32,pub medals:u32}
/// What the game is called, who plays, whether it has begun, whose turn it is to call a vehicle and for how many seconds, and which of them one is oneself.
#[derive(Clone,Debug,Default,PartialEq,Serialize,Deserialize)]
pub struct Room {pub title:String,pub seats:Vec<Seat>,pub started:bool,pub turn:(usize,u16),pub you:usize}
impl Room {
 /// The host begins once all others are ready.
 pub fn ready(&self)->bool{self.seats.len()>1&&self.seats[1..].iter().all(|seat|seat.ready)}
}
/// What the host says.
#[derive(Clone,Debug,Serialize,Deserialize)]
pub enum Word {
 Room(Room),
 /// The map, and what the word is to be mixed with, so that what is sent proves it only this once.
 Ground(Ground,[u8;32]),
 /// The word was right; these are the files the game is played with.
 Open(Files),
 Refused(String),
 /// The game as it is saved, then all that belongs to it and after that what changes.
 #[serde(with="bytes")]
 Game(Vec<u8>),
 News(News),
 Posts(Vec<Post>),
 Offers(Vec<u64>,Vec<(String,bool)>),
 Told(String),
 /// What belongs to somebody else, and to whom.
 Others(BTreeMap<u64,String>),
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

/// What somebody wrote, as one line that nothing in it can break.
pub fn line(text:&str)->String{text.chars().filter(|c|!c.is_control()).take(LINE).collect::<String>().trim().into()}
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
fn attend(mut stream:TcpStream,number:u32,(ground,files):&(Ground,Files),word:&str,to:&Sender<(u32,Heard)>)->io::Result<()>{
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
 stream.write_all(&packed(&Word::Open(files.clone()))?)?;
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

struct Guest {number:u32,name:String,out:SyncSender<Arc<[u8]>>,stream:TcpStream,chosen:Vec<u64>,offered:Option<(Vec<u64>,Vec<(String,bool)>)>,others:Option<BTreeMap<u64,String>>,ready:bool,room:Option<Room>}
/// The game others can join.
pub struct Host {pub port:u16,pub word:String,from:Receiver<(u32,Heard)>,guests:Vec<Guest>,shown:Shown,since:Instant,posts:Vec<Post>,held:bool,ended:Option<Outcome>,
 /// Those who are to get all there is with the next news.
 fresh:BTreeSet<u32>,asked:Instant,beat:Instant,
 /// Whose each vehicle and its crew is: of a guest by his number, of the host by 0. What the map brought is nobody's and obeys all.
 owners:BTreeMap<u64,u32>,pub name:String,about:Arc<Mutex<Found>>,
 /// Whether the game has begun, and how many may play.
 pub started:bool,pub most:usize,
 /// What the game is called in the lists of others, if not like the host.
 pub title:String,
 /// Whose turn it is and for how long, who has called a first vehicle, which needs none, how much each has done,
 /// and the points for each star with the stars for a medal, as the rules of the game have them.
 turn:(u32,f32),called:BTreeSet<u32>,done:BTreeMap<u32,u32>,honours:(Vec<u32>,u32)}
/// What one is told whose turn ends soon.
pub const RUNS_OUT:&str="Du hast noch 60 Sekunden Zeit, um ein Einsatzfahrzeug zu kaufen oder zu alarmieren.";
impl Host {
 /// Without a word whoever reaches the port may join.
 pub fn open(map:&Path,port:u16,word:&str)->io::Result<Self>{
  let (ground,files)=(Ground::of(map)?,files(map));
  let listener=TcpListener::bind(("0.0.0.0",port))?;
  let port=listener.local_addr()?.port();
  let (to,from)=mpsc::channel();
  let asked=word.to_string();
  let about=Arc::new(Mutex::new(Found{address:String::new(),id:RandomState::new().build_hasher().finish(),name:String::new(),map:ground.mark.clone(),players:1,most:GUESTS+1,locked:!word.trim().is_empty(),runs:false,ping:0}));
  // Without it others still join by the address.
  match UdpSocket::bind(("0.0.0.0",port)){Ok(socket)=>{let about=about.clone();thread::spawn(move ||answer(socket,port,about));},Err(error)=>log::warn!("the game is not found by others: {error}")}
  thread::spawn(move ||{
   let mut number=0;
   let ground=(ground,files);
   for stream in listener.incoming().flatten() {
    number+=1;
    let (to,ground,word)=(to.clone(),ground.clone(),asked.clone());
    thread::spawn(move ||if let Err(error)=attend(stream,number,&ground,&word,&to){log::info!("guest {number}: {error}");});
   }
  });
  Ok(Self{port,word:word.into(),from,guests:Vec::new(),shown:Shown::default(),since:Instant::now(),posts:Vec::new(),held:false,ended:None,fresh:BTreeSet::new(),asked:Instant::now(),beat:Instant::now(),owners:BTreeMap::new(),name:String::new(),about,started:false,most:GUESTS+1,title:String::new(),turn:(0,TURN),called:BTreeSet::new(),done:BTreeMap::new(),honours:Default::default()})
 }
 /// What the game is called for others.
 fn called_out(&self)->String{if self.title.trim().is_empty(){self.called(0)}else{plain(&self.title)}}
 fn stars(&self,who:u32)->u32{
  let done=self.done.get(&who).copied().unwrap_or(0);
  self.honours.0.iter().filter(|&&points|points<=done).count() as u32
 }
 /// The players as this one is told of them.
 pub fn room(&self,who:u32)->Room{
  let seat=|who:u32,name:String,ready:bool|{
   let stars=self.stars(who);
   Seat{name,ready,stars,medals:stars.checked_div(self.honours.1).unwrap_or(0)}
  };
  let numbers:Vec<u32>=std::iter::once(0).chain(self.guests.iter().map(|guest|guest.number)).collect();
  let at=|who:u32|numbers.iter().position(|&number|number==who).unwrap_or(0);
  Room{title:self.called_out(),seats:std::iter::once(seat(0,self.called(0),true)).chain(self.guests.iter().map(|guest|seat(guest.number,guest.name.clone(),guest.ready))).collect(),started:self.started,turn:(at(self.turn.0),self.turn.1.ceil() as u16),you:at(who)}
 }
 /// Sends one of the players away, by his seat.
 pub fn expel(&mut self,seat:usize)->Option<String>{
  let number=self.guests.get(seat.checked_sub(1)?)?.number;
  self.tell(Some(number),&Word::Refused("Der Gastgeber hat dich ausgeschlossen.".into()));
  Some(self.lose(number)?)
 }
 /// Forgets somebody who is gone. What he called obeys all from now on.
 fn lose(&mut self,number:u32)->Option<String>{
  let at=self.guests.iter().position(|guest|guest.number==number)?;
  self.fresh.remove(&number);
  self.owners.retain(|_,owner|*owner!=number);
  let name=self.guests.remove(at).name;
  if self.turn.0==number{self.pass();}
  Some(name)
 }
 /// Whether somebody may call a vehicle now: when it is his turn, and a first one whenever he likes.
 pub fn may(&self,who:u32)->bool{self.guests.is_empty()||self.turn.0==who||!self.called.contains(&who)}
 /// What one is told who has to wait for his turn.
 pub fn waits(&self)->String{format!("{} ist gerade an der Reihe, ein Fahrzeug zu rufen.",self.called(self.turn.0))}
 pub fn inform(&mut self,who:u32,text:&str){self.tell(Some(who),&Word::Told(text.into()));}
 /// Takes note that somebody called one.
 pub fn calls(&mut self,who:u32){if !self.called.insert(who)&&self.turn.0==who{self.pass();}}
 /// Gives the turn to the next player.
 pub fn pass(&mut self){self.turn=(self.guests.iter().map(|guest|guest.number).filter(|&number|number>self.turn.0).min().unwrap_or(0),TURN);}
 pub fn names(&self)->Vec<&str>{self.guests.iter().map(|guest|guest.name.as_str()).collect()}
 /// Gives somebody what he called, which then obeys nobody else.
 pub fn give(&mut self,who:u32,things:impl IntoIterator<Item=u64>){self.owners.extend(things.into_iter().map(|thing|(thing,who)));}
 /// Whether somebody may command a thing.
 pub fn lets(&self,who:u32,thing:u64)->bool{self.owners.get(&thing).is_none_or(|&owner|owner==who)}
 /// What a guest, or the host as 0, goes by.
 pub fn called(&self,who:u32)->String{
  if who==0{return plain(&self.name);}
  self.guests.iter().find(|guest|guest.number==who).map_or_else(||plain(""),|guest|guest.name.clone())
 }
 /// What belongs to others than this one, and to whom.
 pub fn others(&self,who:u32)->BTreeMap<u64,String>{self.owners.iter().filter(|(_,&owner)|owner!=who).map(|(&thing,&owner)|(thing,self.called(owner))).collect()}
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
 pub fn wishes(&mut self,scripts:&Scripts,said:&mut Vec<String>)->Vec<(u32,Wish)>{
  if let Ok(mut about)=self.about.lock(){(about.name,about.players,about.most,about.runs)=(self.called_out(),1+self.guests.len(),self.most,self.started);}
  let mut wishes=Vec::new();
  while let Ok((number,heard))=self.from.try_recv() {
   match heard {
    Heard::Joined(name,out,stream)=>{
     if self.guests.len()+1>=self.most {
      let _=packed(&Word::Refused("Das Spiel ist voll.".into())).map(|word|out.try_send(word));
      continue;
     }
     // Nobody took note of what changed while there was no guest.
     if self.guests.is_empty(){self.shown=Shown::default();}
     self.guests.push(Guest{number,name:name.clone(),out,stream,chosen:Vec::new(),offered:None,others:None,ready:false,room:None});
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
    Heard::Left=>if let Some(name)=self.lose(number){said.push(format!("{name} hat das Spiel verlassen."));},
    Heard::Said(Wish::Ready(ready))=>if let Some(guest)=self.guests.iter_mut().find(|guest|guest.number==number){guest.ready=ready;},
    Heard::Said(Wish::Pass)=>if self.turn.0==number{self.pass();},
    Heard::Said(Wish::Choose(chosen))=>if let Some(guest)=self.guests.iter_mut().find(|guest|guest.number==number){(guest.chosen,guest.offered)=(chosen,None);self.asked-=Duration::from_secs(1);},
    Heard::Said(Wish::Say(text))=>if self.guests.iter().any(|guest|guest.number==number)&&!line(&text).is_empty(){said.push(format!("{}: {}",self.called(number),line(&text)));},
    Heard::Said(wish)=>if self.guests.iter().any(|guest|guest.number==number){wishes.push((number,wish));},
   }
  }
  wishes
 }
 /// Tells the guests how the game stands, ten times a second.
 pub fn tick(&mut self,scripts:&mut Scripts,posts:impl FnOnce()->Vec<Post>,held:bool){
  let past=self.since.elapsed().as_secs_f32();
  if self.guests.is_empty()||past<PACE{return;}
  self.since=Instant::now();
  // Nobody loses his turn while the game waits.
  if self.started&&!held {
   let before=self.turn.1;
   self.turn.1-=past.min(1.0);
   if before>LAST&&self.turn.1<=LAST&&self.turn.0!=0{self.tell(Some(self.turn.0),&Word::Told(RUNS_OUT.into()));}
   if self.turn.1<=0.0{self.pass();}
  }
  self.honours.clone_from(&scripts.stage().freeplay.honours);
  for (thing,count) in std::mem::take(&mut scripts.stage().merits) {
   let Some(&who)=self.owners.get(&thing) else{continue};
   let before=self.stars(who);
   *self.done.entry(who).or_default()+=count*JOB;
   if self.stars(who)>before{scripts.stage().messages.push(format!("{} erhält für seine Leistungen eine Auszeichnung!",self.called(who)));}
  }
  for i in 0..self.guests.len() {
   let (number,room)=(self.guests[i].number,Some(self.room(self.guests[i].number)));
   if self.guests[i].room!=room{self.guests[i].room.clone_from(&room);self.tell(Some(number),&Word::Room(room.unwrap_or_default()));}
  }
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
  self.owners.retain(|&thing,_|scripts.stage().thing(thing).is_some());
  for i in 0..self.guests.len() {
   let others=Some(self.others(self.guests[i].number));
   if self.guests[i].others!=others {
    self.guests[i].others.clone_from(&others);
    self.tell(Some(self.guests[i].number),&Word::Others(others.unwrap_or_default()));
   }
   let chosen=self.guests[i].chosen.clone();
   let offers=scripts.shared(&chosen);
   let offered=Some((chosen,offers));
   if self.guests[i].offered!=offered {
    let (number,(chosen,offers))=(self.guests[i].number,offered.clone().unwrap_or_default());
    self.guests[i].offered=offered;
    self.tell(Some(number),&Word::Offers(chosen,offers));
   }
  }
 }
}

fn connect(host:&str,word:&str)->Result<(TcpStream,Ground,Files),String>{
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
   Some((ground,Word::Open(files)))=>Ok((stream,ground,files)),
   Some((_,Word::Refused(why)))=>Err(why),
   _=>Err(format!("{host} hat ein anderes openEM4 oder keins.")),
  };
 }
 Err(lost(last))
}
/// The map a host plays on, among those that are here.
pub fn look(host:&str,word:&str,maps:impl IntoIterator<Item=PathBuf>)->Result<PathBuf,String>{
 let (_,ground,_)=connect(host,word)?;
 let map=maps.into_iter().find(|map|crate::menu::mark(map).as_ref()==Some(&ground.mark)).ok_or_else(||format!("Die Karte {} des Gastgebers gibt es hier nicht.",ground.mark))?;
 if Ground::of(&map).map_err(|error|error.to_string())?!=ground{return Err(format!("Der Gastgeber hat eine andere Fassung der Karte {}.",ground.mark));}
 Ok(map)
}

/// A game somebody else has running.
pub struct Joined {host:String,pub name:String,pub word:String,stream:TcpStream,from:Receiver<Result<Word,String>>,mirror:Mirror,chosen:Vec<u64>,
 pub offers:(Vec<u64>,Vec<(String,bool)>),pub posts:Vec<Post>,pub held:bool,
 /// Set once the host is gone, after which nothing goes on.
 pub lost:bool,
 /// What belongs to somebody else here, and to whom.
 pub others:BTreeMap<u64,String>,
 pub room:Room,
 /// Whether the host sent the player away, who then does not come back by himself.
 pub expelled:bool,
 odd:Option<String>}
impl Joined {
 /// Joins the game and gives it as it stands, for `Scripts::restore`.
 pub fn join(host:&str,name:&str,word:&str,map:&Path)->Result<(Self,Vec<u8>),String>{
  let (mut stream,ground,there)=connect(host,word)?;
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
  Ok((Self{host:host.into(),name:name.into(),word:word.into(),stream,from,mirror:Mirror::default(),chosen:Vec::new(),offers:Default::default(),posts:Vec::new(),held:false,lost:false,others:BTreeMap::new(),room:Room::default(),expelled:false,odd:odd(&files(map),&there)},game))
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
  said.extend(self.odd.take());
  while let Ok(word)=self.from.try_recv() {
   match word.inspect_err(|_|(self.held,self.lost)=(true,true))? {
    Word::News(news)=>self.mirror.apply(scripts.stage(),news)?,
    Word::Posts(posts)=>self.posts=posts,
    Word::Offers(who,offers)=>self.offers=(who,offers),
    Word::Others(others)=>self.others=others,
    Word::Told(text)=>said.push(text),
    Word::Held(held)=>self.held=held,
    Word::Ended(outcome)=>scripts.outcome=outcome,
    Word::Room(room)=>self.room=room,
    Word::Refused(why)=>{(self.held,self.lost,self.expelled)=(true,true,true);return Err(why);},
    Word::Ground(..)|Word::Open(_)|Word::Game(_)=>{},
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
 #[test] fn who_plays_with_other_files_hears_which(){
  let folder=std::env::temp_dir().join(format!("openem4-files-{}",std::process::id()));
  let write=|file:&str,text:&str|{let file=folder.join(file);std::fs::create_dir_all(file.parent().unwrap()).unwrap();std::fs::write(file,text).unwrap();};
  for side in ["a","b"]{for file in ["Maps/m01.e4m","Specs/x.xml","Scripts/Game/y.script","Prototypes/z.e4p"]{write(&format!("{side}/Data/{file}"),"same");}}
  let both=||["a","b"].map(|side|files(&folder.join(side).join("Data/Maps/m01.e4m")));
  let [here,there]=both();
  assert_eq!((here.len(),odd(&here,&there)),(3,None));
  // As long as before, which tells for a script but not for a prototype.
  write("b/Data/Scripts/Game/y.script","else");
  write("b/Data/Prototypes/z.e4p","else");
  let [here,there]=both();
  let told=odd(&here,&there).unwrap();
  assert!(told.contains("Data/Scripts")&&!told.contains("Prototypes"),"{told}");
  write("b/Data/Prototypes/new.e4p","");
  let [here,there]=both();
  assert!(odd(&here,&there).unwrap().contains("Data/Prototypes"));
  std::fs::remove_dir_all(&folder).unwrap();
 }
 #[test] fn somebody_joins_and_leaves(){
  let folder=std::env::temp_dir().join(format!("openem4-coop-{}",std::process::id()));
  for (file,text) in [("Data/Maps/m01.e4m","map"),("Data/Specs/x.xml",""),("Data/Maps/m02.e4m","other")]{std::fs::create_dir_all(folder.join(file).parent().unwrap()).unwrap();std::fs::write(folder.join(file),text).unwrap();}
  let maps=["m02","m01"].map(|map|folder.join(format!("Data/Maps/{map}.e4m")));
  let mut scripts=Scripts::new(Stage::default());
  // Calls come in at a port of the same number, which another program may have taken.
  let port=(0..50).find_map(|_|{let port=UdpSocket::bind("0.0.0.0:0").ok()?.local_addr().ok()?.port();TcpListener::bind(("0.0.0.0",port)).ok().map(|_|port)}).unwrap();
  let mut host=Host::open(&maps[1],port,"Rose").unwrap();
  let address=format!("127.0.0.1:{}",host.port);
  assert_eq!(look(&address," Rose",maps.clone()),Ok(maps[1].clone()));
  assert!(look(&address,"Rose",[maps[0].clone()]).is_err());
  assert!(["","rose"].iter().all(|word|look(&address,word,maps.clone()).is_err_and(|why|why.contains("Passwort"))));
  host.name="Jo".into();
  host.wishes(&scripts,&mut Vec::new());
  let found=find_at([("127.0.0.1".to_string(),([127,0,0,1],host.port).into())]);
  assert_eq!(found,[Found{address:address.clone(),id:found[0].id,name:"Jo".into(),map:"data/m01".into(),players:1,most:4,locked:true,runs:false,ping:found[0].ping}]);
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
  let number=host.guests[0].number;
  assert_eq!((wishes,guest.held),(vec![(number,Wish::Drive{who:4,to:[1.0,2.0]})],true));
  // The room shows who is ready. A first vehicle may be called at any time, more only in turn.
  guest.ask(&Wish::Ready(true));
  while !guest.room.ready()&&since.elapsed()<PATIENCE {
   host.wishes(&scripts,&mut said);
   host.tick(&mut scripts,Vec::new,true);
   guest.follow(&mut theirs,&mut Vec::new(),0.01).unwrap();
   thread::sleep(Duration::from_millis(5));
  }
  assert_eq!((guest.room.ready(),guest.room.you,guest.room.seats.iter().map(|seat|seat.name.as_str()).collect::<Vec<_>>()),(true,1,vec!["Jo","Eva"]));
  assert!(host.may(0)&&host.may(number));
  host.calls(number);
  assert!(!host.may(number)&&host.turn.0==0);
  host.calls(0);
  assert!(host.may(0)&&!host.may(number));
  host.calls(0);
  assert!(!host.may(0)&&host.may(number));
  host.calls(number);
  assert!(host.may(0));
  // What one has called obeys no other, and all see whose it is.
  let [his,hers]=["a","b"].map(|name|scripts.stage().drive_in(name,"car",[0.0;3]));
  host.give(0,[his]);
  host.give(number,[hers]);
  assert_eq!([(0,his),(0,hers),(number,his),(number,hers),(number,hers+1)].map(|(who,thing)|host.lets(who,thing)),[true,false,false,true,true]);
  guest.ask(&Wish::Say(" Ich nehme den \nBrand ".into()));
  while (guest.others.is_empty()||said.len()<2)&&since.elapsed()<PATIENCE {
   host.wishes(&scripts,&mut said);
   host.tick(&mut scripts,Vec::new,true);
   guest.follow(&mut theirs,&mut Vec::new(),0.01).unwrap();
   thread::sleep(Duration::from_millis(5));
  }
  assert_eq!((said.remove(1),&guest.others,host.others(0)),("Eva: Ich nehme den Brand".to_string(),&BTreeMap::from([(his,"Jo".to_string())]),BTreeMap::from([(hers,"Eva".to_string())])));
  // Who does enough gets a star for it, and some of these are a medal.
  scripts.stage().freeplay.honours=(vec![JOB*2,JOB*5,JOB*9],2);
  scripts.stage().merits=BTreeMap::from([(hers,6)]);
  while guest.room.seats[1].stars==0&&since.elapsed()<PATIENCE {
   host.tick(&mut scripts,Vec::new,true);
   guest.follow(&mut theirs,&mut Vec::new(),0.01).unwrap();
   thread::sleep(Duration::from_millis(5));
  }
  assert_eq!((guest.room.seats[1].stars,guest.room.seats[1].medals,guest.room.seats[0].stars),(2,1,0));
  drop(guest.stream.shutdown(Shutdown::Both));
  while said.len()<2&&since.elapsed()<PATIENCE{host.wishes(&scripts,&mut said);thread::sleep(Duration::from_millis(5));}
  assert!(said[1].contains("verlassen")&&host.names().is_empty()&&host.lets(0,hers));
  std::fs::remove_dir_all(folder).unwrap();
 }
}
