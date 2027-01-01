//! The windows drawn over the map: what is selected and its commands, the vehicles that can be called and the menu of a game that waits.
use std::path::PathBuf;
use egui::{pos2,vec2,Align2,Color32,Rect};
use crate::{assets::UnitSpec,coop::Room,team::Team,chart::{self,Chart,Look,Marks},control::Control,funds::Funds,game::Incident,manual::Manual,menu::{self,choose,Device,Kept},pages::{Choice,Shelf},options::Options,scripts::{Desk,Outcome,Score},ranking::{Rank,Ranks},settings::{Level,Settings},skin::{bold,Click,Show,Skin,HIGH}};

/// A vehicle of the world.
pub struct UnitRow<'a> {pub name:&'a str,pub status:u8}
/// Somebody in the vehicle that is selected. `life` is what is left of it, from 0 to 1.
pub struct Rider {pub id:u64,pub name:String,pub prototype:String,pub life:f32}
/// What is selected, who sits in it and who lies in it.
#[derive(Default)]
pub struct Chosen {
 pub prototype:String,pub life:f32,pub hurt:bool,
 /// For somebody hurt whom a doctor has seen, whether the way to hospital can be made by road and by helicopter.
 pub fit:Option<[bool;2]>,
 /// The command it carries out and what it holds, by the names the game has for them.
 pub does:String,pub tool:String,
 /// Whom it treats.
 pub patient:Option<Patient>,
 pub riders:Vec<Rider>,pub patients:Vec<Rider>,
}
pub struct Patient {pub prototype:String,pub life:f32,pub fit:Option<[bool;2]>}
/// The folders the units of the game are filed under, with their buttons. Missions ask about the first two.
pub(crate) const FLEETS:[(&str,&str);4]=[("Fire Department","btnFireDept"),("Ambulance","btnAmbulance"),("Police","btnPolice"),("TEC","btnTHW")];
/// How wide the two windows at the bottom are and how high, and how much of them is left when they are folded away.
const BAR:egui::Vec2=vec2(629.0,171.0);
const INFO:f32=395.0;
const EDGE:f32=14.0;
/// The list of vehicles: its size, how many it shows, where the first is and how high each. The page about one is beside it.
const LIST:(egui::Vec2,usize,f32,f32)=(vec2(165.0,598.0),9,14.0,61.0);
const PAGE:(f32,egui::Vec2)=(160.0,vec2(318.0,475.0));
/// How large the field is to write to the others in.
const CHAT:egui::Vec2=vec2(600.0,132.0);
/// Where the display with more about it is, and how large.
const ABOUT:(egui::Vec2,egui::Vec2)=(vec2(475.0,0.0),vec2(210.0,475.0));
/// The buttons for commands there is room for.
const SLOTS:usize=20;
const RED:Color32=Color32::from_rgb(235,120,100);

/// What the windows show in one frame.
#[derive(Default)]
pub struct View<'a> {
 pub incidents:&'a [Incident],pub finished:u32,pub units:Vec<UnitRow<'a>>,pub selected:Option<usize>,
 /// The vehicles that can be called.
 pub catalog:&'a [UnitSpec],
 /// The money and the points, and which of these vehicles are there, where they count.
 pub funds:Option<&'a Funds>,
 /// What the selected thing looks like and who is in it.
 pub chosen:Option<Chosen>,
 /// The second of the day or, in a mission of the campaign, since it began, and how many hurt lie about.
 pub hour:f64,
 pub since:Option<f64>,
 pub victims:i64,
 /// How many times as fast as usual the game runs, where the player may say so, and which groups have somebody in them.
 pub speed:Option<u8>,
 pub groups:[bool;6],
 /// The name of what is selected in place of a vehicle, and whether it is a person: scripts also
 /// select things the world does not show, such as a dispatch desk.
 pub person:Option<(&'a str,bool)>,
 /// The commands scripts offer the selected vehicle or person, each with whether a click runs it at once.
 pub commands:&'a [(String,bool)],
 /// What the player reads of these commands, and their pictures where they have one.
 pub faces:Vec<(&'a str,Option<&'a str>)>,
 /// The command that waits for its target.
 pub armed:Option<&'a str>,
 /// What came in for the running costs, for the player to read.
 pub grant:Option<&'a str>,
 /// What is said in a scene, the newest last, and what went wrong for good. All else runs through the control display.
 pub messages:Vec<&'a str>,
 pub problem:Option<&'a str>,
 /// What scripts put up for the player to read, the first without a window around it.
 pub hint:Option<&'a str>,
 pub instruction:Option<&'a str>,
 /// The picture of a film that has the window to itself, and how wide it is for its height.
 pub cinema:Option<(egui::TextureId,f32)>,
 /// The picture of who says it, and how wide it is for its height.
 pub speaker:Option<(egui::TextureId,f32)>,
 /// What the mission wants done, each with whether it is, the seconds left of its countdown, and how it ended.
 pub objectives:Vec<(&'a str,bool)>,
 /// What is to be done in the city of the campaign, each with whether it is and what it costs.
 pub goals:Option<&'a [(String,bool,i64)]>,
 pub countdown:Option<(f64,Option<[f32;3]>)>,
 /// A count the mission shows, by its name in the scripts.
 pub tally:Option<(&'a str,i64)>,
 pub outcome:Option<&'a Outcome>,
 /// The points and the seconds of a challenge.
 pub challenge:Option<(i64,f64)>,
 /// Whether the campaign goes on after this mission.
 pub next:bool,
 /// The awards the player got for this mission.
 pub awards:&'a [String],
 /// Whether the game waits, whether it has not begun yet, and title and text of the mission.
 pub paused:bool,
 pub fresh:bool,
 /// Whether somebody else has the game, and where others can join this one and who has.
 pub joined:bool,
 pub open:Option<(&'a [String],u16,Vec<&'a str>)>,
 /// All who play, if that is more than one, and what was said last, for the waiting room.
 pub room:Option<&'a Room>,
 pub talk:&'a [String],
 /// The saved games of this map, the last first.
 pub saved:&'a [Kept],
 pub settings:Settings,
 /// The units of the catalog that no mission before this one had.
 pub new:&'a [String],
 pub briefing:Option<(&'a str,&'a str)>,
 /// What the game advises for a mission of its campaign, and where that is on the map of the region.
 pub tips:&'a str,
 pub site:Option<[f32;2]>,
 /// The overview map with the signs on it, and where the player looks.
 pub chart:Option<(&'a Chart,&'a [(&'static str,[f32;2])],Look)>,
 /// How much of its half of the picture each black bar of a scene covers.
 pub bars:f32,
 /// What the mission knows of these windows and does with them.
 pub desk:Option<&'a Desk>,
}
impl View<'_> {
 pub fn blinks(&self,what:&str)->bool{self.desk.is_some_and(|desk|desk.blinks(what))}
 fn shut(&self,what:&str)->bool{self.desk.is_some_and(|desk|desk.shut(what))}
 fn teaches(&self)->bool{self.desk.is_some_and(|desk|desk.teaches)}
}
/// How high the picture of somebody who speaks is.
const SPEAKER:f32=150.0;
/// What the player asked for; the numbers index the lists of the `View`.
pub enum Action {Skip,Pause,Menu,Quit,
 /// The same map from the beginning, or the mission after it.
 Again,Next,
 Host(String),
 /// Ready to begin or not yet, and has the game begin. Leaves the waiting room, sends somebody away, and calls no vehicle this time.
 Ready(bool),Begin,Alone,Expel(usize),Pass,
 /// Something for all who play along.
 Say(String),
 /// Saves under a name, in place of another game if one is given.
 Save(String,Option<PathBuf>),Load(PathBuf),Forget(PathBuf),Set(Settings),ShowUnit(usize),ShowIncident(usize),Look(Look),Command(usize),
 /// A vehicle of the catalog, with the prototypes of its crew and the place on the map it is to drive to.
 Spawn(usize,Vec<String>,Option<[f32;2]>),Buy(usize),Sell(usize),
 /// The player has read what came in.
 Noted,
 /// Buys what a goal of the city asks for.
 Reach(usize),
 /// The answer to the question of the mission.
 Answer(bool),
 /// What the player did in a window a mod brought.
 Told(crate::skin::Told),
 /// Makes the game so many times as fast.
 Speed(u8),
 /// Selects the group of this number, or makes one of those who are selected.
 Group(usize),Gather(usize),
 /// Has somebody get out of the vehicle he sits in.
 Out(u64)}

/// The list of saved games, to take one up or to be rid of it.
fn load(ui:&mut egui::Ui,skin:&Skin,saved:&[Kept],actions:&mut Vec<Action>){
 actions.extend(choose(ui,skin,saved).and_then(|choice|match choice{Choice::Load(file)=>Some(Action::Load(file)),Choice::Delete(file)=>Some(Action::Forget(file)),_=>None}));
}
/// A page of the menu that shows while the game waits: the first one or what one of its buttons leads to.
/// The windows at the end of a challenge: what came of it, the name for the list of the best, and the list with the new row.
#[derive(Clone,Copy,Debug,PartialEq)]
enum Stand{Told,Named,Ranked(Option<usize>)}
#[derive(Clone,Copy,Debug,PartialEq)]
enum Sheet{Front,Leave,Others,Settings,Saves}
/// The buttons of the first page that do something here, with the page they lead to, its title and what the menu says about them.
const SHEETS:[(&str,Option<(Sheet,&str)>,&str);8]=[
 ("savegames",Some((Sheet::Saves,"Spielstände")),"Dieses Spiel speichern oder ein früheres fortsetzen."),
 ("options",Some((Sheet::Settings,"Einstellungen")),"Spiel, Grafik, Sound und dein Name im Mehrspieler."),
 ("multiplayer",Some((Sheet::Others,"Mitspieler")),"Dieses Spiel für andere öffnen."),
 ("startgame",None,"Beendet diese Karte und führt zum Hauptmenü. Was nicht gespeichert ist, geht verloren."),
 ("freeplay",None,"Beendet diese Karte und führt zum Hauptmenü. Was nicht gespeichert ist, geht verloren."),
 ("mods",None,"Beendet diese Karte und führt zum Hauptmenü. Was nicht gespeichert ist, geht verloren."),
 ("quit",None,"Beendet openEM4. Was nicht gespeichert ist, geht verloren."),
 ("back2game",None,"Zurück zum Einsatzgebiet. Esc macht dasselbe.")];
/// `staffed` is the vehicle of the catalog whose crew the player puts together, with how many he wants of each he can choose,
/// `fleet` the folder whose units are listed.
/// While he `aims`, that vehicle comes with a right click on the place it is to go to.
pub struct Hud {calling:bool,listed:bool,search:String,staffed:Option<(usize,Vec<usize>)>,fleet:String,aims:bool,marks:Marks,
 /// What the display beside the page about a vehicle tells of, how far down it is read, and whether the player wants it.
 topic:Topic,read:f32,informs:bool,
 /// How many of a vehicle are to come at once.
 pub many:usize,
 /// What the player is writing to the others, while he does.
 pub chat:Option<String>,
 pub control:Control,
 /// The page of the menu while that is open.
 sheet:Option<Sheet>,
 options:Option<Options>,
 /// The page with the saved games while that is open.
 shelf:Option<Shelf>,
 /// The new vehicles whose page the player has opened.
 known:Vec<String>,
 /// The vehicle the player is asked about, and whether he would buy it or sell it.
 trade:Option<(usize,bool)>,
 /// The first vehicle of the list that is shown, and the first command.
 first:usize,
 page:usize,
 /// Whether the next number the player clicks gets those who are selected.
 gathers:bool,
 /// Whether the bar with the commands and the window about what is selected are folded away.
 folded:[bool;2],
 /// The film of the supervisor the player closed.
 closed:Option<egui::TextureId>,
 /// The best results of the challenge here, and which of its last windows shows.
 pub ranks:Ranks,
 stand:Stand,
 /// What the next saved game is to be called, or who made it to the best.
 title:String,
 pub team:Team,
 pub skin:Skin,
 pub manual:Manual}
impl Hud {
 /// `calling` opens the list to call vehicles from, for a start with nothing in service.
 pub fn new(calling:bool)->Self{
  Hud{calling,listed:false,search:String::new(),staffed:None,fleet:FLEETS[0].0.into(),aims:false,many:1,topic:Topic::Vehicle,read:0.0,informs:true,chat:None,control:Control::default(),sheet:None,options:None,shelf:None,known:Vec::new(),trade:None,first:0,page:0,gathers:false,folded:[false;2],closed:None,marks:Marks::default(),ranks:Ranks::default(),stand:Stand::Told,title:String::new(),team:Team::default(),skin:Skin::default(),manual:Manual::default()}
 }
 /// Closes the list of vehicles, as missions ask for. A vehicle that waits for its place on the map goes on waiting.
 pub fn close(&mut self){
  self.calling=false;
  if !self.aims{self.staffed=None;}
 }
 /// Tells the mission which windows are open and what is chosen in them.
 pub fn report(&self,desk:&mut Desk,catalog:&[UnitSpec]){
  let staffed=self.staffed.as_ref().filter(|_|self.calling);
  (desk.tasks,desk.aims,desk.fleet)=(self.control.open(),self.aims,FLEETS[..2].iter().position(|fleet|self.calling&&fleet.0==self.fleet));
  desk.chosen=staffed.and_then(|(i,_)|catalog.get(*i)).map_or(String::new(),|unit|unit.name.clone());
  desk.riders=staffed.map_or(0,|(_,counts)|counts.iter().sum());
 }
 /// The vehicle that waits for its place on the map, with its crew.
 pub fn aimed(&self,catalog:&[UnitSpec])->Option<(usize,Vec<String>)>{
  let (i,counts)=self.staffed.as_ref().filter(|_|self.aims)?;
  Some((*i,crew(catalog.get(*i)?,counts)))
 }
 /// The place of the map that is under the pointer while it is on the overview map.
 pub fn charted(&self,chart:&Chart,at:[f32;2])->Option<[f32;2]>{self.marks.under(chart,at.into())}
 pub fn sent(&mut self){self.aims=false;}
 /// Whether the list of vehicles is on the screen, which has the game wait. A scene hides it and has to go on.
 pub fn lists(&self)->bool{self.listed}
 /// Opens the menu, for a game that waits from now on.
 /// Of the free play it asks first whether to end that, as long as the game has the window for it.
 pub fn menu(&mut self,free:bool){self.sheet=Some(if free&&self.skin.dialog("leave").is_some(){Sheet::Leave}else{Sheet::Front});}
 /// Closes the question about a vehicle. False where none is open.
 pub fn dismiss(&mut self)->bool{self.trade.take().is_some()}
 /// Lists the vehicles of the service of this number, or closes the list if it has them already.
 pub fn list_fleet(&mut self,number:usize){
  let fleet=FLEETS[number].0;
  self.calling=!self.calling||self.fleet!=fleet;
  (self.fleet,self.first,self.search)=(fleet.into(),0,String::new());
  self.staffed=None;
  self.aims=false;
 }
 /// Opens the page about a vehicle of the catalog, with its usual crew.
 fn staff(&mut self,i:usize,view:&View){
  // Who learns to fill the seats finds one of each kind on board.
  let (unit,most)=(&view.catalog[i],if view.teaches(){1}else{usize::MAX});
  self.staffed=Some((i,unit.choices.iter().map(|(_,prototype,_)|unit.crew.iter().filter(|rider|*rider==prototype).count().min(most)).collect()));
  (self.aims,self.many,self.topic,self.read)=(false,1,Topic::Vehicle,0.0);
  if view.new.contains(&unit.name)&&!self.known.contains(&unit.name){self.known.push(unit.name.clone());}
 }
}

/// What the display beside the page about a vehicle tells of: the vehicle, one of those who may ride in it or a tool on board.
#[derive(Clone,Copy,Debug,PartialEq)]
enum Topic {Vehicle,Rider(usize),Tool(usize)}
/// The prototypes of so many of each a unit can take along.
fn crew(unit:&UnitSpec,counts:&[usize])->Vec<String>{
 unit.choices.iter().zip(counts).flat_map(|((_,prototype,_),&count)|std::iter::repeat(prototype.clone()).take(count)).collect()
}
/// A window in the middle that has to be answered: it lies above the others, and nothing beside it takes a click.
pub(crate) fn modal(ctx:&egui::Context,skin:&Skin,name:&str,scale:f32,show:&dyn Fn(&str)->Show)->Vec<crate::skin::Click>{
 let (whole,window)=(ctx.screen_rect(),vec2(1024.0,HIGH));
 let veil=egui::Area::new(egui::Id::new("veil")).fixed_pos(whole.min).show(ctx,|ui|{
  ui.allocate_rect(whole,egui::Sense::click());
  ui.painter().rect_filled(whole,0.0,Color32::from_black_alpha(128));
 }).response.layer_id;
 ctx.move_to_top(veil);
 let clicks=skin.draw(ctx,name,"",whole.center()-window*scale*0.5,window,scale,&|path|if path.ends_with("bmpModalDialogBG"){Show::hidden(true)}else{show(path)},|_,_|{});
 ctx.move_to_top(egui::LayerId::new(egui::Order::Middle,egui::Id::new(("dialog",name))));
 clicks
}
/// A game that waits, as the game shows it: a click goes on.
fn pause(ctx:&egui::Context,skin:&Skin,level:Level,scale:f32,actions:&mut Vec<Action>){
 egui::Area::new(egui::Id::new("pause")).order(egui::Order::Foreground).fixed_pos(egui::Pos2::ZERO).show(ctx,|ui|{
  let whole=ctx.screen_rect();
  if ui.allocate_rect(whole,egui::Sense::click()).clicked(){actions.push(Action::Pause);}
  ui.painter().rect_filled(whole,0.0,Color32::from_black_alpha(match level{Level::Easy=>60,Level::Medium=>160,Level::Hard=>255}));
  for (id,other,down,size) in [("id_pause","Pause",-5.0,24.0),("id_clicktocontinue","Klicken, um fortzufahren",25.0,13.0)] {
   ui.painter().text(whole.center()+vec2(0.0,down)*scale,Align2::CENTER_CENTER,skin.word(id,other),bold(size*scale),Color32::WHITE);
  }
 });
}
/// Where others can join, or how to have them.
fn others(ui:&mut egui::Ui,skin:&Skin,view:&View,actions:&mut Vec<Action>){
 match &view.open {
  _ if view.joined=>{ui.label("Du spielst bei jemandem mit. Das Spiel läuft beim Gastgeber weiter, und speichern kann nur er.");},
  Some((addresses,port,guests))=>{
   let with=if guests.is_empty(){"Noch spielt niemand mit.".to_string()}else{format!("Es spielen mit: {}.",guests.join(", "))};
   let own=if addresses.is_empty(){"dieses Rechners".to_string()}else{addresses.iter().map(|address|format!("{address}:{port}")).collect::<Vec<_>>().join(" oder ")};
   ui.label(format!("Mitspieler treten im Hauptmenü mit der Adresse {own} bei. {with}"));
  },
  None=>{
   ui.label("Wer diesen Rechner im Netz erreicht und das Passwort kennt, kann dann beitreten und Befehle geben. Ohne Passwort kann es jeder, der ihn erreicht.");
   ui.horizontal(|ui|{
    let kept=egui::Id::new("password");
    let mut word=ui.data_mut(|data|data.get_temp::<String>(kept)).unwrap_or_default();
    ui.add(egui::TextEdit::singleline(&mut word).hint_text("Passwort").char_limit(64).desired_width(200.0));
    if skin.push(ui,"Für Mitspieler öffnen").clicked(){actions.push(Action::Host(word.clone()));}
    ui.data_mut(|data|data.insert_temp(kept,word));
   });
  },
 }
}
/// The parts of a score, by what the game calls them in its window.
const PARTS:[(&str,fn(&Score)->f64);4]=[("Time",|score|score.time),("Budget",|score|score.budget),("PersonDmg",|score|score.persons),("PropertyDmg",|score|score.things)];
/// How a mission ended, in the window of the game for it, which hangs down from the upper edge.
fn verdict(ctx:&egui::Context,skin:&Skin,view:&View,scale:f32,actions:&mut Vec<Action>){
 const FOLDER:&str="mod:UI/Game/MissionResult/";
 let Some(Outcome{won,reason,score})=view.outcome else{return};
 let name=if *won{"won"}else{"lost"};
 let Some(back)=skin.dialog(name).and_then(|dialog|dialog.place("bmpBackground")) else{return};
 let picture=|name:&str|skin.picture(ctx,&format!("{FOLDER}{name}.dds"));
 // The window is as wide as what its picture has on it.
 let wide=picture("background").map_or(back.width(),|picture|picture.used.width());
 let corner=egui::pos2(ctx.screen_rect().center().x-(back.left()+wide/2.0)*scale,0.0);
 let show=|path:&str|{
  let id=path.rsplit('/').next().unwrap_or(path);
  let part=PARTS.iter().find(|part|id.contains(part.0)).map(|part|part.1);
  match (id,score) {
   ("bmpBackground",_) if *won=>Show{pictures:[picture("background"),None,None],..Show::default()},
   ("textReason",_)=>Show::text(reason.clone()),
   ("textMedal",_)=>Show::text(view.awards.join(", ")),
   ("btnRepeat",_)=>Show::hidden(view.joined),
   ("btnNextMission",_)=>Show::hidden(!view.next||view.joined),
   ("btnBack"|"btnContinue"|"messagetext",_)=>Show::hidden(true),
   ("textTime",Some(score))=>Show::text(format!("{}:{:02}",score.seconds as u64/60,score.seconds as u64%60)),
   ("textBudget",Some(score))=>Show::text(score.spent.to_string()),
   ("textEfficiency",Some(score))=>Show::text(score.percent().to_string()),
   (id,Some(score)) if id.ends_with("Eval")=>{
    // shortcut: the thirds are a guess, no file says where a thumb turns; watch the game for it.
    let thumb=part.map_or("bad",|part|["bad","medium","good"][((part(score)*3.0) as usize).min(2)]);
    Show{pictures:[picture(thumb),None,None],..Show::default()}
   },
   (id,_)=>Show::hidden(id.ends_with("Scale")||id.ends_with("Eval")),
  }
 };
 let clicks=skin.draw(ctx,name,"",corner,vec2(1024.0,back.height()),scale,&show,|ui,dialog|{
  let place=|path:&str|dialog.place(path).map(|place|Rect::from_min_size(corner+place.min.to_vec2()*scale,place.size()*scale));
  if let Some((score,picture))=score.as_ref().zip(picture("progress")) {
   for (part,reached) in PARTS {
    let Some(mut field)=place(&format!("bmp{part}Scale")) else{continue};
    field.set_width(175.0*scale*reached(score).clamp(0.0,1.0) as f32);
    picture.lay(ui.painter(),field,scale,Color32::WHITE);
   }
  }
  if !won {
   // The game has no such button here. It goes between the two it has.
   if let Some((left,right))=place("btnMainMenu").zip(place("btnRepeat")).filter(|_|!view.joined) {
    ui.allocate_ui_at_rect(Rect::from_min_max(left.right_top()+vec2(24.0,4.0)*scale,right.left_bottom()),|ui|if !view.saved.is_empty(){skin.plate(ui,|ui|ui.menu_button(egui::RichText::new("Spielstand laden").font(bold(11.0*scale)),|ui|load(ui,skin,view.saved,actions)).response);});
   }
  }else if let Some(field)=place("boxMessageTicker") {
   let words=ui.painter().layout_no_wrap(reason.clone(),bold(11.0*scale),Color32::WHITE);
   let over=words.size().x-field.width();
   // What is too long runs through.
   let along=if over>0.0{field.width()-(ui.input(|input|input.time) as f32*60.0*scale)%(words.size().x+field.width())}else{-over/2.0};
   ui.painter().with_clip_rect(field).galley(egui::pos2(field.left()+along,field.center().y-words.size().y/2.0),words,Color32::WHITE);
  }
 });
 for click in clicks {
  match click.path.rsplit('/').next() {
   Some("btnMainMenu")=>actions.push(Action::Menu),
   Some("btnRepeat")=>actions.push(Action::Again),
   Some("btnNextMission")=>actions.push(Action::Next),
   _=>{},
  }
 }
}
/// The picture of a film that has the window to itself, of this width for each height. Gives whether the player clicked.
pub fn cinema(ctx:&egui::Context,picture:egui::TextureId,shape:f32)->bool{
 egui::Area::new(egui::Id::new("cinema")).order(egui::Order::Foreground).fixed_pos(egui::Pos2::ZERO).show(ctx,|ui|{
  let whole=ctx.screen_rect();
  let clicked=ui.allocate_rect(whole,egui::Sense::click()).clicked();
  ui.painter().rect_filled(whole,0.0,Color32::BLACK);
  let size=egui::vec2(whole.width().min(whole.height()*shape),whole.height().min(whole.width()/shape));
  ui.painter().image(picture,egui::Rect::from_center_size(whole.center(),size),egui::Rect::from_min_max(egui::Pos2::ZERO,egui::pos2(1.0,1.0)),Color32::WHITE);
  // Black behind white, to be read on dark and on bright pictures.
  for (off,colour) in [(1.0,Color32::BLACK),(0.0,Color32::WHITE)] {
   ui.painter().text(whole.right_bottom()-egui::vec2(16.0-off,12.0-off),Align2::RIGHT_BOTTOM,"Esc überspringt",egui::FontId::proportional(14.0),colour);
  }
  clicked
 }).inner
}

impl Hud {
 pub fn draw(&mut self,ctx:&egui::Context,view:&View)->Vec<Action>{
  let screen=ctx.screen_rect();
  let scale=(screen.height()/HIGH).min(screen.width()/1024.0)*view.settings.size;
  // Eleven days of holding the mouse still is as good as never.
  let delay=if view.settings.tips{egui::style::Interaction::default().tooltip_delay}else{1e6};
  if ctx.style().interaction.tooltip_delay!=delay{ctx.style_mut(|style|style.interaction.tooltip_delay=delay);}
  if let Some((picture,shape))=view.cinema{return if cinema(ctx,picture,shape){vec![Action::Skip]}else{Vec::new()};}
  if let Some(room)=view.room.filter(|room|!room.started){return self.team.wait(ctx,&self.skin,view,room);}
  if !view.paused||view.fresh{(self.sheet,self.options)=(None,None);}
  if let Some(sheet)=self.sheet{return self.device(ctx,view,sheet,scale);}
  if let Some(room)=view.room {
   if view.outcome.is_some()&&!self.team.seen{self.team.ranking(ctx,&self.skin,room,scale);return Vec::new();}
   if view.outcome.is_none(){self.team.honour(ctx,&self.skin,room,scale);}
  }
  if let Some((result,outcome))=view.challenge.zip(view.outcome){return self.ranked(ctx,result,&outcome.reason,scale);}
  // A scene has the picture to itself, but for what is said in it.
  let windows=view.outcome.is_some()||view.bars<=0.0&&!view.shut("windows");
  let mut actions=if windows{self.windows(ctx,view,scale)}else{
   let (black,high)=(ctx.layer_painter(egui::LayerId::background()),screen.height()/2.0*view.bars);
   for bar in [screen.with_max_y(screen.top()+high),screen.with_min_y(screen.bottom()-high)]{black.rect_filled(bar,0.0,Color32::BLACK);}
   // Missions hide the bar with the commands and still have him speak.
   if view.bars<=0.0{self.supervisor(ctx,view,scale,0.0);}
   self.control.hush();
   let mut actions=Vec::new();
   // The mission begins once the player has read what it is about, whatever it shows first.
   if view.fresh{self.control.draw(ctx,&self.skin,view,scale,&mut actions);}
   actions
  };
  let speaker=view.speaker.filter(|_|!windows&&view.bars>0.0||self.skin.dialog("supervisor").is_none());
  let messages:Vec<&str>=view.messages.iter().copied().filter(|_|!windows).chain(view.problem).collect();
  if !messages.is_empty()||speaker.is_some() {
   // Not interactable, so a click on the map behind it still reaches the map.
   egui::Area::new(egui::Id::new("messages")).anchor(Align2::CENTER_BOTTOM,[0.0,if windows{-BAR.y*scale-10.0}else{-16.0}]).interactable(false).show(ctx,|ui|{
    egui::Frame::popup(ui.style()).show(ui,|ui|ui.horizontal(|ui|{
     if let Some((picture,shape))=speaker{ui.image((picture,egui::vec2(SPEAKER*shape,SPEAKER)));}
     ui.vertical(|ui|for message in &messages {
      let text=egui::RichText::new(*message).strong();
      // The comments of the missions are whole sentences.
      if message.chars().count()>100{ui.set_min_width(680.0);ui.add(egui::Label::new(text).wrap());}else{ui.add(egui::Label::new(text).extend());}
     });
    }));
   });
  }
  if windows{self.texts(ctx,view,scale);}
  if let Some(mut text)=self.chat.take() {
   let (place,font)=(Rect::from_center_size(pos2(screen.center().x,screen.center().y+132.0*scale),CHAT*scale),egui::FontId::proportional(10.5*scale));
   let entered=egui::Area::new(egui::Id::new("chat")).fixed_pos(place.min).order(egui::Order::Foreground).show(ctx,|ui|{
    ui.painter().rect_filled(place,0.0,Color32::from_black_alpha(150));
    ui.allocate_ui_at_rect(place.shrink(8.0*scale),|ui|{
     let field=ui.horizontal(|ui|{
      ui.label(egui::RichText::new(">").font(font.clone()).color(Color32::WHITE));
      ui.add(egui::TextEdit::singleline(&mut text).frame(false).hint_text("Nachricht an alle, Eingabe sendet, Esc bricht ab").font(font.clone()).text_color(Color32::WHITE).char_limit(crate::coop::LINE).desired_width(f32::INFINITY))
     }).inner;
     // The last that was said comes first, below what is written.
     for line in view.talk.iter().rev().take(6){ui.add(egui::Label::new(egui::RichText::new(line).font(font.clone()).color(Color32::from_gray(210))).truncate());}
     let ended=field.lost_focus();
     if !ended{field.request_focus();}
     ended
    }).inner
   }).inner;
   if !entered{self.chat=Some(text);}
   else if ctx.input(|input|input.key_pressed(egui::Key::Enter)){actions.push(Action::Say(text));}
  }
  if let Some(question)=view.desk.and_then(|desk|desk.notice.as_deref()) {
   ctx.layer_painter(egui::LayerId::background()).rect_filled(screen,0.0,Color32::from_black_alpha(128));
   let show=|path:&str|match path.rsplit('/').next().unwrap_or(path){"textMessage"=>Show::text(question),"bmpModalDialogBG"=>Show::hidden(true),_=>Show::default()};
   let half=vec2(512.0,384.0);
   for click in self.skin.draw(ctx,"notice","",screen.center()-half*scale,half*2.0,scale,&show,|_,_|{}){actions.push(Action::Answer(click.path.ends_with("btnOk")));}
  }
  self.ask(ctx,view,scale,&mut actions);
  self.skin.let_go();
  // Mods put their own in the place of the windows of the game, which they hide for it.
  if view.bars<=0.0||windows {
   let mut told=Vec::new();
   for (number,dialog) in view.desk.iter().flat_map(|desk|desk.dialogs.iter().enumerate()){self.skin.foreign(ctx,number,dialog,scale,&mut told);}
   actions.extend(told.into_iter().map(Action::Told));
  }
  self.listed=windows&&(self.calling||self.trade.is_some()||view.grant.is_some());
  verdict(ctx,&self.skin,view,scale,&mut actions);
  if view.paused&&!view.fresh{pause(ctx,&self.skin,view.settings.level,scale,&mut actions);}
  actions
 }
 /// What the free play wants to know or to tell: whether to buy or sell a vehicle, and what came in.
 fn ask(&mut self,ctx:&egui::Context,view:&View,scale:f32,actions:&mut Vec<Action>){
  let skin=&self.skin;
  if let Some(text)=view.grant {
   let clicks=modal(ctx,skin,"earning",scale,&|path|if path.ends_with("textMessage"){Show::text(text)}else{Show::default()});
   if !clicks.is_empty()||skin.dialog("earning").is_none(){actions.push(Action::Noted);}
   return;
  }
  let Some((i,buy))=self.trade else{return};
  let Some((unit,funds))=view.catalog.get(i).zip(view.funds) else{self.trade=None;return};
  let offer=funds.offer(unit);
  let word=|id:&str,other:&str|Show::text(skin.word(id,other));
  let show=|path:&str|match path.rsplit('/').next().unwrap_or(path) {
   "textObjectTitle"=>word("id_freeplay_buysell_vehicle","Fahrzeug:"),
   "textObjectName"=>Show::text(&unit.label),
   "textParking"=>Show::text(funds.space().to_string()),
   "textPriceTitle"=>if buy{word("id_freeplay_buy_price","Kaufpreis:")}else{word("id_freeplay_sell_price","Verkaufspreis:")},
   "textPriceValue"=>Show::text(format!("{} Credits",if buy{offer.price}else{offer.value})),
   "textBudgetTitle"=>word("id_freeplay_buysell_budget","Budget:"),
   "textBudgetValue"=>Show::text(format!("{} Credits",funds.budget)),
   "textMessage"=>if buy{word("id_freeplay_buy_vehicle_message","Wollen Sie dieses Fahrzeug kaufen?")}else{word("id_freeplay_sell_vehicle_message","Wollen Sie dieses Fahrzeug verkaufen?")},
   _=>Show::default(),
  };
  let clicks=modal(ctx,skin,"trade",scale,&show);
  let Some(click)=clicks.first() else{return};
  if click.path.ends_with("btnOk"){actions.push(if buy{Action::Buy(i)}else{Action::Sell(i)});}
  self.trade=None;
 }
 /// What came of a challenge, in the windows of the game for it.
 fn ranked(&mut self,ctx:&egui::Context,(points,seconds):(i64,f64),reason:&str,scale:f32)->Vec<Action>{
  let mut actions=Vec::new();
  ctx.layer_painter(egui::LayerId::background()).rect_filled(ctx.screen_rect(),0.0,Color32::from_black_alpha(120));
  let corner=ctx.screen_rect().center()-vec2(512.0,384.0)*scale;
  let time=|seconds:u32|format!("{}:{:02}",seconds/60,seconds%60);
  let (skin,stand)=(&self.skin,self.stand);
  let show=|path:&str|{
   let (row,id)=path.rsplit_once('/').unwrap_or(("",path));
   let row=row.rsplit('/').next().and_then(|row|row.strip_prefix("player")?.parse::<usize>().ok());
   let text=match id {
    "gray"|"bmpModalDialogBG"|"btnLobby"=>return Show::hidden(true),
    "btnContinue" if stand!=Stand::Told=>return Show::hidden(true),
    "textInfo"=>["%d".to_string(),"%d".into(),"%02d".into()].into_iter().zip([points.to_string(),(seconds as u64/60).to_string(),format!("{:02}",seconds as u64%60)])
     .fold(skin.word("id_challenge_info","%d Punkte in %d:%02d Minuten.").to_string(),|text,(gap,value)|text.replacen(&gap,&value,1)),
    "textReason"=>reason.into(),
    "textTitle"=>if stand==Stand::Told{skin.word("id_freeplay_mission_finished","Ende des Einsatzes!")}else{skin.word("id_singleplayer_ranking_challenge","Herausforderung")}.into(),
    _=>{
     let Some(row)=row else{return Show::default()};
     let Some(rank)=self.ranks.best.get(row) else{return Show::hidden(true)};
     let text=match id{"textName"=>rank.name.clone(),"textScore"=>rank.points.to_string(),"textTime"=>time(rank.seconds),"textDate"=>rank.day.clone(),_=>return Show::default()};
     return Show{tint:(stand==Stand::Ranked(Some(row))).then_some(Color32::GREEN),..Show::text(text)};
    },
   };
   Show::text(text)
  };
  let name=match stand{Stand::Told=>"finished",Stand::Named=>"named",Stand::Ranked(_)=>"ranks"};
  let (title,mut entered)=(&mut self.title,false);
  let clicks=skin.draw(ctx,name,"",corner,vec2(1024.0,HIGH),scale,&show,|ui,dialog|{
   let Some(field)=dialog.place("editName").filter(|_|stand==Stand::Named) else{return};
   let field=Rect::from_min_size(corner+field.min.to_vec2()*scale,field.size()*scale);
   let edit=ui.put(field,egui::TextEdit::singleline(title).frame(false).font(bold(11.0*scale)).text_color(Color32::WHITE).char_limit(30));
   if ui.memory(|memory|memory.focused().is_none())&&!edit.lost_focus(){edit.request_focus();}
   entered=edit.lost_focus()&&ui.input(|input|input.key_pressed(egui::Key::Enter));
  });
  let clicked=clicks.first().and_then(|click|click.path.rsplit('/').next());
  match clicked {
   Some("btnContinue")=>self.stand=if self.ranks.place(points).is_some(){Stand::Named}else{Stand::Ranked(None)},
   Some("btnCancel")=>self.stand=Stand::Ranked(None),
   Some("btnMainMenu")=>actions.push(Action::Menu),
   _ if (clicked==Some("btnOk")||entered)&&!self.title.trim().is_empty()=>{
    let (year,month,day)=crate::scripts::freeplay::today();
    let rank=Rank{name:self.title.trim().into(),points,seconds:seconds as u32,day:format!("{day:02}.{month:02}.{year}")};
    self.stand=Stand::Ranked(self.ranks.enter(rank).unwrap_or_else(|error|{eprintln!("the result is not kept: {error}");None}));
   },
   _=>{},
  }
  actions
 }
 /// The menu of the game while that waits.
 fn device(&mut self,ctx:&egui::Context,view:&View,sheet:Sheet,scale:f32)->Vec<Action>{
  let mut actions=Vec::new();
  ctx.layer_painter(egui::LayerId::background()).rect_filled(ctx.screen_rect(),0.0,Color32::from_black_alpha(if view.settings.level==Level::Hard{255}else{120}));
  let (device,skin)=(Device::new(ctx),&self.skin);
  if sheet==Sheet::Leave {
   let clicks=modal(ctx,skin,"leave",scale,&|path|Show::hidden(path.contains("btnFinish")&&!path.ends_with(if view.joined{"btnFinishMPClient"}else if view.room.is_some(){"btnFinishMPServer"}else{"btnFinish"})));
   match clicks.first().and_then(|click|click.path.rsplit('/').next()) {
    Some("btnContinue")=>actions.push(Action::Pause),
    Some("btnFinish"|"btnFinishMPServer"|"btnFinishMPClient")=>actions.push(Action::Menu),
    Some("btnMainMenu")=>self.sheet=Some(Sheet::Front),
    _=>{},
   }
   return actions;
  }
  if sheet==Sheet::Front {
   let title=view.briefing.map_or("",|briefing|briefing.0);
   let say=|on:Option<&str>|SHEETS.iter().find(|known|on==Some(known.0)).map_or_else(||format!("{title}\n\nDas Spiel wartet.").trim().to_string(),|known|known.2.into());
   let show=|path:&str|Show{off:path=="credits"||path=="savegames"&&(view.joined||view.challenge.is_some()),..Show::default()};
   if let Some(clicked)=device.front(ctx,skin,&show,&say) {
    match SHEETS.iter().find(|known|known.0==clicked) {
     Some((_,Some((sheet,_)),_))=>self.sheet=Some(*sheet),
     Some(("back2game",..))=>actions.push(Action::Pause),
     Some(("quit",..))=>actions.push(Action::Quit),
     Some(_)=>actions.push(Action::Menu),
     None=>{},
    }
   }
   return actions;
  }
  if sheet==Sheet::Settings {
   let mut settings=view.settings;
   let options=self.options.get_or_insert_with(||Options::new(settings,menu::Together::load().name));
   let done=options.draw(ctx,skin,&device,&mut settings);
   if settings!=view.settings{actions.push(Action::Set(settings));}
   if done {
    let mut together=menu::Together::load();
    if options.name!=together.name {
     together.name=options.name.clone();
     if let Err(error)=together.save(){eprintln!("the name is not kept: {error}");}
    }
    (self.options,self.sheet)=(None,Some(Sheet::Front));
   }
   return actions;
  }
  if sheet==Sheet::Saves&&skin.dialog("saves").is_some() {
   let can=view.outcome.is_none();
   let shelf=self.shelf.get_or_insert_with(||Shelf::new(can));
   let kept:Vec<(String,Kept)>=view.saved.iter().map(|game|(skin.word("id_quicksave","Schnell gespeichert").to_string(),game.clone())).collect();
   match shelf.draw(ctx,skin,&device,&kept,can) {
    Some(Choice::Back)=>(self.shelf,self.sheet)=(None,Some(Sheet::Front)),
    Some(Choice::Load(file))=>actions.push(Action::Load(file)),
    Some(Choice::Delete(file))=>actions.push(Action::Forget(file)),
    Some(Choice::Save(name,before))=>{actions.push(Action::Save(name,before));self.shelf=None;},
    None=>{},
   }
   return actions;
  }
  let title=SHEETS.iter().filter_map(|known|known.1).find(|known|known.0==sheet).map_or("",|known|known.1);
  let name=&mut self.title;
  let back=device.page(ctx,skin,title,false,None,|ui|match sheet {
   Sheet::Others=>others(ui,skin,view,&mut actions),
   _=>{
    if view.outcome.is_none(){ui.horizontal(|ui|{
     let field=ui.add(egui::TextEdit::singleline(name).hint_text("Name des Spielstands").char_limit(menu::NAME).desired_width(220.0)).on_hover_text("Ein Spielstand gleichen Namens wird ersetzt. Ohne Namen bleiben die letzten zehn.");
     let entered=field.lost_focus()&&ui.input(|input|input.key_pressed(egui::Key::Enter));
     if skin.push(ui,"Speichern").on_hover_text("F5 speichert ohne Namen, F9 lädt den letzten.").clicked()||entered{actions.push(Action::Save(std::mem::take(name),None));}
    });}
    if view.saved.is_empty(){ui.label("Von dieser Karte ist noch kein Spiel gespeichert.");}
    load(ui,skin,view.saved,&mut actions);
   },
  });
  if back.is_some(){self.sheet=Some(Sheet::Front);}
  actions
 }
 /// What scripts put up to read: an instruction below the control display, and a hint without a window above the lower edge.
 fn texts(&self,ctx:&egui::Context,view:&View,scale:f32){
  let screen=ctx.screen_rect();
  let painter=ctx.layer_painter(egui::LayerId::new(egui::Order::Middle,egui::Id::new("texts")));
  if let Some(text)=view.instruction {
   let words=painter.layout(text.into(),bold(11.0*scale),Color32::WHITE,492.0*scale);
   let at=pos2(screen.center().x-256.0*scale,screen.top()+65.0*scale);
   painter.rect_filled(Rect::from_min_size(at,vec2(512.0*scale,words.size().y+20.0*scale)),0.0,Color32::from_black_alpha(160));
   painter.galley(at+vec2(10.0,10.0)*scale,words,Color32::WHITE);
  }
  if let Some(text)=view.hint {
   let at=pos2(screen.center().x-300.0*scale,screen.bottom()-(HIGH-515.0)*scale);
   for (off,colour) in [(1.2,Color32::BLACK),(0.0,Color32::WHITE)] {
    let words=painter.layout(text.into(),bold(13.0*scale),colour,600.0*scale);
    painter.galley(at+vec2(off,off)*scale,words,colour);
   }
  }
 }
 fn windows(&mut self,ctx:&egui::Context,view:&View,scale:f32)->Vec<Action>{
  let mut actions=Vec::new();
  if view.outcome.is_none(){self.control.draw(ctx,&self.skin,view,scale,&mut actions);}
  let chart=view.chart.filter(|_|!view.shut("radar")&&!view.shut("map"));
  if let Some((chart,signs,look))=chart {
   let incidents=view.incidents.iter().map(|incident|[incident.at[0],incident.at[1]]);
   actions.extend(self.marks.draw(ctx,&self.skin,scale,chart,signs,incidents,look).map(Action::Look));
  }
  let below=if chart.is_none(){0.0}else if self.marks.folded{EDGE}else{chart::WINDOW.y}*scale;
  if view.speaker.is_some(){self.supervisor(ctx,view,scale,below);}
  else if let Some(room)=view.room.filter(|room|room.seats.len()>1&&view.outcome.is_none()){actions.extend(self.team.turns(ctx,&self.skin,room,scale,below));}
  self.bar(ctx,view,scale,&mut actions);
  self.selection(ctx,view,scale,&mut actions);
  if self.calling&&!view.shut("browser") {
   self.list(ctx,view,scale,&mut actions);
   self.order(ctx,view,scale,&mut actions);
  }
  self.manual.draw(ctx,view.selected.and_then(|i|view.units.get(i)).map(|unit|unit.name).or(view.person.map(|person|person.0)));
  actions
 }
 /// The supervisor while he speaks, below the map, as the frame of his window is open to the right.
 fn supervisor(&mut self,ctx:&egui::Context,view:&View,scale:f32,top:f32){
  let Some((film,_))=view.speaker.filter(|speaker|self.closed!=Some(speaker.0)) else{return};
  let Some(size)=self.skin.extent(ctx,"supervisor") else{return};
  let corner=ctx.screen_rect().right_top()+vec2(-size.x*scale,top);
  let show=|path:&str|if path=="supervisor"{Show::hidden(true)}else{Show{tip:(path=="btnOpenClose").then(||"Schließen".into()),..Show::default()}};
  let clicks=self.skin.draw(ctx,"supervisor","",corner,size,scale,&show,|ui,window|{
   if let Some(field)=window.place("supervisor") {
    let field=Rect::from_min_size(corner+field.min.to_vec2()*scale,field.size()*scale);
    ui.painter().image(film,field,Rect::from_min_max(egui::Pos2::ZERO,pos2(1.0,1.0)),Color32::WHITE);
   }
  });
  if !clicks.is_empty(){self.closed=Some(film);}
 }
 /// The bar with the services, the groups, the speed, the counts and the commands.
 fn bar(&mut self,ctx:&egui::Context,view:&View,scale:f32,actions:&mut Vec<Action>){
  // More commands than buttons come page by page, with the last button for the next one.
  let commands=if view.shut("orders"){&[][..]}else{view.commands};
  let shown=if commands.len()>SLOTS{SLOTS-1}else{SLOTS};
  if self.page*shown>=commands.len(){self.page=0;}
  let first=self.page*shown;
  let show=|path:&str|{
   let name=path.rsplit('/').next().unwrap_or(path);
   let number=|kind:&str|name.strip_prefix(kind).and_then(|n|n.parse::<usize>().ok());
   if let Some(slot)=number("button") {
    if slot==shown{return Show{text:Some("Mehr".into()),tip:Some("Weitere Befehle".into()),..Show::default()};}
    let Some((command,direct))=commands.get(first+slot) else{return Show::hidden(true)};
    let (title,file)=view.faces.get(first+slot).copied().unwrap_or((command,None));
    // The file is named after its state: `rescue_normal.dds` has `rescue_over.dds` and `rescue_mousedown.dds` beside it.
    let normal=file.and_then(|file|self.skin.picture(ctx,file));
    let state=|state:&str|file.filter(|file|file.contains("_normal")).and_then(|file|self.skin.picture(ctx,&file.replace("_normal",&format!("_{state}"))));
    let hint=if *direct{"Läuft sofort."}else{"Danach mit Rechtsklick das Ziel auf der Karte wählen."};
    let pictures=[normal.clone(),state("over").or(normal.clone()),state("mousedown").or(normal.clone())];
    return Show{on:view.armed==Some(command.as_str()),text:normal.is_none().then(||title.into()),tip:Some(format!("{title}\n{hint}")),glows:view.blinks(&format!("command:{command}"))||view.blinks(&format!("gear:{command}")),pictures,..Show::default()};
   }
   if let Some(group)=number("btnGroup") {
    let filled=view.groups.get(group.wrapping_sub(1)).is_some_and(|&filled|filled);
    return Show{tint:(!filled&&!self.gathers).then_some(Color32::from_gray(130)),tip:Some(format!("Gruppe {group} auswählen. Rechtsklick oder Strg+{group} legt die Auswahl darauf.")),glows:self.gathers,..Show::default()};
   }
   if let Some(speed)=number("btnSpeed"){return if speed==0{Show::on(view.paused)}else{Show{on:!view.paused&&view.speed==Some(speed as u8),off:view.speed.is_none(),..Show::default()}};}
   if let Some(i)=FLEETS.iter().position(|fleet|fleet.1==name) {
    let list=format!("list:{i}");
    return Show{on:self.calling&&self.fleet==FLEETS[i].0,off:view.shut(&list)||!view.catalog.iter().any(|unit|unit.group==FLEETS[i].0),glows:view.blinks(&list),..Show::default()};
   }
   match name {
    "btnClose"=>Show::hidden(self.folded[0]),"btnOpen"=>Show::hidden(!self.folded[0]),
    "btnGroup"=>Show{on:self.gathers,tip:Some("Danach eine Nummer anklicken, um die Auswahl darauf zu legen.".into()),..Show::default()},
    "budget"=>Show::text(view.funds.map_or(String::new(),|funds|funds.budget.to_string())),
    "timeofday"=>{let time=view.since.unwrap_or(view.hour) as u64;Show::text(if view.since.is_some()&&time<3600{format!("{:02}:{:02}",time/60,time%60)}else{format!("{:02}:{:02}",time/3600%24,time/60%60)})},
    "survivors"=>Show::text(view.victims.to_string()),
    "countdown"=>match view.countdown {
     Some((left,colour))=>Show{text:Some(format!("{}:{:02}",left as u64/60,left as u64%60)),tint:Some(colour.map_or(Color32::WHITE,|[r,g,b]|egui::Rgba::from_rgb(r,g,b).into())),..Show::default()},
     // Where no time runs out the field has the points.
     None=>view.funds.filter(|funds|funds.trades()).map_or(Show::hidden(true),|funds|Show{tint:Some(Color32::WHITE),..Show::text(funds.points.to_string())}),
    },
    "bmpCountdownBG"=>Show::hidden(view.countdown.is_some()||view.funds.is_some_and(Funds::trades)),
    name=>Show::hidden(name.starts_with("buttonEqu")),
   }
  };
  let screen=ctx.screen_rect();
  let corner=pos2(screen.left(),screen.bottom()-if self.folded[0]{EDGE}else{BAR.y}*scale);
  let clicks=self.skin.draw(ctx,"navigator","boxNavigator",corner,BAR,scale,&show,|_,_|{});
  for Click{path,right} in clicks {
   let name=path.rsplit('/').next().unwrap_or(&path);
   let number=|kind:&str|name.strip_prefix(kind).and_then(|n|n.parse::<usize>().ok());
   if let Some(slot)=number("button"){if slot==shown{self.page+=1;}else{actions.push(Action::Command(first+slot));}}
   else if let Some(group)=number("btnGroup") {
    actions.push(if right||self.gathers{Action::Gather(group)}else{Action::Group(group)});
    self.gathers=false;
   }else if let Some(speed)=number("btnSpeed"){actions.push(if speed==0{Action::Pause}else{Action::Speed(speed as u8)});}
   else if let Some(fleet)=FLEETS.iter().position(|fleet|fleet.1==name){self.list_fleet(fleet);}
   else{match name{"btnGroup"=>self.gathers=!self.gathers,"btnOpen"|"btnClose"=>self.folded[0]=!self.folded[0],_=>{}}}
  }
 }
 /// The window about what is selected: how it is, who sits in it and who lies in it.
 fn selection(&mut self,ctx:&egui::Context,view:&View,scale:f32,actions:&mut Vec<Action>){
  if view.shut("infobar"){return;}
  let unit=view.selected.and_then(|i|Some((i,view.units.get(i)?)));
  // With nothing selected the window stays, empty.
  let name=unit.map(|(_,unit)|unit.name).or(view.person.map(|person|person.0));
  let chosen=view.chosen.as_ref().filter(|_|name.is_some());
  let patient=chosen.and_then(|chosen|chosen.patient.as_ref());
  let riders=|path:&str|{
   let (list,seat)=path.split_once("/seat").or_else(||path.split_once("/"))?;
   let list=match list{"passengers"=>&view.chosen.as_ref()?.riders,"transports"=>&view.chosen.as_ref()?.patients,_=>return None};
   list.get(seat.trim_end_matches("state").parse::<usize>().ok()?)
  };
  let lit=|yes:bool,wanted:bool,word:&str|Show{hidden:yes!=wanted,tip:Some(self.skin.word(&format!("id_tooltip_{}{word}",if yes{""}else{"no_"}),"").to_string()),..Show::default()};
  let bar=|life:f32,hurt:bool|Show{tint:Some(if hurt{Color32::RED}else{Color32::GREEN}),level:Some(life),..Show::default()};
  let health=|life:f32|Color32::from_rgb((255.0*(2.0-2.0*life).clamp(0.0,1.0)) as u8,(255.0*(2.0*life).clamp(0.0,1.0)) as u8,0);
  let show=|path:&str|match path {
   "btnClose"=>Show::hidden(self.folded[1]),"btnOpen"=>Show::hidden(!self.folded[1]),
   "selection"|"passengers"|"transports"|"info"|"bg"=>Show::default(),
   "selection/selected"=>match chosen.and_then(|chosen|self.skin.face(ctx,&chosen.prototype,"big","")){Some(face)=>Show{pictures:[Some(face),None,None],..Show::default()},None=>Show::hidden(true)},
   "selection/selstate"=>match chosen.filter(|_|unit.is_some()||view.person.is_some_and(|person|person.1)){Some(chosen)=>bar(chosen.life,chosen.hurt),None=>Show::hidden(true)},
   "info/selstate"=>patient.map_or(Show::hidden(true),|patient|bar(patient.life,true)),
   "info/selectedinfo"=>match patient.map_or_else(||self.skin.tool(ctx,&chosen?.tool),|patient|self.skin.face(ctx,&patient.prototype,"big","")){Some(face)=>Show{pictures:[Some(face),None,None],..Show::default()},None=>Show::hidden(true)},
   "infotext"=>{
    let does=chosen.map_or("",|chosen|self.skin.word(&chosen.does.to_lowercase(),""));
    let tool=chosen.map_or("",|chosen|self.skin.tool_name(&chosen.tool));
    Show::text([name.unwrap_or(""),does,tool].into_iter().filter(|part|!part.is_empty()).collect::<Vec<_>>().join(" - "))
   },
   _ if path.contains("/transp")=>{
    let fit=if path.starts_with("info/"){patient.and_then(|patient|patient.fit)}else{chosen.and_then(|chosen|chosen.fit)};
    let Some([road,air])=fit else{return Show::hidden(true)};
    match path.rsplit('/').next().unwrap_or(""){
     "transprtw"=>lit(road,road,"transprtw"),"transprtwon"=>lit(road,true,""),"transprtwoff"=>lit(road,false,""),
     "transprhc"=>lit(air,air,"transprhc"),"transprhcon"=>lit(air,true,""),"transprhcoff"=>lit(air,false,""),
     _=>Show::hidden(true),
    }
   },
   _=>match riders(path) {
    Some(rider) if path.ends_with("state")=>Show{tint:Some(health(rider.life)),..Show::default()},
    Some(rider)=>{
     let pictures=self.skin.button(ctx,&rider.prototype,"icon");
     let civil=||["on","ov","cl"].map(|state|self.skin.picture(ctx,&format!("mod:UI/Game/InfoBar/icon_civil_{state}.dds")));
     let sits=path.starts_with("passengers");
     Show{pictures:if pictures[0].is_some(){pictures}else{civil()},off:!sits,tip:Some(if sits{format!("{}\nEin Klick lässt aussteigen.",rider.name)}else{rider.name.clone()}),..Show::default()}
    },
    None=>Show::hidden(true),
   },
  };
  let screen=ctx.screen_rect();
  let corner=pos2(screen.right()-INFO*scale,screen.bottom()-if self.folded[1]{EDGE}else{BAR.y}*scale);
  let mut buttons=Vec::new();
  let clicks=self.skin.draw(ctx,"infobar","dlg",corner,vec2(INFO,BAR.y),scale,&show,|ui,window|{
   let place=|path:&str|window.place(path).map(|place|Rect::from_min_size(corner+place.min.to_vec2()*scale,place.size()*scale));
   if let Some(field)=place("selection/selected") {
    let hint=if unit.is_some(){"Ein Klick zeigt das Fahrzeug. H schickt es zur Wache."}else{"Rechtsklick auf die Karte schickt die Person dorthin, Rechtsklick auf ein Fahrzeug lässt sie einsteigen."};
    if name.is_some()&&ui.interact(field,ui.id().with("face"),egui::Sense::click()).on_hover_text(hint).clicked(){buttons.extend(unit.map(|(i,_)|Action::ShowUnit(i)));}
   }
   if let Some((patient,field))=patient.zip(place("info/ekg")) {
    // The line of the heart runs from right to left, over the face.
    let Some(line)=self.skin.picture(ctx,if patient.life>0.0{"mod:UI/Game/infobar/puls1.dds"}else{"mod:UI/Game/infobar/puls0.dds"}) else{return};
    let size=vec2(512.0,87.0)*scale;
    let along=(ui.input(|input|input.time) as f32*80.0*scale)%size.x;
    let painter=ui.painter().with_clip_rect(field);
    for left in [-along,size.x-along]{painter.image(line.id(),Rect::from_min_size(field.min+vec2(left,0.0),size),Rect::from_min_max(egui::Pos2::ZERO,pos2(1.0,1.0)),Color32::WHITE);}
    ui.ctx().request_repaint();
   }
  });
  actions.append(&mut buttons);
  for Click{path,..} in clicks {
   if path=="btnOpen"||path=="btnClose"{self.folded[1]=!self.folded[1];}
   else if let Some(rider)=riders(&path){actions.push(Action::Out(rider.id));}
  }
 }
 /// The vehicles of a service that can be called.
 fn list(&mut self,ctx:&egui::Context,view:&View,scale:f32,actions:&mut Vec<Action>){
  let (size,most,top,high)=LIST;
  let wanted=self.search.trim().to_lowercase();
  let fits=|unit:&UnitSpec|if wanted.is_empty(){unit.group==self.fleet}else{unit.name.to_lowercase().contains(&wanted)||unit.label.to_lowercase().contains(&wanted)};
  let rows:Vec<usize>=(0..view.catalog.len()).filter(|&i|fits(&view.catalog[i])&&view.funds.is_none_or(|funds|funds.has(&view.catalog[i]))).collect();
  let last=rows.len().saturating_sub(most);
  self.first=self.first.min(last);
  let corner=ctx.screen_rect().min;
  let first=self.first;
  let show=|path:&str|match path.rsplit('/').next().unwrap_or(path) {
   "btnUp"=>Show{off:first==0,hidden:last==0,..Show::default()},
   "btnDown"=>Show{off:first==last,hidden:last==0,..Show::default()},
   name=>Show::hidden(name=="vehicle"),
  };
  let row=|path:&str|{
   let (i,name)=path.split_once('/').unwrap_or(("",path));
   let Some((i,unit))=i.parse::<usize>().ok().and_then(|i|Some((i,view.catalog.get(i)?))) else{return Show::hidden(true)};
   let offer=view.funds.map(|funds|(funds.offer(unit),funds.budget));
   let ready=offer.is_none_or(|(offer,budget)|offer.ready>0&&offer.sending<=budget);
   match name {
    "textPrice"=>Show::text(offer.map_or(String::new(),|(offer,_)|offer.sending.to_string())),
    "textCount"|"imgCountBG"=>match offer.filter(|_|view.funds.is_some_and(Funds::trades)) {
     Some((offer,_)) if name=="textCount"=>Show::text(offer.ready.to_string()),
     offer=>Show::hidden(offer.is_none()),
    },
    "imgSlots"=>Show{hidden:unit.places[0]==0||self.skin.face(ctx,&unit.prototype,"browser","on").is_none(),pictures:[self.skin.picture(ctx,&format!("mod:UI/Game/VehicleBrowser/slots_{:02}.dds",unit.places[0].min(6))),None,None],..Show::default()},
    "btnSelect"=>{
     let mut pictures=self.skin.button(ctx,&unit.prototype,"browser");
     if !ready{pictures=std::array::from_fn(|_|self.skin.face(ctx,&unit.prototype,"browser","dis").or(pictures[0].clone()));}
     let tip=format!("{}{}",unit.label,if view.teaches(){""}else{"\nEin Klick zeigt Besatzung und Preis, ein Rechtsklick ruft es sofort in die Bildmitte."});
     Show{on:self.staffed.as_ref().is_some_and(|staffed|staffed.0==i),tip:Some(tip),glows:view.blinks(&format!("unit:{}",unit.name))||view.settings.news&&view.new.contains(&unit.name)&&!self.known.contains(&unit.name),pictures,..Show::default()}
    },
    _=>Show::hidden(true),
   }
  };
  let (mut picked,mut wheel)=(Vec::new(),0.0);
  let clicks=self.skin.draw(ctx,"browser","",corner,size,scale,&show,|ui,window|{
   let Some(vehicle)=window.find("vehicle") else{return};
   for (slot,&i) in rows.iter().skip(first).take(most).enumerate() {
    let corner=corner+vec2(0.0,top+high*slot as f32)*scale;
    let (unit,field)=(&view.catalog[i],Rect::from_min_size(corner+vec2(14.0,0.0)*scale,vec2(112.0,60.0)*scale));
    // Mods often have no picture for the list, but the large one for the page.
    let plain=self.skin.face(ctx,&unit.prototype,"browser","on").is_none();
    if plain {
     ui.painter().rect(field.shrink(1.0),2.0,Color32::from_rgb(24,62,78),egui::Stroke::new(1.0f32,Color32::from_rgb(95,150,165)));
     if let Some(face)=self.skin.face(ctx,&unit.prototype,"big","") {
      let shape=face.used.size()*(field.height()*0.78/face.used.height());
      face.fill(ui.painter(),Rect::from_center_size(field.center()-vec2(0.0,5.0*scale),shape),Color32::WHITE);
     }
    }
    self.skin.items(ui,&vehicle.inside,corner,scale,&format!("{i}/"),&row,&mut picked);
    if plain {
     let words=ui.painter().layout(unit.label.clone(),egui::FontId::proportional(9.5*scale),Color32::WHITE,field.width()-8.0*scale);
     let at=pos2(field.left()+4.0*scale,field.bottom()-words.size().y-2.0*scale);
     ui.painter().rect_filled(Rect::from_min_size(at,words.size()).expand(1.5*scale),0.0,Color32::from_black_alpha(150));
     ui.painter().galley(at,words,Color32::WHITE);
    }
   }
   if ui.rect_contains_pointer(Rect::from_min_size(corner,size*scale)){wheel=ui.input(|input|input.raw_scroll_delta.y);}
  });
  if wheel!=0.0{self.first=if wheel>0.0{first.saturating_sub(1)}else{(first+1).min(last)};}
  for Click{path,..} in clicks {
   match path.rsplit('/').next().unwrap_or(&path) {
    "btnUp"=>self.first=first.saturating_sub(most),
    "btnDown"=>self.first=(first+most).min(last),
    // Who closes the list himself does not want the vehicle that waits for its place either.
    "btnClose"=>(self.calling,self.aims,self.staffed)=(false,false,None),
    _=>{},
   }
  }
  for Click{path,right} in picked {
   let Some(i)=path.split_once('/').and_then(|(i,_)|i.parse::<usize>().ok()) else{continue};
   if right&&!view.teaches(){actions.push(Action::Spawn(i,view.catalog[i].crew.clone(),None));}else{self.staff(i,view);}
  }
  // The game has nine or fewer in each list, mods have dozens.
  if view.catalog.iter().filter(|unit|unit.group==self.fleet).count()>most {
   egui::Area::new(egui::Id::new("search")).fixed_pos(corner+vec2(PAGE.0+10.0,PAGE.1.y+6.0)*scale).show(ctx,|ui|egui::Frame::popup(ui.style()).show(ui,|ui|{
    ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("Suchen").desired_width(150.0*scale));
   }));
  }
 }
 /// The page about a vehicle: its picture and price, who comes with it and how it is sent.
 fn order(&mut self,ctx:&egui::Context,view:&View,scale:f32,actions:&mut Vec<Action>){
  let Some((i,mut counts))=self.staffed.clone() else{return};
  let Some(unit)=view.catalog.get(i) else{self.staffed=None;return};
  let seats=unit.places[0] as usize;
  let riders:Vec<usize>=counts.iter().enumerate().flat_map(|(c,&count)|std::iter::repeat(c).take(count)).collect();
  let offer=view.funds.map(|funds|(funds.offer(unit),funds.budget,funds));
  let trades=view.funds.is_some_and(Funds::trades);
  let cost=unit.sending(&crew(unit,&counts));
  let ready=offer.is_none_or(|(offer,budget,_)|offer.ready>=self.many&&cost*self.many as i64<=budget);
  let gear=self.skin.gear(&unit.prototype);
  let show=|path:&str|{
   let name=path.rsplit('/').next().unwrap_or(path);
   let number=|kind:&str|name.strip_prefix(kind).and_then(|n|n.parse::<usize>().ok());
   let money=|amount:i64|Show::text(format!("{amount} Credits"));
   if let Some(seat)=number("bntActCrewp") {
    let Some(&c)=riders.get(seat) else{return Show::hidden(true)};
    return Show{pictures:self.skin.button(ctx,&unit.choices[c].1,"icon"),text:None,tip:Some(format!("{}\nEin Klick lässt den Platz frei, ein Rechtsklick sagt mehr.",unit.choices[c].0)),..Show::default()};
   }
   if let Some(c)=number("bntPotCrewp") {
    let Some((name,prototype,price))=unit.choices.get(c) else{return Show::hidden(true)};
    let full=riders.len()>=seats;
    return Show{pictures:self.skin.button(ctx,prototype,"icon"),off:full,tint:full.then_some(Color32::from_gray(120)),tip:Some(format!("{name}, {price} Credits\n{}",if full{"Alle Plätze sind besetzt."}else{"Ein Klick nimmt jemanden mit."})),glows:c==0&&view.blinks("crew"),..Show::default()};
   }
   if let Some(tool)=number("bntEquipp") {
    let Some((name,file))=gear.get(tool) else{return Show::hidden(true)};
    let picture=self.skin.picture(ctx,&file.to_string_lossy());
    return Show{pictures:[picture.clone(),picture.clone(),picture],tip:Some(name.clone()),..Show::default()};
   }
   match name {
    "v_name_p"=>Show::text(&unit.label),
    "textPrice"=>if offer.is_some(){money(cost)}else{Show::text("")},
    "textVehicleCounter"=>Show::text(offer.map_or(String::new(),|(.., funds)|funds.active(unit).to_string())),
    "btnFreeplayBuy"=>match offer.filter(|_|trades){Some((offer,budget,_))=>Show{off:offer.price>budget,tip:Some(format!("Kaufen für {} Credits",offer.price)),..Show::default()},None=>Show::hidden(true)},
    "btnFreeplaySell"=>match offer.filter(|_|trades){Some((offer,..))=>Show{off:offer.ready==0,tip:Some(format!("Verkaufen für {} Credits",offer.value)),..Show::default()},None=>Show::hidden(true)},
    "textCount"=>Show::text(self.many.to_string()),
    "btnCountUp"=>Show{off:offer.is_some_and(|(offer,..)|self.many>=offer.ready)||self.many>=9,..Show::default()},
    "btnCountDown"=>Show{off:self.many<2,..Show::default()},
    "btnOk"=>Show{off:!ready,glows:view.blinks("send"),tip:Some("Rufen. Das Fahrzeug erscheint in der Bildmitte, dort ist dann seine Wache.".into()),..Show::default()},
    "btnTargetOk"=>Show{off:!ready,on:self.aims,glows:view.blinks("aim"),tip:Some("Gezielt rufen. Danach mit Rechtsklick auf der Karte zeigen, wohin es fahren soll.".into()),..Show::default()},
    "boxMission"=>Show::hidden(trades||offer.is_none()),"boxFreeplay"=>Show::hidden(!trades),
    "budget_p"|"budget_p_FP"=>offer.map_or(Show::hidden(true),|(_,budget,_)|money(budget)),
    "textRemainingBudget"|"textRemainingBudget_FP"=>offer.map_or(Show::hidden(true),|(_,budget,_)|{
     let left=budget-cost*self.many as i64;
     Show{tint:(left<0).then_some(RED),..money(left)}
    }),
    "textRemainingParkingSpace"=>Show::text(offer.map_or(String::new(),|(..,funds)|funds.space().to_string())),
    "textHelp"=>Show::text(match offer {
     Some((offer,..)) if offer.ready<self.many=>"Auf der Wache steht keins mehr.".into(),
     Some((_,budget,_)) if cost*self.many as i64>budget=>"Dafür reicht das Budget nicht.".into(),
     _=>format!("{} von {seats} Plätzen besetzt, {cost} Credits",riders.len()),
    }),
    "overlay"=>Show::hidden(ready),
    "btnInfo"=>Show::hidden(self.informs||self.manual.page(&unit.name).is_none()),
    "bmpWndBackground" if trades=>Show{pictures:[self.skin.picture(ctx,"mod:UI/Game/VehicleBrowser/info_background_fp.dds"),None,None],..Show::default()},
    "v_bitmap_p"=>Show::hidden(true),
    _=>Show::default(),
   }
  };
  let corner=ctx.screen_rect().min+vec2(PAGE.0*scale,0.0);
  let clicks=self.skin.draw(ctx,"info","box_p",corner,PAGE.1,scale,&show,|ui,window|{
   let Some((place,face))=window.place("v_bitmap_p").zip(self.skin.face(ctx,&unit.prototype,"big","")) else{return};
   let field=Rect::from_min_size(corner+place.min.to_vec2()*scale,place.size()*scale);
   let shape=face.used.size()*(field.size()/face.used.size()).min_elem();
   face.fill(ui.painter(),Rect::from_center_size(field.center(),shape),Color32::WHITE);
  });
  let mut open=true;
  for Click{path,right} in clicks {
   let name=path.rsplit('/').next().unwrap_or(&path);
   let number=|kind:&str|name.strip_prefix(kind).and_then(|n|n.parse::<usize>().ok());
   let rider=number("bntActCrewp").and_then(|seat|riders.get(seat).copied()).or(number("bntPotCrewp")).filter(|_|right).map(Topic::Rider);
   let asked=rider.or(number("bntEquipp").map(Topic::Tool)).or(["btnInfo","btnIcon"].contains(&name).then_some(Topic::Vehicle));
   if let Some(topic)=asked{(self.topic,self.read,self.informs)=(topic,0.0,true);}
   else if let Some(&c)=number("bntActCrewp").and_then(|seat|riders.get(seat)){counts[c]=counts[c].saturating_sub(1);}
   else if let Some(count)=number("bntPotCrewp").and_then(|c|counts.get_mut(c)){*count+=1;}
   else{match name {
    "btnCancel"=>open=false,
    "btnFreeplayBuy"|"btnFreeplaySell" if self.skin.dialog("trade").is_some()=>self.trade=Some((i,name=="btnFreeplayBuy")),
    "btnFreeplayBuy"=>actions.push(Action::Buy(i)),
    "btnFreeplaySell"=>actions.push(Action::Sell(i)),
    "btnCountUp"=>self.many+=1,
    "btnCountDown"=>self.many-=1,
    "btnOk"=>actions.extend((0..self.many).map(|_|Action::Spawn(i,crew(unit,&counts),None))),
    "btnTargetOk"=>self.aims=!self.aims,
    _=>{},
   }}
  }
  if self.informs{self.about(ctx,view,unit,scale);}
  if !open{self.aims=false;}
  self.staffed=open.then_some((i,counts));
 }
 /// The display beside the page about a vehicle, with what the game says of it, of who rides in it or of a tool.
 fn about(&mut self,ctx:&egui::Context,view:&View,unit:&UnitSpec,scale:f32){
  let gear=self.skin.gear(&unit.prototype);
  let (name,prototype,price,count)=match self.topic {
   Topic::Vehicle=>(unit.name.as_str(),Some(&unit.prototype),Some(unit.price),view.funds.map(|funds|funds.active(unit))),
   Topic::Rider(c)=>{let Some((name,prototype,price))=unit.choices.get(c) else{return};(name.as_str(),Some(prototype),Some(*price),None)},
   Topic::Tool(tool)=>{let Some((name,_))=gear.get(tool) else{return};(name.as_str(),None,None,None)},
  };
  let Some((title,text))=self.manual.page(name) else{return};
  let show=|path:&str|match path.rsplit('/').next().unwrap_or(path) {
   "textAddInfoName"=>Show::text(title),
   "textAddInfoPrice"=>Show::text(price.map_or(String::new(),|price|format!("{price} Credits"))),
   "textAddInfoCounter"=>Show::text(count.map_or(String::new(),|count|count.to_string())),
   "textAddInfoPriceTitle"=>Show::hidden(price.is_none()),
   "textAddInfoCounterTitle"=>Show::hidden(count.is_none()),
   "bmpAddInfoIcon"|"bmpAddInfoModel"|"sliderInfo"=>Show::hidden(true),
   _=>Show::default(),
  };
  let corner=ctx.screen_rect().min+ABOUT.0*scale;
  let mut read=self.read;
  let clicks=self.skin.draw(ctx,"about","",corner,ABOUT.1,scale,&show,|ui,window|{
   let on_screen=|name:&str|window.place(name).map(|place|Rect::from_min_size(corner+place.min.to_vec2()*scale,place.size()*scale));
   let face=match self.topic{Topic::Tool(tool)=>gear.get(tool).and_then(|tool|self.skin.picture(ctx,&tool.1.to_string_lossy())),_=>prototype.and_then(|prototype|self.skin.face(ctx,prototype,"big",""))};
   if let Some((field,face))=on_screen("bmpAddInfoIcon").zip(face) {
    let shape=face.used.size()*(field.size()/face.used.size()).min_elem();
    face.fill(ui.painter(),Rect::from_center_size(field.center(),shape),Color32::WHITE);
   }
   let Some(field)=on_screen("textwindow") else{return};
   let out=ui.allocate_ui_at_rect(field,|ui|{
    ui.set_clip_rect(field);
    ui.style_mut().override_font_id=Some(egui::FontId::proportional(8.5*scale));
    ui.spacing_mut().item_spacing.y=1.0;
    egui::ScrollArea::vertical().id_source(name).max_height(field.height()).auto_shrink(false).vertical_scroll_offset(read)
     .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui,|ui|self.manual.write(ui,text))
   }).inner;
   read=out.state.offset.y;
   let last=out.content_size.y-field.height();
   let Some((bar,item))=on_screen("sliderInfo").zip(window.find("sliderInfo")).filter(|_|last>0.0) else{return};
   let knob=self.skin.face_of(ctx,item);
   let size=knob.as_ref().map_or(vec2(8.0,22.0),|knob|knob.used.size())*scale;
   let (from,way)=(bar.top()+size.y/2.0,bar.height()-size.y);
   if let Some(at)=ui.interact(bar,ui.id().with("bar"),egui::Sense::click_and_drag()).interact_pointer_pos(){read=((at.y-from)/way).clamp(0.0,1.0)*last;}
   let place=Rect::from_min_size(pos2(bar.left(),from-size.y/2.0+way*(read/last).min(1.0)),size);
   match knob{Some(knob)=>knob.fill(ui.painter(),place,Color32::WHITE),None=>{ui.painter().rect_filled(place,2.0,Color32::WHITE);}}
  });
  self.read=read;
  for click in &clicks{match click.path.rsplit('/').next().unwrap_or(""){"btnCloseAddInfo"=>self.informs=false,"btnScrollUp"=>self.read=(self.read-30.0*scale).max(0.0),"btnScrollDown"=>self.read+=30.0*scale,_=>{}}}
 }
}

#[cfg(test)]
mod tests {
 use super::*;
 #[test] fn the_windows_report_what_was_clicked_nothing_otherwise(){
  let incidents=[Incident{kind:"Verkehrsunfall",progress:0.4,needs:6,missing:4,..Default::default()}];
  let catalog=[UnitSpec{name:"LF".into(),label:"Löschfahrzeug".into(),crew:vec!["fire.e4p".into()],choices:vec![("Feuerwehrmann".into(),"fire.e4p".into(),25),("Taucher".into(),"diver.e4p".into(),250)],places:[2,0],group:"Fire Department".into(),prototype:"mod:Prototypes/Vehicles/Fire/lf.e4p".into(),..UnitSpec::default()}];
  let outcome=Outcome{won:false,reason:"Zu viele Opfer!".into(),score:None};
  let view=View{settings:Settings{size:1.0,..Settings::default()},incidents:&incidents,finished:2,units:vec![UnitRow{name:"lf",status:3}],selected:Some(0),catalog:&catalog,funds:None,person:None,commands:&[("Rescue".into(),true)],faces:Vec::new(),desk:None,armed:None,objectives:vec![("Alle Brände löschen!",false)],countdown:Some((75.0,Some([1.0,0.0,0.0]))),tally:Some(("Not in car",3)),outcome:Some(&outcome),awards:&[],cinema:None,speaker:None,messages:vec!["Status 3"],
   chosen:Some(Chosen{prototype:"mod:lf.e4p".into(),life:1.0,riders:vec![Rider{id:7,name:"Feuerwehrmann".into(),prototype:"fire.e4p".into(),life:1.0}],patients:Vec::new(),..Chosen::default()}),hour:43200.0,victims:1,speed:Some(1),..View::default()};
  let mut hud=Hud::new(true);
  hud.skin=Skin::of(&[
   ("browser",r#"<dialog><list id="listVehicles"><element id="vehicle"><button id="btnSelect" x="14" width="112" height="60"/></element></list></dialog>"#),
   ("info",r#"<dialog><box id="box_p" x="160"><button id="btnOk" x="26" y="390" width="45" height="30"/><button id="bntActCrewp0" x="33" y="216" width="36" height="23"/><button id="bntPotCrewp0" x="33" y="304" width="36" height="23"/><button id="bntPotCrewp1" x="70" y="304" width="36" height="23"/></box></dialog>"#),
   ("navigator",r#"<dialog><box id="boxNavigator" y="200"><box id="boxCommands" x="361" y="26"><togglebutton id="button0" width="45" height="30"/></box><togglebutton id="btnFireDept" x="24" y="30" width="102" height="33"/><togglebutton id="btnSpeed3" x="299" y="84" width="32" height="20"/><button id="btnGroup2" x="251" y="30" width="32" height="16"/></box></dialog>"#),
   ("infobar",r#"<dialog><box id="dlg"><box id="passengers" x="139" y="28"><button id="seat0" x="4" y="6" width="36" height="23"/></box></box></dialog>"#)]);
  let ctx=egui::Context::default();
  crate::skin::dress(&ctx);
  let mut frame=|events:Vec<egui::Event>|{
   let input=egui::RawInput{screen_rect:Some(Rect::from_min_size(egui::Pos2::ZERO,vec2(1500.0,HIGH))),events,..Default::default()};
   let mut actions=Vec::new();
   let _=ctx.run(input,|ctx|actions=hud.draw(ctx,&view));
   actions
  };
  assert!(frame(Vec::new()).is_empty());
  let mut click=|x:f32,y:f32,button:egui::PointerButton|{
   let pos=pos2(x,y);
   let press=|pressed|egui::Event::PointerButton{pos,button,pressed,modifiers:Default::default()};
   frame(vec![egui::Event::PointerMoved(pos)]);
   let mut actions=frame(vec![press(true)]);
   actions.extend(frame(vec![press(false)]));
   actions
  };
  use egui::PointerButton::{Primary,Secondary};
  let (bar,info)=(HIGH-BAR.y,1500.0-INFO);
  assert!(matches!(&click(20.0,20.0,Secondary)[..],[Action::Spawn(0,crew,None)] if *crew==["fire.e4p"]));
  assert!(click(20.0,20.0,Primary).is_empty());
  // The page about it has two seats, one taken by its usual crew, so of two who are to come along one stays.
  for _ in 0..2{assert!(click(160.0+80.0,310.0,Primary).is_empty());}
  assert!(matches!(&click(160.0+30.0,400.0,Primary)[..],[Action::Spawn(0,crew,None)] if *crew==["fire.e4p","diver.e4p"]));
  assert!(click(160.0+40.0,220.0,Primary).is_empty());
  assert!(matches!(&click(160.0+30.0,400.0,Primary)[..],[Action::Spawn(0,crew,None)] if *crew==["diver.e4p"]));
  assert!(matches!(click(370.0,bar+30.0,Primary)[..],[Action::Command(0)]));
  assert!(matches!(click(310.0,bar+90.0,Primary)[..],[Action::Speed(3)]));
  assert!(matches!(click(260.0,bar+35.0,Primary)[..],[Action::Group(2)]));
  assert!(matches!(click(260.0,bar+35.0,Secondary)[..],[Action::Gather(2)]));
  assert!(matches!(click(info+150.0,bar+40.0,Primary)[..],[Action::Out(7)]));
  // The button of the service closes its list, and then there is nothing to call.
  assert!(click(30.0,bar+40.0,Primary).is_empty());
  assert!(click(20.0,20.0,Secondary).is_empty());
 }
 #[test] fn the_supervisor_goes_away_until_he_speaks_again(){
  let mut view=View{settings:Settings{size:1.0,..Settings::default()},..View::default()};
  let mut hud=Hud::new(false);
  hud.skin=Skin::of(&[("supervisor",r#"<dialog><button id="btnOpenClose" x="10" y="100" width="40" height="40"/><staticbitmap id="supervisor" x="20" y="10" width="160" height="80"/><staticbitmap id="background" width="200" height="150"/></dialog>"#)]);
  let ctx=egui::Context::default();
  crate::skin::dress(&ctx);
  let mut drawn=|speaker:u64,events:Vec<egui::Event>|{
   view.speaker=Some((egui::TextureId::User(speaker),1.3));
   let input=egui::RawInput{screen_rect:Some(Rect::from_min_size(egui::Pos2::ZERO,vec2(1024.0,HIGH))),events,..Default::default()};
   let shapes=ctx.run(input,|ctx|{hud.draw(ctx,&view);}).shapes;
   shapes.iter().any(|shape|shape.shape.texture_id()==egui::TextureId::User(speaker))
  };
  // The first time only measures the window.
  drawn(1,Vec::new());
  assert!(drawn(1,Vec::new()));
  let pos=pos2(1024.0-200.0+30.0,120.0);
  let press=|pressed|egui::Event::PointerButton{pos,button:egui::PointerButton::Primary,pressed,modifiers:Default::default()};
  drawn(1,vec![egui::Event::PointerMoved(pos)]);
  drawn(1,vec![press(true)]);
  drawn(1,vec![press(false)]);
  assert!(!drawn(1,Vec::new()));
  assert!(drawn(2,Vec::new()));
 }
 #[test] fn a_challenge_ends_with_the_list_of_the_best(){
  let window=|buttons:&[(&str,u32)],more:&str|format!(r#"<dialog><box id="." x="300" y="200" width="400" height="300">{}{more}</box></dialog>"#,buttons.iter().map(|(id,x)|format!(r#"<button id="{id}" x="{x}" y="10" width="90" height="30"/>"#)).collect::<String>());
  let (finished,named,ranks)=(window(&[("btnContinue",0)],""),window(&[("btnOk",0),("btnCancel",200)],r#"<textedit id="editName" x="0" y="100" width="200" height="20"/>"#),window(&[("btnMainMenu",0),("btnLobby",0)],""));
  let ctx=egui::Context::default();
  crate::skin::dress(&ctx);
  let outcome=Outcome{won:false,reason:"Zu viel".into(),score:None};
  let mut hud=Hud::new(false);
  hud.skin=Skin::of(&[("finished",&finished),("named",&named),("ranks",&ranks)]);
  let mut click=|points:i64,x:f32,typed:Option<&str>|{
   let view=View{challenge:Some((points,61.0)),outcome:Some(&outcome),settings:Settings{size:1.0,..Settings::default()},..View::default()};
   let pos=pos2(x,220.0);
   let press=|pressed|vec![egui::Event::PointerButton{pos,button:egui::PointerButton::Primary,pressed,modifiers:Default::default()}];
   let mut actions=Vec::new();
   for events in [vec![],typed.map(|typed|egui::Event::Text(typed.into())).into_iter().collect(),vec![egui::Event::PointerMoved(pos)],vec![],press(true),press(false)] {
    let input=egui::RawInput{screen_rect:Some(Rect::from_min_size(egui::Pos2::ZERO,vec2(1024.0,HIGH))),events,..Default::default()};
    let _=ctx.run(input,|ctx|actions.extend(hud.draw(ctx,&view)));
   }
   (hud.stand,hud.ranks.best.iter().map(|rank|(rank.name.clone(),rank.points)).collect::<Vec<_>>(),actions.iter().any(|action|matches!(action,Action::Menu)))
  };
  assert_eq!(click(700,340.0,None),(Stand::Named,Vec::new(),false));
  assert_eq!(click(700,340.0,Some("Josy")),(Stand::Ranked(Some(0)),vec![("Josy".into(),700)],false));
  assert!(click(700,340.0,None).2);
 }
 #[test] fn a_question_is_answered_before_anything_else(){
  let window=|buttons:&[(&str,u32)]|format!(r#"<dialog><box id="box" x="300" y="200" width="400" height="300">{}</box></dialog>"#,buttons.iter().map(|(id,x)|format!(r#"<button id="{id}" x="{x}" y="10" width="90" height="30"/>"#)).collect::<String>());
  let (trade,leave,earning)=(window(&[("btnOk",0),("btnClose",200)]),window(&[("btnContinue",0),("btnMainMenu",100),("btnFinish",200),("btnFinishMPClient",200)]),window(&[("btnClose",0)]));
  let ctx=egui::Context::default();
  crate::skin::dress(&ctx);
  let (catalog,funds)=([UnitSpec{name:"RTW".into(),prototype:"rtw.e4p".into(),..UnitSpec::default()}],Funds::mission(500));
  let mut hud=Hud::new(false);
  hud.skin=Skin::of(&[("trade",&trade),("leave",&leave),("earning",&earning)]);
  let click=|hud:&mut Hud,x:f32,paused:bool,grant:Option<&str>|{
   let view=View{grant,paused,catalog:&catalog,funds:Some(&funds),settings:Settings{size:1.0,..Settings::default()},..View::default()};
   let pos=pos2(x,220.0);
   let press=|pressed|vec![egui::Event::PointerButton{pos,button:egui::PointerButton::Primary,pressed,modifiers:Default::default()}];
   let mut actions=Vec::new();
   for events in [vec![],vec![egui::Event::PointerMoved(pos)],vec![],press(true),press(false)] {
    let input=egui::RawInput{screen_rect:Some(Rect::from_min_size(egui::Pos2::ZERO,vec2(1024.0,HIGH))),events,..Default::default()};
    let _=ctx.run(input,|ctx|actions.extend(hud.draw(ctx,&view)));
   }
   actions
  };
  hud.trade=Some((0,true));
  // Beside the buttons nothing happens, and the game goes on waiting.
  assert!(click(&mut hud,450.0,false,None).is_empty()&&hud.lists());
  assert!(click(&mut hud,540.0,false,None).is_empty()&&hud.trade.is_none());
  hud.trade=Some((0,false));
  assert!(matches!(click(&mut hud,340.0,false,None)[..],[Action::Sell(0)])&&!hud.dismiss());
  assert!(matches!(click(&mut hud,340.0,false,Some("Zuschuss"))[..],[Action::Noted]));
  hud.menu(true);
  assert!(matches!(click(&mut hud,540.0,true,None)[..],[Action::Menu]));
  assert!(click(&mut hud,440.0,true,None).is_empty()&&hud.sheet==Some(Sheet::Front));
 }
 #[test] fn the_window_of_a_result_leads_on(){
  let score=Score{efficiency:0.87,persons:1.0,things:0.5,time:0.1,budget:1.0,seconds:95.0,spent:400};
  let outcome=|won:bool|Outcome{won,reason:"Gut".into(),score:won.then_some(score)};
  let button=|id:&str,x:u32|format!(r#"<button id="{id}" x="{x}" y="412" width="90" height="29"/>"#);
  let window=|buttons:String|format!(r#"<dialog><box id="content" x="179" width="1024" height="768">{buttons}<statictext id="textTime" width="80" height="20"/><staticbitmap id="bmpTimeEval"/></box><staticbitmap id="bmpBackground" x="170" width="610" height="512"/></dialog>"#);
  let (won,lost)=(window(button("btnMainMenu",24)+&button("btnRepeat",143)+&button("btnNextMission",476)+&button("btnBack",476)),window(button("btnMainMenu",18)+&button("btnRepeat",470)));
  let skin=Skin::of(&[("won",&won),("lost",&lost)]);
  let ctx=egui::Context::default();
  crate::skin::dress(&ctx);
  let click=|won:bool,next:bool,joined:bool,x:f32|{
   let outcome=outcome(won);
   let view=View{next,joined,outcome:Some(&outcome),..View::default()};
   let pos=pos2(x,420.0);
   let press=|pressed|vec![egui::Event::PointerButton{pos,button:egui::PointerButton::Primary,pressed,modifiers:Default::default()}];
   let mut actions=Vec::new();
   for events in [vec![egui::Event::PointerMoved(pos)],vec![],press(true),press(false)] {
    let input=egui::RawInput{screen_rect:Some(Rect::from_min_size(egui::Pos2::ZERO,vec2(610.0,HIGH))),events,..Default::default()};
    let _=ctx.run(input,|ctx|verdict(ctx,&skin,&view,1.0,&mut actions));
   }
   actions
  };
  // The picture starts at 170, so what is at 24 in the box at 179 is at 33 of it.
  assert!(matches!(click(true,true,false,40.0)[..],[Action::Menu]));
  assert!(matches!(click(true,true,false,160.0)[..],[Action::Again]));
  assert!(matches!(click(true,true,false,500.0)[..],[Action::Next]));
  assert!(click(true,false,false,500.0).is_empty());
  assert!(matches!(click(false,true,false,500.0)[..],[Action::Again]));
  assert!(click(false,true,true,500.0).is_empty());
 }
}
