//! The city of the campaign: what the player is to buy and to deal with there before the next mission, as
//! `Specs/campaign_params.xml` has it.
use super::*;
use super::freeplay::FreePlay;
use crate::{assets::attribute,menu};

/// The name of its map, and the words its saved games begin with.
pub const CITY:&str="campaign";

#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
pub enum Goal {
 /// A kind of vehicle that can be called from then on, by the id of its unit.
 Vehicle(String),
 /// What the persons of a service or of one unit learn.
 Training(String,u32),
 /// So many more of an event are to be dealt with.
 Event(String,u32),
}
#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
pub struct Task {pub goal:Goal,text:String,pub price:i64,pub done:bool,
 /// What the supervisor says once there is so much money.
 hint:Option<(i64,String)>}
/// What is to be done before one of the missions.
#[derive(Clone,Debug,Default,PartialEq,Serialize,Deserialize)]
pub struct City {pub mission:u32,pub tasks:Vec<Task>,
 /// Whether all of it is done, so that the mission can begin.
 pub done:bool,
 /// The areas events happen in; anywhere if there are none.
 areas:Vec<String>,
 /// How many may go on at a time, at first and once something was bought.
 most:[usize;2],
 solved:String}

/// What is to be done before each mission, by its number and in the order of the campaign. The comments must be out of the text.
fn chapters(params:&str)->Vec<(u32,&str)>{
 params.match_indices("<Mission ").filter_map(|(at,_)|Some((attribute(params,at,"Mission","index")?.trim().parse().ok()?,params[at..].split("</Mission>").next()?))).collect()
}
impl City {
 fn read(mission:u32,chapter:&str)->City{
  let number=|text:&str,tag:&str,name:&str|attribute(text,0,tag,name).and_then(|value|value.trim().parse::<i64>().ok());
  let tasks=chapter.split("<Task>").skip(1).filter_map(|task|{
   let task=task.split("</Task>").next()?;
   let id=|tag:&str|attribute(task,0,tag,"id").map(str::to_string);
   let (goal,price)=match number(task,"Type","value")? {
    1=>(Goal::Vehicle(id("Vehicle")?),number(task,"Vehicle","price")),
    2=>(Goal::Training(id("Upgrade")?,number(task,"Upgrade","level")? as u32),number(task,"Upgrade","price")),
    _=>(Goal::Event(id("Event")?,number(task,"Event","number")? as u32),None),
   };
   let hint=number(task,"CheckBudget","value").zip(id("SpecialMessage")).filter(|hint|!hint.1.is_empty());
   Some(Task{goal,text:id("Text").unwrap_or_default(),price:price.unwrap_or(0),done:false,hint})
  }).collect();
  let most=number(chapter,"MaxConcurrentlyEvents","value").map_or(usize::MAX,|most|most as usize);
  City{mission,tasks,done:false,areas:chapter.match_indices("<Area ").filter_map(|(at,_)|attribute(chapter,at,"Area","name")).map(str::to_string).collect(),
   most:[most,number(chapter,"FinalMaxConcurrentlyEvents","value").map_or(most,|most|most as usize)],solved:attribute(chapter,0,"SolvedText","id").unwrap_or_default().into()}
 }
 /// How many events may go on at a time.
 // shortcut: nothing says when the second number takes over; from the first purchase on is a guess, and only the first chapter has two.
 pub fn most(&self)->usize{self.most[usize::from(self.tasks.iter().any(|task|task.done))]}
 /// Whether this event is one of the goals and has happened often enough.
 pub fn had(&self,event:&str)->bool{self.tasks.iter().any(|task|matches!(&task.goal,Goal::Event(wanted,0) if wanted==event))}
 /// Counts an event that was dealt with.
 pub fn dealt(&mut self,event:&str){
  for task in &mut self.tasks{if let Goal::Event(wanted,left)=&mut task.goal{if wanted==event{*left=left.saturating_sub(1);}}}
 }
 #[cfg(test)] pub fn nowhere()->City{City{areas:vec!["nowhere".into()],..City::default()}}
 pub fn zoned(&self)->bool{!self.areas.is_empty()}
 pub fn covers(&self,areas:&[Area],at:[f64;3])->bool{
  self.areas.is_empty()||areas.iter().any(|area|self.areas.iter().any(|name|name.eq_ignore_ascii_case(&area.name))&&area.contains([at[0] as f32,at[1] as f32,area.min[2]]))
 }
}
/// Adds what a service has learnt.
// shortcut: the game has the engineers learn the same twice, while its texts promise them the third level; they get that.
fn learn(levels:&mut Vec<(String,u32)>,who:&str,level:u32){
 let level=if levels.iter().any(|known|known.0==who&&known.1==level){3}else{level};
 levels.push((who.into(),level));
}
/// What the services have learnt before this mission or, `with` it, when it begins. It takes all of a chapter to come to its mission.
fn learnt(params:&str,mission:u32,with:bool)->Vec<(String,u32)>{
 let mut levels=Vec::new();
 for (number,chapter) in chapters(params) {
  if number==mission&&!with{return levels;}
  for task in City::read(number,chapter).tasks{if let Goal::Training(who,level)=task.goal{learn(&mut levels,&who,level);}}
  if number==mission{return levels;}
 }
 Vec::new()
}
/// Whether the campaign comes back to the city before this mission.
pub fn leads_to(root:&Path,mission:u32)->bool{chapters(&params(root)).iter().any(|chapter|chapter.0==mission)}
fn params(root:&Path)->String{
 freeplay::plain(&assets::resolve_game_ref(root,"Specs/campaign_params.xml").and_then(|file|assets::read_text(&file).ok()).unwrap_or_default())
}

impl Stage {
 /// Gets the city ready for what comes before the first mission that is not won yet.
 pub(super) fn city(&mut self)->bool{
  let Some(root)=self.root.clone() else{return false};
  let params=params(&root);
  let all=chapters(&params);
  let Some(mission)=menu::ahead(&root).iter().map(|mission|mission.index).find(|index|all.iter().any(|chapter|chapter.0==*index)).or(all.last().map(|last|last.0)) else{return false};
  self.prepare(mission)
 }
 /// Takes up what the services have learnt when a mission of the campaign begins.
 pub(super) fn schooled(&mut self,mission:u32){
  if let Some(root)=&self.root{self.freeplay.levels=learnt(&params(root),mission,true);}
 }
 /// Gets the city ready for what comes before a mission.
 pub fn prepare(&mut self,mission:u32)->bool{
  let params=self.root.as_deref().map(params).unwrap_or_default();
  let params=params.as_str();
  let Some((_,chapter))=chapters(params).into_iter().find(|chapter|chapter.0==mission) else{return false};
  let number=|tag:&str,name:&str|attribute(chapter,0,tag,name).and_then(|value|value.trim().parse::<f64>().ok());
  let common=params.split("<Missions>").next().unwrap_or_default();
  self.play_events(FreePlay::read(&format!("{common}{chapter}")));
  let city=City::read(mission,chapter);
  let locked=city.tasks.iter().filter_map(|task|if let Goal::Vehicle(unit)=&task.goal{Some(unit.clone())}else{None}).collect();
  let play=&mut self.freeplay;
  (play.runs,play.levels)=(true,learnt(params,mission,false));
  play.funds=Some(Funds::city(number("StartBudget","value").unwrap_or(0.0) as i64,number("InjuredSavedReward","value").unwrap_or(0.0) as i64,locked));
  play.city=Some(city);
  self.rails.cycle=attribute(common,0,"TrainCycle","value").and_then(|cycle|cycle.trim().parse().ok());
  let seed=self.sow();
  if let Some(sky)=chapter.split_once("<Weather>").and_then(|(_,rest)|rest.split("</Weather>").next()) {
   // It is written as one weather of the free play is, but some of it with capitals.
   let sky=["fog","rain","storm","flash","sound","sound2"].iter().fold(sky.to_string(),|sky,name|sky.replace(&format!("<{}{} ",name[..1].to_uppercase(),&name[1..]),&format!("<{name} ")));
   self.weather.change(&format!("<climate initial=\"own\"><weather name=\"own\" changeduration=\"0\" minduration=\"1e9\" maxduration=\"1e9\">{sky}</weather></climate>"),seed);
  }
  if let Some((hour,minute))=number("StartTime","hour").zip(number("StartTime","minute")){(self.clock,self.pace)=(Some(hour*3600.0+minute*60.0),0.0);}
  if let Some(intro)=attribute(chapter,0,"IntroText","id"){self.announce(intro);}
  true
 }
 /// The supervisor says something, and it runs through the control display.
 fn announce(&mut self,key:&str){self.say(key);self.tell(key.into());}
 /// The goals of the city as the player reads them, each with whether it is reached and what it costs.
 pub fn goals(&self)->Vec<(String,bool,i64)>{
  self.freeplay.city.iter().flat_map(|city|&city.tasks).map(|task|{
   let number=if let Goal::Event(_,left)=task.goal{i64::from(left)}else{task.price};
   (self.strings.get(&task.text.to_lowercase()).unwrap_or(&task.text).replace("%d",&number.to_string()),task.done,task.price)
  }).collect()
 }
 /// How many of them are reached, and one more when that is all.
 pub fn reached(&self)->usize{self.freeplay.city.as_ref().map_or(0,|city|city.tasks.iter().filter(|task|task.done).count()+usize::from(city.done))}
 /// Buys what one of the goals asks for.
 pub fn acquire(&mut self,task:usize)->Result<(),String>{
  let play=&mut self.freeplay;
  let (Some(task),Some(funds))=(play.city.as_mut().and_then(|city|city.tasks.get_mut(task)).filter(|task|!task.done),&mut play.funds) else{return Ok(())};
  if matches!(task.goal,Goal::Event(..)){return Ok(());}
  if !funds.pay(task.price){return Err(self.strings.get("id_camp_questbuy_tipp").cloned().unwrap_or_else(||"Dafür reicht das Budget nicht.".into()));}
  match &task.goal{Goal::Vehicle(unit)=>funds.unlock(unit),Goal::Training(who,level)=>learn(&mut play.levels,who,*level),Goal::Event(..)=>{}}
  task.done=true;
  Ok(())
 }
 /// Looks whether the goals are reached.
 pub(super) fn strive(&mut self){
  let Some(mut city)=self.freeplay.city.take() else{return};
  let budget=self.freeplay.funds.as_ref().map_or(0,|funds|funds.budget);
  let quiet=self.freeplay.incidents.is_empty();
  for task in city.tasks.iter_mut().filter(|task|!task.done) {
   if let Some((_,key))=task.hint.take_if(|hint|budget>=hint.0){self.announce(&key);}
   // The words of the game want everybody hurt taken care of as well.
   task.done=quiet&&matches!(task.goal,Goal::Event(_,0));
  }
  if !city.done&&city.tasks.iter().all(|task|task.done) {
   city.done=true;
   self.announce(&city.solved);
  }
  self.freeplay.city=Some(city);
 }
}

#[cfg(test)]
mod tests {
 use super::*;
 const PARAMS:&str=r#"<CampaignParameters><TrainCycle value = "240" /><Missions>
  <Mission index = "2"><MaxConcurrentlyEvents value = "1" /><FinalMaxConcurrentlyEvents value = "2" /><SolvedText id = "DONE" />
   <Quest><Task><Type value = "1" /><Vehicle id = "FGRTW" price = "1000" /><Text id = "BUY" /><CheckBudget value = "800" /><SpecialMessage id = "SOON" /></Task>
   <Task><Type value = "2" /><Upgrade id = "THW" level = "1" price = "500" /><Text id = "LEARN" /></Task></Quest></Mission>
  <Mission index = "13"><MaxConcurrentlyEvents value = "3" /><SolvedText id = "DONE" /><EventAreas><Area name = "Camp00" /></EventAreas>
   <Quest><Task><Type value = "2" /><Upgrade id = "THW" level = "1" price = "500" /><Text id = "LEARN" /></Task>
   <Task><Type value = "3" /><Event id = "EFPArsonist" number = "2" /><Text id = "CATCH" /></Task></Quest></Mission></Missions></CampaignParameters>"#;
 fn stage(mission:u32,budget:i64)->Stage{
  let mut stage=Stage::default();
  let chapter=chapters(PARAMS).into_iter().find(|chapter|chapter.0==mission).unwrap().1;
  stage.freeplay.city=Some(City::read(mission,chapter));
  stage.freeplay.funds=Some(Funds::city(budget,0,vec!["FGRTW".into()]));
  stage
 }
 #[test] fn what_is_bought_opens_the_way_to_the_mission(){
  let mut stage=stage(2,1200);
  assert_eq!((stage.goals().len(),stage.goals()[0].2,stage.freeplay.city.as_ref().unwrap().most()),(2,1000,1));
  stage.strive();
  assert!(!stage.freeplay.city.as_ref().unwrap().done);
  assert!(stage.acquire(0).is_ok()&&stage.acquire(0).is_ok());
  // It is paid once, and the money does not do for the other.
  assert_eq!(stage.freeplay.funds.as_ref().unwrap().budget,200);
  assert!(stage.acquire(1).is_err()&&stage.freeplay.levels.is_empty());
  assert_eq!(stage.freeplay.city.as_ref().unwrap().most(),2);
  stage.freeplay.funds.as_mut().unwrap().earn(300);
  assert!(stage.acquire(1).is_ok());
  stage.strive();
  assert!(stage.freeplay.city.as_ref().unwrap().done&&stage.freeplay.levels==[("THW".into(),1)]);
  assert_eq!(stage.reached(),3);
 }
 #[test] fn an_event_counts_once_nothing_else_is_left_to_do(){
  let mut stage=stage(13,0);
  let dealt=|stage:&mut Stage|stage.freeplay.city.as_mut().unwrap().dealt("EFPArsonist");
  dealt(&mut stage);
  assert!(!stage.freeplay.city.as_ref().unwrap().had("EFPArsonist"));
  dealt(&mut stage);
  stage.freeplay.incidents.push(Default::default());
  stage.strive();
  assert!(stage.freeplay.city.as_ref().unwrap().had("EFPArsonist")&&!stage.goals()[1].1);
  stage.freeplay.incidents.clear();
  stage.strive();
  assert!(stage.goals()[1].1);
 }
 #[test] fn what_was_learnt_stays_for_all_missions_after(){
  assert_eq!(learnt(PARAMS,2,false),[]);
  assert_eq!(learnt(PARAMS,13,false),[("THW".to_string(),1)]);
  assert_eq!(learnt(PARAMS,13,true),[("THW".to_string(),1),("THW".to_string(),3)]);
  // A mission the city does not lead to.
  assert_eq!(learnt(PARAMS,1,true),[]);
 }
}
