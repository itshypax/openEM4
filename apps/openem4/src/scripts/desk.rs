//! What the windows and a mission that explains them tell each other: which of them are open, which buttons blink, and
//! what the mission takes away from the player until he has learnt it.
use super::*;

/// The first two services of the vehicle list, the only ones scripts ask about, by the names they have in the calls.
const LISTS:[&str;2]=["FireDepartment","Ambulance"];
/// The letters of a comment one reads in a second, for one that has no film.
const READING:f64=15.0;

#[derive(Clone,Debug,Default,Serialize,Deserialize)]
pub struct Desk {
 /// Whether the window with the objectives is open, and which service's vehicles are listed, if any.
 pub tasks:bool,
 pub fleet:Option<usize>,
 /// The vehicle whose crew the player puts together, and how many he has put in.
 pub chosen:String,
 pub riders:usize,
 /// Whether he picks the place on the map a vehicle goes to when it comes.
 pub aims:bool,
 /// Whether the equipment a person can fetch is unfolded.
 pub gear:bool,
 /// The command that waits for its target.
 pub armed:String,
 /// Whether the mission explains the game, and what blinks for that.
 pub teaches:bool,
 blinks:BTreeSet<String>,
 /// What is taken from the player: `move`, `turn` and `zoom` of the camera, a list of vehicles by its number, all `windows`, `pick`.
 shut:BTreeSet<String>,
 /// A question with a yes and a no, and the last answer.
 pub notice:Option<String>,
 yes:bool,
 /// Set when the mission wants the lists of vehicles closed.
 pub close:bool,
 /// The number of the mission that is to follow.
 pub next:Option<i64>,
 /// Until when the last comment is being said.
 said:f64,
}
impl Desk {
 /// Whether something blinks: `tasks`, `crew`, `send`, `aim`, `list:` with a number, `unit:`, `command:` or `gear:` with a name.
 pub fn blinks(&self,what:&str)->bool{
  // The buttons of a closed menu do not, nor does the vehicle that is chosen already.
  if what.starts_with("gear:")&&!self.gear||what.strip_prefix("unit:").is_some_and(|name|name.eq_ignore_ascii_case(&self.chosen)){return false;}
  self.blinks.contains(&what.to_lowercase())
 }
 pub fn shut(&self,what:&str)->bool{self.shut.contains(what)}
 pub fn answer(&mut self,yes:bool){(self.notice,self.yes)=(None,yes);}
 fn mark(&mut self,what:&str,on:bool){if on{self.blinks.insert(what.to_lowercase());}else{self.blinks.remove(&what.to_lowercase());}}
 fn keep(&mut self,what:&str,open:bool){if open{self.shut.remove(what);}else{self.shut.insert(what.into());}}
 /// Only one of a kind blinks at a time, and a number in place of its name means none.
 fn single(&mut self,kind:&str,name:Option<&Value>){
  self.blinks.retain(|other|!other.starts_with(kind));
  if let Some(name @ Value::Text(_))=name{self.mark(&format!("{kind}{}",name.to_text()),true);}
 }
}
/// How many seconds a film lasts: the clock in the last of the packs an MPEG program stream is cut into.
fn film_length(film:&[u8])->Option<f64>{
 let at=film.windows(4).rposition(|four|four==[0,0,1,0xba])?;
 let clock:[u64;5]=std::array::from_fn(|i|film.get(at+4+i).copied().unwrap_or_default().into());
 let ticks=if clock[0]>>6==1{(clock[0]>>3&7)<<30|(clock[0]&3)<<28|clock[1]<<20|(clock[2]>>3)<<15|(clock[2]&3)<<13|clock[3]<<5|clock[4]>>3}
  else{(clock[0]>>1&7)<<30|clock[1]<<22|(clock[2]>>1)<<15|clock[3]<<7|clock[4]>>1};
 Some(ticks as f64/90000.0)
}
impl Stage {
 /// The supervisor speaks his comments in films. Nothing here plays them, but a comment takes as long as its film.
 pub(super) fn comment(&mut self,key:&str){
  let film=self.root.as_ref().and_then(|root|assets::lookup_in_root(root,&format!("Lang/de/Supervisor/{key}.mpg"))).and_then(|path|fs::read(path).ok());
  let letters=self.strings.get(&key.to_lowercase()).map_or(0,|text|text.chars().count());
  self.desk.said=self.seconds+film.and_then(|film|film_length(&film)).unwrap_or(letters as f64/READING).max(2.0);
 }
 /// The calls about the windows, `None` for those that are none.
 pub(super) fn window(&mut self,name:&str,args:&[Value])->Option<Value>{
  let (first,on)=(args.first().map(Value::to_text).unwrap_or_default(),args.last().is_none_or(Value::truth));
  let desk=&mut self.desk;
  for (i,list) in LISTS.iter().enumerate() {
   let Some((before,after))=name.strip_prefix("ScriptInterface::").and_then(|name|name.split_once(list)) else{continue};
   return Some(match (before,after) {
    ("Is","WindowOpen")=>truth(desk.fleet==Some(i)),
    ("Is","VehicleSelected")=>truth(desk.fleet==Some(i)&&desk.chosen.eq_ignore_ascii_case(&first)),
    ("Blink","Vehicle")=>{desk.mark(&format!("unit:{first}"),on);Value::Void},
    ("BlinkNavigator","Button")=>{desk.mark(&format!("list:{i}"),on);Value::Void},
    ("EnableNavigator","Button")=>{desk.keep(&format!("list:{i}"),on);if !on{desk.mark(&format!("list:{i}"),false);}Value::Void},
    _=>return None,
   });
  }
  Some(match name {
   "Mission::RemoveAllObjectives"=>{self.objectives.clear();Value::Void},
   "Mission::IsCommentPlaying"=>truth(self.seconds<desk.said),
   "ScriptInterface::EnableTutorialMode"|"ScriptInterface::DisableTutorialMode"=>{
    desk.teaches=name.contains("Enable");
    if !desk.teaches{desk.blinks.clear();desk.shut.clear();}
    Value::Void
   },
   "Camera::EnableCameraXYMovement"|"Camera::DisableCameraXYMovement"=>{desk.keep("move",name.contains("Enable"));Value::Void},
   "Camera::EnableCameraZMovement"|"Camera::DisableCameraZMovement"=>{desk.keep("zoom",name.contains("Enable"));Value::Void},
   "Camera::EnableCameraRotation"|"Camera::DisableCameraRotation"=>{desk.keep("turn",name.contains("Enable"));Value::Void},
   // The picture has two windows where the game has a navigator and a bar of commands.
   "ScriptInterface::HideNavigator"|"ScriptInterface::ShowNavigator"=>{desk.keep("windows",name.contains("Show"));Value::Void},
   "ScriptInterface::BlinkActionButton"=>{desk.single("command:",args.first());Value::Void},
   "ScriptInterface::BlinkEquipmentButton"=>{desk.single("gear:",args.first());Value::Void},
   "ScriptInterface::BlinkCrewButton"=>{desk.mark("crew",on);Value::Void},
   "ScriptInterface::BlinkSendVehicleButton"=>{desk.mark("send",on);Value::Void},
   "ScriptInterface::BlinkSendVehicleTargetButton"=>{desk.mark("aim",on);Value::Void},
   "ScriptInterface::BlinkNavigatorObjectivesButton"=>{desk.mark("tasks",on);Value::Void},
   "ScriptInterface::IsObjectivesWindowOpen"=>truth(desk.tasks),
   "ScriptInterface::IsEquipmentMenuOpen"=>truth(desk.gear),
   "ScriptInterface::IsCurrentCommand"=>truth(!first.is_empty()&&desk.armed.eq_ignore_ascii_case(&first)),
   "ScriptInterface::GetNumVehicleCrewMembersAdded"=>Value::Int(desk.riders as i64),
   "ScriptInterface::GetOrderTargetMode"=>truth(desk.aims),
   "ScriptInterface::CloseAllVehicleBrowsers"=>{
    (desk.close,desk.fleet,desk.riders)=(true,None,0);desk.chosen.clear();
    desk.blinks.retain(|what|!["crew","send","aim"].contains(&what.as_str())&&!what.starts_with("unit:"));
    Value::Void
   },
   "ScriptInterface::ShowNotice"=>{desk.notice=Some(self.strings.get(&first.to_lowercase()).cloned().unwrap_or(first));Value::Void},
   "ScriptInterface::NoticeIsHidden"=>truth(desk.notice.is_none()),
   "ScriptInterface::DidUserHitOK"=>truth(desk.yes),
   "Game::SetObjectsSelectable"=>{desk.keep("pick",on);Value::Void},
   "Game::ScheduleMissionStart"=>{desk.next=args.first().map(Value::int);Value::Void},
   // What the windows here do anyway, or have no counterpart for.
   "ScriptInterface::LockObjectivesWindow"|"ScriptInterface::UnlockObjectivesWindow"|"ScriptInterface::EnableOpenCloseBaseWindow"|"ScriptInterface::SetBaseWindowKeepOpen"
   |"ScriptInterface::HideActionBar"|"ScriptInterface::ShowActionBar"|"ScriptInterface::OpenActionBar"|"ScriptInterface::OpenNavigator"|"ScriptInterface::ShowInfoBar"
   |"ScriptInterface::OpenInfoBar"|"ScriptInterface::HideTutorialOverlay"|"ScriptInterface::SetEnableActionButtonsBlinking"|"ScriptInterface::SetMessageTickerSpeed"
   |"ScriptInterface::SetVehicleBrowserAutohide"|"ScriptInterface::SetShowVehiclePageAfterOrder"|"ScriptInterface::UnlockExit"|"Camera::EnableEntryPoint"
   |"Game::EnableUpdateMissionOnPause"|"Game::SetMapBoundsBlockCamera"=>Value::Void,
   _=>return None,
  })
 }
}

#[cfg(test)]
mod tests {
 use super::*;
 #[test] fn a_lesson_blinks_until_the_player_did_it(){
  let mut stage=Stage::default();
  let mut asks=|stage:&mut Stage,name:&str,args:&[Value]|stage.window(&format!("ScriptInterface::{name}"),args).unwrap();
  asks(&mut stage,"EnableTutorialMode",&[]);
  asks(&mut stage,"EnableNavigatorAmbulanceButton",&[Value::Int(0)]);
  asks(&mut stage,"BlinkFireDepartmentVehicle",&[Value::text("RW"),Value::Int(1)]);
  assert!(stage.desk.teaches&&stage.desk.shut("list:1")&&!stage.desk.shut("list:0")&&stage.desk.blinks("unit:rw"));
  assert!(!asks(&mut stage,"IsFireDepartmentVehicleSelected",&[Value::text("RW")]).truth());
  (stage.desk.fleet,stage.desk.chosen)=(Some(0),"RW".into());
  assert!(asks(&mut stage,"IsFireDepartmentVehicleSelected",&[Value::text("RW")]).truth()&&!stage.desk.blinks("unit:rw"));
  // One command at a time, and equipment only while its menu is open.
  for name in ["Use","Lift"]{asks(&mut stage,"BlinkActionButton",&[Value::text(name)]);}
  asks(&mut stage,"BlinkEquipmentButton",&[Value::text("GetHose")]);
  assert!(!stage.desk.blinks("command:Use")&&stage.desk.blinks("command:Lift")&&!stage.desk.blinks("gear:GetHose"));
  stage.desk.gear=true;
  assert!(stage.desk.blinks("gear:GetHose"));
  asks(&mut stage,"CloseAllVehicleBrowsers",&[]);
  assert!(stage.desk.close&&stage.desk.fleet.is_none()&&!stage.desk.blinks("unit:rw"));
  asks(&mut stage,"DisableTutorialMode",&[]);
  assert!(!stage.desk.shut("list:1")&&!stage.desk.blinks("command:Lift"));
 }
 #[test] fn a_film_lasts_as_long_as_its_last_clock_says(){
  // 2 s are 180000 ticks of 90 kHz, written the MPEG-1 and the MPEG-2 way.
  let ticks=180_000u64;
  let old=[0x21|(ticks>>30<<1) as u8,(ticks>>22) as u8,(ticks>>14) as u8|1,(ticks>>7) as u8,(ticks<<1) as u8|1];
  let new=[0x44|(ticks>>27&0x38) as u8|(ticks>>28&3) as u8,(ticks>>20) as u8,(ticks>>12&0xf8) as u8|4|(ticks>>13&3) as u8,(ticks>>5) as u8,(ticks<<3) as u8|4];
  for clock in [old,new] {
   let film=[&[0,0,1,0xba,0x21,0,1,0,1,9][..],&[0,0,1,0xba],&clock,&[7,7,7]].concat();
   assert_eq!(film_length(&film),Some(2.0));
  }
  assert_eq!(film_length(b"no film"),None);
 }
}
