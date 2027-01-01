//! What a map of the player is won and lost by. It is kept as a script of a mission next to the map, which can be written by hand as well.
use egui::Color32;

/// The first line of a script the editor wrote.
const MARK:&str="// Written by the editor of openEM4. Delete this line before you change anything, or the editor overwrites it.";
/// The goals there are: the word for it in the script, what the editor calls it, the key or the text the player reads, and when it is reached.
const GOALS:[(&str,&str,&str,&str);4]=[
 ("fires","Alle Brände löschen","EXTINGUISH_FIRES","Mission::GetCounter(\"Burning Objects\") + Mission::GetCounter(\"Burning Houses\") + Mission::GetCounter(\"Burning Places\") == 0"),
 ("injured","Alle Opfer abtransportieren","TRANSPORT_INJURED","Mission::GetCounter(\"Injured Persons\") + Mission::GetCounter(\"Dead Persons\") == 0"),
 ("gangsters","Alle Gangster festnehmen","Alle Gangster festnehmen!","GangstersAtLarge() == 0"),
 ("contaminated","Alle Personen dekontaminieren","DECONTAMINATE_PERSONS","Mission::GetCounter(\"Contaminated Persons\") == 0")];

/// What can happen during the mission: the word for it in the script, what the editor calls it, and what the script does
/// with each thing of the name. Without that the name is what the player gets to read.
const EVENTS:[(&str,&str,&str);5]=[
 ("burn","fängt Feuer:","one.GetFireChild(0).Burn();"),
 ("explode","explodiert:","one.Explode();"),
 ("injure","wird verletzt:","Person hurt(&one); hurt.Injure(INJUREREASON_UNKNOWN);"),
 ("appear","erscheint:","one.Show();"),
 ("hint","Meldung:","")];
/// What happens how many seconds after the start, a place in `EVENTS`, and to what.
#[derive(Debug,Clone,PartialEq)]
pub struct Event {after:u32,what:usize,name:String}
/// A name as it can stand between quotes in a script and in the rest of a line of a comment.
fn quoted(name:&str)->String{name.trim().replace('\\',"/").replace('"',"'").replace(['\r','\n']," ")}

#[derive(Debug,Clone,PartialEq)]
pub struct Goals {
 /// Which of `GOALS` have to be reached.
 wanted:[bool;4],
 /// With how many dead civilians and after how many minutes it is lost, 0 for never.
 deaths:u32,minutes:u32,
 /// The money for vehicles, 0 for no limit.
 pub budget:u32,
 pub briefing:String,
 events:Vec<Event>,
}
impl Default for Goals {
 fn default()->Self{Self{wanted:[true,true,false,false],deaths:4,minutes:0,budget:0,briefing:String::new(),events:Vec::new()}}
}
impl Goals {
 /// The goals of a script the editor wrote.
 pub fn read(script:&[u8])->Option<Self>{
  let text=String::from_utf8_lossy(script);
  let mut lines=text.lines().map(str::trim_end);
  if lines.next()?!=MARK{return None;}
  let mut goals=Self{wanted:[false;4],deaths:0,..Self::default()};
  for line in lines.map_while(|line|line.strip_prefix("// ")) {
   if let Some(text)=line.strip_prefix("briefing: "){goals.briefing=text.replace("\\n","\n");}
   if let Some((after,(what,name)))=line.strip_prefix("event: ").and_then(|line|line.split_once(' ')).and_then(|(after,rest)|Some((after.parse().ok()?,rest.split_once(' ').unwrap_or((rest,""))))) {
    if let Some(what)=EVENTS.iter().position(|event|event.0==what){goals.events.push(Event{after,what,name:name.into()});}
   }
   for word in line.strip_prefix("goals:").into_iter().flat_map(str::split_whitespace) {
    if let Some(i)=GOALS.iter().position(|goal|goal.0==word){goals.wanted[i]=true;}
    if let Some((name,Ok(value)))=word.split_once('=').map(|(name,value)|(name,value.parse())) {
     match name{"deaths"=>goals.deaths=value,"minutes"=>goals.minutes=value,"budget"=>goals.budget=value,_=>{}}
    }
   }
  }
  Some(goals)
 }
 /// The script of a mission with these goals.
 pub fn script(&self)->String{
  let mine=||GOALS.iter().zip(self.wanted).filter(|(_,wanted)|*wanted).map(|(goal,_)|goal);
  let words:String=mine().map(|goal|format!("{} ",goal.0)).collect();
  // A backslash at the end of a line would take the next one into the comment.
  let briefing=self.briefing.trim().replace('\\',"/").replace('\r',"").replace('\n',"\\n");
  let begin:String=mine().map(|goal|format!("\t\tMission::AddObjective(\"{}\");\n",goal.2)).collect();
  let look:String=mine().map(|goal|format!("\t\tLook(\"{}\", {});\n",goal.2,goal.3)).collect();
  let clock=if self.minutes>0{format!("\t\tMission::StartCountDown({}.0f);\n",self.minutes*60)}else{String::new()};
  let dead=if self.deaths>0{format!("\t\tif (Mission::GetCounter(\"Civil deaths\") >= {})\n\t\t\treturn MISSION_FAILED;\n",self.deaths)}else{String::new()};
  let notes:String=self.events.iter().map(|event|format!("// event: {} {} {}\n",event.after,EVENTS[event.what].0,quoted(&event.name))).collect();
  let timers:String=self.events.iter().enumerate().map(|(i,event)|format!("\t\tMission::StartSingleTimer(\"Event{i}\", {}.0f);\n",event.after.max(1))).collect();
  let each=|name:&str,does:&str|format!("\t\t{{\n\t\t\tActorList all = Game::GetActors(\"{}\");\n\t\t\tfor (int i = 0; i < all.GetNumActors(); i++)\n\t\t\t{{\n\t\t\t\tGameObject one(all.GetActor(i));\n\t\t\t\t{does}\n\t\t\t}}\n\t\t}}\n",quoted(name));
  // What is to appear later is out of sight until then.
  let hidden:String=self.events.iter().filter(|event|EVENTS[event.what].0=="appear").map(|event|each(&event.name,"one.Hide();")).collect();
  let happens:String=self.events.iter().enumerate().map(|(i,event)|{
   let does=EVENTS[event.what].2;
   let does=if does.is_empty(){format!("\t\tMission::PlayHint(\"{}\");\n",quoted(&event.name))}else{each(&event.name,does)};
   format!("\t\tcase \"Event{i}\":\n{does}\t\tmWaiting--;\n\t\tbreak;\n")
  }).collect();
  let waiting=self.events.len();
  let won=if words.is_empty(){""}else{"\t\tif (mWaiting == 0 && Mission::AllObjectivesAccomplished())\n\t\t\treturn MISSION_SUCCEEDED;\n"};
  format!("{MARK}
// goals: {words}deaths={} minutes={} budget={}
// briefing: {briefing}
{notes}
object OwnMission : MissionScript
{{
	bool mLate;
	int mWaiting;

	OwnMission()
	{{
		mLate = false;
		mWaiting = {waiting};
	}}

	~OwnMission()
	{{
	}}

	void Start()
	{{
{begin}{clock}{hidden}{timers}	}}

	void OnTimer(const char *name_, float time_)
	{{
		switch (name_)
		{{
{happens}		}}
	}}

	void OnCountDownEnded()
	{{
		mLate = true;
	}}

	int GangstersAtLarge()
	{{
		int free = 0;
		PersonList gangsters(ROLE_GANGSTER);
		for (int i = 0; i < gangsters.GetNumPersons(); i++)
		{{
			Person *one = gangsters.GetPerson(i);
			if (!one->IsArrested() && !one->IsInjured() && !one->IsDead())
				free++;
		}}
		return free;
	}}

	void Look(const char *goal_, bool reached_)
	{{
		if (reached_ && !Mission::IsObjectiveAccomplished(goal_))
			Mission::SetObjectiveAccomplished(goal_, true);
		if (!reached_ && Mission::IsObjectiveAccomplished(goal_))
			Mission::SetObjectiveAccomplished(goal_, false);
	}}

	MissionState GetMissionState()
	{{
{look}{dead}{won}		if (mLate)
			return MISSION_FAILED;
		return MISSION_RUNNING;
	}}

	const char *GetFailReason()
	{{
		if (mLate)
			return \"Die Zeit ist abgelaufen.\";
		return \"TOO_MANY_DIED\";
	}}
}};
",self.deaths,self.minutes,self.budget)
 }
}
/// Shows the goals to change them. Without any the map keeps the script it has from the game, or none.
pub fn show(ui:&mut egui::Ui,goals:&mut Option<Goals>,known:impl Fn(&str)->bool){
 ui.strong("Ziele");
 let mut own=goals.is_some();
 if ui.checkbox(&mut own,"Eigener Einsatz mit Zielen").on_hover_text("Ersetzt das Skript, das die Karte aus dem Spiel hat, mit allem, was darin geschieht. Im freien Spiel kommen dann keine Einsätze mehr von selbst.").changed(){*goals=own.then(Goals::default);}
 let Some(goals)=goals else{return};
 for (goal,wanted) in GOALS.iter().zip(&mut goals.wanted){ui.checkbox(wanted,goal.1);}
 if goals.wanted==[false;4]{ui.colored_label(Color32::from_rgb(255,190,60),"Ohne Ziel lässt sich der Einsatz nicht gewinnen.");}
 else{ui.weak("Was am Anfang schon erreicht ist, etwa ohne ein einziges Feuer, zählt sofort.");}
 let never=|text:&'static str|move |value:f64,_:std::ops::RangeInclusive<usize>|if value<1.0{text.to_string()}else{format!("{value:.0}")};
 egui::Grid::new("goals").num_columns(2).show(ui,|ui|{
  ui.label("Verloren ab toten Zivilisten");
  ui.add(egui::DragValue::new(&mut goals.deaths).speed(0.1).range(0..=999).custom_formatter(never("nie")));
  ui.end_row();
  ui.label("Verloren nach Minuten");
  ui.add(egui::DragValue::new(&mut goals.minutes).speed(0.1).range(0..=600).custom_formatter(never("nie")));
  ui.end_row();
  ui.label("Geld für Fahrzeuge in €");
  ui.add(egui::DragValue::new(&mut goals.budget).speed(100.0).range(0..=1_000_000).custom_formatter(never("unbegrenzt")));
  ui.end_row();
 });
 ui.label("Was während des Einsatzes geschieht");
 let mut gone=None;
 for (i,event) in goals.events.iter_mut().enumerate() {
  ui.push_id(("event",i),|ui|{
  ui.horizontal(|ui|{
   ui.label("Nach");
   ui.add(egui::DragValue::new(&mut event.after).speed(1.0).range(1..=36000).suffix(" s"));
   egui::ComboBox::from_id_source("what").width(96.0).selected_text(EVENTS[event.what].1).show_ui(ui,|ui|for (what,of) in EVENTS.iter().enumerate(){ui.selectable_value(&mut event.what,what,of.1);});
   if ui.button("Entfernen").clicked(){gone=Some(i);}
  });
  let tells=EVENTS[event.what].2.is_empty();
  ui.add(egui::TextEdit::singleline(&mut event.name).hint_text(if tells{"Text"}else{"Name des Objekts"}).char_limit(200).desired_width(330.0));
  if !tells&&!event.name.trim().is_empty()&&!known(event.name.trim()){ui.colored_label(Color32::from_rgb(255,190,60),"Nichts auf der Karte heißt so.");}
  });
 }
 if let Some(i)=gone{goals.events.remove(i);}
 if ui.button("Ereignis hinzufügen").on_hover_text("Alles, was den Namen trägt, ist gemeint. Gewonnen wird erst, wenn alle Ereignisse vorbei sind.").clicked(){goals.events.push(Event{after:60,what:0,name:String::new()});}
 ui.label("Besprechung vor dem Einsatz");
 ui.add(egui::TextEdit::multiline(&mut goals.briefing).desired_rows(3).desired_width(330.0).char_limit(1000));
}
#[cfg(test)]
mod tests {
 use super::*;
 #[test] fn goals_come_back_from_the_script_they_became(){
  for wanted in [[true,false,true,false],[false;4],[true;4]] {
   let goals=Goals{wanted,deaths:3,minutes:20,budget:50_000,briefing:"Brand in der Lagerhalle.\nZwei Täter sind noch im Gebäude: C:/x".into(),
    events:EVENTS.iter().enumerate().map(|(what,_)|Event{after:30*what as u32+1,what,name:"Halle 'Nord' 2".into()}).collect()};
   let script=goals.script();
   assert_eq!(Goals::read(script.as_bytes()),Some(goals));
   assert!(em4_script::parse(&em4_script::source(script.as_bytes()).unwrap()).is_ok());
  }
  // One written by hand is not the editor's to change.
  assert_eq!(Goals::read(Goals::default().script().split_once('\n').unwrap().1.as_bytes()),None);
 }
}
