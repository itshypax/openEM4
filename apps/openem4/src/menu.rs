//! What starts without a map: the missions and maps of the game and its mods to choose from.
use std::{collections::{HashMap,HashSet},env,error::Error,fs,path::{Path,PathBuf},process::Command,sync::Arc};
use egui::{Color32,RichText};
use winit::{event::{Event,WindowEvent},event_loop::{ControlFlow,EventLoop},window::WindowBuilder};
use crate::{assets,overlay::Overlay,scripts};

/// A map to play, with the name the player reads.
#[derive(Clone,Debug,PartialEq)]
struct Entry{label:String,map:PathBuf}
/// The game or a mod with its missions in the order of the campaign and its other maps.
struct Source{name:String,missions:Vec<Entry>,maps:Vec<Entry>}
/// Maps nobody plays alone, by how their names begin: those of the multiplayer, what the editor saved, the picture behind
/// the campaign and the training, which explains windows openEM4 does not have.
const LEFT_OUT:[&str;4]=["multiplayer","autosave","campaign","tutorial"];

/// The folder that keeps what openEM4 remembers of the player.
fn state_dir()->Option<PathBuf>{
 #[cfg(windows)]
 let base=env::var_os("LOCALAPPDATA").map(PathBuf::from);
 #[cfg(not(windows))]
 let base=env::var_os("XDG_DATA_HOME").map(PathBuf::from).or_else(||env::var_os("HOME").map(|home|PathBuf::from(home).join(".local/share")));
 base.map(|base|base.join("openEM4"))
}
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
fn mark(map:&Path)->Option<String>{
 let root=assets::data_root(map).ok()?;
 Some(format!("{}/{}",root.file_name()?.to_string_lossy(),map.file_stem()?.to_string_lossy()).to_lowercase())
}
fn won()->HashSet<String>{
 state_dir().and_then(|dir|fs::read_to_string(dir.join("won.txt")).ok()).map(|text|text.lines().map(str::to_string).collect()).unwrap_or_default()
}
/// Remembers that the player has won the mission of a map.
pub fn remember_won(map:&Path)->std::io::Result<()>{
 let (Some(dir),Some(mark))=(state_dir(),mark(map)) else{return Ok(())};
 let mut marks=won();
 if !marks.insert(mark){return Ok(());}
 let mut lines:Vec<String>=marks.into_iter().collect();
 lines.sort();
 fs::create_dir_all(&dir)?;
 fs::write(dir.join("won.txt"),lines.join("\n"))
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
  Some(Entry{label:match lower.as_str(){"freeplay"=>"Freies Spiel".into(),"dfreeplay"=>"Freies Spiel Deluxe".into(),_=>stem},map})
 }).collect();
 // The free play goes before maps that only have a file name.
 maps.sort_by_key(|entry|(!entry.label.starts_with("Freies Spiel"),entry.label.to_lowercase()));
 Source{name,missions,maps}
}
/// The game first, then its mods by name, each if it has something to play.
fn sources(game:&Path)->Vec<Source>{
 let mut mods:Vec<Source>=fs::read_dir(game.join("Mods")).into_iter().flatten().flatten().filter(|entry|entry.path().is_dir())
  .map(|entry|source(entry.file_name().to_string_lossy().into_owned(),&entry.path())).collect();
 mods.sort_by_key(|source|source.name.to_lowercase());
 std::iter::once(source("Hauptspiel".into(),&game.join("Data"))).chain(mods).filter(|source|!source.missions.is_empty()||!source.maps.is_empty()).collect()
}

/// The arguments for a map or, without one, for the menu: those openEM4 was started with, less what belonged to the map before.
fn arguments(given:impl Iterator<Item=String>,map:Option<&Path>)->Vec<String>{
 let mut out=Vec::new();
 let mut given=given;
 while let Some(argument)=given.next() {
  if ["--map","--camera","--call","--nav-image"].contains(&argument.as_str()){given.next();}else{out.push(argument);}
 }
 if let Some(map)=map{out.extend(["--map".to_string(),map.to_string_lossy().into_owned()]);}
 out
}
/// Starts openEM4 anew with a map, or with the menu.
// shortcut: a program of its own for each map, because a map is loaded before the window opens; keep the window once it shows how far loading is.
pub fn open(map:Option<&Path>)->std::io::Result<()>{
 Command::new(env::current_exe()?).args(arguments(env::args().skip(1),map)).spawn().map(|_|())
}

struct Menu{game:Option<PathBuf>,typed:String,sources:Vec<Source>,chosen:usize,won:HashSet<String>,problem:Option<String>}
impl Menu {
 fn new(game:Option<PathBuf>)->Self{
  Menu{sources:game.as_deref().map(sources).unwrap_or_default(),typed:String::new(),chosen:0,won:won(),problem:None,game}
 }
 /// The map the player clicked.
 fn draw(&mut self,ctx:&egui::Context)->Option<PathBuf>{
  let mut picked=None;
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
       *self=Menu::new(Some(folder));
       if let Err(error)=kept{self.problem=Some(format!("Der Ordner lässt sich nicht merken ({error})."));}
      }else{self.problem=Some("In diesem Ordner fehlen Data/Maps und Data/Specs.".into());}
     }
    });
    if let Some(problem)=&self.problem{ui.colored_label(Color32::from_rgb(235,120,100),problem);}
   });
   return None;
  }
  egui::SidePanel::left("sources").resizable(false).exact_width(300.0).show(ctx,|ui|{
   ui.add_space(16.0);
   ui.heading("openEM4");
   ui.add_space(8.0);
   egui::ScrollArea::vertical().auto_shrink([false;2]).show(ui,|ui|for (i,source) in self.sources.iter().enumerate() {
    if i==1{ui.add_space(8.0);ui.weak("Mods");}
    if ui.selectable_label(self.chosen==i,&source.name).clicked(){self.chosen=i;}
   });
  });
  egui::CentralPanel::default().show(ctx,|ui|{
   let Some(source)=self.sources.get(self.chosen) else{return};
   ui.add_space(8.0);
   ui.heading(&source.name);
   if let Some(problem)=&self.problem{ui.colored_label(Color32::from_rgb(235,120,100),problem);}
   egui::ScrollArea::vertical().auto_shrink([false;2]).id_source(self.chosen).show(ui,|ui|{
    for (title,entries) in [("Karten",&source.maps),("Missionen",&source.missions)] {
     if entries.is_empty(){continue;}
     ui.add_space(12.0);
     ui.label(RichText::new(title).strong());
     for (i,entry) in entries.iter().enumerate() {
      let mission=title=="Missionen";
      let done=mission&&mark(&entry.map).is_some_and(|mark|self.won.contains(&mark));
      let label=if mission{format!("{}. {}",i+1,entry.label)}else{entry.label.clone()};
      ui.horizontal(|ui|{
       if ui.allocate_ui_with_layout(egui::vec2(420.0,ui.spacing().interact_size.y),egui::Layout::top_down_justified(egui::Align::LEFT),|ui|ui.button(label)).inner.clicked(){picked=Some(entry.map.clone());}
       if done{ui.colored_label(Color32::from_rgb(110,200,120),"☑ Erfüllt");}
      });
     }
    }
   });
  });
  picked
 }
}

/// Shows the menu until the player has chosen a map or closed it.
pub fn run(game:Option<PathBuf>,background:bool)->Result<(),Box<dyn Error>>{
 if let Some(folder)=&game{if !is_game(folder){return Err(format!("{} has no Data/Maps and Data/Specs",folder.display()).into());}}
 let mut menu=Menu::new(game.or_else(find_game));
 let event_loop=EventLoop::new()?;
 let window=Arc::new(WindowBuilder::new().with_title("openEM4").with_inner_size(winit::dpi::LogicalSize::new(1200.0,720.0)).with_active(!background).build(&event_loop)?);
 let mut renderer=pollster::block_on(em4_render::Renderer::new(window.clone()))?;
 let mut overlay=Overlay::new(&window,renderer.device(),renderer.format());
 event_loop.set_control_flow(ControlFlow::Wait);
 event_loop.run(move |event,target|{
  let Event::WindowEvent{window_id,event}=event else{return};
  if window_id!=window.id(){return;}
  overlay.takes(&window,&event);
  match event {
   WindowEvent::CloseRequested=>target.exit(),
   WindowEvent::Resized(size)=>{renderer.resize(size.width,size.height);window.request_redraw();},
   WindowEvent::RedrawRequested=>{
    let mut picked=None;
    let drawn=overlay.lay_out(&window,|ctx|picked=menu.draw(ctx).or(picked.take()));
    if let Some(map)=picked {
     match open(Some(&map)){Ok(())=>target.exit(),Err(error)=>menu.problem=Some(format!("Die Karte lässt sich nicht öffnen ({error})."))}
    }
    let size=renderer.size();
    match renderer.render(|device,queue,encoder,frame|overlay.paint(&drawn,size,device,queue,encoder,frame)) {
     Ok(())=>{},
     Err(wgpu::SurfaceError::Lost|wgpu::SurfaceError::Outdated)=>{let size=window.inner_size();renderer.resize(size.width,size.height);window.request_redraw();},
     Err(wgpu::SurfaceError::OutOfMemory)=>target.exit(),
     Err(wgpu::SurfaceError::Timeout)=>log::warn!("GPU surface timeout"),
    }
    if overlay.context.has_requested_repaint(){window.request_redraw();}
   },
   _=>window.request_redraw(),
  }
 })?;
 Ok(())
}

#[cfg(test)]
mod tests {
 use super::*;
 #[test] fn the_menu_lists_what_game_and_mods_bring(){
  let game=env::temp_dir().join(format!("openem4-menu-{}",std::process::id()));
  let campaign="<campaign>\n<mission name=\"MISSION01\" index=\"1\" order=\"1\" map=\"mod:Maps/m01.e4m\"/>\n<mission name=\"MISSION02\" index=\"2\" order=\"0\" map=\"mod:Maps/m02.e4m\"/>\n<mission name=\"Tutorial\" index=\"21\" order=\"9\" tutorial=\"1\" map=\"mod:Maps/tutorial.e4m\"/>\n</campaign>";
  for (file,text) in [("Data/Specs/campaign.xml",campaign),("Data/Lang/de/missiontitles.xml","<string name=\"MISSION01\">Kirche</string>"),
   ("Data/Maps/m01.e4m",""),("Data/Maps/m02.e4m",""),("Data/Maps/tutorial.e4m",""),("Data/Maps/dfreeplay.e4m",""),("Data/Maps/freeplay.e4m",""),("Data/Maps/multiplayer.e4m",""),
   ("Mods/Stadt/Specs/campaign.xml",campaign),("Mods/Stadt/Maps/m01.e4m",""),("Mods/Stadt/Maps/Alt.e4m",""),("Mods/Stadt/Maps/freeplay.e4m",""),("Mods/Leer/Specs/x.xml","")] {
   fs::create_dir_all(game.join(file).parent().unwrap()).unwrap();fs::write(game.join(file),text).unwrap();
  }
  assert!(is_game(&game));
  let labels=|entries:&[Entry]|entries.iter().map(|entry|entry.label.clone()).collect::<Vec<_>>();
  let found:Vec<_>=sources(&game).iter().map(|source|(source.name.clone(),labels(&source.missions),labels(&source.maps))).collect();
  let words=|words:&[&str]|words.iter().map(|word|word.to_string()).collect::<Vec<_>>();
  assert_eq!(found,vec![("Hauptspiel".into(),words(&["MISSION02","Kirche"]),words(&["Freies Spiel","Freies Spiel Deluxe"])),("Stadt".into(),words(&["Kirche"]),words(&["Freies Spiel","Alt"]))]);
  assert_eq!(mark(&game.join("Mods/Stadt/Maps/M01.e4m")).as_deref(),Some("stadt/m01"));
  fs::remove_dir_all(&game).unwrap();
 }
 #[test] fn the_arguments_of_the_map_before_are_left_out(){
  let given=||["--volume","0.5","--map","a.e4m","--call","rtw","--background"].into_iter().map(str::to_string);
  assert_eq!(arguments(given(),None),["--volume","0.5","--background"]);
  assert_eq!(arguments(given(),Some(Path::new("b.e4m"))),["--volume","0.5","--background","--map","b.e4m"]);
 }
 #[test] fn steam_tells_its_libraries(){
  assert_eq!(libraries("\"0\"\n{\n\t\"path\"\t\t\"G:\\\\SteamLibrary\"\n\t\"label\"\t\t\"\"\n}"),[PathBuf::from("G:\\SteamLibrary")]);
 }
}
