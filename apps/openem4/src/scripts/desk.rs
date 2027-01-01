//! What the windows and a mission that explains them tell each other: which of them are open, which buttons blink, and
//! what the mission takes away from the player until he has learnt it.
use super::*;

/// The first two services of the vehicle list, the only ones scripts ask about, by the names they have in the calls.
const LISTS:[&str;2]=["FireDepartment","Ambulance"];
/// The letters of a comment one reads in a second, for one that has no film.
const READING:f64=15.0;

/// A window a mod brings: its file, which of its parts scripts showed or hid, what is written on them and which switches are on.
/// Names are small.
#[derive(Clone,Debug,Default,Serialize,Deserialize)]
pub struct Dialog {pub file:String,shown:BTreeMap<String,bool>,texts:BTreeMap<String,String>,on:BTreeSet<String>}
impl Dialog {
 /// Whether a part shows, or the window by its own name. Most mods never open theirs and hide it where it is not wanted yet.
 pub fn shows(&self,part:&str)->bool{self.shown.get(&part.to_lowercase()).copied().unwrap_or(true)}
 pub fn show(&mut self,part:&str,shows:bool){self.shown.insert(part.to_lowercase(),shows);}
 pub fn on(&self,part:&str)->bool{self.on.contains(&part.to_lowercase())}
 pub fn write(&mut self,part:&str,text:String){self.texts.insert(part.to_lowercase(),text);}
 pub fn switch(&mut self,part:&str,on:bool){if on{self.on.insert(part.to_lowercase());}else{self.on.remove(&part.to_lowercase());}}
 pub fn text(&self,part:&str)->Option<&str>{self.texts.get(&part.to_lowercase()).map(String::as_str)}
 pub(super) fn ask(&mut self,name:&str,args:&[Value])->Option<Value>{
  let part=args.first().map(Value::to_text).unwrap_or_default();
  match name {
   "Load"=>*self=Dialog{file:part,..Dialog::default()},
   "Show"=>self.show(&part,args.get(1).is_none_or(Value::truth)),
   "StaticText_SetText"|"TextEdit_SetText"=>self.write(&part,args.get(1).map(Value::to_text).unwrap_or_default()),
   "StaticText_GetText"|"TextEdit_GetText"=>return Some(Value::text(self.text(&part).unwrap_or(""))),
   // A window of its own shows at once. What was clicked in it a command hears of, so nothing waits here.
   "CheckboxSetChecked"=>self.switch(&part,args.get(1).is_some_and(Value::truth)),
   "CheckboxIsChecked"=>return Some(truth(self.on(&part))),
   "GetCaption"=>return Some(Value::text(self.text(&part).unwrap_or(""))),
   "GetControl"=>return Some(Value::text(&part)),
   "GetEvent"=>return Some(truth(false)),
   "Togglebutton_SetValue"=>self.switch(&part,args.get(1).is_some_and(Value::truth)),
   "Togglebutton_GetValue"=>return Some(truth(self.on(&part))),
   _=>return None,
  }
  Some(Value::Void)
 }
}
#[derive(Clone,Debug,Default,Serialize,Deserialize)]
pub struct Desk {
 /// The windows of mods, by the numbers scripts know them by.
 #[serde(default)]
 pub dialogs:Vec<Dialog>,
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
 /// Until when the last comment without a film is being read.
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
impl Stage {
 /// The supervisor speaks his comments in films, of which only the sound is played. One without a film takes the time to read it.
 pub(super) fn comment(&mut self,key:&str){
  if self.say(key){return;}
  let letters=self.strings.get(&key.to_lowercase()).map_or(0,|text|text.chars().count());
  self.desk.said=self.seconds+(letters as f64/READING).max(2.0);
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
   "Mission::IsCommentPlaying"=>{
    let films=self.sounds.get(&self.voice).map(|sound|&sound.file).into_iter().chain(&self.to_say).any(|file|voices::is_film(file));
    truth(films||self.seconds<desk.said)
   },
   "ScriptInterface::EnableTutorialMode"|"ScriptInterface::DisableTutorialMode"=>{
    desk.teaches=name.contains("Enable");
    if !desk.teaches{desk.blinks.clear();desk.shut.clear();}
    Value::Void
   },
   "Camera::EnableCameraXYMovement"|"Camera::UnlockCameraMovement"|"Camera::LockCameraMovement"|"Camera::DisableCameraXYMovement"=>{desk.keep("move",name.contains("Enable")||name.contains("Unlock"));Value::Void},
   "Camera::EnableCameraZMovement"|"Camera::UnlockCameraZoom"|"Camera::DisableCameraZMovement"=>{desk.keep("zoom",!name.contains("Disable"));Value::Void},
   "Camera::EnableCameraRotation"|"Camera::UnlockCameraRotation"|"Camera::DisableCameraRotation"=>{desk.keep("turn",!name.contains("Disable"));Value::Void},
   "ScriptInterface::HideNavigator"|"ScriptInterface::ShowNavigator"=>{desk.keep("windows",name.contains("Show"));Value::Void},
   "ScriptInterface::HideInfoBar"|"ScriptInterface::ShowInfoBar"=>{desk.keep("infobar",name.contains("Show"));Value::Void},
   "ScriptInterface::HideRadar"|"ScriptInterface::ShowRadar"=>{desk.keep("radar",name.contains("Show"));Value::Void},
   "ScriptInterface::DisableRadar"=>{desk.keep("radar",!on);Value::Void},
   "ScriptInterface::HideMap"|"ScriptInterface::ShowMap"=>{desk.keep("map",name.contains("Show"));Value::Void},
   "ScriptInterface::HideActionBar"|"ScriptInterface::ShowActionBar"|"ScriptInterface::OpenActionBar"=>{desk.keep("orders",!name.contains("Hide"));Value::Void},
   "ScriptInterface::HideVehicleBrowser"|"ScriptInterface::ShowVehicleBrowser"=>{desk.keep("browser",name.contains("Show"));Value::Void},
   "ScriptInterface::HideMouseCursor"|"ScriptInterface::ShowMouseCursor"=>{desk.keep("pointer",name.contains("Show")==on);Value::Void},
   "ScriptInterface::HideInterface"|"ScriptInterface::ShowInterface"=>{for what in ["windows","infobar"]{desk.keep(what,name.contains("Show"));}Value::Void},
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
   |"ScriptInterface::OpenObjectives"|"ScriptInterface::HideObjectives"|"ScriptInterface::OpenRadar"|"ScriptInterface::OpenNavigator"|"Camera::SynchronizeWithGame"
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
 #[test] fn a_mod_shows_a_window_of_its_own_with_what_it_writes_on_it(){
  let mut scripts=Scripts::new(Stage::default());
  scripts.add("GameDialog Box; GameDialog Other;
   object Tells : CommandScript { void PushActions(GameObject *Caller, Actor *Target, int childID) {
    if (childID == 0) { Other.Load(\"mod:UI/other.xml\"); Box.Load(\"mod:UI/box.xml\"); Box.Show(\"inner\", false); Box.StaticText_SetText(\"Header\", \"Fire\"); }
    if (childID == 1) { Box.Show(\"BOX\", false); Box.Show(\"inner\", true); } } };").unwrap();
  scripts.stage().add(Thing::new(5,"p","",PERSON,[0.0;3]));
  let mut told=|child:i64|{
   scripts.stage().push(5,INSERT,Action::Execute{command:"Tells".into(),target:0,child});
   scripts.step(0.1);
   let dialog=scripts.stage().desk.dialogs.iter().find(|dialog|dialog.file=="mod:UI/box.xml").cloned().unwrap();
   (dialog.shows("box"),dialog.shows("inner"),dialog.shows("header"),dialog.text("header").map(str::to_owned))
  };
  assert_eq!([told(0),told(1)],[(true,false,true,Some("Fire".into())),(false,true,true,Some("Fire".into()))]);
 }
 #[test] fn a_mission_hears_what_was_clicked_in_a_window_of_a_mod(){
  let mut scripts=Scripts::new(Stage::default());
  scripts.mission=Some(scripts.add("GameDialog Pager;
   object M : MissionScript { void OnClickedElement(const char *Dialog, const char *Element) {
    switch(Dialog) { case \"Other\": System::Log(\"wrong\"); break;
     case \"Pager\": System::Log(\"%s %i %s\", Element, Pager.Togglebutton_GetValue(Element), Pager.TextEdit_GetText(\"name\")); break; } } };").unwrap());
  let number=scripts.stage().desk.dialogs.len()-1;
  scripts.stage().desk.dialogs[number].write("NAME","Kim".into());
  for toggles in [true,true,false]{scripts.clicked(number,"Pager","Free",toggles);}
  assert_eq!(scripts.stage().log,["Free 1 Kim","Free 0 Kim","Free 0 Kim"]);
 }
 #[test] fn a_lesson_blinks_until_the_player_did_it(){
  let mut stage=Stage::default();
  let asks=|stage:&mut Stage,name:&str,args:&[Value]|stage.window(&format!("ScriptInterface::{name}"),args).unwrap();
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
}
