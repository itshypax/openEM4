//! The two pages of the main menu for several players: the games others have open, and the one for an own game.
use egui::{vec2,Color32,FontId,Rect};
use crate::{coop::{self,Found},menu::{Device,Together},pages::Rows,skin::{Show,Skin}};

/// A map to be played with others: what it is called, and whether as the challenge.
pub struct Ground{pub label:String,pub map:std::path::PathBuf,pub challenge:bool}
pub enum Meeting{Back,Join,
 /// Opens a game on the map of this number for so many players.
 Open(usize,usize)}
pub struct Meet{rows:Rows,
 /// Whether the page for an own game shows, whether a game is joined by its address, and by what the list is sorted, the other way round if so.
 hosts:bool,direct:bool,sorted:(u8,bool),
 map:usize,players:usize,addresses:Vec<String>}
impl Default for Meet {
 fn default()->Self{Meet{rows:Rows::default(),hosts:false,direct:false,sorted:(1,false),map:0,players:4,addresses:coop::addresses()}}
}
/// A line of the page the player writes in.
fn field(ui:&mut egui::Ui,place:Option<Rect>,device:&Device,line:&mut String,most:usize,hidden:bool,colour:Color32){
 let Some(place)=place else{return};
 let field=Rect::from_min_size(device.corner+place.min.to_vec2()*device.scale,place.size()*device.scale);
 ui.put(field,egui::TextEdit::singleline(line).password(hidden).frame(false).font(FontId::proportional(10.5*device.scale)).text_color(colour).char_limit(most));
}
impl Meet {
 /// `near` are the games found in the network, `title` what a map is called here, `busy` whether one is being joined.
 #[allow(clippy::too_many_arguments)]
 pub fn draw(&mut self,ctx:&egui::Context,skin:&Skin,device:&Device,mine:&mut Together,near:&[Found],title:&dyn Fn(&str)->String,grounds:&[Ground],busy:bool,problem:Option<&str>)->Option<Meeting>{
  if let Some(problem)=problem {
   ctx.debug_painter().text(device.corner+vec2(513.0,560.0)*device.scale,egui::Align2::CENTER_CENTER,problem,FontId::proportional(13.0*device.scale),Color32::from_rgb(255,170,150));
  }
  if self.hosts{self.open(ctx,skin,device,mine,grounds)}else{self.join(ctx,skin,device,mine,near,title,busy)}
 }
 #[allow(clippy::too_many_arguments)]
 fn join(&mut self,ctx:&egui::Context,skin:&Skin,device:&Device,mine:&mut Together,near:&[Found],title:&dyn Fn(&str)->String,busy:bool)->Option<Meeting>{
  let mut games:Vec<&Found>=near.iter().collect();
  let (by,turned)=self.sorted;
  games.sort_by(|a,b|match by{0=>b.locked.cmp(&a.locked),2=>a.players.cmp(&b.players),3=>title(&a.map).cmp(&title(&b.map)),4=>a.ping.cmp(&b.ping),_=>a.name.to_lowercase().cmp(&b.name.to_lowercase())});
  if turned{games.reverse();}
  let direct=self.direct;
  self.rows.picked=games.iter().position(|game|game.address==mine.address);
  let picked=self.rows.picked.filter(|_|!direct).map(|at|games[at]);
  let ready=!busy&&if direct{!mine.address.trim().is_empty()}else{picked.is_some()};
  let (enter,mode)=(skin.word("id_multiplayer_enter","Beitreten").to_string(),if direct{skin.word("id_multiplayer_directip","Direkt-IP")}else{skin.word("id_multiplayer_lan","LAN")}.to_string());
  let show=|path:&str|match path.rsplit('/').next().unwrap_or(path) {
   "boxServerList"=>Show::hidden(direct),
   "boxDirectIP"=>Show::hidden(!direct),
   "boxServerDetails"=>Show::hidden(picked.is_none()),
   "textEmptyList"=>Show::hidden(!games.is_empty()),
   "textLabelPasswordDisabled"|"btnModeHelp"|"textNationality"=>Show::hidden(true),
   "textMode"=>Show::text(&mode),
   "textTitleServerName"=>Show::text(picked.map_or(String::new(),|game|game.name.clone())),
   "textRunning"=>Show::hidden(!picked.is_some_and(|game|game.runs)),
   "textPasswordProtected"=>Show::text(format!("{} {}",skin.word("id_multiplayer_protected","Passwortgeschützt:"),if picked.is_some_and(|game|game.locked){"Ja"}else{"Nein"})),
   "textPlayers"=>Show::text(picked.map_or(String::new(),|game|format!("Karte: {}",title(&game.map)))),
   "btnEnter"=>Show{off:!ready,text:busy.then(||"Verbinde ...".into()).or(Some(enter.clone())),..Show::default()},
   name=>["btnSortPwd","btnSortServerName","btnSortSlots","btnSortMode","btnSortPing"].iter().position(|sort|*sort==name).map_or_else(Show::default,|sort|Show::on(sort==usize::from(by))),
  };
  let row=|n:usize,path:&str|{
   let game=games[n];
   // One that has begun is grey in the list of the game, though it can still be joined here.
   let tint=game.runs.then_some(Color32::GRAY);
   match path {
    "bmpLock"|"btnLockHelp"=>Show::hidden(!game.locked),
    "textServerName"=>Show{tint,..Show::text(&game.name)},
    "textSlots"=>Show{tint,..Show::text(format!("{}/{}",game.players,game.most))},
    "textGameMode"=>Show{tint,..Show::text(title(&game.map))},
    "textPing"=>Show{tint,..Show::text(game.ping.to_string())},
    "bmpHighlight"=>Show::hidden(mine.address!=game.address),
    "scrollDummy"|"btnDoubleSelect"=>Show::hidden(true),
    _=>Show::default(),
   }
  };
  let (clicks,hit)=self.rows.draw(ctx,skin,device,("meet","listServers"),if direct{0}else{games.len()},&show,&row,&mut |_,_,_,_|{});
  let chosen=hit.map(|hit|(games[hit.row].address.clone(),hit.twice));
  let twice=chosen.as_ref().is_some_and(|chosen|chosen.1);
  if let Some((address,_))=chosen{mine.address=address;}
  let page=skin.dialog("meet")?;
  egui::Area::new(egui::Id::new("meet fields")).fixed_pos(device.corner).order(egui::Order::Foreground).show(ctx,|ui|{
   field(ui,page.place("editPlayerName"),device,&mut mine.name,24,false,Color32::WHITE);
   field(ui,page.place("editPassword"),device,&mut mine.word,64,true,Color32::WHITE);
   if direct{field(ui,page.place("editIP"),device,&mut mine.address,100,false,Color32::BLACK);}
  });
  for click in clicks {
   match click.path.rsplit('/').next().unwrap_or("") {
    "btnCancel"=>return Some(Meeting::Back),
    "btnTabServer"=>self.hosts=true,
    "btnPrevMode"|"btnNextMode"=>self.direct=!direct,
    "btnEnter"=>return Some(Meeting::Join),
    name=>if let Some(sort)=["btnSortPwd","btnSortServerName","btnSortSlots","btnSortMode","btnSortPing"].iter().position(|sort|*sort==name){self.sorted=(sort as u8,usize::from(by)==sort&&!turned);},
   }
  }
  (twice&&!busy).then_some(Meeting::Join)
 }
 fn open(&mut self,ctx:&egui::Context,skin:&Skin,device:&Device,mine:&mut Together,grounds:&[Ground])->Option<Meeting>{
  let count=grounds.len();
  self.map=self.map.min(count.saturating_sub(1));
  let ground=grounds.get(self.map);
  let own=self.addresses.first().map_or(String::new(),|own|format!("{} {own}",skin.word("id_multiplayer_createserver_title_ip","Eigene IP-Adresse:")));
  let players=skin.word(&format!("id_multiplayer_number_of_players_{}",self.players),"").to_string();
  let show=|path:&str|match path {
   // openEM4 has no list of the games on the internet, so there is nothing to choose.
   "btnPrevVisibility"|"btnNextVisibility"=>Show{off:true,..Show::default()},
   "btnVisibilityHelp"|"btnModeHelp"|"btnNumPlayersHelp"|"btnServerAddressHelp"=>Show::hidden(true),
   "textVisibility"=>Show::text(skin.word("id_multiplayer_privatserver","Privater Server")),
   "textMode"=>Show::text(ground.map_or("",|ground|&ground.label)),
   "textNumPlayers"=>Show::text(&players),
   "textServerAddress"=>Show::text(&own),
   "btnCreate"=>Show{off:ground.is_none(),..Show::default()},
   _=>Show::default(),
  };
  let clicks=skin.draw(ctx,"create","",device.corner,vec2(1024.0,768.0),device.scale,&show,|ui,page|{
   field(ui,page.place("editPlayerName"),device,&mut mine.name,24,false,Color32::WHITE);
   field(ui,page.place("editServerName"),device,&mut mine.server,24,false,Color32::WHITE);
   field(ui,page.place("editPassword"),device,&mut mine.word,64,false,Color32::WHITE);
  });
  for click in clicks {
   match click.path.as_str() {
    "btnCancel"=>return Some(Meeting::Back),
    "btnTabClient"=>self.hosts=false,
    "btnPrevMode" if count>0=>self.map=(self.map+count-1)%count,
    "btnNextMode" if count>0=>self.map=(self.map+1)%count,
    "btnPrevNumPlayers"=>self.players=if self.players<=2{4}else{self.players-1},
    "btnNextNumPlayers"=>self.players=if self.players>=4{2}else{self.players+1},
    "btnCreate"=>return Some(Meeting::Open(self.map,self.players)),
    _=>{},
   }
  }
  None
 }
}
