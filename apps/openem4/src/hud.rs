//! The windows drawn over the map: open incidents, the player's vehicles and the list to call new ones from.
use std::path::PathBuf;
use egui::{pos2,vec2,Align2,Color32,Rect,RichText};
use crate::{assets::UnitSpec,chart::{self,Chart,Look,Marks},funds::Funds,game::{Incident,SERVICES},manual::Manual,menu::{self,choose,Choice,Kept},scripts::{Desk,Outcome,Score},settings::Settings,skin::{bold,glow,Click,Show,Skin,HIGH}};

/// A vehicle of the world; `own` if it is one the player commands, the others are not listed.
pub struct UnitRow<'a> {pub name:&'a str,pub status:u8,pub own:bool}
/// Somebody in the vehicle that is selected. `life` is what is left of it, from 0 to 1.
pub struct Rider {pub id:u64,pub name:String,pub prototype:String,pub life:f32}
/// What is selected, who sits in it and who lies in it.
pub struct Chosen {pub prototype:String,pub life:f32,pub riders:Vec<Rider>,pub patients:Vec<Rider>}
/// The folders the units of the game are filed under, with their buttons. Missions ask about the first two.
const FLEETS:[(&str,&str);4]=[("Fire Department","btnFireDept"),("Ambulance","btnAmbulance"),("Police","btnPolice"),("TEC","btnTHW")];
/// How wide the two windows at the bottom are and how high, and how much of them is left when they are folded away.
const BAR:egui::Vec2=vec2(629.0,171.0);
const INFO:f32=395.0;
const EDGE:f32=14.0;
/// The list of vehicles: its size, how many it shows, where the first is and how high each. The page about one is beside it.
const LIST:(egui::Vec2,usize,f32,f32)=(vec2(165.0,598.0),9,14.0,61.0);
const PAGE:(f32,egui::Vec2)=(160.0,vec2(318.0,475.0));
/// The buttons for commands there is room for.
const SLOTS:usize=20;
const RED:Color32=Color32::from_rgb(235,120,100);
const GREEN:Color32=Color32::from_rgb(110,200,120);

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
 /// The second of the day, and how many hurt lie about.
 pub hour:f64,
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
 /// What scripts tell the player, the newest last.
 pub messages:Vec<&'a str>,
 /// The picture of a film that has the window to itself, and how wide it is for its height.
 pub cinema:Option<(egui::TextureId,f32)>,
 /// The picture of who says it, and how wide it is for its height.
 pub speaker:Option<(egui::TextureId,f32)>,
 /// What the mission wants done, each with whether it is, the seconds left of its countdown, and how it ended.
 pub objectives:Vec<(&'a str,bool)>,
 pub countdown:Option<(f64,Option<[f32;3]>)>,
 /// A count the mission shows, by its name in the scripts.
 pub tally:Option<(&'a str,i64)>,
 pub outcome:Option<&'a Outcome>,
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
 /// The saved games of this map, the last first.
 pub saved:&'a [Kept],
 pub settings:Settings,
 pub briefing:Option<(&'a str,&'a str)>,
 /// The overview map with the signs on it, and where the player looks.
 pub chart:Option<(&'a Chart,&'a [(&'static str,[f32;2])],Look)>,
 /// How much of its half of the picture each black bar of a scene covers.
 pub bars:f32,
 /// What the mission knows of these windows and does with them.
 pub desk:Option<&'a Desk>,
}
impl View<'_> {
 fn blinks(&self,what:&str)->bool{self.desk.is_some_and(|desk|desk.blinks(what))}
 fn shut(&self,what:&str)->bool{self.desk.is_some_and(|desk|desk.shut(what))}
 fn teaches(&self)->bool{self.desk.is_some_and(|desk|desk.teaches)}
}
/// How high the picture of somebody who speaks is.
const SPEAKER:f32=150.0;
/// What the player asked for; the numbers index the lists of the `View`.
pub enum Action {Skip,Pause,Menu,
 /// The same map from the beginning, or the mission after it.
 Again,Next,
 Host(String),Save(String),Load(PathBuf),Forget(PathBuf),Set(Settings),Select(usize),ShowUnit(usize),Home(usize),ShowIncident(usize),Look(Look),Alarm(usize),Command(usize),
 /// A vehicle of the catalog, with the prototypes of its crew and the place on the map it is to drive to.
 Spawn(usize,Vec<String>,Option<[f32;2]>),Buy(usize),Sell(usize),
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
 if saved.is_empty(){return;}
 skin.plate(ui,|ui|ui.menu_button("Spielstand laden",|ui|actions.extend(choose(ui,skin,saved).map(|choice|match choice{Choice::Load(file)=>Action::Load(file),Choice::Delete(file)=>Action::Forget(file)}))).response).on_hover_text("F9 lädt den letzten");
}
/// `shown` is the selected vehicle the list has already brought into view, `staffed` the one of the catalog whose crew
/// the player puts together, with how many he wants of each he can choose, `fleet` the folder whose units are listed.
/// While he `aims`, that vehicle comes with a right click on the place it is to go to.
pub struct Hud {calling:bool,search:String,shown:Option<usize>,staffed:Option<(usize,Vec<usize>)>,fleet:String,aims:bool,marks:Marks,
 /// How many of a vehicle are to come at once.
 pub many:usize,
 /// Whether the incidents are listed, or nothing as long as the player leaves that to the game.
 tasks:Option<bool>,
 /// The first vehicle of the list that is shown, and the first command.
 first:usize,
 page:usize,
 /// Whether the next number the player clicks gets those who are selected.
 gathers:bool,
 /// Whether the bar with the commands and the window about what is selected are folded away.
 folded:[bool;2],
 /// The film of the supervisor the player closed.
 closed:Option<egui::TextureId>,
 /// What the next saved game is to be called.
 title:String,
 pub skin:Skin,
 pub manual:Manual}
impl Hud {
 /// `calling` opens the list to call vehicles from, for a start with nothing in service.
 pub fn new(calling:bool)->Self{
  Hud{calling,search:String::new(),shown:None,staffed:None,fleet:FLEETS[0].0.into(),aims:false,many:1,tasks:None,first:0,page:0,gathers:false,folded:[false;2],closed:None,marks:Marks::default(),title:String::new(),skin:Skin::default(),manual:Manual::default()}
 }
 /// Closes the list of vehicles, as missions ask for. A vehicle that waits for its place on the map goes on waiting.
 pub fn close(&mut self){
  self.calling=false;
  if !self.aims{self.staffed=None;}
 }
 /// Tells the mission which windows are open and what is chosen in them.
 pub fn report(&self,desk:&mut Desk,catalog:&[UnitSpec]){
  let staffed=self.staffed.as_ref().filter(|_|self.calling);
  (desk.tasks,desk.aims,desk.fleet)=(self.tasks.unwrap_or(!desk.teaches),self.aims,FLEETS[..2].iter().position(|fleet|self.calling&&fleet.0==self.fleet));
  desk.chosen=staffed.and_then(|(i,_)|catalog.get(*i)).map_or(String::new(),|unit|unit.name.clone());
  desk.riders=staffed.map_or(0,|(_,counts)|counts.iter().sum());
 }
 /// The vehicle that waits for its place on the map, with its crew.
 pub fn aimed(&self,catalog:&[UnitSpec])->Option<(usize,Vec<String>)>{
  let (i,counts)=self.staffed.as_ref().filter(|_|self.aims)?;
  Some((*i,crew(catalog.get(*i)?,counts)))
 }
 pub fn sent(&mut self){self.aims=false;}
 /// Opens the page about a vehicle of the catalog, with its usual crew.
 fn staff(&mut self,i:usize,view:&View){
  // Who learns to fill the seats finds one of each kind on board.
  let (unit,most)=(&view.catalog[i],if view.teaches(){1}else{usize::MAX});
  self.staffed=Some((i,unit.choices.iter().map(|(_,prototype,_)|unit.crew.iter().filter(|rider|*rider==prototype).count().min(most)).collect()));
  (self.aims,self.many)=(false,1);
 }
}

/// The prototypes of so many of each a unit can take along.
fn crew(unit:&UnitSpec,counts:&[usize])->Vec<String>{
 unit.choices.iter().zip(counts).flat_map(|((_,prototype,_),&count)|std::iter::repeat(prototype.clone()).take(count)).collect()
}
/// The window of a game that waits, which also says what the mission is about.
fn pause(ctx:&egui::Context,skin:&Skin,view:&View,scale:f32,name:&mut String,actions:&mut Vec<Action>){
 let screen=ctx.screen_rect();
 ctx.layer_painter(egui::LayerId::background()).rect_filled(screen,0.0,Color32::from_black_alpha(140));
 let title=view.briefing.map(|(title,_)|title).filter(|title|!title.is_empty()).unwrap_or("Pause");
 skin.window(ctx,title,(Align2::CENTER_CENTER,egui::Vec2::ZERO),560.0,scale,|ui|{
  if let Some((_,text))=view.briefing {
   egui::ScrollArea::vertical().max_height(screen.height()*0.6).min_scrolled_height(screen.height()*0.6).show(ui,|ui|ui.label(RichText::new(text).strong()));
   ui.add_space(8.0);
  }
  ui.horizontal(|ui|{
   if skin.push(ui,if view.fresh{"Einsatz beginnen"}else{"Weiterspielen"}).on_hover_text("Esc").clicked(){actions.push(Action::Pause);}
   if view.outcome.is_none()&&!view.joined {
    let field=ui.add(egui::TextEdit::singleline(name).hint_text("Name des Spielstands").char_limit(menu::NAME).desired_width(150.0)).on_hover_text("Ein Spielstand gleichen Namens wird ersetzt. Ohne Namen bleiben die letzten zehn.");
    let entered=field.lost_focus()&&ui.input(|input|input.key_pressed(egui::Key::Enter));
    if skin.push(ui,"Speichern").on_hover_text("F5 speichert ohne Namen").clicked()||entered{actions.push(Action::Save(std::mem::take(name)));}
   }
   if !view.joined{load(ui,skin,view.saved,actions);}
   if skin.push(ui,"Zum Hauptmenü").clicked(){actions.push(Action::Menu);}
  });
  ui.separator();
  match &view.open {
   _ if view.joined=>{ui.weak("Das Spiel läuft beim Gastgeber weiter. Speichern kann nur er.");},
   Some((addresses,port,guests))=>{
    let with=if guests.is_empty(){"Noch spielt niemand mit.".to_string()}else{format!("Es spielen mit: {}.",guests.join(", "))};
    let own=if addresses.is_empty(){"dieses Rechners".to_string()}else{addresses.iter().map(|address|format!("{address}:{port}")).collect::<Vec<_>>().join(" oder ")};
    ui.label(format!("Mitspieler treten im Hauptmenü mit der Adresse {own} bei. {with}"));
   },
   None=>{ui.horizontal(|ui|{
    let kept=egui::Id::new("password");
    let mut word=ui.data_mut(|data|data.get_temp::<String>(kept)).unwrap_or_default();
    if skin.push(ui,"Für Mitspieler öffnen").on_hover_text("Wer diesen Rechner im Netz erreicht und das Passwort kennt, kann dann beitreten und Befehle geben.").clicked(){actions.push(Action::Host(word.clone()));}
    ui.add(egui::TextEdit::singleline(&mut word).hint_text("Passwort").char_limit(64).desired_width(150.0)).on_hover_text("Ohne Passwort kann jeder beitreten, der diesen Rechner erreicht.");
    ui.data_mut(|data|data.insert_temp(kept,word));
   });},
  }
  ui.separator();
  let mut settings=view.settings;
  if settings.show(ui){actions.push(Action::Set(settings));}
 });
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
    ui.allocate_ui_at_rect(Rect::from_min_max(left.right_top()+vec2(24.0,4.0)*scale,right.left_bottom()),|ui|load(ui,skin,view.saved,actions));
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
fn status_look(status:u8)->(Color32,&'static str){
 match status {
  2=>(Color32::from_rgb(70,170,90),"Einsatzbereit auf Wache"),
  3=>(Color32::from_rgb(225,160,40),"Einsatz übernommen"),
  4=>(Color32::from_rgb(215,70,60),"Am Einsatzort"),
  _=>(Color32::from_rgb(90,150,220),"Einsatzbereit über Funk"),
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
  if let Some((picture,shape))=view.cinema{return if cinema(ctx,picture,shape){vec![Action::Skip]}else{Vec::new()};}
  // A scene has the picture to itself, but for what is said in it.
  let windows=view.outcome.is_some()||view.bars<=0.0&&!view.shut("windows");
  let mut actions=if windows{self.windows(ctx,view,scale)}else{
   let (black,high)=(ctx.layer_painter(egui::LayerId::background()),screen.height()/2.0*view.bars);
   for bar in [screen.with_max_y(screen.top()+high),screen.with_min_y(screen.bottom()-high)]{black.rect_filled(bar,0.0,Color32::BLACK);}
   // Missions hide the bar with the commands and still have him speak.
   if view.bars<=0.0{self.supervisor(ctx,view,scale,0.0);}
   Vec::new()
  };
  let speaker=view.speaker.filter(|_|!windows&&view.bars>0.0||self.skin.dialog("supervisor").is_none());
  if !view.messages.is_empty()||speaker.is_some() {
   // Not interactable, so a click on the map behind it still reaches the map.
   egui::Area::new(egui::Id::new("messages")).anchor(Align2::CENTER_BOTTOM,[0.0,if windows{-BAR.y*scale-10.0}else{-16.0}]).interactable(false).show(ctx,|ui|{
    egui::Frame::popup(ui.style()).show(ui,|ui|ui.horizontal(|ui|{
     if let Some((picture,shape))=speaker{ui.image((picture,egui::vec2(SPEAKER*shape,SPEAKER)));}
     ui.vertical(|ui|for message in &view.messages {
      let text=egui::RichText::new(*message).strong();
      // The comments of the missions are whole sentences.
      if message.chars().count()>100{ui.set_min_width(680.0);ui.add(egui::Label::new(text).wrap());}else{ui.add(egui::Label::new(text).extend());}
     });
    }));
   });
  }
  if let Some(question)=view.desk.and_then(|desk|desk.notice.as_deref()) {
   self.skin.window(ctx,"Training",(Align2::CENTER_CENTER,egui::Vec2::ZERO),420.0,scale,|ui|{
    ui.label(RichText::new(question).strong());
    ui.add_space(8.0);
    ui.horizontal(|ui|for (text,yes) in [("Starten",true),("Überspringen",false)]{if self.skin.push(ui,text).clicked(){actions.push(Action::Answer(yes));}});
   });
  }
  self.skin.let_go();
  // Mods put their own in the place of the windows of the game, which they hide for it.
  if view.bars<=0.0||windows {
   let mut told=Vec::new();
   for (number,dialog) in view.desk.iter().flat_map(|desk|desk.dialogs.iter().enumerate()){self.skin.foreign(ctx,number,dialog,scale,&mut told);}
   actions.extend(told.into_iter().map(Action::Told));
  }
  verdict(ctx,&self.skin,view,scale,&mut actions);
  if view.paused{pause(ctx,&self.skin,view,scale,&mut self.title,&mut actions);}
  actions
 }
 fn windows(&mut self,ctx:&egui::Context,view:&View,scale:f32)->Vec<Action>{
  let mut actions=Vec::new();
  if view.outcome.is_none(){self.tasks(ctx,view,scale,&mut actions);}
  if let Some((chart,signs,look))=view.chart {
   let incidents=view.incidents.iter().map(|incident|[incident.at[0],incident.at[1]]);
   actions.extend(self.marks.draw(ctx,&self.skin,scale,chart,signs,incidents,look).map(Action::Look));
  }
  let below=if view.chart.is_none(){0.0}else if self.marks.folded{EDGE}else{chart::WINDOW.y}*scale;
  let spoken=self.supervisor(ctx,view,scale,below);
  self.service(ctx,view,scale,[below,spoken],&mut actions);
  self.bar(ctx,view,scale,&mut actions);
  self.selection(ctx,view,scale,&mut actions);
  if self.calling {
   self.list(ctx,view,scale,&mut actions);
   self.order(ctx,view,scale,&mut actions);
  }
  self.manual.draw(ctx);
  actions
 }
 /// The incidents and what the mission wants done, below a button at the upper edge.
 fn tasks(&mut self,ctx:&egui::Context,view:&View,scale:f32,actions:&mut Vec<Action>){
  // A mission that explains the windows lets the player open this one, so there it begins closed.
  let mut open=self.tasks.unwrap_or(!view.teaches()&&!(view.incidents.is_empty()&&view.objectives.is_empty()));
  let name=if view.objectives.is_empty(){format!("Einsätze: {}",view.incidents.len())}else{format!("Ziele: {} von {}",view.objectives.iter().filter(|objective|objective.1).count(),view.objectives.len())};
  let button=egui::Area::new(egui::Id::new("tasks")).anchor(Align2::CENTER_TOP,[0.0,0.0]).show(ctx,|ui|{
   let button=self.skin.tab(ui,open,RichText::new(name).strong()).on_hover_text(if open{"Zuklappen"}else{"Aufklappen"});
   if view.blinks("tasks"){glow(ui.painter(),button.rect);}
   button
  }).inner;
  if button.clicked(){open=!open;self.tasks=Some(open);}
  if !open{return;}
  self.skin.window(ctx,"",(Align2::CENTER_TOP,vec2(0.0,button.rect.bottom()+2.0)),260.0,scale,|ui|egui::ScrollArea::vertical().max_height(ctx.screen_rect().height()*0.55).min_scrolled_height(ctx.screen_rect().height()*0.55).show(ui,|ui|{
   if let Some((name,count))=view.tally{ui.label(format!("{}: {count}",if name.eq_ignore_ascii_case("Not in car"){"Verletzte außerhalb der Fahrzeuge"}else{name}));}
   for (text,done) in &view.objectives {
    ui.horizontal_top(|ui|{
     self.skin.light(ui,*done);
     ui.add(egui::Label::new(RichText::new(*text).color(if *done{GREEN}else{Color32::WHITE})).wrap());
    });
   }
   if view.incidents.is_empty()&&view.objectives.is_empty(){ui.label("Kein Einsatz offen.");}
   for (i,incident) in view.incidents.iter().enumerate() {
    ui.label(RichText::new(format!("{}  {}",i+1,incident.kind)).strong());
    ui.horizontal(|ui|{
     ui.weak("Braucht");
     for (service,name) in SERVICES {
      if incident.needs&service==0{continue;}
      let there=incident.missing&service==0;
      ui.label(RichText::new(name).color(if there{GREEN}else{RED})).on_hover_text(if there{"Ist am Einsatzort."}else{"Fehlt noch am Einsatzort."});
     }
    });
    ui.add(egui::ProgressBar::new(incident.progress).desired_width(240.0).show_percentage());
    ui.horizontal(|ui|{
     if self.skin.push(ui,"Zeigen").clicked(){actions.push(Action::ShowIncident(i));}
     let alarm=self.skin.plate(ui,|ui|ui.add_enabled(view.selected.is_some(),egui::Button::new("Alarmieren")))
      .on_hover_text(format!("Taste {}",i+1)).on_disabled_hover_text("Erst ein eigenes Fahrzeug auswählen.");
     if alarm.clicked(){actions.push(Action::Alarm(i));}
    });
    ui.separator();
   }
   if view.objectives.is_empty(){ui.label(format!("Abgeschlossen: {}",view.finished));}
   if let Some(funds)=view.funds.filter(|funds|funds.trades()){ui.label(format!("Punkte: {}",funds.points));}
  }));
 }
 /// The supervisor while he speaks, below the map, as the frame of his window is open to the right. Gives how high it is.
 fn supervisor(&mut self,ctx:&egui::Context,view:&View,scale:f32,top:f32)->f32{
  let Some((film,_))=view.speaker.filter(|speaker|self.closed!=Some(speaker.0)) else{return 0.0};
  let Some(size)=self.skin.extent(ctx,"supervisor") else{return 0.0};
  let corner=ctx.screen_rect().right_top()+vec2(-size.x*scale,top);
  let show=|path:&str|if path=="supervisor"{Show::hidden(true)}else{Show{tip:(path=="btnOpenClose").then(||"Schließen".into()),..Show::default()}};
  let clicks=self.skin.draw(ctx,"supervisor","",corner,size,scale,&show,|ui,window|{
   if let Some(field)=window.place("supervisor") {
    let field=Rect::from_min_size(corner+field.min.to_vec2()*scale,field.size()*scale);
    ui.painter().image(film,field,Rect::from_min_max(egui::Pos2::ZERO,pos2(1.0,1.0)),Color32::WHITE);
   }
  });
  if !clicks.is_empty(){self.closed=Some(film);}
  size.y*scale
 }
 /// The player's vehicles, below the map and the supervisor.
 fn service(&mut self,ctx:&egui::Context,view:&View,scale:f32,[below,spoken]:[f32;2],actions:&mut Vec<Action>){
  if view.selected.is_none(){self.shown=None;}
  if !view.units.iter().any(|unit|unit.own){return;}
  let top=below+spoken;
  let room=ctx.screen_rect().height()-top-BAR.y*scale-100.0*scale;
  // Mods with a high window for the supervisor leave no place below it.
  if spoken>0.0&&room<60.0{return;}
  let shown=&mut self.shown;
  self.skin.window(ctx,"Im Dienst",(Align2::RIGHT_TOP,vec2(0.0,top)),(chart::WINDOW.x-48.0)*scale,scale,|ui|egui::ScrollArea::vertical().max_height(room.max(60.0)).min_scrolled_height(room.max(60.0)).show(ui,|ui|for (i,unit) in view.units.iter().enumerate().filter(|(_,unit)|unit.own) {
   let (colour,meaning)=status_look(unit.status);
   ui.horizontal(|ui|{
    ui.label(RichText::new(format!(" {} ",unit.status)).strong().color(Color32::WHITE).background_color(colour)).on_hover_text(meaning);
    let row=ui.selectable_label(view.selected==Some(i),unit.name);
    if row.clicked(){actions.push(Action::Select(i));*shown=Some(i);}
    // One that was selected on the map may be far down the list.
    else if view.selected==Some(i)&&*shown!=Some(i){row.scroll_to_me(Some(egui::Align::Center));*shown=Some(i);}
   });
  }));
 }
 /// The bar with the services, the groups, the speed, the counts and the commands.
 fn bar(&mut self,ctx:&egui::Context,view:&View,scale:f32,actions:&mut Vec<Action>){
  // More commands than buttons come page by page, with the last button for the next one.
  let shown=if view.commands.len()>SLOTS{SLOTS-1}else{SLOTS};
  if self.page*shown>=view.commands.len(){self.page=0;}
  let first=self.page*shown;
  let show=|path:&str|{
   let name=path.rsplit('/').next().unwrap_or(path);
   let number=|kind:&str|name.strip_prefix(kind).and_then(|n|n.parse::<usize>().ok());
   if let Some(slot)=number("button") {
    if slot==shown{return Show{text:Some("Mehr".into()),tip:Some("Weitere Befehle".into()),..Show::default()};}
    let Some((command,direct))=view.commands.get(first+slot) else{return Show::hidden(true)};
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
    "timeofday"=>Show::text(format!("{:02}:{:02}",view.hour as u64/3600%24,view.hour as u64/60%60)),
    "survivors"=>Show::text(view.victims.to_string()),
    "countdown"=>match view.countdown {
     Some((left,colour))=>Show{text:Some(format!("{}:{:02}",left as u64/60,left as u64%60)),tint:Some(colour.map_or(Color32::WHITE,|[r,g,b]|egui::Rgba::from_rgb(r,g,b).into())),..Show::default()},
     None=>Show::hidden(true),
    },
    "bmpCountdownBG"=>Show::hidden(view.countdown.is_some()),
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
   else if let Some(fleet)=FLEETS.iter().find(|fleet|fleet.1==name) {
    self.calling=!self.calling||self.fleet!=fleet.0;
    (self.fleet,self.first,self.search)=(fleet.0.into(),0,String::new());
    self.staffed=None;
    self.aims=false;
   }else{match name{"btnGroup"=>self.gathers=!self.gathers,"btnOpen"|"btnClose"=>self.folded[0]=!self.folded[0],_=>{}}}
  }
 }
 /// The window about what is selected: how it is, who sits in it and who lies in it.
 fn selection(&mut self,ctx:&egui::Context,view:&View,scale:f32,actions:&mut Vec<Action>){
  if view.shut("infobar"){return;}
  let unit=view.selected.and_then(|i|Some((i,view.units.get(i)?)));
  let Some(name)=unit.map(|(_,unit)|unit.name).or(view.person.map(|person|person.0)) else{return};
  let riders=|path:&str|{
   let (list,seat)=path.split_once("/seat").or_else(||path.split_once("/"))?;
   let list=match list{"passengers"=>&view.chosen.as_ref()?.riders,"transports"=>&view.chosen.as_ref()?.patients,_=>return None};
   list.get(seat.trim_end_matches("state").parse::<usize>().ok()?)
  };
  let health=|life:f32|Color32::from_rgb((255.0*(2.0-2.0*life).clamp(0.0,1.0)) as u8,(255.0*(2.0*life).clamp(0.0,1.0)) as u8,0);
  let show=|path:&str|match path {
   "btnClose"=>Show::hidden(self.folded[1]),"btnOpen"=>Show::hidden(!self.folded[1]),
   "selection"|"passengers"|"transports"|"bg"=>Show::default(),
   "selection/selected"=>match view.chosen.as_ref().and_then(|chosen|self.skin.face(ctx,&chosen.prototype,"big","")){Some(face)=>Show{pictures:[Some(face),None,None],..Show::default()},None=>Show::hidden(true)},
   "selection/selstate"=>Show{hidden:unit.is_none()&&!view.person.is_some_and(|person|person.1),tint:view.chosen.as_ref().map(|chosen|health(chosen.life)),..Show::default()},
   "infotext"=>Show::text(unit.map_or(name.to_string(),|(_,unit)|format!("{name}, Status {}",unit.status))),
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
  let mut manual=false;
  let clicks=self.skin.draw(ctx,"infobar","dlg",corner,vec2(INFO,BAR.y),scale,&show,|ui,window|{
   let place=|path:&str|window.place(path).map(|place|Rect::from_min_size(corner+place.min.to_vec2()*scale,place.size()*scale));
   if let Some(field)=place("selection/selected") {
    let hint=if unit.is_some(){"Ein Klick zeigt das Fahrzeug, die Leertaste auch."}else{"Rechtsklick auf die Karte schickt die Person dorthin, Rechtsklick auf ein Fahrzeug lässt sie einsteigen."};
    if ui.interact(field,ui.id().with("face"),egui::Sense::click()).on_hover_text(hint).clicked(){buttons.extend(unit.map(|(i,_)|Action::ShowUnit(i)));}
   }
   if let Some(line)=place("infotext") {
    let mut ui=ui.child_ui(line.translate(vec2(0.0,-3.0*scale)),egui::Layout::right_to_left(egui::Align::Center),None);
    ui.style_mut().text_styles.insert(egui::TextStyle::Button,egui::FontId::proportional(10.0*scale));
    (ui.spacing_mut().button_padding,ui.spacing_mut().interact_size.y)=(vec2(4.0,0.0)*scale,14.0*scale);
    if self.manual.knows(name)&&ui.button("?").on_hover_text("Im Handbuch nachlesen").clicked(){manual=true;}
    if let Some((i,_))=unit{if ui.button("Zur Wache").on_hover_text("Taste H").clicked(){buttons.push(Action::Home(i));}}
   }
  });
  actions.append(&mut buttons);
  if manual{self.manual.show(name);}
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
  let rows:Vec<usize>=(0..view.catalog.len()).filter(|&i|fits(&view.catalog[i])).collect();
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
     Show{on:self.staffed.as_ref().is_some_and(|staffed|staffed.0==i),tip:Some(tip),glows:view.blinks(&format!("unit:{}",unit.name)),pictures,..Show::default()}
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
    return Show{pictures:self.skin.button(ctx,&unit.choices[c].1,"icon"),text:None,tip:Some(format!("{}\nEin Klick lässt den Platz frei.",unit.choices[c].0)),..Show::default()};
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
    "btnInfo"=>Show::hidden(!self.manual.knows(&unit.name)),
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
  for Click{path,..} in clicks {
   let name=path.rsplit('/').next().unwrap_or(&path);
   let number=|kind:&str|name.strip_prefix(kind).and_then(|n|n.parse::<usize>().ok());
   if let Some(&c)=number("bntActCrewp").and_then(|seat|riders.get(seat)){counts[c]=counts[c].saturating_sub(1);}
   else if let Some(count)=number("bntPotCrewp").and_then(|c|counts.get_mut(c)){*count+=1;}
   else{match name {
    "btnCancel"=>open=false,
    "btnInfo"=>self.manual.show(&unit.name),
    "btnFreeplayBuy"=>actions.push(Action::Buy(i)),
    "btnFreeplaySell"=>actions.push(Action::Sell(i)),
    "btnCountUp"=>self.many+=1,
    "btnCountDown"=>self.many-=1,
    "btnOk"=>actions.extend((0..self.many).map(|_|Action::Spawn(i,crew(unit,&counts),None))),
    "btnTargetOk"=>self.aims=!self.aims,
    _=>{},
   }}
  }
  if !open{self.aims=false;}
  self.staffed=open.then_some((i,counts));
 }
}

#[cfg(test)]
mod tests {
 use super::*;
 #[test] fn the_windows_report_what_was_clicked_nothing_otherwise(){
  let incidents=[Incident{kind:"Verkehrsunfall",progress:0.4,needs:6,missing:4,..Default::default()}];
  let catalog=[UnitSpec{name:"LF".into(),label:"Löschfahrzeug".into(),crew:vec!["fire.e4p".into()],choices:vec![("Feuerwehrmann".into(),"fire.e4p".into(),25),("Taucher".into(),"diver.e4p".into(),250)],places:[2,0],group:"Fire Department".into(),prototype:"mod:Prototypes/Vehicles/Fire/lf.e4p".into(),..UnitSpec::default()}];
  let outcome=Outcome{won:false,reason:"Zu viele Opfer!".into(),score:None};
  let view=View{joined:false,next:false,open:None,paused:false,fresh:false,saved:&[],settings:Settings{size:1.0,..Settings::default()},briefing:None,chart:None,bars:0.0,incidents:&incidents,finished:2,units:vec![UnitRow{name:"lf",status:3,own:true}],selected:Some(0),catalog:&catalog,funds:None,person:None,commands:&[("Rescue".into(),true)],faces:Vec::new(),desk:None,armed:None,objectives:vec![("Alle Brände löschen!",false)],countdown:Some((75.0,Some([1.0,0.0,0.0]))),tally:Some(("Not in car",3)),outcome:Some(&outcome),awards:&[],cinema:None,speaker:None,messages:vec!["Status 3"],
   chosen:Some(Chosen{prototype:"mod:lf.e4p".into(),life:1.0,riders:vec![Rider{id:7,name:"Feuerwehrmann".into(),prototype:"fire.e4p".into(),life:1.0}],patients:Vec::new()}),hour:43200.0,victims:1,speed:Some(1),groups:[false;6]};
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
  let mut view=View{joined:false,next:false,open:None,paused:false,fresh:false,saved:&[],settings:Settings{size:1.0,..Settings::default()},briefing:None,chart:None,bars:0.0,incidents:&[],finished:0,units:Vec::new(),selected:None,
   catalog:&[],funds:None,person:None,commands:&[],faces:Vec::new(),desk:None,armed:None,objectives:Vec::new(),countdown:None,tally:None,outcome:None,awards:&[],cinema:None,speaker:None,messages:Vec::new(),
   chosen:None,hour:43200.0,victims:0,speed:None,groups:[false;6]};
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
