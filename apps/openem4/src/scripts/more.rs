//! What mods ask of things and of the game beyond what its own missions are built on.
use super::*;

/// A puff of an emitter that belongs to no thing: what it is, where, and since when.
#[derive(Clone,Serialize,Deserialize)]
pub struct Puff {name:String,at:[f64;3],since:f64}
/// Where the numbers begin that the effects of puffs go by, above those of things.
const PUFFS:u64=1<<62;
/// How far a vehicle reaches with its cannon, and a person with the hose.
/// How flat and how steep the camera looks down, in degrees.
const CAMERA:(f64,f64)=(10.0,86.0);
/// How many seconds it takes to go nearer when a script asks.
const ZOOMS:f64=1.0;
/// How hard and how far something pushes that a script gives a field of force, as a strong explosion of the game does.
const FIELD:(f64,f64)=(1300.0,1000.0);
const REACH:[f64;2]=[CANNON.0,JET.0];

/// Puts numbers where a script wants them: into the vector it gave, or into one slot each.
fn hand(args:&[Value],at:[f64;3],handed:&mut Option<Vec<Value>>)->Value{
 match args.first() {
  Some(Value::List(out))=>{for (slot,number) in out.borrow_mut().iter_mut().zip(at){*slot=Value::Float(number);}},
  _=>*handed=Some(at.map(Value::Float).to_vec()),
 }
 Value::Void
}
fn listed(ids:impl IntoIterator<Item=u64>)->Value{Value::List(Rc::new(ids.into_iter().map(handle).collect::<Vec<_>>().into()))}

impl Stage {
 pub(super) fn more_of_game(&mut self,name:&str,args:&[Value])->Option<Value>{
  let text=|i:usize|args.get(i).map(Value::to_text).unwrap_or_default();
  Some(match name {
   "System::Error"|"System::Print"|"System::LogFile"=>{self.log.push(format(&text(0),args.get(1..).unwrap_or(&[])));Value::Void},
   // The missions ask it before they make the air shimmer, which here costs next to nothing.
   "System::GetEnvInt"=>Value::Int(if text(0)=="e4_detaillevel"{2}else{0}),
   "System::GetEnvFloat"=>Value::Float(0.0),
   "System::SetGFXFeatureFlag"|"Process::Boost"|"Game::EnableMultiSelection"=>Value::Void,
   // A map that is not there is left alone, such as the one a mod names for a mission of its makers.
   // What a graphics card can do is for openEM4 to find out, not for the scripts of the game.
   "System::GetGFXVendorString"|"System::GetGFXRendererString"|"System::GetGFXExtensionsString"=>Value::text(""),
   "Game::ActivateSceneLens"=>Value::Void,
   "ScriptInterface::HideBriefing"=>{self.recap=false;Value::Void},
   "ScriptInterface::HideTips"=>{self.hint=None;Value::Void},
   "ScriptInterface::IsMessageTickerOpen"=>truth(!self.messages.is_empty()||self.reading),
   "ScriptInterface::IsTutorialMessageOpen"=>truth(self.instruction.is_some()),
   "ScriptInterface::GetMousePos"=>{let [x,y]=self.mouse;hand(args,[x,y,0.0],&mut self.handed)},
   "Camera::GetMinCamPitch"=>Value::Float(CAMERA.0),
   "Camera::GetMaxCamPitch"=>Value::Float(CAMERA.1),
   "Camera::SetCameraRotationTo"=>{
    let view=self.film.view;
    let [yaw,pitch,lasts]=[(0,view.yaw.into()),(1,view.pitch.into()),(2,0.0)].map(|(i,now)|args.get(i).map_or(now,Value::float));
    if yaw.is_finite()&&pitch.is_finite() {
     let to=View{yaw:yaw as f32,pitch:pitch as f32,..view};
     if lasts>0.0{self.film.fly(to,lasts,self.seconds);}else{self.film.jump(to);}
    }
    Value::Void
   },
   // It looks at the same place from so far away.
   "Camera::ZoomInTo"=>{
    let (view,far)=(self.film.view,args.first().map_or(0.0,Value::float));
    let ground=self.floor_height(view.eye[0].into(),view.eye[1].into()).unwrap_or(0.0);
    let (up,pitch)=(f64::from(view.eye[2])-ground,f64::from(view.pitch).clamp(CAMERA.0,CAMERA.1).to_radians());
    let ahead=up/pitch.tan();
    let yaw=f64::from(view.yaw).to_radians();
    let aim=[f64::from(view.eye[0])+ahead*yaw.cos(),f64::from(view.eye[1])+ahead*yaw.sin(),ground];
    if far>0.0{self.film.fly(crate::film::above(aim,far*pitch.sin(),view.yaw.into(),pitch.to_degrees()),ZOOMS,self.seconds);}
    Value::Void
   },
   "Input::GetFloorPos"=>{let at=self.command_pos;hand(args,at,&mut self.handed)},
   "Audio::StopSoundtrack"=>{self.music=None;Value::Void},
   "Mission::StopCountDown"=>{self.countdown=None;Value::Void},
   "Camera::IsCameraTransitioning"=>truth(self.film.flies()),
   "Game::CollectObstaclesOnPath"=>{
    let lines:Vec<&Vec<[f64;3]>>=self.paths.iter().filter(|path|path.0.eq_ignore_ascii_case(&text(0))).map(|path|&path.1).collect();
    let hit:Vec<u64>=self.things().filter(|thing|matches!(thing.kind,OBJECT|PERSON|VEHICLE)&&!thing.hidden&&!thing.seated()&&!thing.passable
     &&lines.iter().any(|line|nearest(line,thing.position).is_some_and(|(_,spot)|(spot[0]-thing.position[0]).hypot(spot[1]-thing.position[1])<radius(thing.kind)))).map(|thing|thing.id).collect();
    if let Some(Value::List(out))=args.get(1){*out.borrow_mut()=hit.iter().copied().map(handle).collect();}
    truth(!hit.is_empty())
   },
   "Game::LoadMap"=>{self.onward=self.root.as_ref().and_then(|root|assets::resolve_game_ref(root,&text(0)));Value::Void},
   "Game::GetLastTickDuration"=>Value::Float(self.tick),
   "Game::ShowObjects"=>{
    if let Some(Value::List(all))=args.first(){for id in all.borrow().iter().filter_map(|thing|id_of(Some(thing))).collect::<Vec<_>>(){self.method(id,"Show",&[]);}}
    Value::Void
   },
   "Game::IsSquadInVirtualObject"=>truth(self.things().any(|thing|thing.kind&args.get(1).map_or(PERSON|VEHICLE,Value::int)!=0&&!thing.hidden&&!thing.seated()&&self.side(thing)==SQUAD&&self.within(&text(0),thing.position))),
   "Game::IsParamedicWithInjuredInSelection"=>{
    let all=self.selected.clone();
    truth(all.into_iter().any(|id|self.cargo(id).is_some()&&self.method(id,"IsParamedicTeam",&[]).is_some_and(|team|team.truth())))
   },
   "Game::GetFirefighters"|"Game::GetDoctors"|"Game::GetParamedics"=>{
    let starts=match name{"Game::GetDoctors"=>"doctor","Game::GetParamedics"=>"paramedic",_=>"firefighter"};
    listed(self.things().filter(|thing|thing.kind==PERSON&&self.side(thing)==SQUAD&&thing.trade().starts_with(starts)).map(|thing|thing.id))
   },
   "Game::ExistsFreeVehicle"=>{
    let [kind,seats,beds]=[0,1,2].map(|i|args.get(i).map_or(0,Value::int));
    let all:Vec<u64>=self.things().filter(|thing|thing.kind==VEHICLE&&thing.visible()&&self.side(thing)==SQUAD).map(|thing|thing.id).collect();
    truth(all.into_iter().any(|id|[("GetVehicleType",kind),("GetFreePassengers",seats),("GetFreeTransports",beds)].into_iter()
     .all(|(ask,wanted)|self.method(id,ask,&[]).is_some_and(|found|if ask=="GetVehicleType"{found.int()==wanted}else{found.int()>=wanted}))))
   },
   // shortcut: things are as wide as their kind; take the box of the model once a script has to tell a near miss from a hit.
   "Game::GetPotentialCollisions"=>{
    let thing=self.thing(id_of(args.first())?)?;
    let (far,kinds)=(args.get(2).map_or(0.0,Value::float),args.get(3).map_or(PERSON|VEHICLE,Value::int));
    let hit:Vec<u64>=self.things().filter(|other|other.id!=thing.id&&other.kind&kinds!=0&&!other.hidden&&!other.seated()
     &&distance(other.position,thing.position)<radius(thing.kind)+radius(other.kind)+far).map(|other|other.id).collect();
    if let Some(Value::List(out))=args.get(1){*out.borrow_mut()=hit.iter().copied().map(handle).collect();}
    truth(!hit.is_empty())
   },
   "Game::PlayEmitter"=>{
    let at=args.get(1).and_then(Value::as_vector)?;
    let now=self.seconds;
    self.puffs.retain(|puff|now-puff.since<EXPLOSION);
    self.puffs.push(Puff{name:text(0),at,since:now});
    Value::Void
   },
   "Audio::PlaySample3DAndReplace"=>{
    let rest:Vec<Value>=args.iter().enumerate().filter(|(i,_)|*i!=1).map(|(_,arg)|arg.clone()).collect();
    return self.global("Audio::PlaySample3D",&rest);
   },
   "ScriptInterface::ShowMessageTickerTextForAll"=>{self.messages.push(text(0));Value::Void},
   "Camera::GetDirection"=>{
    let (yaw,pitch)=(f64::from(self.film.view.yaw).to_radians(),f64::from(self.film.view.pitch).to_radians());
    hand(args,[yaw.cos()*pitch.cos(),yaw.sin()*pitch.cos(),-pitch.sin()],&mut self.handed)
   },
   "Camera::LookAtPoint"=>{let at=args.first().and_then(Value::as_vector)?;self.film.follow(0,at,true);Value::Void},
   // Only a scene that shook the camera itself turns that off.
   "Camera::SetShakingEnabled"=>{if !args.first().is_none_or(Value::truth){self.film.shake(0.0,0.0,self.seconds);}Value::Void},
   "Mission::PauseTimer"|"Mission::ResumeTimer"=>{
    let (now,pauses)=(self.seconds,name=="Mission::PauseTimer");
    for timer in self.timers.iter_mut().filter(|timer|timer.name.eq_ignore_ascii_case(&text(0))&&timer.held.is_some()!=pauses) {
     if pauses{(timer.held,timer.due)=(Some(timer.due-now),f64::MAX);}else if let Some(left)=timer.held.take(){timer.due=now+left;}
    }
    Value::Void
   },
   _=>return None,
  })
 }
 pub(super) fn more_of_thing(&mut self,id:u64,name:&str,args:&[Value])->Option<Value>{
  let text=|i:usize|args.get(i).map(Value::to_text).unwrap_or_default();
  let other=id_of(args.first());
  match name {
   "HasFireChilds"=>return Some(truth(!self.fire_places(id).is_empty())),
   "SetFireObjectBurning"=>{
    let place=self.fire_places(id).iter().position(|place|place.name.eq_ignore_ascii_case(&text(0)))?;
    return self.fire(id,place,"Burn",&[]);
   },
   "GetInhouseFires"=>{
    let fires:Vec<Value>=self.fire_places(id).iter().enumerate().filter(|(_,place)|place.inside).map(|(at,_)|Value::Native(Rc::from("Fire"),id*FIRES+at as u64)).collect();
    if let Some(Value::List(out))=args.first(){*out.borrow_mut()=fires;}
    return Some(Value::Void);
   },
   // It is pushed away from by what lies about loose, as by a blast.
   "AddExplosionForceField"=>{
    let at=self.thing(id)?.position;
    self.throw(id,at,FIELD.0,FIELD.1);
    return Some(Value::Void);
   },
   // The transport plane of the tutorial keeps them until it is told to let them out.
   "AddSquad"=>{
    if let Some(who)=other.filter(|&who|self.thing(who).is_some_and(|who|who.kind==PERSON)){self.board(who,id,true);}
    return Some(Value::Void);
   },
   "PushActionUnloadTransEvac"=>{
    let first=args.first().map_or(NEW_LIST,Value::int);
    for (n,who) in self.thing(id)?.passengers.clone().into_iter().enumerate() {
     self.push(who,first,Action::Wait(n as f32));
     self.push(who,APPEND,Action::Board(id,false));
    }
    return Some(Value::Void);
   },
   "HasHadContact"=>{
    let all=[handle(id),Value::List(Rc::new(Vec::new().into())),Value::Float(0.0),Value::Int(OBJECT|PERSON|VEHICLE)];
    return self.global("Game::GetPotentialCollisions",&all);
   },
   // All its flags in one number: those of its prototype, and what scripts made of them.
   "GetFlags"=>{
    let thing=self.thing(id)?;
    let (said,marks,prototype)=(thing.flags.clone(),thing.marks,thing.prototype.clone());
    let own=marks.unwrap_or_else(||self.prototype(&prototype).flags);
    return Some(Value::Int(said.into_iter().fold(own,|all,(flag,on)|if on{all|flag}else{all&!flag})));
   },
   // The height of the ground below a place, which it puts where the script has its third number.
   "ComputePlacement"=>{
    let [x,y,z]=[0,1,2].map(|i|args.get(i).map_or(0.0,Value::float));
    self.handed=Some([x,y,self.floor_height(x,y).unwrap_or(z)].map(Value::Float).to_vec());
    return Some(Value::Void);
   },
   "PushActionLiftDown"=>{
    let [by,pace]=[1,2].map(|i|args.get(i).map_or(0.0,Value::float));
    self.push(id,args.first().map_or(APPEND,Value::int),Action::Slide{by,pace:pace.abs().max(1.0)});
    return Some(Value::Void);
   },
   "IsJumppad"=>return Some(truth(self.thing(id)?.kind==OBJECT&&self.marked(id,HAS_CUSHION))),
   "IsRoadblock"=>return Some(truth(self.thing(id)?.kind==OBJECT&&self.marked(id,HAS_ROADBLOCK))),
   // shortcut: doors between the rooms of a house are not told apart and are never locked.
   "IsDoor"|"IsDoorLocked"=>{
    let door=args.first().map_or(0,Value::int);
    let way=self.method(id,"GetEntranceDoorID",&[])?.int();
    return Some(truth(door!=0&&door==way&&(name=="IsDoor"||self.marked(id,LOCKED))));
   },
   "GetDoorPosition"=>return self.entrance(id,args.get(1).is_none_or(Value::truth),THRESHOLD).map(Value::vector),
   "CheckExtinguishDistance"=>{
    let (at,to)=(self.thing(id)?,self.thing(other?)?);
    return Some(truth(distance(at.position,to.position)<=REACH[usize::from(at.kind==PERSON)]));
   },
   "IsPoliceSquadInRange"|"IsSquadCarInRange"=>{
    let (at,range,police)=(self.thing(id)?.position,args.first().map_or(0.0,Value::float),name=="IsPoliceSquadInRange");
    return Some(truth(self.things().any(|thing|thing.id!=id&&if police{matches!(thing.kind,PERSON|VEHICLE)&&thing.prototype.to_lowercase().contains("police")}else{thing.kind==VEHICLE}
     &&!thing.hidden&&!thing.seated()&&self.side(thing)==SQUAD&&(thing.position[0]-at[0]).hypot(thing.position[1]-at[1])<=range)));
   },
   "GetObjectsWithNameInRange"=>{
    let (at,range,kinds)=(self.thing(id)?.position,args.first().map_or(0.0,Value::float),args.get(2).map_or(!0,Value::int));
    return Some(listed(self.things().filter(|thing|thing.kind&kinds!=0&&thing.name.eq_ignore_ascii_case(&text(1))&&(thing.position[0]-at[0]).hypot(thing.position[1]-at[1])<=range).map(|thing|thing.id)));
   },
   // Puts a thing in somebody's hand, or with `false` takes it out again. It is the model in the hand that shows it from then on.
   "SetObjectToEquipmentLocation"=>{
    let what=other.filter(|&what|self.thing(what).is_some())?;
    let holds=args.get(1).is_none_or(Value::truth);
    let model=self.method(what,"GetModelFileName",&[])?.to_text();
    self.thing_mut(id)?.held=if holds{model}else{String::new()};
    self.thing_mut(what)?.hidden=true;
    self.changes.push(Change::Hidden(what));
    return Some(truth(true));
   },
   // A corner of the box around it. The mods take 0, 1 and 2 for the corners from front left round to the back and add 4 for those above.
   // shortcut: which corner has which number is a guess from the two mods that park by them; compare once the original can be asked.
   "GetOrientedBBoxPoint"=>{
    let (corner,prototype)=(args.first().map_or(0,Value::int),self.thing(id)?.prototype.clone());
    let [rear,right,front,left]=self.extent(&prototype).unwrap_or([-BODY,-BODY,BODY,BODY]);
    let [x,y]=[[front,left],[rear,left],[rear,right],[front,right]][corner.rem_euclid(4) as usize];
    let thing=self.thing(id)?;
    let up=if corner&4==0{0.0}else{TALL};
    let at=world(thing.position,&thing.rotation,[x as f32,y as f32,up]);
    return Some(hand(&args[1..],at,&mut self.handed));
   },
   "IsTriggering"=>{let at=self.thing(id)?.position;return Some(truth(self.triggers.iter().any(|trigger|trigger.area.name.eq_ignore_ascii_case(&text(0))&&trigger.area.contains(at.map(|v|v as f32)))));},
   // Turns it to face that way, on the ground it stands on.
   "SetLookatDir"=>{
    let [x,y,_]=args.first().and_then(Value::as_vector)?;
    let long=x.hypot(y);
    if long>0.0 {
     let (x,y)=(x/long,y/long);
     self.thing_mut(id)?.rotation=[x,-y,0.0,y,x,0.0,0.0,0.0,1.0];
     self.changes.push(Change::Moved(id));
    }
    return Some(Value::Void);
   },
   "EnableChild"|"DisableChild"=>return self.method(id,"SetChildEnabled",&[Value::text(&text(0)),truth(name=="EnableChild")]),
   "PutObjectInRightHand"=>return self.method(id,"SetEquipment",args),
   "PushActionFlyToLanding"=>{
    let all=[args.first()?.clone(),args.get(1)?.clone(),Value::Int(1)];
    return self.method(id,"PushActionFlyTo",&all);
   },
   "PushActionExamineVehicle"=>{
    self.push(id,args.first().map_or(APPEND,Value::int),Action::Work{name:"EActionExamineVehicle",target:id_of(args.get(1))?,left:EXAMINING});
    return Some(Value::Void);
   },
   // The bulldozer drives what lies there into the ground.
   "PushActionPlanate"=>{
    self.push(id,args.first().map_or(APPEND,Value::int),Action::Work{name:PLANATE,target:id_of(args.get(1))?,left:SHOVELING});
    return Some(Value::Void);
   },
   "PauseParticleEffectChild"=>return self.method(id,"SetChildEnabled",&[Value::text(&text(0)),truth(false)]),
   "IsDriveByShooting"=>return Some(truth(self.freeplay.runs_amok(id))),
   "ShootOutOfGetawayCar"=>{let thing=self.thing_mut(id)?;(thing.favours,thing.holds_fire)=(other,false);return Some(Value::Void);},
   "RemoveRouterObject"=>return self.method(id,"RemoveFromRouter",args),
   "EnablePhysics"=>return self.method(id,"EnablePhysicsSimulation",args),
   "DisablePhysics"=>return self.method(id,"FreezePhysics",args),
   "GetBoundingRadius"=>return self.method(id,"GetBoundingRadiusXY",args),
   "SetCurrentPathSpeed"=>return self.method(id,"SetSpeed",args),
   "GetCurrentPathSpeed"=>{
    let thing=self.thing(id)?;
    return Some(Value::Float(thing.speed.or_else(||Some(self.courses.get(thing.path?.0)?.1.into())).unwrap_or(0.0)));
   },
   "GetDestination"=>{let to=self.goal(id).or_else(||Some(self.thing(id)?.position))?;return Some(hand(args,to,&mut self.handed));},
   "CheckCollision"=>{
    let at=args.first().and_then(Value::as_vector)?;
    return Some(truth(self.things().any(|thing|thing.id!=id&&thing.kind&(OBJECT|VEHICLE)!=0&&!thing.hidden&&!thing.passable&&(thing.position[0]-at[0]).hypot(thing.position[1]-at[1])<radius(thing.kind))));
   },
   // Its way is looked for anew from where it is.
   "PushActionRedirectCar"=>{if let Some(to)=self.goal(id){self.push(id,args.first().map_or(NEW_LIST,Value::int),Action::Move{to,going:false});}return Some(Value::Void);},
   "PushActionMoveFollow"=>{
    let target=id_of(args.get(1)).filter(|&target|self.thing(target).is_some())?;
    // One mod gives no distances, as a negative one.
    let near=args.get(3).or(args.get(2)).map_or(0.0,Value::float);
    self.push(id,args.first().map_or(APPEND,Value::int),Action::Follow{target,near:if near>0.0{near}else{APART}});
    return Some(Value::Void);
   },
   // shortcut: a jump is a straight way over the edge, without an animation of its own.
   "PushActionJump"=>{
    let to=args.get(1).and_then(Value::as_vector)?;
    self.push(id,args.first().map_or(APPEND,Value::int),Action::Move{to,going:false});
    return Some(Value::Void);
   },
   "PushActionDogDig"=>{self.push(id,args.first().map_or(APPEND,Value::int),Action::Wait(args.get(1).map_or(0.0,Value::float) as f32));return Some(Value::Void);},
   // Mission 11 takes it from here: it hears of this before it happens, without a house as its target, and sends the people out itself.
   "PushActionEvacuate"=>{
    self.push_asked(id,args.first().map_or(APPEND,Value::int),"EActionEvacuate",id_of(args.get(1)).unwrap_or(u64::MAX),0.0,Action::Wait(0.0));
    return Some(Value::Void);
   },
   _=>{},
  }
  if name=="GetModelFileName" {
   let thing=self.thing(id)?;
   if let Some(file)=&thing.remade{return Some(Value::text(file));}
   let prototype=thing.prototype.clone();
   return Some(Value::text(&self.prototype(&prototype).model));
  }
  let now=self.seconds;
  let thing=self.thing_mut(id)?;
  let (position,rotation)=(thing.position,thing.rotation);
  Some(match name {
   "IsOpen"=>truth(thing.bare),
   // Whether those in a getaway car shoot at the squad out of its windows, and that one of them has a rifle for it.
   "SetAutoShoot"=>{thing.holds_fire=!args.first().is_none_or(Value::truth);Value::Void},
   "AddRifleToGetawayCar"=>{thing.equipment=RIFLE;Value::Void},
   "DisableAllCommands"=>{thing.disabled=thing.commands.iter().map(|command|command.to_lowercase()).collect();Value::Void},
   "Revive"=>{
    (thing.hurt,thing.dead,thing.lapsed,thing.life)=(None,false,None,WHOLE);
    thing.animation.clear();
    self.changes.push(Change::Child(id));
    Value::Void
   },
   "IsCompletelyBurning"=>truth(!thing.fires.is_empty()&&thing.fires.iter().all(|fire|fire.0)),
   "GetContainerObjectID"=>Value::Int(thing.inside.or(thing.carrier).or(thing.house).map_or(0,|inside|inside as i64)),
   "ToggleFlag"=>{let flag=args.first().map_or(0,Value::int);let on=thing.flags.get(&flag)==Some(&true);thing.flags.insert(flag,!on);Value::Void},
   "SetSirenFile"=>{thing.siren=args.first().map(Value::to_text);let before=std::mem::take(&mut thing.wail);self.sounds.remove(&before);Value::Void},
   "SetWaterStreamEndWidth"=>{thing.spread=args.first().map(Value::float);Value::Void},
   "GetWaterStreamEndWidth"=>Value::Float(thing.spread.unwrap_or(1.0)),
   "SetAutoHealDistance"=>{thing.tends=args.first().map(Value::float);Value::Void},
   "StopAnimation"=>{thing.animation.clear();self.changes.push(Change::Child(id));Value::Void},
   "SetAnimationTime"=>{thing.posed=now-args.first().map_or(0.0,Value::float);Value::Void},
   "IsComatose"=>truth(thing.lapsed.is_some()&&!thing.dead),
   "IsWoundedSquad"=>truth(thing.role==SQUAD&&thing.kind==PERSON&&thing.hurt.is_some()&&!thing.dead),
   "IsDoctor"=>truth(thing.trade().starts_with("doctor")),
   "IsFireFighterABC"=>truth(thing.trade().starts_with("firefighterabc")),
   "IsRescueDogLeader"=>truth(thing.trade().starts_with("leaderrescuedog")),
   "IsPolarBear"=>truth(thing.trade().starts_with("polarbear")),
   "IsBridge"=>truth(crate::world::is_deck(&thing.prototype.to_lowercase())),
   "IsForwardOnPath"=>truth(thing.path.is_some_and(|path|path.1)),
   "SetEnergy" if thing.kind==VEHICLE=>{thing.health=args.first().map_or(0.0,Value::float).clamp(0.0,thing.strength);Value::Void},
   "Destroy"=>{(thing.burnt,thing.health)=(BURNT,0.0);self.changes.push(Change::Child(id));Value::Void},
   "GetMedicalLifeGain"=>Value::Float(thing.gain.unwrap_or(HEALING)),
   "GetSmokeLevelDuration"=>Value::Float(thing.smoulder),
   "GetDisableGangsterSymbol"=>truth(thing.unmarked),
   // How good the crew is. Scripts hand it on when they swap one person for another, and nothing else here goes by it.
   "SetUpgradeLevel"=>{thing.upgrade=args.first().map_or(0,Value::int);Value::Void},
   "GetUpgradeLevel"=>Value::Int(thing.upgrade),
   "GetChildID"=>Value::Int(args.first().map_or(0,Value::int)),
   "GetNumTrainWaggons"=>Value::Int(thing.waggons.len() as i64),
   "RemoveTrainWaggon"=>{thing.waggons.retain(|waggon|Some(waggon.0)!=other);Value::Void},
   // The way it faces. With places for the numbers they go there, without it is the answer.
   "GetLookatDir"=>{
    let ahead=[rotation[0],rotation[3],rotation[6]];
    if args.is_empty(){Value::vector(ahead)}else{hand(args,ahead,&mut self.handed)}
   },
   "RelativeToWorldPosition"=>Value::vector(world(position,&rotation,args.first().and_then(Value::as_vector)?.map(|v|v as f32))),
   "GetOBBCollision"=>truth(true),
   "HasPhysicsCollision"=>truth(false),
   // What these change is not shown here, or needs no help: a hose finds its own connector, a house opens by who is in it.
   "PushActionCheckFreeConnector"|"UpdateOpenCloseState"|"SetDoorCollision"|"SetTraceAccuracy_NoCollision"|"SetTraceAccuracy_Polygons"|"ActivateOBBCollision"|"SetCeilingCollision"|"SetIgnoreUserData"|"CloseDoor"|"SetMaxLife"
   // The box around it is for those who write scripts, its lamps go with its doors, and a dog finds whoever lies hurt.
   |"DisableCollisionResponse"|"DrawOrientedBBox"|"SetLightEnabled"|"SetFoundByDog"|"SetTerrain"|"SetEffect"|"SetCollisionResponseByForces"|"EnableOnContactCallback"=>Value::Void,
   _=>return None,
  })
 }
 pub(super) fn puffs(&self)->impl Iterator<Item=(u64,&str,[f64;3],[f64;9],f64)>{
  self.puffs.iter().enumerate().map(|(at,puff)|(PUFFS+at as u64,puff.name.as_str(),puff.at,[1.0,0.0,0.0,0.0,1.0,0.0,0.0,0.0,1.0],self.seconds-puff.since)).filter(|puff|puff.4<EXPLOSION)
 }
}
impl Thing {
 /// What a person is by trade, as the file of its prototype begins.
 fn trade(&self)->String{if self.kind==PERSON{file_stem(&self.prototype).to_lowercase()}else{String::new()}}
}
#[cfg(test)]
mod tests {
 use super::*;
 fn stage()->Stage{
  let mut stage=Stage::default();
  let at=|x:f64|[x,0.0,0.0];
  stage.add(Thing::new(1,"Doc","mod:Prototypes/Persons/doctor01.e4p",PERSON,at(0.0)));
  stage.add(Thing::new(2,"Crew","mod:Prototypes/Persons/firefighterabc01.e4p",PERSON,at(300.0)));
  stage.add(Thing::new(3,"Car","mod:Prototypes/Vehicles/police_car.e4p",VEHICLE,at(500.0)));
  for id in [1,2]{stage.thing_mut(id).unwrap().role=SQUAD;}
  let police=VEHICLE_TYPES.iter().find(|kind|kind.0.starts_with("VT_POLICE_")).unwrap().1;
  stage.prototypes.insert("mod:Prototypes/Vehicles/police_car.e4p".into(),Prototype{kind:police,..Default::default()});
  stage
 }
 #[test] fn scripts_ask_who_somebody_is_and_who_is_near(){
  let mut stage=stage();
  let yes=|stage:&mut Stage,id:u64,name:&str,args:&[Value]|stage.method(id,name,args).unwrap().truth();
  assert_eq!(["IsDoctor","IsFireFighterABC","IsRescueDogLeader","IsWoundedSquad"].map(|name|yes(&mut stage,1,name,&[])),[true,false,false,false]);
  stage.thing_mut(1).unwrap().hurt=Some(1);
  assert!(yes(&mut stage,1,"IsWoundedSquad",&[])&&!yes(&mut stage,1,"IsComatose",&[]));
  assert_eq!([400.0,600.0].map(|range|yes(&mut stage,1,"IsPoliceSquadInRange",&[Value::Float(range)])),[false,true]);
  let Some(Value::List(crew))=stage.global("Game::GetFirefighters",&[]) else{panic!()};
  assert_eq!(crew.borrow().iter().filter_map(|one|id_of(Some(one))).collect::<Vec<_>>(),[2]);
  let out=Value::List(Rc::new(Vec::new().into()));
  assert!(!stage.global("Game::GetPotentialCollisions",&[handle(1),out.clone(),Value::Float(0.0),Value::Int(VEHICLE)]).unwrap().truth());
  assert!(stage.global("Game::GetPotentialCollisions",&[handle(1),out,Value::Float(400.0),Value::Int(VEHICLE)]).unwrap().truth());
 }
 #[test] fn a_rope_lets_somebody_down_and_flags_read_as_one_number(){
  let mut scripts=Scripts::new(stage());
  let stage=scripts.stage();
  stage.thing_mut(1).unwrap().position[2]=700.0;
  stage.method(1,"PushActionLiftDown",&[Value::Int(APPEND),Value::Float(-700.0),Value::Float(300.0),truth(true)]);
  scripts.step(1.0);
  assert_eq!(scripts.stage().thing(1).unwrap().position[2],400.0);
  scripts.step(2.0);
  let stage=scripts.stage();
  assert_eq!((stage.thing(1).unwrap().position[2],stage.thing(1).unwrap().actions.len()),(0.0,0));
  for (name,flags) in [("SetFlags",8448),("SetFlags",4),("ClearFlags",4)]{stage.method(1,name,&[Value::Int(flags)]);}
  assert_eq!(stage.method(1,"GetFlags",&[]).unwrap().int(),8448);
  stage.thing_mut(3).unwrap().blue=true;
  stage.method(3,"SetSirenFile",&[Value::text("mod:Audio/own.wav")]);
  assert_eq!(stage.thing(3).unwrap().siren.as_deref(),Some("mod:Audio/own.wav"));
  for (call,shut) in [("ScriptInterface::HideRadar",true),("ScriptInterface::ShowRadar",false)]{stage.global(call,&[]);assert_eq!(stage.desk.shut("radar"),shut);}
  for (on,shut) in [(1,true),(0,false)]{stage.global("ScriptInterface::DisableRadar",&[Value::Int(on)]);assert_eq!(stage.desk.shut("radar"),shut);}
 }
 #[test] fn scripts_shut_spawn_points_and_hand_in_whom_they_lead(){
  let mut stage=stage();
  stage.spawns=vec![("Ship".into(),[5.0,6.0,7.0]),("car".into(),[0.0;3])];
  let list=stage.construct("ActorList",&[Value::Int(SPAWN)]).unwrap();
  let Value::List(all)=&list else{panic!()};
  assert_eq!(all.borrow().len(),2);
  let Some(Value::List(ships))=stage.construct("SpawnPointList",&[Value::text("ship")]) else{panic!()};
  let ship=ships.borrow()[0].clone();
  assert_eq!(stage.call(Some(&ship),"GetPosition",&[]).unwrap().as_vector(),Some([5.0,6.0,7.0]));
  stage.call(Some(&ship),"SetEnabled",&[truth(false)]);
  assert_eq!([0,1].map(|n|stage.rests(n)),[true,false]);
  stage.link(1,2);
  stage.method(1,"PushActionPutInBase",&[Value::Int(NEW_LIST)]);
  let mut scripts=Scripts::new(stage);
  for _ in 0..3{scripts.step(0.1);}
  assert!(scripts.stage().thing(2).is_none_or(|thing|thing.gone)&&scripts.stage().thing(1).unwrap().leads.is_none());
 }
 #[test] fn a_script_goes_on_with_a_map_that_is_there(){
  let root=std::env::temp_dir().join(format!("openem4-onward-{}",std::process::id()));
  std::fs::create_dir_all(root.join("Maps")).unwrap();
  std::fs::write(root.join("Maps/City.e4m"),"").unwrap();
  let mut stage=Stage{root:Some(root.clone()),..Default::default()};
  stage.more_of_game("Game::LoadMap",&[Value::text("mod:Maps/Nowhere.e4m")]);
  assert_eq!(stage.onward,None);
  stage.more_of_game("Game::LoadMap",&[Value::text("mod:Maps/City.e4m")]);
  assert!(stage.onward.is_some_and(|map|map.ends_with("City.e4m")));
  std::fs::remove_dir_all(root).unwrap();
 }
 #[test] fn a_timer_that_was_stopped_runs_on_with_what_it_had_left(){
  let mut stage=stage();
  let name=[Value::text("T"),Value::Float(10.0)];
  stage.global("Mission::StartSingleTimer",&name);
  stage.seconds=4.0;
  stage.global("Mission::PauseTimer",&name);
  stage.seconds=100.0;
  // Stopping it twice takes nothing away.
  stage.global("Mission::PauseTimer",&name);
  assert!(stage.timers[0].due>1e9);
  stage.global("Mission::ResumeTimer",&name);
  assert_eq!(stage.timers[0].due,106.0);
 }
 #[test] fn a_puff_shows_for_a_while_where_a_script_put_it(){
  let mut stage=stage();
  stage.seconds=5.0;
  stage.global("Game::PlayEmitter",&[Value::text("smoke01"),Value::vector([1.0,2.0,3.0])]);
  stage.seconds=7.0;
  assert_eq!(stage.effects().iter().map(|effect|(effect.1,effect.2,effect.4)).collect::<Vec<_>>(),[("smoke01",[1.0,2.0,3.0],2.0)]);
  stage.seconds=5.0+EXPLOSION;
  assert!(stage.effects().is_empty());
 }
 #[test] fn places_and_directions_follow_how_a_thing_stands(){
  let mut stage=stage();
  stage.thing_mut(3).unwrap().rotation=[0.0,-1.0,0.0,1.0,0.0,0.0,0.0,0.0,1.0];
  let found=|stage:&mut Stage,name:&str,args:&[Value]|stage.method(3,name,args).unwrap().as_vector().unwrap().map(f64::round);
  assert_eq!(found(&mut stage,"GetLookatDir",&[]),[0.0,1.0,0.0]);
  assert_eq!(found(&mut stage,"RelativeToWorldPosition",&[Value::vector([100.0,0.0,0.0])]),[500.0,100.0,0.0]);
 }
}
