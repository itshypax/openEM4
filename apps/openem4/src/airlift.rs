//! The transport plane some missions of the campaign begin with. The player fills it with persons and vehicles for a fixed sum
//! before the map opens, and has nobody else there.
use std::{path::{Path,PathBuf},time::{Duration,Instant}};
use egui::{pos2,vec2,Color32,Rect};
use crate::{assets::{self,UnitSpec},hud::FLEETS,skin::{Click,Show,Skin}};

/// How many persons and how many vehicles it takes.
const SEATS:usize=12;
const BAYS:usize=8;
/// How long the player sees that there is no money or room for somebody.
const REFUSED:Duration=Duration::from_millis(1200);
/// The window of the game in its file: its corner there, its size and that of the whole screen it is drawn for.
const WINDOW:[egui::Vec2;3]=[vec2(150.0,30.0),vec2(640.0,680.0),vec2(1024.0,768.0)];

/// Who can come along on a mission, the vehicles first.
#[derive(Clone,Debug,PartialEq)]
pub struct Freight{pub units:Vec<UnitSpec>,vehicles:usize,pub budget:i64,
 /// What the game has on board before the player changes it.
 // shortcut: that the counts of `Specs/transaid.xml` mean this, and -1 that there is none, is a guess; watch the game for it.
 pub usual:Vec<String>}
impl Freight {
 #[cfg(test)]
 pub fn new(mut units:Vec<UnitSpec>,persons:Vec<UnitSpec>,budget:i64)->Freight{
  let vehicles=units.len();
  units.extend(persons);
  Freight{units,vehicles,budget,usual:Vec::new()}
 }
 /// What there is for the mission of a map, or nothing if it has no plane.
 pub fn of(map:&Path)->Option<Freight>{
  let root=assets::data_root(map).ok()?;
  let mission=assets::mission(&root,&assets::map_name(map))?;
  let budget=mission.airlift?.into();
  let counts=assets::airlift_counts(&root,mission.index);
  let count=|unit:&UnitSpec|counts.iter().find(|(name,_)|unit.name.eq_ignore_ascii_case(name)).map_or(0,|known|known.1);
  let there=|units:Vec<UnitSpec>|units.into_iter().filter(|unit|count(unit)>=0).collect::<Vec<_>>();
  let mut units=there(assets::mission_units(&root,mission.index));
  let vehicles=units.len();
  units.extend(there(assets::mission_persons(&root,mission.index)));
  let usual=units.iter().flat_map(|unit|std::iter::repeat(unit.name.clone()).take(count(unit).max(0) as usize)).collect();
  Some(Freight{units,vehicles,budget,usual})
 }
 pub fn vehicle(&self,i:usize)->bool{i<self.vehicles}
}
/// What is on board: for each place the number of a unit.
struct Load{places:[Option<usize>;SEATS+BAYS]}
impl Load {
 fn of(freight:&Freight)->Self{
  let mut load=Load{places:[None;SEATS+BAYS]};
  for name in &freight.usual{if let Some(i)=freight.units.iter().position(|unit|unit.name==*name){let _=load.take(freight,i);}}
  load
 }
 fn cost(&self,freight:&Freight)->i64{self.places.iter().flatten().map(|&i|freight.units[i].price).sum()}
 /// Takes one on board, or says why not.
 fn take(&mut self,freight:&Freight,i:usize)->Result<(),&'static str>{
  let free=if freight.vehicle(i){&mut self.places[SEATS..]}else{&mut self.places[..SEATS]}.iter().position(Option::is_none);
  let Some(free)=free else{return Err(if freight.vehicle(i){"Für weitere Fahrzeuge ist kein Platz."}else{"Für weitere Personen ist kein Platz."})};
  if self.cost(freight)+freight.units[i].price>freight.budget{return Err("Dafür reicht das Budget nicht.");}
  self.places[if freight.vehicle(i){SEATS+free}else{free}]=Some(i);
  Ok(())
 }
}

/// What the player did with the plane.
pub enum Done{Sent(Vec<String>),Back}
/// The window the player loads it in.
pub struct Hold{pub map:PathBuf,skin:Skin,freight:Freight,load:Load,service:usize,first:usize,refused:Option<(&'static str,Instant)>}
impl Hold {
 /// The window for a map, or nothing if its mission has no plane or the window of the game cannot be read.
 pub fn of(map:&Path)->Option<Hold>{
  let freight=Freight::of(map)?;
  let skin=Skin::load(&assets::data_root(map).ok()?);
  skin.dialog("airlift")?;
  let service=SERVICES.into_iter().find(|&fleet|freight.units.iter().any(|unit|unit.group==FLEETS[fleet].0)).unwrap_or(0);
  Some(Hold{map:map.into(),skin,load:Load::of(&freight),freight,service,first:0,refused:None})
 }
 pub fn draw(&mut self,ctx:&egui::Context)->Option<Done>{
  let (freight,skin)=(&self.freight,&self.skin);
  let whole=ctx.screen_rect();
  let scale=(whole.width()/WINDOW[2].x).min(whole.height()/WINDOW[2].y);
  let corner=whole.center()-WINDOW[2]*scale*0.5+WINDOW[0]*scale;
  ctx.layer_painter(egui::LayerId::background()).rect_filled(whole,0.0,Color32::BLACK);
  let most=skin.dialog("airlift").and_then(|dialog|dialog.find("listSquads")).map_or(6,|list|((list.size.y-20.0)/HIGH).floor().max(1.0) as usize);
  let rows:Vec<usize>=(0..freight.units.len()).filter(|&i|freight.units[i].group==FLEETS[self.service].0).collect();
  let last=rows.len().saturating_sub(most);
  let first=self.first.min(last);
  if self.refused.is_some_and(|(_,since)|since.elapsed()>REFUSED){self.refused=None;}
  let refused=self.refused.map(|(why,since)|(why,since.elapsed().as_millis()/200%2==0));
  if refused.is_some(){ctx.request_repaint();}
  let place=|name:&str|{
   let number=|kind:&str|name.strip_prefix(kind).and_then(|n|n.parse::<usize>().ok());
   number("crew").filter(|&seat|seat<SEATS).or_else(||number("vehicle").filter(|&bay|bay<BAYS).map(|bay|SEATS+bay))
  };
  let left=freight.budget-self.load.cost(freight);
  let show=|path:&str|{
   let name=path.rsplit('/').next().unwrap_or(path);
   if let Some(at)=place(name) {
    let Some(unit)=self.load.places[at].map(|i|&freight.units[i]) else{
     // The file has the pictures of empty places only as a style, which the game gives them itself.
     let empty=skin.picture(ctx,if at<SEATS{"mod:UI/Game/Infobar/infoscreen_ico_leer.dds"}else{"mod:UI/Game/TransevacMenu/vehicle_empty.dds"});
     return Show{off:true,pictures:[empty.clone(),empty.clone(),empty],..Show::default()};
    };
    return Show{pictures:skin.button(ctx,&unit.prototype,"icon"),tip:Some(format!("{}\nEin Klick lädt wieder aus.",unit.label)),..Show::default()};
   }
   if let Some(service)=name.strip_prefix("group").and_then(|n|n.parse::<usize>().ok()) {
    return Show{on:SERVICES.get(service)==Some(&self.service),off:!SERVICES.get(service).is_some_and(|&fleet|freight.units.iter().any(|unit|unit.group==FLEETS[fleet].0)),..Show::default()};
   }
   match name {
    "currentBudget"=>Show::text(format!("{} Credits",freight.budget)),
    "remainingBudget"=>Show{tint:refused.filter(|refused|refused.1).map(|_|Color32::RED),..Show::text(format!("{left} Credits"))},
    "info"=>{
     let count=|places:&[Option<usize>]|places.iter().flatten().count();
     Show::text(refused.map_or_else(||format!("{} von {SEATS} Personen, {} von {BAYS} Fahrzeugen",count(&self.load.places[..SEATS]),count(&self.load.places[SEATS..])),|(why,_)|why.into()))
    },
    "btnUp"=>Show{off:first==0,..Show::hidden(last==0)},
    "btnDown"=>Show{off:first==last,..Show::hidden(last==0)},
    "btnSend"=>Show{off:self.load.places.iter().all(Option::is_none),..Show::default()},
    name=>Show::hidden(name=="vehicle"),
   }
  };
  let row=|path:&str|{
   let (i,name)=path.split_once('/').unwrap_or(("",path));
   let Some(unit)=i.parse::<usize>().ok().and_then(|i|freight.units.get(i)) else{return Show::hidden(true)};
   match name {
    "textPrice"=>Show::text(unit.price.to_string()),
    "imgSlots"=>Show{hidden:unit.places[0]==0,pictures:[skin.picture(ctx,&format!("mod:UI/Game/VehicleBrowser/slots_{:02}.dds",unit.places[0].min(6))),None,None],..Show::default()},
    "btnSelect"=>{
     let mut pictures=skin.button(ctx,&unit.prototype,"browser");
     if unit.price>left{pictures=std::array::from_fn(|_|skin.face(ctx,&unit.prototype,"browser","dis").or(pictures[0].clone()));}
     // Without a picture there is the name.
     Show{text:pictures[0].is_none().then(||unit.label.clone()),tip:Some(format!("{}, {} Credits\nEin Klick lädt ein.",unit.label,unit.price)),pictures,..Show::default()}
    },
    _=>Show::hidden(true),
   }
  };
  let (mut picked,mut wheel)=(Vec::new(),0.0);
  let clicks=skin.draw(ctx,"airlift","box",corner,WINDOW[1],scale,&show,|ui,window|{
   let Some((list,element))=window.place("listSquads").zip(window.find("listSquads").and_then(|list|list.find("vehicle"))) else{return};
   let corner=corner+list.min.to_vec2()*scale;
   for (slot,i) in rows.iter().skip(first).take(most).enumerate(){skin.items(ui,&element.inside,corner+vec2(0.0,HIGH*slot as f32)*scale,scale,&format!("{i}/"),&row,&mut picked);}
   if ui.rect_contains_pointer(Rect::from_min_size(pos2(corner.x,corner.y),list.size()*scale)){wheel=ui.input(|input|input.raw_scroll_delta.y);}
  });
  let mut done=None;
  self.first=if wheel>0.0{first.saturating_sub(1)}else if wheel<0.0{(first+1).min(last)}else{first};
  for Click{path,..} in clicks {
   let name=path.rsplit('/').next().unwrap_or(&path);
   if let Some(at)=place(name){self.load.places[at]=None;}
   else if let Some(&service)=name.strip_prefix("group").and_then(|n|n.parse::<usize>().ok()).and_then(|n|SERVICES.get(n)){(self.service,self.first)=(service,0);}
   else{match name {
    "btnUp"=>self.first=first.saturating_sub(most),
    "btnDown"=>self.first=(first+most).min(last),
    "btnSend"=>done=Some(Done::Sent(self.load.places.iter().flatten().map(|&i|self.freight.units[i].name.clone()).collect())),
    _=>{},
   }}
  }
  for Click{path,..} in picked {
   let Some(i)=path.split_once('/').and_then(|(i,_)|i.parse::<usize>().ok()) else{continue};
   self.refused=self.load.take(&self.freight,i).err().map(|why|(why,Instant::now()));
  }
  if ctx.input(|input|input.key_pressed(egui::Key::Escape)){done=Some(Done::Back);}
  done
 }
}
/// How high an entry of the list is.
const HIGH:f32=61.0;
/// The services by the numbers of their buttons, as they stand in `FLEETS`.
const SERVICES:[usize;4]=[0,3,2,1];

#[cfg(test)]
mod tests {
 use super::*;
 #[test] fn the_plane_takes_what_there_is_room_and_money_for(){
  let unit=|name:&str,price|UnitSpec{name:name.into(),price,..UnitSpec::default()};
  let freight=Freight{usual:["RTW","RTW","DOCTOR","NOBODY"].map(String::from).into(),..Freight::new(vec![unit("RTW",100)],vec![unit("DOCTOR",10)],1000)};
  let mut load=Load::of(&freight);
  assert_eq!((load.cost(&freight),load.places[0],load.places[SEATS+1]),(210,Some(1),Some(0)));
  for _ in 2..BAYS{load.take(&freight,0).unwrap();}
  assert!(load.take(&freight,0).unwrap_err().contains("Platz"));
  for _ in 1..SEATS{load.take(&freight,1).unwrap();}
  assert_eq!((load.cost(&freight),load.take(&freight,1).is_err()),(920,true));
  // A place that was freed is filled first, and the sum is never passed.
  load.places[3]=None;
  assert!(load.take(&Freight{budget:919,..freight.clone()},1).unwrap_err().contains("Budget"));
  load.take(&freight,1).unwrap();
  assert_eq!(load.places[3],Some(1));
 }
}
