//! The windows drawn over the map: open incidents, the player's vehicles and the list to call new ones from.
use egui::{Align2,Color32,RichText};
use crate::{assets::UnitSpec,funds::Funds,game::{Incident,SERVICES},scripts::Outcome,settings::Settings};

/// A vehicle of the world; `own` if it is one the player commands, the others are not listed.
pub struct UnitRow<'a> {pub name:&'a str,pub status:u8,pub own:bool}
/// Rows of vehicles shown at once; a mod's fleet is longer than the screen.
const FLEET_HEIGHT:f32=420.0;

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
 /// The pictures of these commands, where they have one.
 pub pictures:Vec<Option<egui::TextureId>>,
 /// The command that waits for its target.
 pub armed:Option<&'a str>,
 /// What scripts tell the player, the newest last.
 pub messages:Vec<&'a str>,
 /// What the mission wants done, each with whether it is, the seconds left of its countdown, and how it ended.
 pub objectives:Vec<(&'a str,bool)>,
 pub countdown:Option<f64>,
 pub outcome:Option<&'a Outcome>,
 /// The awards the player got for this mission.
 pub awards:&'a [String],
 /// Whether the game waits, whether it has not begun yet, and title and text of the mission.
 pub paused:bool,
 pub fresh:bool,
 /// Whether there is a saved game of this map.
 pub saved:bool,
 pub settings:Settings,
 pub briefing:Option<(&'a str,&'a str)>,
 /// How much of its half of the picture each black bar of a scene covers.
 pub bars:f32,
}

/// What the player asked for; the numbers index the lists of the `View`.
pub enum Action {Pause,Menu,Save,Load,Set(Settings),Select(usize),ShowUnit(usize),Home(usize),ShowIncident(usize),Alarm(usize),Command(usize),
 /// A vehicle of the catalog, with the prototypes of its crew.
 Spawn(usize,Vec<String>),Buy(usize),Sell(usize)}

/// `shown` is the selected vehicle the list has already brought into view, `staffed` the one of the catalog whose crew
/// the player puts together, with how many he wants of each he can choose.
pub struct Hud {calling:bool,search:String,shown:Option<usize>,staffed:Option<(usize,Vec<usize>)>}
impl Hud {
 /// `calling` opens the list to call vehicles from, for a start with nothing in service.
 pub fn new(calling:bool)->Self{Hud{calling,search:String::new(),shown:None,staffed:None}}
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
    if ui.add_enabled(taken<seats,egui::Button::new("+").min_size(egui::vec2(24.0,0.0))).on_hover_text(format!("{name} mitnehmen")).on_disabled_hover_text("Alle Plätze sind besetzt.").clicked(){counts[c]+=1;}
    ui.label(name);
   });
  }
  ui.horizontal(|ui|{
   if ui.add_enabled(view.funds.is_none_or(|funds|funds.offer(unit).ready>0),egui::Button::new("Rufen")).clicked() {
    let crew=unit.choices.iter().zip(counts.iter()).flat_map(|((_,prototype,_),&count)|std::iter::repeat(prototype.clone()).take(count)).collect();
    actions.push(Action::Spawn(*i,crew));
   }
   ui.label(format!("{} von {seats} Plätzen besetzt",counts.iter().sum::<usize>()));
   if view.funds.is_some() {
    ui.label(format!("{} Credits",unit.price+unit.choices.iter().zip(counts.iter()).map(|(choice,&count)|choice.2*count as i64).sum::<i64>()));
   }
  });
 }
}

/// The files of command pictures are 64 pixels square and hold the picture in their top left corner, this wide and high.
const ICON:[f32;2]=[46.0,35.0];

/// The buttons for what scripts offer the selected vehicle or person.
fn commands(ui:&mut egui::Ui,view:&View,actions:&mut Vec<Action>){
 ui.horizontal_wrapped(|ui|for (c,(command,direct)) in view.commands.iter().enumerate() {
  let button=match view.pictures.get(c).copied().flatten() {
   Some(picture)=>egui::Button::image(egui::Image::new(egui::load::SizedTexture::new(picture,ICON)).uv(egui::Rect::from_min_max(egui::Pos2::ZERO,egui::pos2(ICON[0]/64.0,ICON[1]/64.0)))),
   None=>egui::Button::new(command).small(),
  };
  let hint=if *direct{"Läuft sofort."}else{"Danach mit Rechtsklick das Ziel auf der Karte wählen."};
  if ui.add(button.selected(view.armed==Some(command.as_str()))).on_hover_text(format!("{command}\n{hint}")).clicked(){actions.push(Action::Command(c));}
 });
}
/// The window of a game that waits, which also says what the mission is about.
fn pause(ctx:&egui::Context,view:&View,actions:&mut Vec<Action>){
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
   if view.outcome.is_none()&&ui.button("Speichern").on_hover_text("F5").clicked(){actions.push(Action::Save);}
   if view.saved&&ui.button("Spielstand laden").on_hover_text("F9").clicked(){actions.push(Action::Load);}
   if ui.button("Zum Hauptmenü").clicked(){actions.push(Action::Menu);}
  });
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

impl Hud {
 pub fn draw(&mut self,ctx:&egui::Context,view:&View)->Vec<Action>{
  // A scene has the picture to itself, but for what is said in it.
  let mut actions=if view.bars<=0.0||view.outcome.is_some(){self.windows(ctx,view)}else{
   let screen=ctx.screen_rect();
   let (black,high)=(ctx.layer_painter(egui::LayerId::background()),screen.height()/2.0*view.bars);
   for bar in [screen.with_max_y(screen.top()+high),screen.with_min_y(screen.bottom()-high)]{black.rect_filled(bar,0.0,Color32::BLACK);}
   Vec::new()
  };
  if !view.messages.is_empty() {
   // Not interactable, so a click on the map behind it still reaches the map.
   egui::Area::new(egui::Id::new("messages")).anchor(Align2::CENTER_BOTTOM,[0.0,-16.0]).interactable(false).show(ctx,|ui|{
    egui::Frame::popup(ui.style()).show(ui,|ui|for message in &view.messages {
     let text=egui::RichText::new(*message).strong();
     // The comments of the missions are whole sentences.
     if message.chars().count()>100{ui.set_min_width(680.0);ui.add(egui::Label::new(text).wrap());}else{ui.add(egui::Label::new(text).extend());}
    });
   });
  }
  if view.paused{pause(ctx,view,&mut actions);}
  actions
 }
 fn windows(&mut self,ctx:&egui::Context,view:&View)->Vec<Action>{
  let mut actions=Vec::new();
  egui::Window::new("Einsätze").anchor(Align2::LEFT_TOP,[12.0,12.0]).resizable(false).default_width(260.0).show(ctx,|ui|{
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
    if !won&&view.saved&&ui.button("Spielstand laden").on_hover_text("F9").clicked(){actions.push(Action::Load);}
    if ui.button("Zum Hauptmenü").clicked(){actions.push(Action::Menu);}
    ui.separator();
   }
   if let Some(left)=view.countdown{ui.label(RichText::new(format!("Noch {}:{:02}",left as u64/60,left as u64%60)).strong());}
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
  egui::Window::new("Fahrzeuge").anchor(Align2::RIGHT_TOP,[-12.0,12.0]).resizable(false).default_width(260.0).show(ctx,|ui|{
   if let Some(funds)=view.funds{ui.label(RichText::new(format!("Budget: {} Credits",funds.budget)).strong());}
   if ui.button("Fahrzeug rufen").clicked(){self.calling=!self.calling;}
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
     });
     commands(ui,view,&mut actions);
    }
   });
   if let Some((name,walks))=view.person {
    ui.separator();
    let label=ui.label(RichText::new(if walks{format!("Person {name}")}else{name.to_string()}).strong());
    if walks{label.on_hover_text("Rechtsklick auf die Karte schickt sie dorthin, Rechtsklick auf ein Fahrzeug lässt sie einsteigen.");}
    commands(ui,view,&mut actions);
   }
  });
  let mut open=self.calling;
  egui::Window::new("Fahrzeug rufen").open(&mut open).default_width(if view.funds.is_some(){560.0}else{340.0}).default_pos([300.0,60.0]).show(ctx,|ui|{
   ui.label("Das Fahrzeug erscheint in der Bildmitte, dort ist dann seine Wache.");
   ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("Suchen").desired_width(f32::INFINITY));
   let wanted=self.search.to_lowercase();
   let rows:Vec<usize>=(0..view.catalog.len())
    .filter(|&i|view.catalog[i].name.to_lowercase().contains(&wanted)||view.catalog[i].label.to_lowercase().contains(&wanted)||view.catalog[i].group.to_lowercase().contains(&wanted)).collect();
   let height=ui.text_style_height(&egui::TextStyle::Button)+6.0;
   egui::ScrollArea::vertical().max_height(360.0).auto_shrink([false,true]).show_rows(ui,height,rows.len(),|ui,range|{
    for &i in &rows[range] {
     ui.horizontal(|ui|{
      let unit=&view.catalog[i];
      let offer=view.funds.map(|funds|(funds.offer(unit),funds.budget));
      if ui.add_enabled(offer.is_none_or(|(offer,budget)|offer.ready>0&&offer.sending<=budget),egui::Button::new(&unit.label)).on_hover_text(&unit.group).clicked(){actions.push(Action::Spawn(i,unit.crew.clone()));}
      if unit.places[0]>0&&unit.choices.len()>1&&ui.small_button("Besatzung").on_hover_text("Selbst wählen, wer mitfährt.").clicked() {
       self.staffed=Some((i,unit.choices.iter().map(|(_,prototype,_)|unit.crew.iter().filter(|rider|*rider==prototype).count()).collect()));
      }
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
  self.calling=open;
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
  let view=View{paused:false,fresh:false,saved:false,settings:Settings::default(),briefing:None,bars:0.0,incidents:&incidents,finished:2,units:vec![UnitRow{name:"lf",status:3,own:true}],selected:Some(0),catalog:&catalog,funds:None,problem:None,person:None,commands:&[],pictures:Vec::new(),armed:None,objectives:vec![("Alle Brände löschen!",false)],countdown:Some(75.0),outcome:Some(&outcome),awards:&[],messages:vec!["Status 3"]};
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
    spawned|=frame(vec![button(pos,false)]).iter().any(|action|matches!(action,Action::Spawn(0,crew) if *crew==["fire.e4p"]));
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
  for y in (150..500).step_by(4) {
   // Right of the buttons that take somebody away.
   for x in [320.0,365.0] {
    let pos=egui::pos2(x,y as f32);
    frame(vec![egui::Event::PointerMoved(pos)]);
    for pressed in [true,false]{for action in frame(vec![button(pos,pressed)]){if let Action::Spawn(0,crew)=action{crews.push(crew);}}}
   }
  }
  assert!(crews.iter().any(|crew|crew.len()==2)&&crews.iter().all(|crew|crew.len()<=2));
 }
}
