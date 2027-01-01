//! What starts without a map: the missions and maps of the game and its mods to choose from.
use std::{collections::HashMap,env,error::Error,fs,path::{Path,PathBuf},process::Command,rc::Rc,sync::Arc,time::{Duration,Instant,SystemTime}};
use egui::Color32;
use em4_render::world::GLIMPSE;
use winit::{event::{Event,WindowEvent},event_loop::{ControlFlow,EventLoop},window::WindowBuilder};
use crate::{airlift::{Done,Freight,Hold},assets,coop,credits::Credits,curtain::Behind,hud,loading::Loading,meet::{Ground,Meet,Meeting},music,options::Options,overlay::Overlay,pages::{self,About,Campaign,Choice,Course,Line,Rows,Shelf},scripts,settings::Settings,skin::{self,Show,Skin},voices::{Screen,Theatre}};

/// A map to play, with the name the player reads.
#[derive(Clone,Debug,Default,PartialEq)]
struct Entry{label:String,map:PathBuf,
 /// Whether it is a mission of the Deluxe edition.
 extra:bool}
/// The game or a mod with its missions in the order of the campaign and its other maps.
struct Source{name:String,
 /// Its folder, which only the maps of the player do not have.
 root:PathBuf,
 /// What a mod says about itself.
 about:About,
 /// What each award is called in the files, and what the player reads.
 awards:Vec<(String,String)>,missions:Vec<Entry>,maps:Vec<Entry>,
 /// The city between the missions, which only the campaign leads to.
 city:Option<Entry>}
/// Maps nobody plays alone, by how their names begin: those of the multiplayer, what the editor saved and the city
/// of the campaign.
const LEFT_OUT:[&str;3]=["multiplayer","autosave","campaign"];

/// Has a crash leave behind what happened and where, since a game started from the menu has no console to say it in.
pub fn keep_crashes(){
 let before=std::panic::take_hook();
 std::panic::set_hook(Box::new(move |crash|{
  if let Some(dir)=state_dir() {
   let (year,month,day)=scripts::freeplay::today();
   let asked=env::args().skip(1).collect::<Vec<_>>().join(" ");
   let what=format!("openEM4 {}, {year}-{month:02}-{day:02}\n{asked}\n{crash}\n",env!("CARGO_PKG_VERSION"));
   // Nothing better can be done here than to let the crash go on.
   let _=fs::create_dir_all(&dir).and_then(|()|fs::write(dir.join("crash.txt"),what));
  }
  before(crash);
 }));
}
/// The folder that keeps what openEM4 remembers of the player.
pub(crate) fn state_dir()->Option<PathBuf>{
 #[cfg(windows)]
 let base=env::var_os("LOCALAPPDATA").map(PathBuf::from);
 #[cfg(not(windows))]
 let base=env::var_os("XDG_DATA_HOME").map(PathBuf::from).or_else(||env::var_os("HOME").map(|home|PathBuf::from(home).join(".local/share")));
 base.map(|base|base.join("openEM4"))
}
/// What the menu calls the maps the player changed.
const OWN:&str="Eigene Karten";
const GAME:&str="Hauptspiel";
/// Where the maps go that the player changed.
pub(crate) fn own_maps()->Option<PathBuf>{state_dir().map(|dir|dir.join("maps"))}
fn is_game(folder:&Path)->bool{folder.join("Data/Specs").is_dir()&&folder.join("Data/Maps").is_dir()}
/// The folders of the libraries Steam lists in its `libraryfolders.vdf`.
fn libraries(text:&str)->Vec<PathBuf>{
 text.lines().filter_map(|line|line.trim().strip_prefix("\"path\"")?.trim().strip_prefix('"')?.strip_suffix('"')).map(|path|PathBuf::from(path.replace("\\\\","\\"))).collect()
}
/// Where the game is: the folder the player gave last, or the one Steam put it in.
fn find_game()->Option<PathBuf>{
 let kept=state_dir().and_then(|dir|fs::read_to_string(dir.join("game.txt")).ok()).map(|text|PathBuf::from(text.trim()));
 let steam:Vec<PathBuf>=["ProgramFiles(x86)","ProgramFiles"].iter().filter_map(env::var_os).map(|dir|PathBuf::from(dir).join("Steam"))
  .chain(env::var_os("HOME").map(|home|PathBuf::from(home).join(".steam/steam"))).collect();
 let found=steam.iter().filter_map(|steam|fs::read_to_string(steam.join("steamapps/libraryfolders.vdf")).ok()).flat_map(|text|libraries(&text))
  .map(|library|library.join("steamapps/common/EMERGENCY 4 Deluxe"));
 kept.into_iter().chain(found).find(|folder|is_game(folder))
}

/// How a won mission is written down: the folder of its game or mod and the name of its map.
pub(crate) fn mark(map:&Path)->Option<String>{
 if own_maps().is_some_and(|folder|map.starts_with(folder)){return Some(format!("own/{}",map.file_stem()?.to_string_lossy()).to_lowercase());}
 let root=assets::data_root(map).ok()?;
 Some(format!("{}/{}",root.file_name()?.to_string_lossy(),map.file_stem()?.to_string_lossy()).to_lowercase())
}
/// A saved game of a map, when it was saved, and the name the player gave it, if any.
#[derive(Clone,Debug,PartialEq)]
pub struct Kept{pub file:PathBuf,pub since:SystemTime,pub name:String}
impl Kept {
 /// What the player tells it from the others by.
 fn label(&self,now:SystemTime)->String{if self.name.is_empty(){self.age(now)}else{format!("{}, {}",self.name,self.age(now))}}
 /// How long ago that was, as the player reads it.
 pub fn age(&self,now:SystemTime)->String{
  let minutes=now.duration_since(self.since).unwrap_or_default().as_secs()/60;
  let ago=|count:u64,one:&str,many:&str|format!("vor {count} {}",if count==1{one}else{many});
  match minutes{0=>"gerade eben".into(),1..=59=>ago(minutes,"Minute","Minuten"),60..=1439=>ago(minutes/60,"Stunde","Stunden"),_=>ago(minutes/1440,"Tag","Tagen")}
 }
}
/// How many saved games of a map without a name are kept; the oldest goes for the next one. Those with a name all stay.
const KEPT:usize=10;
/// How long the name of a saved game may be.
pub const NAME:usize=40;
/// The saved games of a map in a folder, the last first. Their files are called by the map, the milliseconds since 1970 and the
/// name the player gave them. Without those it is one from when each map had only one.
fn games_in(folder:&Path,map:&str)->Vec<Kept>{
 let mut found:Vec<Kept>=fs::read_dir(folder).into_iter().flatten().flatten().filter_map(|entry|{
  let file=entry.file_name().into_string().ok()?;
  let rest=file.get(map.len()..).filter(|_|file[..map.len()].to_lowercase()==map)?.strip_suffix(".save")?;
  if rest.is_empty(){return Some(Kept{file:entry.path(),since:entry.metadata().ok()?.modified().ok()?,name:String::new()});}
  let (time,name)=rest.strip_prefix('.').map(|rest|rest.split_once('.').unwrap_or((rest,"")))?;
  if time.len()!=13{return None;}
  Some(Kept{file:entry.path(),since:SystemTime::UNIX_EPOCH+Duration::from_millis(time.parse().ok()?),name:name.into()})
 }).collect();
 found.sort_by(|a,b|b.since.cmp(&a.since));
 found
}
/// The folder with the saved games of a map, and what their names begin with.
pub(crate) fn shelf(map:&Path)->Option<(PathBuf,String)>{
 let mark=mark(map)?;
 let (folder,name)=mark.rsplit_once('/')?;
 Some((state_dir()?.join("saves").join(folder),name.to_string()))
}
pub fn games(map:&Path)->Vec<Kept>{shelf(map).map(|(folder,name)|games_in(&folder,&name)).unwrap_or_default()}
/// Keeps a saved game beside those before, or in place of the one of the same name. Nothing goes until this one is written whole.
fn keep_in(folder:&Path,map:&str,name:&str,game:&[u8],now:SystemTime)->std::io::Result<()>{
 fs::create_dir_all(folder)?;
 let time=now.duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_millis();
 let new=folder.join(format!("{map}.new"));
 fs::write(&new,game)?;
 // What Windows does not have in the name of a file.
 let name:String=name.trim().chars().take(NAME).map(|c|if c.is_control()||"<>:\"/\\|?*".contains(c){'_'}else{c}).collect();
 let file=folder.join(if name.is_empty(){format!("{map}.{time}.save")}else{format!("{map}.{time}.{name}.save")});
 fs::rename(new,&file)?;
 let alike=games_in(folder,map).into_iter().filter(|old|old.file!=file&&old.name.to_lowercase()==name.to_lowercase());
 for old in alike.skip(if name.is_empty(){KEPT-1}else{0}){forget(&old.file)?;}
 Ok(())
}
pub fn keep_game(map:&Path,name:&str,game:&[u8])->std::io::Result<()>{
 let (folder,shelf)=shelf(map).ok_or(std::io::ErrorKind::NotFound)?;
 keep_in(&folder,&shelf,name,game,SystemTime::now())
}
/// The file beside a saved game with how long it was played, in seconds, and the small picture of it.
fn beside(game:&Path)->PathBuf{let mut name=game.as_os_str().to_owned();name.push(".seen");name.into()}
/// Puts a picture of `GLIMPSE` beside a saved game.
pub fn remember(game:&Path,seconds:u32,pixels:Vec<u8>)->std::io::Result<()>{
 let [wide,high]=GLIMPSE;
 let Some(picture)=image::RgbImage::from_raw(wide as u32,high as u32,pixels) else{return Ok(())};
 let mut bytes=std::io::Cursor::new(seconds.to_le_bytes().to_vec());
 bytes.set_position(4);
 picture.write_to(&mut bytes,image::ImageFormat::Png).map_err(std::io::Error::other)?;
 fs::write(beside(game),bytes.into_inner())
}
/// How long a saved game was played, and its picture with how large that is.
pub fn glimpse(game:&Path)->Option<(u32,[usize;2],Vec<u8>)>{
 let bytes=fs::read(beside(game)).ok()?;
 let (seconds,picture)=bytes.split_first_chunk::<4>()?;
 let picture=image::load_from_memory_with_format(picture,image::ImageFormat::Png).ok()?.to_rgb8();
 Some((u32::from_le_bytes(*seconds),[picture.width() as usize,picture.height() as usize],picture.into_raw()))
}
/// Deletes a saved game with what lies beside it.
pub fn forget(game:&Path)->std::io::Result<()>{
 fs::remove_file(game)?;
 match fs::remove_file(beside(game)){Err(error) if error.kind()!=std::io::ErrorKind::NotFound=>Err(error),_=>Ok(())}
}
/// The missions that were won, each with how well in percent, 0 where nobody knows.
type Won=HashMap<String,u32>;
fn read_won(text:&str)->Won{
 text.lines().map(|line|line.split_once('\t').map_or((line.to_string(),0),|(mark,percent)|(mark.to_string(),percent.trim().parse().unwrap_or(0)))).collect()
}
fn won()->Won{state_dir().and_then(|dir|fs::read_to_string(dir.join("won.txt")).ok()).map(|text|read_won(&text)).unwrap_or_default()}
/// Remembers that the player has won the mission of a map and how well at best, and gives the awards that are new.
pub fn remember_won(map:&Path,percent:u32)->std::io::Result<Vec<String>>{
 let (Some(dir),Some(mark),Ok(root))=(state_dir(),mark(map),assets::data_root(map)) else{return Ok(Vec::new())};
 let mut marks=won();
 if marks.get(&mark).is_some_and(|before|*before>=percent){return Ok(Vec::new());}
 let had=awards(&root,&marks);
 marks.insert(mark,percent);
 write_won(&dir,&marks)?;
 Ok(awards(&root,&marks).into_iter().filter(|award|!had.contains(award)).map(|(_,name)|name).collect())
}
fn write_won(dir:&Path,marks:&Won)->std::io::Result<()>{
 let mut lines:Vec<String>=marks.iter().map(|(mark,percent)|format!("{mark}\t{percent}")).collect();
 lines.sort();
 fs::create_dir_all(dir)?;
 fs::write(dir.join("won.txt"),lines.join("\n"))
}
/// Forgets which missions of the campaign were won, and the city between them. What was won before stays in `won.before.txt`.
fn anew(dir:&Path,root:&Path)->std::io::Result<()>{
 let missions:Vec<String>=assets::campaign(root).iter().filter_map(|mission|mark(&assets::resolve_game_ref(root,&mission.map)?)).collect();
 let text=fs::read_to_string(dir.join("won.txt")).unwrap_or_default();
 if !text.is_empty(){fs::write(dir.join("won.before.txt"),&text)?;}
 write_won(dir,&read_won(&text).into_iter().filter(|(mark,_)|!missions.contains(mark)).collect())?;
 let chapters:Vec<String>=assets::campaign(root).iter().map(|mission|chapter(mission.index)).collect();
 for game in city(root).map(|city|games(&city)).unwrap_or_default().into_iter().filter(|game|chapters.contains(&game.name)){forget(&game.file)?;}
 Ok(())
}
/// The awards the player has earned: each names the missions it takes and how well they have to go.
// shortcut: the last one names none and is taken to need all the others, as its words say; watch the game for it.
fn awards(root:&Path,won:&Won)->Vec<(String,String)>{
 let read=|file:&str|assets::resolve_game_ref(root,file).and_then(|file|assets::read_text(&file).ok()).unwrap_or_default();
 let (text,names)=(read("Specs/awards.xml"),scripts::strings(&read("Lang/de/score.xml")).into_iter().collect::<HashMap<_,_>>());
 let missions=assets::campaign(root);
 let reached=|index:&str|missions.iter().find(|mission|!mission.tutorial&&mission.index.to_string()==index)
  .and_then(|mission|won.get(&mark(&assets::resolve_game_ref(root,&mission.map)?)?)).copied();
 let starts:Vec<usize>=text.match_indices("<award ").map(|(at,_)|at).collect();
 let mut earned=Vec::new();
 for (i,&at) in starts.iter().enumerate() {
  let own=&text[at..starts.get(i+1).copied().unwrap_or(text.len())];
  let mut asks=own.match_indices("<condition ").map(|(at,_)|{
   let field=|name|assets::attribute(own,at,"condition",name);
   let least=field("minefficiency").and_then(|least|least.trim().parse::<u32>().ok()).unwrap_or(0);
   field("missionindex").and_then(reached).is_some_and(|percent|percent>=least)
  }).peekable();
  let all=if asks.peek().is_some(){asks.all(|met|met)}else{earned.len()==i};
  if let Some(key)=assets::attribute(own,0,"award","text").filter(|_|all) {
   earned.push((assets::attribute(own,0,"award","id").unwrap_or_default().into(),names.get(&key.to_lowercase()).map_or(key,|name|name).trim_end_matches('!').to_string()));
  }
 }
 earned
}

fn source(name:String,root:&Path)->Source{
 // A mod without titles of its own has the missions of the game under theirs.
 let texts:HashMap<String,String>=[assets::base_data(root),Some(root.to_path_buf())].into_iter().flatten().filter_map(|data|assets::lookup_in_root(&data,"Lang/de/missiontitles.xml"))
  .filter_map(|file|assets::read_text(&file).ok()).flat_map(|text|scripts::strings(&text)).collect();
 // Many mods have copied the campaign of the game without its maps; only what they bring themselves is theirs.
 let missions:Vec<Entry>=assets::campaign(root).into_iter().filter(|mission|!mission.tutorial).filter_map(|mission|Some(Entry{
  extra:mission.extra,label:texts.get(&mission.name.to_lowercase()).cloned().unwrap_or(mission.name),map:assets::lookup_in_root(root,mission.map.rsplit_once(':').map_or(mission.map.as_str(),|(_,map)|map))?})).collect();
 let mut maps:Vec<Entry>=fs::read_dir(root.join("Maps")).into_iter().flatten().flatten().map(|entry|entry.path()).filter_map(|map|{
  let stem=map.file_stem()?.to_string_lossy().into_owned();
  let lower=stem.to_lowercase();
  if !map.extension()?.eq_ignore_ascii_case("e4m")||LEFT_OUT.iter().any(|name|lower.starts_with(name))||missions.iter().any(|mission|mission.map==map){return None;}
  Some(Entry{label:match lower.as_str(){"freeplay"=>"Freies Spiel".into(),"dfreeplay"=>"Freies Spiel Deluxe".into(),"tutorial"=>"Training".into(),_=>stem},map,extra:false})
 }).collect();
 // The training comes first, and the free play before maps that only have a file name.
 maps.sort_by_key(|entry|(entry.label!="Training",!entry.label.starts_with("Freies Spiel"),entry.label.to_lowercase()));
 let text=assets::read_text(&root.join("e4mod.info")).unwrap_or_default();
 let said=|what:&str|text.find("<mod ").and_then(|at|assets::attribute(&text,at,"mod",what)).unwrap_or_default().trim().to_string();
 let about=About{name:Some(said("name")).filter(|name|!name.is_empty()).unwrap_or(name.clone()),author:said("author"),comment:said("comment"),icon:root.join("e4mod.dds")};
 Source{awards:awards(root,&won()),name,root:root.to_path_buf(),about,missions,maps,city:city(root).map(|map|Entry{label:"Ihre Stadt".into(),map,extra:false})}
}
/// The game first, then its mods by name, each if it has something to play.
fn sources(game:&Path)->Vec<Source>{
 let mut mods:Vec<Source>=fs::read_dir(game.join("Mods")).into_iter().flatten().flatten().filter(|entry|entry.path().is_dir())
  .map(|entry|source(entry.file_name().to_string_lossy().into_owned(),&entry.path())).collect();
 mods.sort_by_key(|source|source.name.to_lowercase());
 let mut own:Vec<Entry>=own_maps().and_then(|folder|fs::read_dir(folder).ok()).into_iter().flatten().flatten().map(|entry|entry.path()).filter(|map|map.extension().is_some_and(|kind|kind=="e4m"))
  .filter_map(|map|Some(Entry{label:map.file_stem()?.to_string_lossy().into_owned(),map,extra:false})).collect();
 own.sort_by_key(|entry|entry.label.to_lowercase());
 let own=Source{name:OWN.into(),root:PathBuf::new(),about:About::default(),awards:Vec::new(),missions:Vec::new(),maps:own,city:None};
 [source(GAME.into(),&game.join("Data")),own].into_iter().chain(mods).filter(|source|!source.missions.is_empty()||!source.maps.is_empty()).collect()
}

/// The mission of the campaign that follows on this one.
pub fn next(map:&Path)->Option<PathBuf>{
 let (root,map)=(assets::data_root(map).ok()?,fs::canonicalize(map).ok()?);
 let mut missions=source(String::new(),&root).missions.into_iter().map(|mission|mission.map);
 missions.find(|mission|fs::canonicalize(mission).is_ok_and(|mission|mission==map))?;
 let next=missions.next()?;
 // Who plays a mission again that he has won goes straight on.
 Some(city(&root).filter(|_|ahead(&root).first().is_some_and(|first|scripts::city::leads_to(&root,first.index)&&map_of(&root,first.index).as_ref()==Some(&next))).unwrap_or(next))
}
/// The missions of the campaign that are not won yet.
pub fn ahead(root:&Path)->Vec<assets::Mission>{
 let won=won();
 assets::campaign(root).into_iter().filter(|mission|!mission.tutorial&&assets::resolve_game_ref(root,&mission.map).and_then(|map|mark(&map)).is_none_or(|mark|!won.contains_key(&mark))).collect()
}
/// The map of a mission by its number.
pub fn map_of(root:&Path,index:u32)->Option<PathBuf>{
 let mission=assets::campaign(root).into_iter().find(|mission|!mission.tutorial&&mission.index==index)?;
 assets::lookup_in_root(root,mission.map.rsplit_once(':').map_or(mission.map.as_str(),|(_,map)|map))
}
/// The map of the city between the missions, if the game or the mod has one.
fn city(root:&Path)->Option<PathBuf>{assets::lookup_in_root(root,&format!("Maps/{}.e4m",scripts::city::CITY))}
/// What the city before a mission is saved as.
pub fn chapter(mission:u32)->String{format!("Kampagne {mission}")}
/// Where the campaign goes on: with the `training` if the player wants that first, in the city as it was saved, in the city before the next mission, or with the first mission.
fn onward(root:&Path,training:bool)->Option<(PathBuf,Option<PathBuf>)>{
 let left=ahead(root);
 let first=left.first().map(|mission|mission.index)?;
 let missions=assets::campaign(root);
 // Nothing is won yet: the campaign is a new one.
 if let Some(map)=missions.iter().find(|mission|mission.tutorial).filter(|_|training&&left.len()+1==missions.len()).and_then(|mission|assets::resolve_game_ref(root,&mission.map)) {
  if mark(&map).is_none_or(|mark|!won().contains_key(&mark)){return Some((map,None));}
 }
 let Some(city)=city(root).filter(|_|scripts::city::leads_to(root,first)) else{return Some((map_of(root,first)?,None))};
 let saved=games(&city).into_iter().find(|game|game.name==chapter(first)).map(|game|game.file);
 Some((city,saved))
}
/// The arguments for a map or, without one, for the menu: those openEM4 was started with, less what belonged to the map before.
pub(crate) fn arguments(given:impl Iterator<Item=String>,map:Option<&Path>,game:Option<&Path>)->Vec<String>{
 let mut out=Vec::new();
 let mut given=given;
 while let Some(argument)=given.next() {
  if ["--map","--camera","--call","--nav-image","--load-file","--host","--players","--title","--join","--name","--held","--cargo"].contains(&argument.as_str()){given.next();}else if !["--challenge","--load","--no-intro","--serve","--edit","--through","--credits"].contains(&argument.as_str()){out.push(argument);}
 }
 // Who comes back from a map has seen the intro.
 match map{Some(map)=>out.extend(["--map".to_string(),map.to_string_lossy().into_owned()]),None=>out.push("--no-intro".into())}
 if let Some(game)=game{out.extend(["--load-file".to_string(),game.to_string_lossy().into_owned()]);}
 out
}
/// Starts openEM4 anew with a map or with the menu. The menu shows how far the map is until that has a window of its own.
pub fn open(map:Option<&Path>)->std::io::Result<()>{
 Command::new(env::current_exe()?).args(arguments(env::args().skip(1),map,None)).args(map.map(|_|"--through")).spawn().map(|_|())
}
/// Starts openEM4 anew with those who made the game, as after the last mission.
pub fn finale()->std::io::Result<()>{
 Command::new(env::current_exe()?).args(arguments(env::args().skip(1),None,None)).arg("--credits").spawn().map(|_|())
}

/// Takes up a saved game. If others play along they find it on the same port again.
pub fn take_up(map:&Path,game:&Path,host:Option<&coop::Host>)->std::io::Result<()>{
 let mut anew=Command::new(env::current_exe()?);
 anew.args(arguments(env::args().skip(1),Some(map),Some(game)));
 match host {
  Some(host)=>{anew.args(["--host",&host.port.to_string()]).env(coop::PASSWORD,&host.word);},
  None=>{anew.arg("--through");},
 }
 anew.spawn().map(|_|())
}

/// Puts an empty map for the game or a mod to those of the player.
fn begin(root:&Path,folder:&Path)->std::io::Result<PathBuf>{
 fs::create_dir_all(folder)?;
 let map=(1..).map(|n|folder.join(if n==1{"Neue Karte.e4m".to_string()}else{format!("Neue Karte {n}.e4m")})).find(|map|!map.exists()).unwrap_or_default();
 fs::write(map.with_extension("root"),format!("{}\n{}\n",root.display(),map.display()))?;
 fs::write(&map,em4_formats::e4m_write::blank())?;
 Ok(map)
}
/// Starts openEM4 anew to change a map.
fn edit(map:&Path)->std::io::Result<()>{
 Command::new(env::current_exe()?).args(arguments(env::args().skip(1),Some(map),None)).arg("--edit").spawn().map(|_|())
}

/// The film behind the menu, which has no end, and how wide it is for its height.
// shortcut: its pictures are square like textures and taken to be meant for a screen of 4 to 3; compare it with the game.
const BACKDROP_FILM:&str="base:Video/video_background.mpg";
const BACKDROP:f32=4.0/3.0;
struct Backdrop{file:PathBuf,screen:Screen,since:f64,last:Instant}
impl Backdrop {
 fn open(file:PathBuf,context:&egui::Context)->Option<Self>{Some(Self{screen:Screen::open(0,&file,context)?,file,since:0.0,last:Instant::now()})}
 /// Goes on by the time that has passed, but does not catch up on what nobody saw while the window was away.
 fn follow(&mut self,context:&egui::Context){
  self.since+=self.last.elapsed().as_secs_f64().min(0.1);
  self.last=Instant::now();
  if !self.screen.follow(self.since){if let Some(again)=Backdrop::open(self.file.clone(),context){*self=again;}}
 }
}

/// Lists saved games.
pub fn choose(ui:&mut egui::Ui,skin:&Skin,kept:&[Kept])->Option<Choice>{
 let mut choice=None;
 egui::ScrollArea::vertical().max_height(300.0).show(ui,|ui|for one in kept{ui.horizontal(|ui|{
  if skin.push(ui,one.label(SystemTime::now())).clicked(){choice=Some(Choice::Load(one.file.clone()));ui.close_menu();}
  if delete(ui,skin){choice=Some(Choice::Delete(one.file.clone()));}
 });});
 choice
}
/// A button for what cannot be brought back, which asks once more.
fn delete(ui:&mut egui::Ui,skin:&Skin)->bool{
 let mut sure=false;
 skin.plate(ui,|ui|ui.menu_button("Löschen",|ui|if skin.push(ui,"Endgültig löschen").clicked(){sure=true;ui.close_menu();}).response);
 sure
}

/// How often the network is searched for games while the page for it is open.
const SEARCH:Duration=Duration::from_secs(4);
/// The address and the name the player last joined a game with.
#[derive(Clone,Default)]
pub(crate) struct Together{pub(crate) address:String,pub(crate) name:String,
 /// What an own game is called, if not like the player.
 pub(crate) server:String,
 /// Not kept, since everybody could read it there.
 pub(crate) word:String}
impl Together {
 pub(crate) fn load()->Self{
  let kept=state_dir().and_then(|dir|fs::read_to_string(dir.join("together.txt")).ok()).unwrap_or_default();
  let mut lines=kept.lines().map(str::to_string);
  Self{address:lines.next().unwrap_or_default(),name:lines.next().unwrap_or_default(),server:lines.next().unwrap_or_default(),word:String::new()}
 }
 pub(crate) fn save(&self)->std::io::Result<()>{
  let Some(dir)=state_dir() else{return Ok(())};
  fs::create_dir_all(&dir)?;
  fs::write(dir.join("together.txt"),format!("{}\n{}\n{}\n",self.address.trim(),self.name.trim(),self.server.trim()))
 }
}
/// Starts openEM4 anew to join the game of somebody else.
pub fn join(map:&Path,address:&str,name:&str,word:&str,view:Option<[f32;5]>)->std::io::Result<()>{
 let view=view.map(|view|["--camera".to_string(),view.map(|v|v.to_string()).join(",")]);
 Command::new(env::current_exe()?).args(arguments(env::args().skip(1),Some(map),None)).args(["--join",address.trim(),"--name",name.trim()]).args(view.into_iter().flatten()).env(coop::PASSWORD,word).spawn().map(|_|())
}

/// What the menu shows: its first page or what one of the buttons there leads to.
#[derive(Clone,Copy,Debug,PartialEq)]
enum Page{Main,Campaign,Free,Join,Mods,
 /// One of the sources.
 Mod(usize),Games,Settings,About}
/// The pages by the buttons of the game that lead there, with their titles and what the menu says about them.
const PAGES:[(&str,Page,&str,&str);7]=[
 ("startgame",Page::Campaign,"Kampagne","Die Missionen des Spiels in ihrer Reihenfolge. Jede lässt sich einzeln starten."),
 ("freeplay",Page::Free,"Freies Spiel","Das Training, das freie Spiel und deine eigenen Karten."),
 ("multiplayer",Page::Join,"Multiplayer","Zu zweit, zu dritt oder zu viert spielen: selbst ein Spiel stellen oder einem beitreten."),
 ("mods",Page::Mods,"Mods","Die Karten und Missionen deiner Mods."),
 ("options",Page::Settings,"Einstellungen","Spiel, Grafik, Sound und dein Name im Mehrspieler."),
 ("savegames",Page::Games,"Spielstände","Gespeicherte Spiele fortsetzen oder löschen."),
 ("credits",Page::About,"Credits","Wer das Spiel gemacht hat und was openEM4 ist.")];
/// The device of the main menu: where its upper left corner is and how large it is drawn.
pub struct Device{pub corner:egui::Pos2,pub scale:f32}
impl Device {
 /// As large as the window has room for.
 pub fn new(ctx:&egui::Context)->Self{
  let whole=ctx.screen_rect();
  let scale=(whole.width()/DEVICE[1].x).min(whole.height()/DEVICE[1].y);
  Device{corner:whole.center()-DEVICE[0]*scale,scale}
 }
 /// Its first page, with what `say` has about the button the pointer is on. Gives the button that was clicked.
 pub fn front(&self,ctx:&egui::Context,skin:&Skin,show:&dyn Fn(&str)->Show,say:&dyn Fn(Option<&str>)->String)->Option<String>{
  let on=skin.dialog("mainmenu").zip(ctx.pointer_hover_pos()).and_then(|(dialog,at)|dialog.button_at(((at-self.corner)/self.scale).to_pos2()));
  let show=|path:&str|if path=="helpText"{Show::text(say(on))}else{show(path)};
  skin.draw(ctx,"mainmenu","",self.corner,egui::vec2(1024.0,768.0),self.scale,&show,|_,_|{}).into_iter().next().map(|click|click.path)
 }
 /// A page with a title. Gives whether the player goes on with what is on it, which not every page has him do, or back.
 /// `challenge` has it show the tabs for the two kinds of free play.
 pub fn page(&self,ctx:&egui::Context,skin:&Skin,title:&str,goes:bool,challenge:Option<&mut bool>,add:impl FnOnce(&mut egui::Ui))->Option<bool>{
  let &Device{corner,scale}=self;
  let on=challenge.as_deref().copied();
  let show=|path:&str|match path {
   KINDS if on.is_some()=>Show::on(on==Some(false)),
   "btnSelectChallenge" if on.is_some()=>Show::on(on==Some(true)),
   "btnOk"=>Show::hidden(!goes),
   _=>Show::hidden(!["btnCancel","bmpPdaBackground"].contains(&path)),
  };
  let clicks=skin.draw(ctx,"page","",corner,egui::vec2(1024.0,768.0),scale,&show,|ui,_|{
   skin::write(ui.painter(),title,egui::Rect::from_min_size(corner+egui::vec2(FIELD.min.x,263.0)*scale,egui::vec2(FIELD.width(),20.0)*scale),egui::Align2::LEFT_CENTER,scale*1.2);
   let field=egui::Rect::from_min_size(corner+FIELD.min.to_vec2()*scale,FIELD.size()*scale);
   ui.allocate_ui_at_rect(field,|ui|{
    ui.set_clip_rect(field);
    let by=scale/USUAL;
    let style=ui.style_mut();
    for font in style.text_styles.values_mut(){font.size*=by;}
    let spacing=&mut style.spacing;
    for space in [&mut spacing.item_spacing,&mut spacing.button_padding,&mut spacing.interact_size]{*space*=by;}
    for width in [&mut spacing.slider_width,&mut spacing.icon_width,&mut spacing.icon_width_inner,&mut spacing.icon_spacing]{*width*=by;}
    add(ui);
   });
  });
  if let Some(challenge)=challenge{for click in &clicks{if click.path==KINDS{*challenge=false;}else if click.path=="btnSelectChallenge"{*challenge=true;}}}
  clicks.iter().find_map(|click|match click.path.as_str(){"btnOk"=>Some(true),"btnCancel"=>Some(false),_=>None})
 }
}
/// The tab for the endless game, beside which there is one for the challenge.
const KINDS:&str="btnSelectNeverending";
/// The part of a page of the game that is empty, in the units of its file, and the device around it: middle and size.
const FIELD:egui::Rect=egui::Rect{min:egui::pos2(255.0,301.0),max:egui::pos2(776.0,473.0)};
const DEVICE:[egui::Vec2;2]=[egui::vec2(513.0,385.0),egui::vec2(890.0,535.0)];
/// How large the page of the game is drawn where the text on it has its usual size.
const USUAL:f32=1.1;
/// Whether a map can be played as the challenge: it is one of the free play, and there are rules for it beside it.
fn dares(map:&Path)->bool{
 let rules=match assets::map_name(map).to_lowercase().as_str(){"freeplay"=>"fp_params_challenge.xml","dfreeplay"=>"fp_params_challenge_d.xml",_=>return false};
 map.parent().and_then(Path::parent).is_some_and(|root|root.join("Specs").join(rules).is_file())
}
/// What the player did on a page: the map he clicked with the saved game to take up, one of his own he deleted, the one
/// the pointer is on and the one he will probably click next.
#[derive(Default)]
struct Wish{picked:Option<(PathBuf,Option<PathBuf>)>,dropped:Option<PathBuf>,aimed:Option<PathBuf>,likely:Option<PathBuf>}

/// How long the pointer rests on a map before it is loaded.
const AIMED:Duration=Duration::from_millis(250);
struct Menu{page:Page,quits:bool,skin:Rc<Skin>,game:Option<PathBuf>,together:Together,
 /// The map that loads while the player still looks around, and whether it was clicked.
 behind:Option<Behind>,going:Option<Loading>,
 options:Option<Options>,credits:Option<Credits>,campaign:Campaign,meet:Meet,mods:Rows,shelf:Shelf,
 /// Whether the free play is to be the challenge.
 challenge:bool,
 /// The map that is picked in a list.
 row:Option<PathBuf>,
 /// The transport plane the player loads before his mission.
 hold:Option<Hold>,
 /// The map the pointer is on and since when.
 aimed:Option<(PathBuf,Instant)>,
 /// The search for the map of a game that is to be joined, which would hold up the picture.
 looking:Option<std::sync::mpsc::Receiver<Result<PathBuf,String>>>,
 /// The games others have open in the same network, and the search for them with when it began.
 near:Vec<coop::Found>,finding:Option<(Instant,std::sync::mpsc::Receiver<Vec<coop::Found>>)>,
 /// The map the player wants to change.
 edited:Option<PathBuf>,typed:String,sources:Vec<Source>,won:Won,settings:Settings,problem:Option<String>,
 /// The saved games of each map that was listed.
 kept:HashMap<PathBuf,Vec<Kept>>,
 /// Where the campaign goes on.
 onward:Option<(PathBuf,Option<PathBuf>)>}
impl Menu {
 fn new(game:Option<PathBuf>,settings:Settings)->Self{
  let skin=Rc::new(game.as_deref().map_or_else(Skin::default,|game|Skin::menu(&game.join("Data"))));
  Menu{page:Page::Main,near:Vec::new(),finding:None,quits:false,onward:game.as_deref().and_then(|game|onward(&game.join("Data"),settings.training)),skin,behind:None,going:None,options:None,credits:None,campaign:Campaign::default(),meet:Meet::default(),mods:Rows::default(),shelf:Shelf::default(),challenge:false,row:None,hold:None,aimed:None,together:Together::load(),looking:None,edited:None,sources:game.as_deref().map(sources).unwrap_or_default(),typed:String::new(),won:won(),settings,problem:None,kept:HashMap::new(),game}
 }
 /// Loads a map that is likely to be wanted. One at a time, as a large mod fills gigabytes of memory.
 fn prepare(&mut self,map:&Path,game:Option<&Path>){
  let challenge=self.challenge&&game.is_none()&&dares(map);
  if self.behind.as_ref().is_some_and(|behind|behind.map==map&&behind.game.as_deref()==game&&behind.challenge==challenge){return;}
  self.behind=None;
  // What comes with the plane is not known yet.
  if game.is_none()&&Freight::of(map).is_some(){return;}
  self.load(map,game,challenge,None);
 }
 fn load(&mut self,map:&Path,game:Option<&Path>,challenge:bool,cargo:Option<&[String]>){
  match Behind::load(map,game,challenge,cargo,None) {
   Ok(behind)=>self.behind=Some(behind),
   Err(error)=>self.problem=Some(format!("Die Karte lässt sich nicht öffnen ({error}).")),
  }
 }
 /// Opens a map, after the player has loaded the plane if its mission begins with one.
 fn open(&mut self,map:&Path,game:Option<&Path>){
  self.hold=Hold::of(map).filter(|_|game.is_none());
  if self.hold.is_some(){self.behind=None;return;}
  self.prepare(map,game);
  // A plane whose window cannot be shown brings the usual.
  if self.behind.is_none()&&self.problem.is_none(){self.load(map,game,false,None);}
  self.go();
 }
 /// The player waits for the map that loads from now on.
 fn go(&mut self){self.going=self.behind.as_ref().map(|behind|Loading::new(&behind.map,behind.game.as_deref(),behind.challenge,behind.joins));}
 /// Whether the map that was clicked shows now, which ends the menu.
 fn gone(&mut self)->bool{
  if self.going.is_none(){return false;}
  match self.behind.as_mut().map(Behind::show) {
   Some(Ok(shown))=>shown,
   failed=>{
    if let Some(Err(error))=failed{self.problem=Some(format!("Die Karte lässt sich nicht öffnen ({error})."));}
    (self.behind,self.going)=(None,None);
    false
   },
  }
 }
 /// The map the player clicked, and the saved game to take up. What is behind the menu shows through it.
 fn draw(&mut self,ctx:&egui::Context,behind:Option<&egui::TextureHandle>)->Option<(PathBuf,Option<PathBuf>)>{
  if let Some(going)=&self.going {
   going.draw(ctx,self.behind.as_ref().map_or(0.0,|behind|f32::from(behind.far)/100.0));
   if ctx.input(|input|input.key_pressed(egui::Key::Escape)){(self.behind,self.going,self.hold)=(None,None,None);}
   return None;
  }
  if let Some(hold)=self.hold.as_mut() {
   match hold.draw(ctx) {
    Some(Done::Sent(cargo))=>{let map=hold.map.clone();self.load(&map,None,false,Some(&cargo));self.go();},
    Some(Done::Back)=>self.hold=None,
    None=>{},
   }
   return None;
  }
  if self.game.is_none() {
   egui::CentralPanel::default().show(ctx,|ui|{
    ui.heading("openEM4");
    ui.add_space(12.0);
    ui.label("EMERGENCY 4 wurde nicht gefunden. Bitte den Ordner angeben, in dem Em4.exe liegt:");
    ui.horizontal(|ui|{
     ui.add(egui::TextEdit::singleline(&mut self.typed).desired_width(520.0));
     if ui.button("Übernehmen").clicked() {
      let folder=PathBuf::from(self.typed.trim().trim_matches('"'));
      if is_game(&folder) {
       let kept=state_dir().map_or(Ok(()),|dir|fs::create_dir_all(&dir).and_then(|()|fs::write(dir.join("game.txt"),folder.to_string_lossy().as_bytes())));
       *self=Menu::new(Some(folder),self.settings);
       if let Err(error)=kept{self.problem=Some(format!("Der Ordner lässt sich nicht merken ({error})."));}
      }else{self.problem=Some("In diesem Ordner fehlen Data/Maps und Data/Specs.".into());}
     }
    });
    if let Some(problem)=&self.problem{ui.colored_label(Color32::from_rgb(235,120,100),problem);}
   });
   return None;
  }
  if let Some(picture)=behind {
   let whole=ctx.screen_rect();
   let shape=whole.width()/whole.height().max(1.0);
   let seen=egui::vec2((shape/BACKDROP).min(1.0),(BACKDROP/shape).min(1.0));
   ctx.layer_painter(egui::LayerId::background()).image(picture.id(),whole,egui::Rect::from_center_size(egui::pos2(0.5,0.5),seen),Color32::WHITE);
  }
  let mut wish=Wish::default();
  if ctx.input(|input|input.key_pressed(egui::Key::Escape)){self.back();}
  if ["mainmenu","page"].iter().all(|name|self.skin.dialog(name).is_some()){self.device(ctx,&mut wish);}else {
   // Without the pages of the game there are plain ones.
   egui::CentralPanel::default().show(ctx,|ui|{
    ui.horizontal_wrapped(|ui|for (_,page,title,_) in PAGES{if ui.selectable_label(self.page==page,title).clicked(){self.page=page;}});
    ui.separator();
    self.content(ui,&mut wish);
   });
  }
  let Wish{picked,dropped,aimed,mut likely}=wish;
  match (aimed,&self.aimed) {
   (Some(map),Some((before,since))) if map==*before=>if since.elapsed()>AIMED{likely=Some(map);},
   (map,_)=>self.aimed=map.map(|map|(map,Instant::now())),
  }
  if self.aimed.is_some(){ctx.request_repaint_after(AIMED);}
  if let Some(map)=likely.filter(|_|picked.is_none()){self.prepare(&map,None);}
  if let Some(map)=dropped {
   match fs::remove_file(&map) {
    Ok(())=>for beside in [map.with_extension("root"),map.with_extension("script"),assets::floor_beside(&map)]{let _=fs::remove_file(beside);},
    Err(error)=>self.problem=Some(format!("Die Karte lässt sich nicht löschen ({error}).")),
   }
   self.sources=self.game.as_deref().map(sources).unwrap_or_default();
  }
  picked
 }
 /// What was changed on the page with the settings counts from now on.
 fn set(&mut self,settings:Settings,name:String){
  // What loads behind the menu has the settings from before.
  if settings!=self.settings{self.behind=None;}
  if settings.training!=self.settings.training{self.onward=self.game.as_deref().and_then(|game|onward(&game.join("Data"),settings.training));}
  (self.settings,self.together.name)=(settings,name);
  if let Err(error)=self.settings.save().and_then(|()|self.together.save()){self.problem=Some(format!("Die Einstellungen lassen sich nicht merken ({error})."));}
 }
 fn back(&mut self){
  // Esc leaves the settings as the cross does.
  if let Some(options)=self.options.take(){let (settings,name)=options.before();self.set(settings,name);}
  self.credits=None;
  self.page=if matches!(self.page,Page::Mod(_)){Page::Mods}else{Page::Main};
 }
 fn title(&self)->&str{
  if let Page::Mod(i)=self.page{return self.sources.get(i).map_or("",|source|&source.name);}
  PAGES.iter().find(|page|page.1==self.page).map_or("",|page|page.2)
 }
 /// The menu on the device of the game, which comes closer for what one of its buttons leads to.
 fn device(&mut self,ctx:&egui::Context,wish:&mut Wish){
  let (skin,device)=(self.skin.clone(),Device::new(ctx));
  if self.page==Page::Main {
   let say=|on:Option<&str>|match (&self.problem,PAGES.iter().find(|page|on==Some(page.0))) {
    (_,Some(page))=>page.3,
    (Some(problem),None)=>problem,
    (None,None) if on==Some("quit")=>"openEM4 beenden.",
    _=>"openEM4\n\nEine freie Engine für die Karten und Mods von EMERGENCY 4.",
   }.to_string();
   if let Some(clicked)=device.front(ctx,&skin,&|path|Show::hidden(path=="back2game"),&say) {
    if clicked=="quit"{self.quits=true;}
    if let Some(page)=PAGES.iter().find(|page|page.0==clicked){(self.page,self.problem)=(page.1,None);}
   }
   return;
  }
  if self.page==Page::Settings&&skin.dialog("options").is_some() {
   let (mut settings,name)=(self.settings,&self.together.name);
   let options=self.options.get_or_insert_with(||Options::new(settings,name.clone()));
   let done=options.draw(ctx,&skin,&device,&mut settings);
   let name=options.name.clone();
   if settings!=self.settings||name!=self.together.name{self.set(settings,name);}
   if done{(self.options,self.page)=(None,Page::Main);}
   return;
  }
  if let Some(game)=self.game.as_ref().filter(|_|self.page==Page::About&&skin.dialog("credits").is_some()) {
   if self.credits.get_or_insert_with(||Credits::new(&game.join("Data"))).draw(ctx,&skin,&device){self.back();}
   return;
  }
  match self.page {
   Page::Campaign if skin.dialog("campaign").is_some()=>return self.campaign(ctx,&skin,&device,wish),
   Page::Mods if skin.dialog("mods").is_some()=>{
    let found:Vec<usize>=self.sources.iter().enumerate().filter(|(_,source)|![GAME,OWN].contains(&source.name.as_str())).map(|(i,_)|i).collect();
    let all:Vec<About>=found.iter().map(|&i|self.sources[i].about.clone()).collect();
    match pages::mods(&mut self.mods,ctx,&skin,&device,&all) {
     Some(Some(row))=>{self.page=Page::Mod(found[row]);wish.likely=self.sources[found[row]].maps.first().map(|entry|entry.map.clone());},
     Some(None)=>self.back(),
     None=>{},
    }
    return;
   },
   Page::Games if skin.dialog("saves").is_some()=>return self.shelf(ctx,&skin,&device,wish),
   Page::Join if skin.dialog("meet").is_some()&&skin.dialog("create").is_some()=>return self.meet(ctx,&skin,&device),
   _=>{},
  }
  let title=self.title().to_string();
  let mut challenge=self.challenge;
  let source=match self.page{Page::Free=>self.sources.iter().position(|source|source.name==GAME),Page::Mod(i)=>Some(i),_=>None};
  let tabs=self.dared(source).then_some(&mut challenge);
  let maps=matches!(self.page,Page::Campaign|Page::Free|Page::Mod(_));
  let done=device.page(ctx,&skin,&title,maps,tabs,|ui|self.content(ui,wish));
  self.challenge=challenge;
  match done{Some(true)=>wish.picked=self.row.clone().map(|map|(map,None)),Some(false)=>self.back(),None=>{},}
 }
 fn campaign(&mut self,ctx:&egui::Context,skin:&Skin,device:&Device,wish:&mut Wish){
  let Some(source)=self.sources.iter().find(|source|source.name==GAME) else{return self.back()};
  let lines:Vec<Line>=source.missions.iter().map(|entry|Line{title:entry.label.clone(),won:mark(&entry.map).and_then(|mark|self.won.get(&mark).copied()),extra:entry.extra}).collect();
  match self.campaign.draw(ctx,skin,device,&lines,&source.awards,self.onward.is_some()) {
   Some(Course::Back)=>self.back(),
   Some(Course::Onward)=>wish.picked=self.onward.clone(),
   Some(Course::Play(i))=>wish.picked=Some((source.missions[i].map.clone(),None)),
   Some(Course::Edit(i))=>self.edited=Some(source.missions[i].map.clone()),
   Some(Course::Anew)=>{
    let root=source.root.clone();
    if let Err(error)=state_dir().ok_or_else(||std::io::ErrorKind::NotFound.into()).and_then(|dir|anew(&dir,&root)) {
     (self.problem,self.page)=(Some(format!("Die neue Kampagne lässt sich nicht beginnen ({error}).")),Page::Main);
     return;
    }
    (self.won,self.kept,self.sources)=(won(),HashMap::new(),self.game.as_deref().map(sources).unwrap_or_default());
    self.onward=onward(&root,self.settings.training);
    wish.picked=self.onward.clone();
   },
   None=>{},
  }
 }
 /// What a map is called that others play on.
 fn titled(sources:&[Source],wanted:&str)->String{
  let found=sources.iter().flat_map(|source|source.maps.iter().chain(&source.missions).chain(&source.city).map(move |entry|(source,entry))).find(|(_,entry)|mark(&entry.map).as_deref()==Some(wanted));
  found.map_or_else(||format!("{wanted}, hier nicht vorhanden"),|(source,entry)|if source.name==GAME{entry.label.clone()}else{format!("{}: {}",source.name,entry.label)})
 }
 /// Looks for the games in the network every few seconds.
 fn seek(&mut self,ctx:&egui::Context){
  if let Some(found)=self.finding.as_ref().and_then(|(_,found)|found.try_recv().ok()){self.near=found;}
  if self.finding.as_ref().is_none_or(|(since,_)|since.elapsed()>SEARCH) {
   let (to,from)=std::sync::mpsc::channel();
   std::thread::spawn(move ||to.send(coop::find()));
   self.finding=Some((Instant::now(),from));
  }
  ctx.request_repaint_after(Duration::from_millis(500));
 }
 /// Looks which map the host plays on. Once it is found the menu loads it.
 fn connect(&mut self){
  self.problem=self.together.save().err().map(|error|format!("Die Adresse lässt sich nicht merken ({error})."));
  let maps:Vec<PathBuf>=self.sources.iter().flat_map(|source|source.maps.iter().chain(&source.missions)).map(|entry|entry.map.clone()).collect();
  let (address,word,(to,from))=(self.together.address.clone(),self.together.word.clone(),std::sync::mpsc::channel());
  std::thread::spawn(move ||to.send(coop::look(&address,&word,maps)));
  self.looking=Some(from);
 }
 fn meet(&mut self,ctx:&egui::Context,skin:&Skin,device:&Device){
  self.seek(ctx);
  // The free play of the game as it is and as the challenge, then that of each mod.
  let grounds:Vec<Ground>=self.sources.iter().flat_map(|source|source.maps.iter().filter(|entry|source.name!=GAME||dares(&entry.map)).flat_map(move |entry|[false,true].into_iter().filter(|&challenge|!challenge||dares(&entry.map)).map(move |challenge|{
   let label=if challenge{"Herausforderung"}else if dares(&entry.map){"Endlosspiel"}else{&entry.label};
   Ground{label:if source.name==GAME{label.into()}else{format!("{}: {label}",source.name)},map:entry.map.clone(),challenge}
  }))).collect();
  let sources=&self.sources;
  match self.meet.draw(ctx,skin,device,&mut self.together,&self.near,&|map|Self::titled(sources,map),&grounds,self.looking.is_some(),self.problem.as_deref()) {
   Some(Meeting::Back)=>self.back(),
   Some(Meeting::Join)=>self.connect(),
   Some(Meeting::Open(at,players))=>{
    self.problem=self.together.save().err().map(|error|format!("Der Name lässt sich nicht merken ({error})."));
    let shared=["--host".to_string(),coop::PORT.to_string(),"--players".into(),players.to_string(),"--title".into(),self.together.server.trim().into()];
    // What loaded while the player looked around gives way.
    self.behind=None;
    match Behind::load(&grounds[at].map,None,grounds[at].challenge,None,Some((&shared,&self.together.word))) {
     Ok(behind)=>{self.behind=Some(behind);self.go();},
     Err(error)=>self.problem=Some(format!("Die Karte lässt sich nicht öffnen ({error}).")),
    }
   },
   None=>{},
  }
 }
 fn shelf(&mut self,ctx:&egui::Context,skin:&Skin,device:&Device,wish:&mut Wish){
  let mut all:Vec<(String,Kept)>=Vec::new();
  for source in &self.sources{for entry in source.missions.iter().chain(&source.maps).chain(&source.city) {
   let title=if source.name==GAME{entry.label.clone()}else{format!("{}: {}",source.name,entry.label)};
   all.extend(self.kept.entry(entry.map.clone()).or_insert_with(||games(&entry.map)).iter().map(|game|(title.clone(),game.clone())));
  }}
  all.sort_by(|a,b|b.1.since.cmp(&a.1.since));
  let map=|file:&Path|self.kept.iter().find(|(_,games)|games.iter().any(|game|game.file==file)).map(|(map,_)|map.clone());
  match self.shelf.draw(ctx,skin,device,&all,false) {
   Some(Choice::Back)=>self.back(),
   Some(Choice::Load(file))=>wish.picked=map(&file).map(|map|(map,Some(file))),
   Some(Choice::Delete(file))=>{
    if let Err(error)=forget(&file){(self.problem,self.page)=(Some(format!("Der Spielstand lässt sich nicht löschen ({error}).")),Page::Main);}
    self.kept.clear();
   },
   Some(Choice::Save(..))|None=>{},
  }
 }
 /// Whether there is a challenge beside the endless game.
 fn dared(&self,source:Option<usize>)->bool{source.and_then(|i|self.sources.get(i)).is_some_and(|source|source.maps.iter().any(|entry|dares(&entry.map)))}
 fn content(&mut self,ui:&mut egui::Ui,wish:&mut Wish){
  if let Some(problem)=&self.problem{ui.colored_label(Color32::from_rgb(255,170,150),problem);}
  let [game,own]=[GAME,OWN].map(|name|self.sources.iter().position(|source|source.name==name));
  match self.page {
   Page::Main=>{},
   Page::Join=>{ui.label("Dem Spiel fehlen in UI/Game/Multiplayer die Seiten für mehrere Spieler.");},
   Page::Settings=>{ui.label("Dem Spiel fehlt UI/Game/MainMenu/Options/optionsmenu.xml, die Seite für die Einstellungen.");},
   Page::About=>{
    ui.label(concat!("openEM4 ",env!("CARGO_PKG_VERSION"),", freie Software unter der MIT-Lizenz."));
    ui.label("Bilder, Töne, Karten und Regeln liest openEM4 aus deiner Installation von EMERGENCY 4 Deluxe und aus deinen Mods. Es ändert dort nichts und bringt selbst nichts davon mit.");
    ui.label("Quelltext: github.com/itshypax/openEM4");
   },
   Page::Free=>{
    self.kinds(ui,game);
    let groups:Vec<_>=[game,own].into_iter().flatten().map(|i|(i,false)).collect();
    self.entries(ui,&groups,wish);
   },
   Page::Mod(i)=>{
    self.kinds(ui,Some(i));
    if let Some(source)=self.sources.get(i).filter(|source|!source.awards.is_empty()){ui.label(source.awards.iter().map(|(_,award)|award.as_str()).collect::<Vec<_>>().join(", "));}
    self.entries(ui,&[(i,true),(i,false)],wish);
   },
   page=>{egui::ScrollArea::vertical().auto_shrink([false;2]).id_source(format!("{page:?}")).show(ui,|ui|match page {
    Page::Campaign=>if let Some(i)=game {
     if self.onward.is_some() {
      let button=self.skin.push(ui,"Kampagne fortsetzen").on_hover_text("Führt in deine Stadt, wo du die Ziele vor dem nächsten Einsatz erreichst, oder zum ersten Einsatz.");
      if button.clicked(){wish.picked=self.onward.clone();}
     }
     self.entries(ui,&[(i,true)],wish);
    },
    Page::Mods=>self.mods(ui,wish),
    _=>self.games(ui,wish),
   });},
  }
 }
 /// The two kinds of free play, where a source has both.
 fn kinds(&mut self,ui:&mut egui::Ui,source:Option<usize>){
  if !self.dared(source){return;}
  if self.skin.dialog("page").is_none_or(|page|page.find(KINDS).is_none()){ui.horizontal(|ui|for (challenge,name) in [(false,"Endlosspiel"),(true,"Herausforderung")]{ui.selectable_value(&mut self.challenge,challenge,name);});}
  ui.label(if self.challenge{"Das freie Spiel wird mit der Zeit immer schwerer. Je länger du durchhältst, desto mehr Punkte bekommst du. Speichern geht hier nicht."}else{"Das freie Spiel dauert, so lange du willst."});
 }
 fn mods(&mut self,ui:&mut egui::Ui,wish:&mut Wish){
  if self.sources.iter().all(|source|[GAME,OWN].contains(&source.name.as_str())){ui.label("Im Ordner Mods des Spiels liegt noch keine Mod mit Karten.");}
  for (i,source) in self.sources.iter().enumerate() {
   if [GAME,OWN].contains(&source.name.as_str()){continue;}
   let high=ui.spacing().interact_size.y*1.6;
   let row=ui.add_sized([ui.available_width(),high],egui::Button::new("").frame(false));
   if !ui.is_rect_visible(row.rect){continue;}
   if row.hovered(){ui.painter().rect_filled(row.rect,3.0,Color32::from_white_alpha(30));}
   let icon=egui::Rect::from_min_size(row.rect.min,egui::Vec2::splat(high)).shrink(2.0);
   if let Some(picture)=self.skin.picture(ui.ctx(),&source.about.icon.to_string_lossy()){picture.fill(ui.painter(),icon,Color32::WHITE);}
   let font=egui::TextStyle::Button.resolve(ui.style());
   ui.painter().text(egui::pos2(icon.right()+high*0.3,row.rect.center().y),egui::Align2::LEFT_CENTER,&source.name,font,Color32::WHITE);
   if row.clicked(){self.page=Page::Mod(i);wish.likely=source.maps.first().map(|entry|entry.map.clone());}
  }
 }
 /// The maps and missions of some sources. One is picked with a click and starts with two, and below is what else can be done with it.
 fn entries(&mut self,ui:&mut egui::Ui,groups:&[(usize,bool)],wish:&mut Wish){
  let scale=ui.spacing().interact_size.y/18.0*USUAL;
  let rows:Vec<(usize,bool,usize)>=groups.iter().filter_map(|&(i,missions)|Some((i,missions,self.sources.get(i)?))).flat_map(|(i,missions,source)|(0..if missions{source.missions.len()}else{source.maps.len()}).map(move |n|(i,missions,n))).collect();
  let sources=&self.sources;
  let entry=|&(i,missions,n):&(usize,bool,usize)|if missions{&sources[i].missions[n]}else{&sources[i].maps[n]};
  if !rows.iter().any(|row|Some(&entry(row).map)==self.row.as_ref()){self.row=rows.first().map(|row|entry(row).map.clone());}
  let row=rows.iter().find(|row|Some(&entry(row).map)==self.row.as_ref()).copied();
  let root=groups.iter().filter_map(|&(i,_)|sources.get(i)).map(|source|&source.root).find(|root|!root.as_os_str().is_empty()).cloned();
  let (mut edited,mut begins)=(None,false);
  ui.with_layout(egui::Layout::bottom_up(egui::Align::Min),|ui|{
   ui.horizontal(|ui|{
    if let Some(row)=row {
     let entry=entry(&row);
     if let Some(last)=self.kept.entry(entry.map.clone()).or_insert_with(||games(&entry.map)).first() {
      if self.skin.push(ui,"Fortsetzen").on_hover_text(format!("Spielstand laden: {}",last.label(SystemTime::now()))).clicked(){wish.picked=Some((entry.map.clone(),Some(last.file.clone())));}
     }
     if self.skin.push(ui,"Bearbeiten").on_hover_text("Objekte setzen, verschieben und entfernen. Gespeichert wird eine eigene Karte, das Spiel bleibt, wie es ist.").clicked(){edited=Some(entry.map.clone());}
     if sources[row.0].name==OWN&&delete(ui,&self.skin){wish.dropped=Some(entry.map.clone());}
    }
    if root.is_some(){begins=self.skin.push(ui,"Neue Karte").on_hover_text("Beginnt im Editor mit einer leeren Karte. Sie kann alles benutzen, was hier mitkommt.").clicked();}
   });
   ui.with_layout(egui::Layout::top_down(egui::Align::Min),|ui|egui::ScrollArea::vertical().auto_shrink([false;2]).show(ui,|ui|{
    ui.spacing_mut().item_spacing.y=scale;
    for row in &rows {
     let entry=entry(row);
     let (field,press)=ui.allocate_exact_size(egui::vec2(ui.available_width(),20.0*scale),egui::Sense::click());
     if !ui.is_rect_visible(field){continue;}
     let picked=self.row.as_ref()==Some(&entry.map);
     if picked||press.hovered(){ui.painter().rect_filled(field,0.0,Color32::from_rgba_unmultiplied(0,24,70,if picked{190}else{90}));}
     if press.hovered(){wish.aimed=Some(entry.map.clone());}
     if press.clicked(){self.row=Some(entry.map.clone());}
     if press.double_clicked(){wish.picked=Some((entry.map.clone(),None));}
     let inner=field.shrink2(egui::vec2(8.0*scale,0.0));
     let label=if row.1{format!("{}. {}",row.2+1,entry.label)}else{entry.label.clone()};
     skin::write(ui.painter(),&label,inner,egui::Align2::LEFT_CENTER,scale);
     let done=mark(&entry.map).filter(|_|row.1).and_then(|mark|self.won.get(&mark));
     let note=match done{Some(0)=>"Gewonnen".into(),Some(percent)=>format!("{percent} %"),None if sources[row.0].name==OWN=>"Eigene Karte".into(),None=>String::new()};
     skin::write(ui.painter(),&note,inner,egui::Align2::RIGHT_CENTER,scale);
    }
   }));
  });
  if let Some(root)=root.filter(|_|begins) {
   match own_maps().ok_or_else(||std::io::ErrorKind::NotFound.into()).and_then(|folder|begin(&root,&folder)) {
    Ok(map)=>edited=Some(map),
    Err(error)=>self.problem=Some(format!("Die Karte lässt sich nicht anlegen ({error}).")),
   }
  }
  if edited.is_some(){self.edited=edited;}
 }
 /// The saved games of all maps.
 fn games(&mut self,ui:&mut egui::Ui,wish:&mut Wish){
  let mut none=true;
  for source in &self.sources{for entry in source.missions.iter().chain(&source.maps).chain(&source.city) {
   let kept=self.kept.entry(entry.map.clone()).or_insert_with(||games(&entry.map));
   if kept.is_empty(){continue;}
   none=false;
   ui.strong(if source.name==GAME{entry.label.clone()}else{format!("{}: {}",source.name,entry.label)});
   match ui.push_id(&entry.map,|ui|choose(ui,&self.skin,kept)).inner {
    Some(Choice::Load(file))=>wish.picked=Some((entry.map.clone(),Some(file))),
    Some(Choice::Delete(file))=>{
     if let Err(error)=forget(&file){self.problem=Some(format!("Der Spielstand lässt sich nicht löschen ({error})."));}
     *kept=games(&entry.map);
    },
    _=>{},
   }
  }}
  if none{ui.label("Noch ist kein Spiel gespeichert. Das geht im Spiel mit F5 oder unter Esc, Spielstände.");}
 }
}

/// What the menu begins with.
#[derive(Clone,Copy)]
pub enum First<'a>{Intro,Page,Credits,Map(&'a Path,Option<&'a Path>)}
/// Shows the menu until the player has chosen a map or closed it.
pub fn run(game:Option<PathBuf>,settings:Settings,background:bool,problem:Option<String>,first:First)->Result<(),Box<dyn Error>>{
 if let Some(folder)=&game{if !is_game(folder){return Err(format!("{} has no Data/Maps and Data/Specs",folder.display()).into());}}
 let mut menu=Menu{problem,..Menu::new(game.or_else(find_game),settings)};
 match first {
  First::Map(map,game)=>menu.open(map,game),
  First::Credits if menu.game.is_some()=>menu.page=Page::About,
  _=>{},
 }
 let event_loop=EventLoop::new()?;
 let window=Arc::new(WindowBuilder::new().with_title("openEM4").with_inner_size(winit::dpi::LogicalSize::new(1200.0,720.0)).with_active(!background).build(&event_loop)?);
 let mut renderer=pollster::block_on(em4_render::Renderer::new(window.clone()))?;
 let mut overlay=Overlay::new(&window,renderer.device(),renderer.format());
 // Without a sound device the menu is silent, and so is a window nobody asked to see.
 let device=(!background).then(rodio::DeviceSinkBuilder::open_default_sink).and_then(Result::ok).map(|mut device|{device.log_on_drop(false);device});
 let mixer=||device.as_ref().map(|device|device.mixer());
 let data=menu.game.as_ref().map(|game|game.join("Data"));
 let find=|file:&str|data.as_deref().and_then(|data|assets::resolve_game_ref(data,file));
 let mut theatre=find("base:Video/intro.mpg").filter(|_|matches!(first,First::Intro)).and_then(|file|Theatre::open(&file,&overlay.context,mixer(),menu.settings.films));
 let mut whole=false;
 let mut backdrop=find(BACKDROP_FILM).and_then(|file|Backdrop::open(file,&overlay.context));
 let mut theme:Option<rodio::Player>=None;
 event_loop.set_control_flow(ControlFlow::Wait);
 event_loop.run(move |event,target|{
  let Event::WindowEvent{window_id,event}=event else{return};
  if window_id!=window.id(){return;}
  overlay.takes(&window,&event);
  match event {
   WindowEvent::CloseRequested=>target.exit(),
   WindowEvent::Resized(size)=>{renderer.resize(size.width,size.height);window.request_redraw();},
   WindowEvent::KeyboardInput{event:ref key,..} if theatre.is_some()=>{if Theatre::skips(key){theatre=None;}window.request_redraw();},
   WindowEvent::RedrawRequested=>{
    let mut picked=None;
    if theatre.as_mut().is_some_and(|film|!film.follow()){theatre=None;}
    if theatre.is_none() {
     if let Some(backdrop)=&mut backdrop{backdrop.follow(&overlay.context);}
     if theme.as_ref().is_none_or(rodio::Player::empty){theme=data.as_deref().zip(mixer()).and_then(|(data,mixer)|music::open(data,"mod:Audio/Soundtracks/01_maintheme.ogg",Duration::ZERO,mixer));}
     if let Some(theme)=&theme{theme.set_volume(menu.settings.volume*menu.settings.music);}
    }
    if whole!=(menu.settings.fullscreen&&!background) {
     whole=!whole;
     window.set_fullscreen(whole.then_some(winit::window::Fullscreen::Borderless(None)));
    }
    let mut skipped=false;
    let drawn=overlay.lay_out(&window,|ctx|match &theatre {
     Some(film)=>skipped|=hud::cinema(ctx,film.picture().id(),film.picture().aspect_ratio()),
     None=>picked=menu.draw(ctx,backdrop.as_ref().map(|backdrop|backdrop.screen.picture())).or(picked.take()),
    });
    if skipped{theatre=None;}
    if let Some((data,mixer))=data.as_deref().zip(mixer()).filter(|_|drawn.clicked){music::click(data,mixer,menu.settings.volume);}
    if let Some(found)=menu.looking.as_ref().and_then(|looking|looking.try_recv().ok()) {
     menu.looking=None;
     let Together{address,name,word,..}=menu.together.clone();
     let shared=["--join",address.trim(),"--name",name.trim()].map(String::from);
     // What loaded while the player looked around gives way.
     menu.behind=None;
     match found.and_then(|map|Behind::load(&map,None,false,None,Some((&shared,&word))).map_err(|error|format!("Die Karte lässt sich nicht öffnen ({error})."))) {
      Ok(behind)=>{menu.behind=Some(behind);menu.go();},
      Err(problem)=>menu.problem=Some(problem),
     }
    }
    if let Some(map)=menu.edited.take(){match edit(&map){Ok(())=>target.exit(),Err(error)=>menu.problem=Some(format!("Die Karte lässt sich nicht öffnen ({error})."))}}
    if let Some((map,game))=picked {
     menu.open(&map,game.as_deref());
    }
    if menu.gone()||menu.quits{target.exit();}
    let size=renderer.size();
    match renderer.render(|device,queue,encoder,frame|overlay.paint(&drawn,size,device,queue,encoder,frame)) {
     Ok(())=>{},
     Err(wgpu::SurfaceError::Lost|wgpu::SurfaceError::Outdated)=>{let size=window.inner_size();renderer.resize(size.width,size.height);window.request_redraw();},
     Err(wgpu::SurfaceError::OutOfMemory)=>target.exit(),
     Err(wgpu::SurfaceError::Timeout)=>log::warn!("GPU surface timeout"),
    }
    if theatre.is_some()||backdrop.is_some()||menu.looking.is_some()||menu.going.is_some()||overlay.context.has_requested_repaint(){window.request_redraw();}
   },
   _=>window.request_redraw(),
  }
 })?;
 Ok(())
}

#[cfg(test)]
mod tests {
 use super::*;
 #[test] fn the_last_saved_games_of_a_map_are_kept(){
  let folder=env::temp_dir().join(format!("openem4-saves-{}",std::process::id()));
  let at=|minutes:u64|SystemTime::UNIX_EPOCH+Duration::from_secs(1_700_000_000+minutes*60);
  fs::create_dir_all(&folder).unwrap();
  // What another map saved, a file half written and one with a name of its own are none of them.
  for name in ["m010.save","m01.new","m01.2.save"]{fs::write(folder.join(name),"").unwrap();}
  for minutes in 0..12{keep_in(&folder,"m01","",&[minutes as u8],at(minutes)).unwrap();}
  let kept=games_in(&folder,"m01");
  assert_eq!(kept.iter().map(|one|one.since).collect::<Vec<_>>(),(2..12).rev().map(at).collect::<Vec<_>>());
  assert_eq!((fs::read(&kept[0].file).unwrap(),fs::read(&kept[9].file).unwrap()),(vec![11],vec![2]));
  assert_eq!([11,12,30,71,131,1451,3000].map(|minutes|kept[0].age(at(minutes))),["gerade eben","vor 1 Minute","vor 19 Minuten","vor 1 Stunde","vor 2 Stunden","vor 1 Tag","vor 2 Tagen"]);
  // Those with a name stay whatever comes after them, until one of the same name takes their place.
  let named=|name:&str,minutes|{keep_in(&folder,"m01",name,&[99],at(minutes)).unwrap();games_in(&folder,"m01").into_iter().filter(|one|!one.name.is_empty()).map(|one|(one.name.clone(),one.since)).collect::<Vec<_>>()};
  named(" Vor dem Brand: 1. Versuch ",0);
  assert_eq!(named("Größe/..\\x",13),[("Größe_.._x".to_string(),at(13)),("Vor dem Brand_ 1. Versuch".to_string(),at(0))]);
  assert_eq!(named("größe/../x",12),[("größe_.._x".to_string(),at(12)),("Vor dem Brand_ 1. Versuch".to_string(),at(0))]);
  assert_eq!((games_in(&folder,"m01").len(),games_in(&folder,"m01")[0].label(at(15))),(12,"größe_.._x, vor 3 Minuten".into()));
  // A picture goes with its game.
  let last=games_in(&folder,"m01").remove(0).file;
  remember(&last,3725,[[7,8,9];GLIMPSE[0]*GLIMPSE[1]].concat()).unwrap();
  let (seconds,size,pixels)=glimpse(&last).unwrap();
  assert_eq!((seconds,size,&pixels[..3]),(3725,GLIMPSE,&[7,8,9][..]));
  forget(&last).unwrap();
  assert!(glimpse(&last).is_none()&&!beside(&last).exists());
  // The one from when there was one for each map counts too.
  fs::write(folder.join("m01.save"),"").unwrap();
  assert_eq!(games_in(&folder,"m01")[0].file,folder.join("m01.save"));
  assert!(folder.join("m01.2.save").is_file()&&folder.join("m010.save").is_file());
  fs::remove_dir_all(folder).unwrap();
 }
 #[test] fn a_new_map_belongs_to_its_mod_and_never_takes_the_place_of_another(){
  let folder=env::temp_dir().join(format!("openem4-begin-{}",std::process::id()));
  let maps=[0,1].map(|_|begin(Path::new("C:/Game/Mods/A mod"),&folder).unwrap());
  assert_eq!(maps,["Neue Karte.e4m","Neue Karte 2.e4m"].map(|name|folder.join(name)));
  assert_eq!((assets::data_root(&maps[1]).unwrap(),assets::home(&maps[1])),(PathBuf::from("C:/Game/Mods/A mod"),maps[1].clone()));
  assert!(em4_formats::e4m::parse(&fs::read(&maps[1]).unwrap()).unwrap().warnings.is_empty());
  fs::remove_dir_all(folder).unwrap();
 }
 #[test] fn the_menu_lists_what_game_and_mods_bring(){
  let game=env::temp_dir().join(format!("openem4-menu-{}",std::process::id()));
  let campaign="<campaign>\n<mission name=\"MISSION01\" index=\"1\" order=\"1\" final=\"1\" map=\"mod:Maps/m01.e4m\"/>\n<mission name=\"MISSION02\" index=\"2\" order=\"0\" map=\"mod:Maps/m02.e4m\"/>\n<mission name=\"Tutorial\" index=\"21\" order=\"9\" tutorial=\"1\" map=\"mod:Maps/tutorial.e4m\"/>\n</campaign>";
  for (file,text) in [("Data/Specs/campaign.xml",campaign),("Data/Lang/de/missiontitles.xml","<string name=\"MISSION01\">Kirche</string>"),
   ("Data/Maps/m01.e4m",""),("Data/Maps/m02.e4m",""),("Data/Maps/tutorial.e4m",""),("Data/Maps/dfreeplay.e4m",""),("Data/Maps/freeplay.e4m",""),("Data/Maps/multiplayer.e4m",""),
   ("Mods/Stadt/Specs/campaign.xml",campaign),("Mods/Stadt/Maps/m01.e4m",""),("Mods/Stadt/Maps/Alt.e4m",""),("Mods/Stadt/Maps/freeplay.e4m",""),("Mods/Leer/Specs/x.xml","")] {
   fs::create_dir_all(game.join(file).parent().unwrap()).unwrap();fs::write(game.join(file),text).unwrap();
  }
  assert!(is_game(&game));
  assert_eq!(["m01","m02"].map(|map|assets::mission(&game.join("Data"),map).map(|mission|mission.last)),[Some(true),Some(false)]);
  let labels=|entries:&[Entry]|entries.iter().map(|entry|entry.label.clone()).collect::<Vec<_>>();
  let found:Vec<_>=sources(&game).iter().map(|source|(source.name.clone(),labels(&source.missions),labels(&source.maps))).collect();
  let words=|words:&[&str]|words.iter().map(|word|word.to_string()).collect::<Vec<_>>();
  assert_eq!(found,vec![("Hauptspiel".into(),words(&["MISSION02","Kirche"]),words(&["Training","Freies Spiel","Freies Spiel Deluxe"])),("Stadt".into(),words(&["Kirche"]),words(&["Freies Spiel","Alt"]))]);
  assert_eq!(mark(&game.join("Mods/Stadt/Maps/M01.e4m")).as_deref(),Some("stadt/m01"));
  let after=|map:&str|next(&game.join(map)).map(|map|map.file_stem().unwrap().to_string_lossy().into_owned());
  assert_eq!(["Data/Maps/m02.e4m","Data/Maps/m01.e4m","Data/Maps/freeplay.e4m","Mods/Stadt/Maps/m01.e4m"].map(after),[Some("m01".into()),None,None,None]);
  fs::remove_dir_all(&game).unwrap();
 }
 #[test] fn the_buttons_of_the_game_lead_through_the_menu(){
  let entry=|name:&str|Entry{label:name.into(),map:format!("Maps/{name}.e4m").into(),extra:false};
  let source=|name:&str,missions:Vec<Entry>|Source{name:name.into(),root:PathBuf::new(),about:About::default(),awards:Vec::new(),missions,maps:vec![entry("frei")],city:None};
  let skin=Skin::of(&[
   ("mainmenu",r#"<dialog><button id="startgame" x="259" y="251" width="156" height="43"/><button id="mods" x="259" y="440" width="156" height="43"/><button id="quit" x="604" y="440" width="156" height="43"/></dialog>"#),
   ("page",r#"<dialog><button id="btnCancel" x="649" y="502" width="145" height="35"/><button id="btnOk" x="234" y="502" width="145" height="35"/></dialog>"#)]);
  let mut menu=Menu{game:Some("Spiel".into()),sources:vec![source(GAME,vec![entry("m01")]),source("Stadt",Vec::new())],skin:Rc::new(skin),problem:None,..Menu::new(None,Settings::default())};
  let ctx=egui::Context::default();
  crate::skin::dress(&ctx);
  let mut time=0.0;
  let mut click=|menu:&mut Menu,x:f32,y:f32|{
   let mut picked=None;
   for step in 0..6 {
    time+=0.3;
    let pos=egui::pos2(600.0,360.0)+(egui::vec2(x,y)-DEVICE[0])*(1200.0f32/890.0).min(720.0/535.0);
    let press=|pressed|egui::Event::PointerButton{pos,button:egui::PointerButton::Primary,pressed,modifiers:Default::default()};
    let events=match step{2=>vec![egui::Event::PointerMoved(pos)],3=>vec![press(true)],4=>vec![press(false)],_=>Vec::new()};
    let input=egui::RawInput{time:Some(time),screen_rect:Some(egui::Rect::from_min_size(egui::Pos2::ZERO,egui::vec2(1200.0,720.0))),events,..Default::default()};
    // The pointer stays too short on a map to have it loaded.
    menu.aimed=None;
    let _=ctx.run(input,|ctx|picked=menu.draw(ctx,None).or(picked.take()));
    if step==4{break;}
   }
   picked
  };
  assert!(click(&mut menu,300.0,270.0).is_none());
  assert_eq!(menu.page,Page::Campaign);
  assert!(click(&mut menu,FIELD.min.x+20.0,FIELD.min.y+6.0).is_none());
  assert_eq!(click(&mut menu,300.0,520.0),Some(("Maps/m01.e4m".into(),None)));
  assert_eq!(menu.page,Page::Campaign);
  assert!(click(&mut menu,700.0,520.0).is_none());
  assert_eq!(menu.page,Page::Main);
  click(&mut menu,300.0,460.0);
  assert_eq!(menu.page,Page::Mods);
  assert!(!menu.quits);
  click(&mut menu,700.0,520.0);
  click(&mut menu,700.0,460.0);
  assert!(menu.quits);
 }
 #[test] fn awards_come_for_missions_that_went_well(){
  let game=env::temp_dir().join(format!("openem4-awards-{}",std::process::id()));
  let award=|id:&str,asks:&str|format!("<award id=\"{id}\" text=\"ID_{id}\">{asks}</award>\n");
  let ask=|mission:u32|format!("<condition missionindex=\"{mission}\" minefficiency=\"90\"/>");
  for (file,text) in [("Data/Specs/campaign.xml","<mission name=\"A\" index=\"1\" map=\"mod:Maps/m01.e4m\"/>\n<mission name=\"B\" index=\"2\" map=\"mod:Maps/m02.e4m\"/>".to_string()),
   ("Data/Specs/awards.xml",award("fire",&(ask(1)+&ask(2)))+&award("dog",&ask(2))+&award("gold","")),("Data/Lang/de/score.xml","<string name=\"ID_fire\">Feuer!</string>".into()),
   ("Data/Maps/m01.e4m",String::new()),("Data/Maps/m02.e4m",String::new())] {
   fs::create_dir_all(game.join(file).parent().unwrap()).unwrap();fs::write(game.join(file),text).unwrap();
  }
  let has=|text:&str|awards(&game.join("Data"),&read_won(text)).into_iter().map(|(_,name)|name).collect::<Vec<_>>();
  // Missions that were won before anybody counted have no percent.
  assert_eq!([has("data/m01\ndata/m02\t95"),has("data/m01\t89\ndata/m02\t10")],[vec!["ID_dog".to_string()],vec![]]);
  assert_eq!(has("data/m01\t90\ndata/m02\t100"),["Feuer","ID_dog","ID_gold"]);
  // A new campaign forgets its missions and nothing else, and what was known before is still to be found.
  let won="data/fest\t80\ndata/m01\t90\ndata/m02\t100";
  fs::write(game.join("won.txt"),won).unwrap();
  anew(&game,&game.join("Data")).unwrap();
  assert_eq!(["won.txt","won.before.txt"].map(|file|fs::read_to_string(game.join(file)).unwrap()),["data/fest\t80",won]);
  fs::remove_dir_all(&game).unwrap();
 }
 #[test] fn the_arguments_of_the_map_before_are_left_out(){
  let given=||["--volume","0.5","--map","a.e4m","--call","rtw","--background"].into_iter().map(str::to_string);
  assert_eq!(arguments(given(),None,None),["--volume","0.5","--background","--no-intro"]);
  assert_eq!(arguments(["--no-intro".to_string()].into_iter(),Some(Path::new("b.e4m")),None),["--map","b.e4m"]);
  assert_eq!(arguments(given(),Some(Path::new("b.e4m")),None),["--volume","0.5","--background","--map","b.e4m"]);
  assert_eq!(arguments(given().chain(["--load".to_string(),"--load-file".into(),"a.save".into()]),Some(Path::new("b.e4m")),Some(Path::new("b.save"))),["--volume","0.5","--background","--map","b.e4m","--load-file","b.save"]);
 }
 #[test] fn steam_tells_its_libraries(){
  assert_eq!(libraries("\"0\"\n{\n\t\"path\"\t\t\"G:\\\\SteamLibrary\"\n\t\"label\"\t\t\"\"\n}"),[PathBuf::from("G:\\SteamLibrary")]);
 }
}
