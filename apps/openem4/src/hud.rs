//! The windows drawn over the map: open incidents, the player's vehicles and the list to call new ones from.
use std::path::PathBuf;
use egui::{Align2,Color32,RichText};
use crate::{assets::UnitSpec,chart::{Chart,Look,Marks},funds::Funds,game::{Incident,SERVICES},manual::Manual,menu::{self,choose,Kept},scripts::{Desk,Outcome},settings::Settings};

/// A vehicle of the world; `own` if it is one the player commands, the others are not listed.
pub struct UnitRow<'a> {pub name:&'a str,pub status:u8,pub own:bool}
/// Rows of vehicles shown at once; a mod's fleet is longer than the screen.
const FLEET_HEIGHT:f32=420.0;
/// The folders the units of the game are filed under, with what the player reads for them. Missions ask about the first two.
const FLEETS:[(&str,&str);4]=[("Fire Department","Feuerwehr"),("Ambulance","Rettungsdienst"),("Police","Polizei"),("TEC","THW")];

/// What the windows show in one frame.
pub struct View<'a> {
 pub incidents:&'a [Incident],pub finished:u32,pub units:Vec<UnitRow<'a>>,pub selected:Option<usize>,
 /// The vehicles that can be called.
 pub catalog:&'a [UnitSpec],
 /// The money and the points, and which of these vehicles are there, where they count.
 pub funds:Option<&'a Funds>,
 /// Why the last call for a vehicle failed.
 pub problem:Option<&'a str>,
 /// The name of what is selected in place of a vehicle, and whether it is a person: scripts also
 /// select things the world does not show, such as a dispatch desk.
 pub person:Option<(&'a str,bool)>,
 /// The commands scripts offer the selected vehicle or person, each with whether a click runs it at once.
 pub commands:&'a [(String,bool)],
 /// What the player reads of these commands, and their pictures where they have one.
 pub faces:Vec<(&'a str,Option<egui::TextureId>)>,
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
/// Draws the player's eye to a place on the screen.
fn glow(painter:&egui::Painter,on:bool,place:egui::Rect){
 if !on{return;}
 let beat=(painter.ctx().input(|input|input.time)*6.0).sin()*0.5+0.5;
 painter.rect_stroke(place.expand(2.0),4.0,egui::Stroke::new(3.0f32,Color32::from_rgba_unmultiplied(255,215,60,(80.0+175.0*beat) as u8)));
}

/// What the player asked for; the numbers index the lists of the `View`.
pub enum Action {Skip,Pause,Menu,Host,Save(String),Load(PathBuf),Set(Settings),Select(usize),ShowUnit(usize),Home(usize),ShowIncident(usize),Look(Look),Alarm(usize),Command(usize),
 /// A vehicle of the catalog, with the prototypes of its crew and the place on the map it is to drive to.
 Spawn(usize,Vec<String>,Option<[f32;2]>),Buy(usize),Sell(usize),
 /// The answer to the question of the mission.
 Answer(bool)}

/// The button that takes up a saved game, with a list where there are several.
fn load(ui:&mut egui::Ui,saved:&[Kept],actions:&mut Vec<Action>){
 match saved {
  []=>{},
  [one]=>if ui.button("Spielstand laden").on_hover_text("F9").clicked(){actions.push(Action::Load(one.file.clone()));},
  _=>{ui.menu_button("Spielstand laden",|ui|if let Some(file)=choose(ui,saved){actions.push(Action::Load(file));}).response.on_hover_text("F9 lädt den letzten");},
 }
}
/// `shown` is the selected vehicle the list has already brought into view, `staffed` the one of the catalog whose crew
/// the player puts together, with how many he wants of each he can choose, `fleet` the folder whose units are listed or
/// nothing for all of them. While he `aims`, that vehicle comes with a right click on the place it is to go to.
pub struct Hud {calling:bool,search:String,shown:Option<usize>,staffed:Option<(usize,Vec<usize>)>,fleet:String,aims:bool,tasks:bool,marks:Marks,
 /// What the next saved game is to be called.
 title:String,
 pub manual:Manual}
impl Hud {
 /// `calling` opens the list to call vehicles from, for a start with nothing in service.
 pub fn new(calling:bool)->Self{Hud{calling,search:String::new(),shown:None,staffed:None,fleet:String::new(),aims:false,tasks:false,marks:Marks::default(),title:String::new(),manual:Manual::default()}}
 /// Closes the list of vehicles, as missions ask for. A vehicle that waits for its place on the map goes on waiting.
 pub fn close(&mut self){
  self.calling=false;self.fleet.clear();
  if !self.aims{self.staffed=None;}
 }
 /// Tells the mission which windows are open and what is chosen in them.
 pub fn report(&self,desk:&mut Desk,catalog:&[UnitSpec]){
  let staffed=self.staffed.as_ref().filter(|_|self.calling);
  (desk.tasks,desk.aims,desk.fleet)=(self.tasks,self.aims,FLEETS[..2].iter().position(|fleet|self.calling&&fleet.0==self.fleet));
  desk.chosen=staffed.and_then(|(i,_)|catalog.get(*i)).map_or(String::new(),|unit|unit.name.clone());
  desk.riders=staffed.map_or(0,|(_,counts)|counts.iter().sum());
 }
 /// The vehicle that waits for its place on the map, with its crew.
 pub fn aimed(&self,catalog:&[UnitSpec])->Option<(usize,Vec<String>)>{
  let (i,counts)=self.staffed.as_ref().filter(|_|self.aims)?;
  Some((*i,crew(catalog.get(*i)?,counts)))
 }
 pub fn sent(&mut self){self.aims=false;}
 /// Lets the player put together who comes with a vehicle.
 fn staff(&mut self,ui:&mut egui::Ui,view:&View,actions:&mut Vec<Action>){
  let Some((i,counts))=&mut self.staffed else{return};
  let Some(unit)=view.catalog.get(*i) else{return};
  let seats=unit.places[0] as usize;
  ui.separator();
  ui.label(RichText::new(format!("Besatzung: {}",unit.label)).strong());
  for (c,(name,..)) in unit.choices.iter().enumerate() {
   let taken:usize=counts.iter().sum();
   ui.horizontal(|ui|{
    if ui.add_enabled(counts[c]>0,egui::Button::new("-").min_size(egui::vec2(24.0,0.0))).on_hover_text(format!("{name} weglassen")).clicked(){counts[c]-=1;}
    ui.label(RichText::new(counts[c].to_string()).monospace());
    let more=ui.add_enabled(taken<seats,egui::Button::new("+").min_size(egui::vec2(24.0,0.0))).on_hover_text(format!("{name} mitnehmen")).on_disabled_hover_text("Alle Plätze sind besetzt.");
    glow(ui.painter(),c==0&&view.blinks("crew"),more.rect);
    if more.clicked(){counts[c]+=1;}
    ui.label(name);
    self.manual.button(ui,name);
   });
  }
  ui.horizontal(|ui|{
   let ready=view.funds.is_none_or(|funds|funds.offer(unit).ready>0);
   let send=ui.add_enabled(ready,egui::Button::new("Rufen"));
   glow(ui.painter(),view.blinks("send"),send.rect);
   if send.clicked(){actions.push(Action::Spawn(*i,crew(unit,counts),None));}
   let aim=ui.add_enabled(ready,egui::Button::new("Gezielt rufen").selected(self.aims)).on_hover_text("Danach mit Rechtsklick auf der Karte zeigen, wohin es fahren soll.");
   glow(ui.painter(),view.blinks("aim"),aim.rect);
   if aim.clicked(){self.aims=!self.aims;}
   ui.label(format!("{} von {seats} Plätzen besetzt",counts.iter().sum::<usize>()));
   if view.funds.is_some() {
    ui.label(format!("{} Credits",unit.price+unit.choices.iter().zip(counts.iter()).map(|(choice,&count)|choice.2*count as i64).sum::<i64>()));
   }
  });
 }
}

/// The prototypes of so many of each a unit can take along.
fn crew(unit:&UnitSpec,counts:&[usize])->Vec<String>{
 unit.choices.iter().zip(counts).flat_map(|((_,prototype,_),&count)|std::iter::repeat(prototype.clone()).take(count)).collect()
}
/// The files of command pictures are 64 pixels square and hold the picture in their top left corner, this wide and high.
const ICON:[f32;2]=[46.0,35.0];

/// The buttons for what scripts offer the selected vehicle or person.
fn commands(ui:&mut egui::Ui,view:&View,actions:&mut Vec<Action>){
 ui.horizontal_wrapped(|ui|for (c,(command,direct)) in view.commands.iter().enumerate() {
  let (title,picture)=view.faces.get(c).copied().unwrap_or((command,None));
  let button=match picture {
   Some(picture)=>egui::Button::image(egui::Image::new(egui::load::SizedTexture::new(picture,ICON)).uv(egui::Rect::from_min_max(egui::Pos2::ZERO,egui::pos2(ICON[0]/64.0,ICON[1]/64.0)))),
   None=>egui::Button::new(title).small(),
  };
  let hint=if *direct{"Läuft sofort."}else{"Danach mit Rechtsklick das Ziel auf der Karte wählen."};
  let button=ui.add(button.selected(view.armed==Some(command.as_str()))).on_hover_text(format!("{title}\n{hint}"));
  glow(ui.painter(),view.blinks(&format!("command:{command}"))||view.blinks(&format!("gear:{command}")),button.rect);
  if button.clicked(){actions.push(Action::Command(c));}
 });
}
/// The window of a game that waits, which also says what the mission is about.
fn pause(ctx:&egui::Context,view:&View,name:&mut String,actions:&mut Vec<Action>){
 let screen=ctx.screen_rect();
 ctx.layer_painter(egui::LayerId::background()).rect_filled(screen,0.0,Color32::from_black_alpha(140));
 let title=view.briefing.map(|(title,_)|title).filter(|title|!title.is_empty()).unwrap_or("Pause");
 egui::Window::new(title).id(egui::Id::new("pause")).anchor(Align2::CENTER_CENTER,[0.0,0.0]).resizable(false).collapsible(false).default_width(520.0).show(ctx,|ui|{
  if let Some((_,text))=view.briefing {
   egui::ScrollArea::vertical().max_height(screen.height()*0.6).show(ui,|ui|ui.label(RichText::new(text).strong()));
   ui.add_space(8.0);
  }
  ui.horizontal(|ui|{
   if ui.button(if view.fresh{"Einsatz beginnen"}else{"Weiterspielen"}).on_hover_text("Esc").clicked(){actions.push(Action::Pause);}
   if view.outcome.is_none()&&!view.joined {
    let field=ui.add(egui::TextEdit::singleline(name).hint_text("Name des Spielstands").char_limit(menu::NAME).desired_width(150.0)).on_hover_text("Ein Spielstand gleichen Namens wird ersetzt. Ohne Namen bleiben die letzten zehn.");
    let entered=field.lost_focus()&&ui.input(|input|input.key_pressed(egui::Key::Enter));
    if ui.button("Speichern").on_hover_text("F5 speichert ohne Namen").clicked()||entered{actions.push(Action::Save(std::mem::take(name)));}
   }
   if !view.joined{load(ui,view.saved,actions);}
   if ui.button("Zum Hauptmenü").clicked(){actions.push(Action::Menu);}
  });
  ui.separator();
  match &view.open {
   _ if view.joined=>{ui.weak("Das Spiel läuft beim Gastgeber weiter. Speichern kann nur er.");},
   Some((addresses,port,guests))=>{
    let with=if guests.is_empty(){"Noch spielt niemand mit.".to_string()}else{format!("Es spielen mit: {}.",guests.join(", "))};
    let own=if addresses.is_empty(){"dieses Rechners".to_string()}else{addresses.iter().map(|address|format!("{address}:{port}")).collect::<Vec<_>>().join(" oder ")};
    ui.label(format!("Mitspieler treten im Hauptmenü mit der Adresse {own} bei. {with}"));
   },
   None=>if ui.button("Für Mitspieler öffnen").on_hover_text("Jeder, der diesen Rechner im Netz erreicht, kann dann beitreten und Befehle geben.").clicked(){actions.push(Action::Host);},
  }
  ui.separator();
  let mut settings=view.settings;
  if settings.show(ui){actions.push(Action::Set(settings));}
 });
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
  if let Some((picture,shape))=view.cinema{return if cinema(ctx,picture,shape){vec![Action::Skip]}else{Vec::new()};}
  // A scene has the picture to itself, but for what is said in it.
  let mut actions=if view.outcome.is_some()||view.bars<=0.0&&!view.shut("windows"){self.windows(ctx,view)}else{
   let screen=ctx.screen_rect();
   let (black,high)=(ctx.layer_painter(egui::LayerId::background()),screen.height()/2.0*view.bars);
   for bar in [screen.with_max_y(screen.top()+high),screen.with_min_y(screen.bottom()-high)]{black.rect_filled(bar,0.0,Color32::BLACK);}
   Vec::new()
  };
  if !view.messages.is_empty()||view.speaker.is_some() {
   // Not interactable, so a click on the map behind it still reaches the map.
   egui::Area::new(egui::Id::new("messages")).anchor(Align2::CENTER_BOTTOM,[0.0,-16.0]).interactable(false).show(ctx,|ui|{
    egui::Frame::popup(ui.style()).show(ui,|ui|ui.horizontal(|ui|{
     if let Some((picture,shape))=view.speaker{ui.image((picture,egui::vec2(SPEAKER*shape,SPEAKER)));}
     ui.vertical(|ui|for message in &view.messages {
      let text=egui::RichText::new(*message).strong();
      // The comments of the missions are whole sentences.
      if message.chars().count()>100{ui.set_min_width(680.0);ui.add(egui::Label::new(text).wrap());}else{ui.add(egui::Label::new(text).extend());}
     });
    }));
   });
  }
  if let Some(question)=view.desk.and_then(|desk|desk.notice.as_deref()) {
   egui::Window::new("Training").anchor(Align2::CENTER_CENTER,[0.0,0.0]).resizable(false).collapsible(false).show(ctx,|ui|{
    ui.label(RichText::new(question).strong());
    ui.add_space(8.0);
    ui.horizontal(|ui|for (text,yes) in [("Starten",true),("Überspringen",false)]{if ui.button(text).clicked(){actions.push(Action::Answer(yes));}});
   });
  }
  if view.paused{pause(ctx,view,&mut self.title,&mut actions);}
  actions
 }
 fn windows(&mut self,ctx:&egui::Context,view:&View)->Vec<Action>{
  let mut actions=Vec::new();
  // A mission that explains the windows lets the player open this one, so there it begins closed.
  let tasks=egui::Window::new("Einsätze").id(egui::Id::new(("tasks",view.teaches()))).default_open(!view.teaches()).anchor(Align2::LEFT_TOP,[12.0,12.0]).resizable(false).default_width(260.0).show(ctx,|ui|{
   if let Some(Outcome{won,reason,score})=view.outcome {
    let (text,colour)=if *won{("Mission erfüllt",Color32::from_rgb(110,200,120))}else{("Mission gescheitert",Color32::from_rgb(235,120,100))};
    ui.label(RichText::new(text).heading().color(colour));
    if !reason.is_empty(){ui.label(reason);}
    if let Some(score)=score {
     let rate=|ui:&mut egui::Ui,name:&str,reached:f64|{ui.label(name);ui.add(egui::ProgressBar::new(reached as f32).desired_width(240.0).show_percentage());};
     rate(ui,&format!("Benötigte Zeit: {}:{:02}",score.seconds as u64/60,score.seconds as u64%60),score.time);
     rate(ui,&format!("Benötigtes Budget: {} Credits",score.spent),score.budget);
     rate(ui,"Verhinderte Personenschäden",score.persons);
     rate(ui,"Verhinderte Sachschäden",score.things);
     ui.label(RichText::new(format!("Gesamteffizienz: {} %",score.percent())).strong());
    }
    for award in view.awards{ui.label(RichText::new(award).strong().color(Color32::from_rgb(235,200,90)));}
    if !won{load(ui,view.saved,&mut actions);}
    if ui.button("Zum Hauptmenü").clicked(){actions.push(Action::Menu);}
    ui.separator();
   }
   if let Some((left,colour))=view.countdown {
    let text=RichText::new(format!("Noch {}:{:02}",left as u64/60,left as u64%60)).strong();
    ui.label(match colour{Some([r,g,b])=>text.color(egui::Rgba::from_rgb(r,g,b)),None=>text});
   }
   if let Some((name,count))=view.tally{ui.label(format!("{}: {count}",if name.eq_ignore_ascii_case("Not in car"){"Verletzte außerhalb der Fahrzeuge"}else{name}));}
   for (text,done) in &view.objectives {
    let (mark,colour)=if *done{("☑",Color32::from_rgb(110,200,120))}else{("☐",ui.visuals().strong_text_color())};
    ui.label(RichText::new(format!("{mark} {text}")).color(colour));
   }
   if view.incidents.is_empty()&&view.objectives.is_empty(){ui.label("Kein Einsatz offen.");}
   for (i,incident) in view.incidents.iter().enumerate() {
    ui.label(RichText::new(format!("{}  {}",i+1,incident.kind)).strong());
    ui.horizontal(|ui|{
     ui.weak("Braucht");
     for (service,name) in SERVICES {
      if incident.needs&service==0{continue;}
      let there=incident.missing&service==0;
      ui.label(RichText::new(name).color(if there{Color32::from_rgb(110,200,120)}else{Color32::from_rgb(235,120,100)}))
       .on_hover_text(if there{"Ist am Einsatzort."}else{"Fehlt noch am Einsatzort."});
     }
    });
    ui.add(egui::ProgressBar::new(incident.progress).desired_width(240.0).show_percentage());
    ui.horizontal(|ui|{
     if ui.button("Zeigen").clicked(){actions.push(Action::ShowIncident(i));}
     let alarm=ui.add_enabled(view.selected.is_some(),egui::Button::new("Alarmieren"))
      .on_hover_text(format!("Taste {}",i+1)).on_disabled_hover_text("Erst ein eigenes Fahrzeug auswählen.");
     if alarm.clicked(){actions.push(Action::Alarm(i));}
    });
    ui.separator();
   }
   if view.objectives.is_empty(){ui.label(format!("Abgeschlossen: {}",view.finished));}
   if let Some(funds)=view.funds.filter(|funds|funds.trades()){ui.label(format!("Punkte: {}",funds.points));}
   if ui.small_button("Pause").on_hover_text("Esc").clicked(){actions.push(Action::Pause);}
  });
  self.tasks=tasks.as_ref().is_some_and(|window|window.inner.is_some());
  if let Some(window)=tasks{glow(&ctx.layer_painter(window.response.layer_id),view.blinks("tasks"),egui::Rect::from_min_size(window.response.rect.min,egui::vec2(30.0,30.0)));}
  egui::Window::new("Fahrzeuge").anchor(Align2::RIGHT_TOP,[-12.0,12.0]).resizable(false).default_width(260.0).show(ctx,|ui|{
   if let Some(funds)=view.funds{ui.label(RichText::new(format!("Budget: {} Credits",funds.budget)).strong());}
   let call=ui.button("Fahrzeug rufen");
   glow(ui.painter(),!self.calling&&(view.blinks("list:0")||view.blinks("list:1")),call.rect);
   if call.clicked(){self.calling=!self.calling;}
   if let Some(problem)=view.problem{ui.colored_label(Color32::from_rgb(235,120,100),problem);}
   if !view.units.iter().any(|unit|unit.own){ui.label("Noch kein Fahrzeug im Dienst.");}
   if view.selected.is_none(){self.shown=None;}
   egui::ScrollArea::vertical().max_height(FLEET_HEIGHT).show(ui,|ui|for (i,unit) in view.units.iter().enumerate().filter(|(_,unit)|unit.own) {
    let (colour,meaning)=status_look(unit.status);
    ui.horizontal(|ui|{
     ui.label(RichText::new(format!(" {} ",unit.status)).strong().color(Color32::WHITE).background_color(colour)).on_hover_text(meaning);
     let row=ui.selectable_label(view.selected==Some(i),unit.name);
     if row.clicked(){actions.push(Action::Select(i));self.shown=Some(i);}
     // One that was selected on the map may be far down the list.
     else if view.selected==Some(i)&&self.shown!=Some(i){row.scroll_to_me(Some(egui::Align::Center));self.shown=Some(i);}
    });
    if view.selected==Some(i) {
     ui.horizontal(|ui|{
      ui.label(meaning);
      if ui.small_button("Zeigen").on_hover_text("Leertaste").clicked(){actions.push(Action::ShowUnit(i));}
      if ui.small_button("Zur Wache").on_hover_text("Taste H").clicked(){actions.push(Action::Home(i));}
      self.manual.button(ui,unit.name);
     });
     commands(ui,view,&mut actions);
    }
   });
   if let Some((name,walks))=view.person {
    ui.separator();
    let label=ui.horizontal(|ui|{
     let label=ui.label(RichText::new(if walks{format!("Person {name}")}else{name.to_string()}).strong());
     self.manual.button(ui,name);
     label
    }).inner;
    if walks{label.on_hover_text("Rechtsklick auf die Karte schickt sie dorthin, Rechtsklick auf ein Fahrzeug lässt sie einsteigen.");}
    commands(ui,view,&mut actions);
   }
  });
  if let Some((chart,signs,look))=view.chart {
   egui::Window::new("Übersichtskarte").anchor(Align2::LEFT_BOTTOM,[12.0,-12.0]).resizable(false).show(ctx,|ui|{
    if let Some(look)=self.marks.draw(ui,chart,signs,view.incidents.iter().map(|incident|[incident.at[0],incident.at[1]]),look){actions.push(Action::Look(look));}
   });
  }
  let mut open=self.calling;
  egui::Window::new("Fahrzeug rufen").open(&mut open).default_width(if view.funds.is_some(){560.0}else{340.0}).default_pos([300.0,60.0]).show(ctx,|ui|{
   ui.label("Das Fahrzeug erscheint in der Bildmitte, dort ist dann seine Wache.");
   ui.horizontal(|ui|{
    if !view.teaches()&&ui.selectable_label(self.fleet.is_empty(),"Alle").clicked(){self.fleet.clear();}
    for (i,(folder,name)) in FLEETS.into_iter().enumerate() {
     if !view.catalog.iter().any(|unit|unit.group==folder){continue;}
     let list=format!("list:{i}");
     let tab=ui.add_enabled(!view.shut(&list),egui::SelectableLabel::new(self.fleet==folder,name));
     glow(ui.painter(),view.blinks(&list),tab.rect);
     if tab.clicked(){self.fleet=folder.into();}
    }
   });
   ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("Suchen").desired_width(f32::INFINITY));
   let wanted=self.search.to_lowercase();
   let rows:Vec<usize>=(0..view.catalog.len())
    .filter(|&i|if self.fleet.is_empty(){!view.teaches()}else{view.catalog[i].group==self.fleet})
    .filter(|&i|view.catalog[i].name.to_lowercase().contains(&wanted)||view.catalog[i].label.to_lowercase().contains(&wanted)||view.catalog[i].group.to_lowercase().contains(&wanted)).collect();
   let height=ui.text_style_height(&egui::TextStyle::Button)+6.0;
   egui::ScrollArea::vertical().max_height(360.0).auto_shrink([false,true]).show_rows(ui,height,rows.len(),|ui,range|{
    for &i in &rows[range] {
     ui.horizontal(|ui|{
      let unit=&view.catalog[i];
      let offer=view.funds.map(|funds|(funds.offer(unit),funds.budget));
      let call=ui.add_enabled(offer.is_none_or(|(offer,budget)|offer.ready>0&&offer.sending<=budget),egui::Button::new(&unit.label));
      glow(ui.painter(),view.blinks(&format!("unit:{}",unit.name)),call.rect);
      let call=call.on_hover_text(&unit.group).clicked();
      if call&&!view.teaches(){actions.push(Action::Spawn(i,unit.crew.clone(),None));}
      if ui.small_button("Auswählen").on_hover_text("Bestimmen, wer mitfährt und wohin es fährt.").clicked()||call&&view.teaches() {
       // Who learns to fill the seats finds one of each kind on board.
       let most=if view.teaches(){1}else{usize::MAX};
       (self.staffed,self.aims)=(Some((i,unit.choices.iter().map(|(_,prototype,_)|unit.crew.iter().filter(|rider|*rider==prototype).count().min(most)).collect())),false);
      }
      self.manual.button(ui,&unit.name);
      if let Some((offer,budget))=offer {
       ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{
        if !view.funds.is_some_and(Funds::trades){ui.weak(format!("{} Credits",offer.sending));return;}
        if ui.add_enabled(offer.ready>0,egui::Button::new("Verkaufen").small()).on_hover_text(format!("Bringt {} Credits.",offer.value)).clicked(){actions.push(Action::Sell(i));}
        if ui.add_enabled(offer.price<=budget,egui::Button::new("Kaufen").small()).on_hover_text(format!("Kostet {} Credits.",offer.price)).on_disabled_hover_text(format!("Kostet {} Credits, das Budget reicht nicht.",offer.price)).clicked(){actions.push(Action::Buy(i));}
        ui.weak(format!("{} bereit, {} Credits",offer.ready,offer.sending));
       });
      }
     });
    }
   });
   self.staff(ui,view,&mut actions);
  });
  // Who closes the list himself does not want the vehicle that waits for its place either.
  if self.calling&&!open{self.aims=false;}
  self.calling=open;
  self.manual.draw(ctx);
  actions
 }
}

#[cfg(test)]
mod tests {
 use super::*;
 #[test] fn the_windows_report_what_was_clicked_nothing_otherwise(){
  let incidents=[Incident{kind:"Verkehrsunfall",progress:0.4,needs:6,missing:4,..Default::default()}];
  let catalog=[UnitSpec{name:"LF".into(),label:"Löschfahrzeug".into(),crew:vec!["fire.e4p".into()],choices:vec![("Feuerwehrmann".into(),"fire.e4p".into(),25),("Taucher".into(),"diver.e4p".into(),250)],places:[2,0],group:"Fire Department".into(),prototype:"mod:Prototypes/Vehicles/Fire/lf.e4p".into(),..UnitSpec::default()}];
  let outcome=Outcome{won:false,reason:"Zu viele Opfer!".into(),score:None};
  let view=View{joined:false,open:None,paused:false,fresh:false,saved:&[],settings:Settings::default(),briefing:None,chart:None,bars:0.0,incidents:&incidents,finished:2,units:vec![UnitRow{name:"lf",status:3,own:true}],selected:Some(0),catalog:&catalog,funds:None,problem:None,person:None,commands:&[],faces:Vec::new(),desk:None,armed:None,objectives:vec![("Alle Brände löschen!",false)],countdown:Some((75.0,Some([1.0,0.0,0.0]))),tally:Some(("Not in car",3)),outcome:Some(&outcome),awards:&[],cinema:None,speaker:None,messages:vec!["Status 3"]};
  let mut hud=Hud::new(true);
  let ctx=egui::Context::default();
  let mut frame=|events:Vec<egui::Event>|{
   let input=egui::RawInput{screen_rect:Some(egui::Rect::from_min_size(egui::Pos2::ZERO,egui::vec2(1600.0,900.0))),events,..Default::default()};
   let mut actions=Vec::new();
   let _=ctx.run(input,|ctx|actions=hud.draw(ctx,&view));
   actions
  };
  assert!(frame(Vec::new()).is_empty());
  // Somewhere below the title of the list is the button of its only vehicle.
  let button=|pos,pressed|egui::Event::PointerButton{pos,button:egui::PointerButton::Primary,pressed,modifiers:Default::default()};
  let mut spawned=false;
  for y in (100..400).step_by(6) {
   for x in (312..340).step_by(4) {
    let pos=egui::pos2(x as f32,y as f32);
    frame(vec![egui::Event::PointerMoved(pos)]);
    frame(vec![button(pos,true)]);
    spawned|=frame(vec![button(pos,false)]).iter().any(|action|matches!(action,Action::Spawn(0,crew,None) if *crew==["fire.e4p"]));
   }
  }
  assert!(spawned);
  // With a crew of his own the player gets just whom he chose, and no more than there are seats.
  let mut hud=Hud::new(true);
  hud.staffed=Some((0,vec![1,0]));
  let ctx=egui::Context::default();
  let mut crews=Vec::new();
  let mut frame=|events:Vec<egui::Event>|{
   let input=egui::RawInput{screen_rect:Some(egui::Rect::from_min_size(egui::Pos2::ZERO,egui::vec2(1600.0,900.0))),events,..Default::default()};
   let mut actions=Vec::new();
   let _=ctx.run(input,|ctx|actions=hud.draw(ctx,&view));
   actions
  };
  // Down the buttons that take somebody along, which end at the vehicle's own, then up from there to the one that calls it.
  let calls=(150..500).step_by(4).map(|y|egui::pos2(365.0,y as f32)).chain((150..500).rev().step_by(4).map(|y|egui::pos2(320.0,y as f32)));
  for pos in calls {
   frame(vec![egui::Event::PointerMoved(pos)]);
   for pressed in [true,false]{for action in frame(vec![button(pos,pressed)]){if let Action::Spawn(0,crew,_)=action{crews.push(crew);}}}
  }
  assert!(crews.iter().any(|crew|crew.len()==2)&&crews.iter().all(|crew|crew.len()<=2));
 }
}
