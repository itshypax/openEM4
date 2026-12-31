//! What starts without a map: the missions and maps of the game and its mods to choose from.
use std::{collections::HashMap,env,error::Error,fs,path::{Path,PathBuf},process::Command,sync::Arc,time::{Duration,Instant,SystemTime}};
use egui::{Color32,RichText};
use winit::{event::{Event,WindowEvent},event_loop::{ControlFlow,EventLoop},window::WindowBuilder};
use crate::{assets,coop,curtain::Behind,hud,music,overlay::Overlay,scripts,settings::Settings,voices::{Screen,Theatre}};

/// A map to play, with the name the player reads.
#[derive(Clone,Debug,PartialEq)]
struct Entry{label:String,map:PathBuf}
/// The game or a mod with its missions in the order of the campaign and its other maps.
struct Source{name:String,awards:Vec<String>,missions:Vec<Entry>,maps:Vec<Entry>}
/// Maps nobody plays alone, by how their names begin: those of the multiplayer, what the editor saved and the picture behind
/// the campaign.
const LEFT_OUT:[&str;3]=["multiplayer","autosave","campaign"];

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
fn shelf(map:&Path)->Option<(PathBuf,String)>{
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
 for old in alike.skip(if name.is_empty(){KEPT-1}else{0}){fs::remove_file(old.file)?;}
 Ok(())
}
pub fn keep_game(map:&Path,name:&str,game:&[u8])->std::io::Result<()>{
 let (folder,shelf)=shelf(map).ok_or(std::io::ErrorKind::NotFound)?;
 keep_in(&folder,&shelf,name,game,SystemTime::now())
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
 let mut lines:Vec<String>=marks.iter().map(|(mark,percent)|format!("{mark}\t{percent}")).collect();
 lines.sort();
 fs::create_dir_all(&dir)?;
 fs::write(dir.join("won.txt"),lines.join("\n"))?;
 Ok(awards(&root,&marks).into_iter().filter(|award|!had.contains(award)).collect())
}
/// The awards the player has earned: each names the missions it takes and how well they have to go.
// shortcut: the last one names none and is taken to need all the others, as its words say; watch the game for it.
fn awards(root:&Path,won:&Won)->Vec<String>{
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
   earned.push(names.get(&key.to_lowercase()).map_or(key,|name|name).trim_end_matches('!').to_string());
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
  label:texts.get(&mission.name.to_lowercase()).cloned().unwrap_or(mission.name),map:assets::lookup_in_root(root,mission.map.rsplit_once(':').map_or(mission.map.as_str(),|(_,map)|map))?})).collect();
 let mut maps:Vec<Entry>=fs::read_dir(root.join("Maps")).into_iter().flatten().flatten().map(|entry|entry.path()).filter_map(|map|{
  let stem=map.file_stem()?.to_string_lossy().into_owned();
  let lower=stem.to_lowercase();
  if !map.extension()?.eq_ignore_ascii_case("e4m")||LEFT_OUT.iter().any(|name|lower.starts_with(name))||missions.iter().any(|mission|mission.map==map){return None;}
  Some(Entry{label:match lower.as_str(){"freeplay"=>"Freies Spiel".into(),"dfreeplay"=>"Freies Spiel Deluxe".into(),"tutorial"=>"Training".into(),_=>stem},map})
 }).collect();
 // The training comes first, and the free play before maps that only have a file name.
 maps.sort_by_key(|entry|(entry.label!="Training",!entry.label.starts_with("Freies Spiel"),entry.label.to_lowercase()));
 Source{awards:awards(root,&won()),name,missions,maps}
}
/// The game first, then its mods by name, each if it has something to play.
fn sources(game:&Path)->Vec<Source>{
 let mut mods:Vec<Source>=fs::read_dir(game.join("Mods")).into_iter().flatten().flatten().filter(|entry|entry.path().is_dir())
  .map(|entry|source(entry.file_name().to_string_lossy().into_owned(),&entry.path())).collect();
 mods.sort_by_key(|source|source.name.to_lowercase());
 let mut own:Vec<Entry>=own_maps().and_then(|folder|fs::read_dir(folder).ok()).into_iter().flatten().flatten().map(|entry|entry.path()).filter(|map|map.extension().is_some_and(|kind|kind=="e4m"))
  .filter_map(|map|Some(Entry{label:map.file_stem()?.to_string_lossy().into_owned(),map})).collect();
 own.sort_by_key(|entry|entry.label.to_lowercase());
 let own=Source{name:OWN.into(),awards:Vec::new(),missions:Vec::new(),maps:own};
 [source("Hauptspiel".into(),&game.join("Data")),own].into_iter().chain(mods).filter(|source|!source.missions.is_empty()||!source.maps.is_empty()).collect()
}

/// The mission of the campaign that follows on this one.
pub fn next(map:&Path)->Option<PathBuf>{
 let (root,map)=(assets::data_root(map).ok()?,fs::canonicalize(map).ok()?);
 let mut missions=source(String::new(),&root).missions.into_iter().map(|mission|mission.map);
 missions.find(|mission|fs::canonicalize(mission).is_ok_and(|mission|mission==map))?;
 missions.next()
}
/// The arguments for a map or, without one, for the menu: those openEM4 was started with, less what belonged to the map before.
pub(crate) fn arguments(given:impl Iterator<Item=String>,map:Option<&Path>,game:Option<&Path>)->Vec<String>{
 let mut out=Vec::new();
 let mut given=given;
 while let Some(argument)=given.next() {
  if ["--map","--camera","--call","--nav-image","--load-file","--host","--join","--name","--held"].contains(&argument.as_str()){given.next();}else if !["--load","--no-intro","--serve","--edit"].contains(&argument.as_str()){out.push(argument);}
 }
 // Who comes back from a map has seen the intro.
 match map{Some(map)=>out.extend(["--map".to_string(),map.to_string_lossy().into_owned()]),None=>out.push("--no-intro".into())}
 if let Some(game)=game{out.extend(["--load-file".to_string(),game.to_string_lossy().into_owned()]);}
 out
}
/// Starts openEM4 anew with a map, there with a saved `game` of it if there is one, or with the menu.
// shortcut: a program of its own for each map, because a map is loaded before the window opens; keep the window once it shows how far loading is.
pub fn open(map:Option<&Path>,game:Option<&Path>)->std::io::Result<()>{
 Command::new(env::current_exe()?).args(arguments(env::args().skip(1),map,game)).spawn().map(|_|())
}

/// Takes up a saved game. If others play along they find it on the same port again.
pub fn take_up(map:&Path,game:&Path,host:Option<&coop::Host>)->std::io::Result<()>{
 let mut anew=Command::new(env::current_exe()?);
 anew.args(arguments(env::args().skip(1),Some(map),Some(game)));
 if let Some(host)=host{anew.args(["--host",&host.port.to_string()]).env(coop::PASSWORD,&host.word);}
 anew.spawn().map(|_|())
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

/// What the player wants with a saved game: to take it up, or to be rid of it.
pub enum Choice {Load(PathBuf),Delete(PathBuf)}
/// Lists saved games.
pub fn choose(ui:&mut egui::Ui,kept:&[Kept])->Option<Choice>{
 let mut choice=None;
 egui::ScrollArea::vertical().max_height(300.0).show(ui,|ui|for one in kept{ui.horizontal(|ui|{
  if ui.button(one.label(SystemTime::now())).clicked(){choice=Some(Choice::Load(one.file.clone()));ui.close_menu();}
  if delete(ui){choice=Some(Choice::Delete(one.file.clone()));}
 });});
 choice
}
/// A button for what cannot be brought back, which asks once more.
fn delete(ui:&mut egui::Ui)->bool{
 ui.menu_button("Löschen",|ui|{
  let sure=ui.button("Endgültig löschen").clicked();
  if sure{ui.close_menu();}
  sure
 }).inner.unwrap_or(false)
}

/// The address and the name the player last joined a game with.
#[derive(Clone,Default)]
struct Together{address:String,name:String,
 /// Not kept, since everybody could read it there.
 word:String}
impl Together {
 fn load()->Self{
  let kept=state_dir().and_then(|dir|fs::read_to_string(dir.join("together.txt")).ok()).unwrap_or_default();
  let mut lines=kept.lines().map(str::to_string);
  Self{address:lines.next().unwrap_or_default(),name:lines.next().unwrap_or_default(),word:String::new()}
 }
 fn save(&self)->std::io::Result<()>{
  let Some(dir)=state_dir() else{return Ok(())};
  fs::create_dir_all(&dir)?;
  fs::write(dir.join("together.txt"),format!("{}\n{}\n",self.address.trim(),self.name.trim()))
 }
}
/// Starts openEM4 anew to join the game of somebody else.
pub fn join(map:&Path,address:&str,name:&str,word:&str,view:Option<[f32;5]>)->std::io::Result<()>{
 let view=view.map(|view|["--camera".to_string(),view.map(|v|v.to_string()).join(",")]);
 Command::new(env::current_exe()?).args(arguments(env::args().skip(1),Some(map),None)).args(["--join",address.trim(),"--name",name.trim()]).args(view.into_iter().flatten()).env(coop::PASSWORD,word).spawn().map(|_|())
}

/// How long the pointer rests on a map before it is loaded.
const AIMED:Duration=Duration::from_millis(250);
struct Menu{game:Option<PathBuf>,together:Together,
 /// The map that loads while the player still looks around, and whether it was clicked.
 behind:Option<Behind>,going:bool,
 /// The map the pointer is on and since when.
 aimed:Option<(PathBuf,Instant)>,
 /// The search for the map of a game that is to be joined, which would hold up the picture.
 looking:Option<std::sync::mpsc::Receiver<Result<PathBuf,String>>>,
 /// The map the player wants to change.
 edited:Option<PathBuf>,typed:String,sources:Vec<Source>,chosen:usize,won:Won,settings:Settings,problem:Option<String>,
 /// The saved games of each map that was listed.
 kept:HashMap<PathBuf,Vec<Kept>>}
impl Menu {
 fn new(game:Option<PathBuf>,settings:Settings)->Self{
  Menu{behind:None,going:false,aimed:None,together:Together::load(),looking:None,edited:None,sources:game.as_deref().map(sources).unwrap_or_default(),typed:String::new(),chosen:0,won:won(),settings,problem:None,kept:HashMap::new(),game}
 }
 /// Loads a map that is likely to be wanted. One at a time, as a large mod fills gigabytes of memory.
 fn prepare(&mut self,map:&Path,game:Option<&Path>){
  if self.behind.as_ref().is_some_and(|behind|behind.map==map&&behind.game.as_deref()==game){return;}
  self.behind=None;
  match Behind::load(map,game) {
   Ok(behind)=>self.behind=Some(behind),
   Err(error)=>self.problem=Some(format!("Die Karte lässt sich nicht öffnen ({error}).")),
  }
 }
 /// Whether the map that was clicked shows now, which ends the menu.
 fn gone(&mut self)->bool{
  if !self.going{return false;}
  match self.behind.as_mut().map(Behind::show) {
   Some(Ok(shown))=>shown,
   failed=>{
    if let Some(Err(error))=failed{self.problem=Some(format!("Die Karte lässt sich nicht öffnen ({error})."));}
    (self.behind,self.going)=(None,false);
    false
   },
  }
 }
 /// The map the player clicked, and the saved game to take up. What is behind the menu shows through it.
 fn draw(&mut self,ctx:&egui::Context,behind:Option<&egui::TextureHandle>)->Option<(PathBuf,Option<PathBuf>)>{
  let (mut picked,mut dropped,mut aimed)=(None,None,None);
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
  let (mut aside,mut centre)=(egui::Frame::side_top_panel(&ctx.style()),egui::Frame::central_panel(&ctx.style()));
  if let Some(picture)=behind {
   let whole=ctx.screen_rect();
   let shape=whole.width()/whole.height().max(1.0);
   let seen=egui::vec2((shape/BACKDROP).min(1.0),(BACKDROP/shape).min(1.0));
   ctx.layer_painter(egui::LayerId::background()).image(picture.id(),whole,egui::Rect::from_center_size(egui::pos2(0.5,0.5),seen),Color32::WHITE);
   (aside.fill,centre.fill)=(Color32::from_black_alpha(215),Color32::from_black_alpha(200));
  }
  let mut likely=None;
  egui::SidePanel::left("sources").frame(aside).resizable(false).exact_width(300.0).show(ctx,|ui|{
   ui.add_space(16.0);
   ui.heading("openEM4");
   ui.add_space(8.0);
   egui::TopBottomPanel::bottom("settings").frame(egui::Frame::none()).show_separator_line(false).show_inside(ui,|ui|{
    ui.add_space(8.0);
    ui.weak("Bei jemandem mitspielen");
    ui.add(egui::TextEdit::singleline(&mut self.together.address).hint_text("Adresse des Gastgebers").char_limit(100)).on_hover_text("Der Gastgeber öffnet sein Spiel im Pausenfenster und liest dort die Adresse ab.");
    ui.add(egui::TextEdit::singleline(&mut self.together.name).hint_text("Dein Name").char_limit(24));
    ui.add(egui::TextEdit::singleline(&mut self.together.word).password(true).hint_text("Passwort, wenn es eins gibt").char_limit(64));
    let ready=self.looking.is_none()&&!self.together.address.trim().is_empty();
    if ui.add_enabled(ready,egui::Button::new(if self.looking.is_some(){"Verbinde ..."}else{"Beitreten"})).clicked() {
     self.problem=self.together.save().err().map(|error|format!("Die Adresse lässt sich nicht merken ({error})."));
     let maps:Vec<PathBuf>=self.sources.iter().flat_map(|source|source.maps.iter().chain(&source.missions)).map(|entry|entry.map.clone()).collect();
     let (address,word,(to,from))=(self.together.address.clone(),self.together.word.clone(),std::sync::mpsc::channel());
     std::thread::spawn(move ||to.send(coop::look(&address,&word,maps)));
     self.looking=Some(from);
    }
    ui.add_space(12.0);
    ui.weak("Einstellungen");
    if self.settings.show(ui){
     // What loads behind the menu has the settings from before.
     if !self.going{self.behind=None;}
     if let Err(error)=self.settings.save(){self.problem=Some(format!("Die Einstellungen lassen sich nicht merken ({error})."));}
    }
    ui.add_space(12.0);
   });
   egui::ScrollArea::vertical().auto_shrink([false;2]).show(ui,|ui|for (i,source) in self.sources.iter().enumerate() {
    if i>0&&source.name!=OWN&&(i==1||self.sources[i-1].name==OWN){ui.add_space(8.0);ui.weak("Mods");}
    if ui.selectable_label(self.chosen==i,&source.name).clicked(){self.chosen=i;likely=source.maps.first().map(|entry|entry.map.clone());}
   });
  });
  egui::CentralPanel::default().frame(centre).show(ctx,|ui|{
   let Some(source)=self.sources.get(self.chosen) else{return};
   ui.add_space(8.0);
   ui.heading(&source.name);
   if let Some(problem)=&self.problem{ui.colored_label(Color32::from_rgb(235,120,100),problem);}
   egui::ScrollArea::vertical().auto_shrink([false;2]).id_source(self.chosen).show(ui,|ui|{
    for (title,entries) in [("Karten",&source.maps),("Missionen",&source.missions)] {
     if entries.is_empty(){continue;}
     ui.add_space(12.0);
     ui.label(RichText::new(title).strong());
     if title=="Missionen"{for award in &source.awards{ui.colored_label(Color32::from_rgb(235,200,90),award);}}
     for (i,entry) in entries.iter().enumerate() {
      let mission=title=="Missionen";
      let done=mark(&entry.map).filter(|_|mission).and_then(|mark|self.won.get(&mark));
      let label=if mission{format!("{}. {}",i+1,entry.label)}else{entry.label.clone()};
      ui.horizontal(|ui|{
       if ui.allocate_ui_with_layout(egui::vec2(350.0,ui.spacing().interact_size.y),egui::Layout::top_down_justified(egui::Align::LEFT),|ui|{
        let button=ui.button(label);
        if button.hovered(){aimed=Some(entry.map.clone());}
        button
       }).inner.clicked(){picked=Some((entry.map.clone(),None));}
       if ui.button("Bearbeiten").on_hover_text("Objekte setzen, verschieben und entfernen. Gespeichert wird eine eigene Karte, das Spiel bleibt, wie es ist.").clicked(){self.edited=Some(entry.map.clone());}
       let kept=self.kept.entry(entry.map.clone()).or_insert_with(||games(&entry.map));
       if let Some(last)=kept.first() {
        if ui.button("Fortsetzen").on_hover_text(format!("Spielstand laden: {}",last.label(SystemTime::now()))).clicked(){picked=Some((entry.map.clone(),Some(last.file.clone())));}
       }
       let mut gone=None;
       if !kept.is_empty() {
        ui.menu_button("Spielstände",|ui|match choose(ui,kept){Some(Choice::Load(file))=>picked=Some((entry.map.clone(),Some(file))),Some(Choice::Delete(file))=>gone=Some(file),None=>{}});
       }
       if let Some(file)=gone {
        if let Err(error)=fs::remove_file(&file){self.problem=Some(format!("Der Spielstand lässt sich nicht löschen ({error})."));}
        *kept=games(&entry.map);
       }
       if source.name==OWN&&delete(ui){dropped=Some(entry.map.clone());}
       if let Some(percent)=done{ui.colored_label(Color32::from_rgb(110,200,120),if *percent>0{format!("☑ Erfüllt, {percent} %")}else{"☑ Erfüllt".into()});}
      });
     }
    }
   });
  });
  if self.going {
   egui::Area::new("loading".into()).order(egui::Order::Foreground).anchor(egui::Align2::CENTER_CENTER,[0.0,0.0]).show(ctx,|ui|egui::Frame::window(ui.style()).inner_margin(20.0).show(ui,|ui|ui.horizontal(|ui|{
    ui.spinner();
    ui.label("Die Karte wird geladen ...");
   })));
   return None;
  }
  match (aimed,&self.aimed) {
   (Some(map),Some((before,since))) if map==*before=>if since.elapsed()>AIMED{likely=Some(map);},
   (map,_)=>self.aimed=map.map(|map|(map,Instant::now())),
  }
  if self.aimed.is_some(){ctx.request_repaint_after(AIMED);}
  if let Some(map)=likely.filter(|_|picked.is_none()){self.prepare(&map,None);}
  if let Some(map)=dropped {
   match fs::remove_file(&map) {
    Ok(())=>{let _=fs::remove_file(map.with_extension("root"));},
    Err(error)=>self.problem=Some(format!("Die Karte lässt sich nicht löschen ({error}).")),
   }
   self.sources=self.game.as_deref().map(sources).unwrap_or_default();
   self.chosen=self.sources.iter().position(|source|source.name==OWN).unwrap_or(0);
  }
  picked
 }
}

/// Shows the menu until the player has chosen a map or closed it.
pub fn run(game:Option<PathBuf>,settings:Settings,intro:bool,background:bool,problem:Option<String>)->Result<(),Box<dyn Error>>{
 if let Some(folder)=&game{if !is_game(folder){return Err(format!("{} has no Data/Maps and Data/Specs",folder.display()).into());}}
 let mut menu=Menu{problem,..Menu::new(game.or_else(find_game),settings)};
 let event_loop=EventLoop::new()?;
 let window=Arc::new(WindowBuilder::new().with_title("openEM4").with_inner_size(winit::dpi::LogicalSize::new(1200.0,720.0)).with_active(!background).build(&event_loop)?);
 let mut renderer=pollster::block_on(em4_render::Renderer::new(window.clone()))?;
 let mut overlay=Overlay::new(&window,renderer.device(),renderer.format());
 // Without a sound device the menu is silent.
 let device=rodio::DeviceSinkBuilder::open_default_sink().ok().map(|mut device|{device.log_on_drop(false);device});
 let mixer=||device.as_ref().map(|device|device.mixer());
 let data=menu.game.as_ref().map(|game|game.join("Data"));
 let find=|file:&str|data.as_deref().and_then(|data|assets::resolve_game_ref(data,file));
 let mut theatre=find("base:Video/intro.mpg").filter(|_|intro).and_then(|file|Theatre::open(&file,&overlay.context,mixer(),menu.settings.volume));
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
    let mut skipped=false;
    let drawn=overlay.lay_out(&window,|ctx|match &theatre {
     Some(film)=>skipped|=hud::cinema(ctx,film.picture().id(),film.picture().aspect_ratio()),
     None=>picked=menu.draw(ctx,backdrop.as_ref().map(|backdrop|backdrop.screen.picture())).or(picked.take()),
    });
    if skipped{theatre=None;}
    if let Some((data,mixer))=data.as_deref().zip(mixer()).filter(|_|drawn.clicked){music::click(data,mixer,menu.settings.volume);}
    if let Some(found)=menu.looking.as_ref().and_then(|looking|looking.try_recv().ok()) {
     menu.looking=None;
     match found.and_then(|map|join(&map,&menu.together.address,&menu.together.name,&menu.together.word,None).map_err(|error|format!("Die Karte lässt sich nicht öffnen ({error})."))) {
      Ok(())=>target.exit(),
      Err(problem)=>menu.problem=Some(problem),
     }
    }
    if let Some(map)=menu.edited.take(){match edit(&map){Ok(())=>target.exit(),Err(error)=>menu.problem=Some(format!("Die Karte lässt sich nicht öffnen ({error})."))}}
    if let Some((map,game))=picked {
     menu.prepare(&map,game.as_deref());
     menu.going=true;
    }
    if menu.gone(){target.exit();}
    let size=renderer.size();
    match renderer.render(|device,queue,encoder,frame|overlay.paint(&drawn,size,device,queue,encoder,frame)) {
     Ok(())=>{},
     Err(wgpu::SurfaceError::Lost|wgpu::SurfaceError::Outdated)=>{let size=window.inner_size();renderer.resize(size.width,size.height);window.request_redraw();},
     Err(wgpu::SurfaceError::OutOfMemory)=>target.exit(),
     Err(wgpu::SurfaceError::Timeout)=>log::warn!("GPU surface timeout"),
    }
    if theatre.is_some()||backdrop.is_some()||menu.looking.is_some()||menu.going||overlay.context.has_requested_repaint(){window.request_redraw();}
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
  // The one from when there was one for each map counts too.
  fs::write(folder.join("m01.save"),"").unwrap();
  assert_eq!(games_in(&folder,"m01")[0].file,folder.join("m01.save"));
  assert!(folder.join("m01.2.save").is_file()&&folder.join("m010.save").is_file());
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
 #[test] fn awards_come_for_missions_that_went_well(){
  let game=env::temp_dir().join(format!("openem4-awards-{}",std::process::id()));
  let award=|id:&str,asks:&str|format!("<award id=\"{id}\" text=\"ID_{id}\">{asks}</award>\n");
  let ask=|mission:u32|format!("<condition missionindex=\"{mission}\" minefficiency=\"90\"/>");
  for (file,text) in [("Data/Specs/campaign.xml","<mission name=\"A\" index=\"1\" map=\"mod:Maps/m01.e4m\"/>\n<mission name=\"B\" index=\"2\" map=\"mod:Maps/m02.e4m\"/>".to_string()),
   ("Data/Specs/awards.xml",award("fire",&(ask(1)+&ask(2)))+&award("dog",&ask(2))+&award("gold","")),("Data/Lang/de/score.xml","<string name=\"ID_fire\">Feuer!</string>".into()),
   ("Data/Maps/m01.e4m",String::new()),("Data/Maps/m02.e4m",String::new())] {
   fs::create_dir_all(game.join(file).parent().unwrap()).unwrap();fs::write(game.join(file),text).unwrap();
  }
  let has=|text:&str|awards(&game.join("Data"),&read_won(text));
  // Missions that were won before anybody counted have no percent.
  assert_eq!([has("data/m01\ndata/m02\t95"),has("data/m01\t89\ndata/m02\t10")],[vec!["ID_dog".to_string()],vec![]]);
  assert_eq!(has("data/m01\t90\ndata/m02\t100"),["Feuer","ID_dog","ID_gold"]);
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
