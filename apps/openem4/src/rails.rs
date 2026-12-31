//! The trains a map runs by itself and the level crossings in their way. The vehicles that have the name of a path are a train on
//! it. The gates, lights and stop lines of crossing 2 are called `railgate_a2_1`, `railgatelight_a2_1` and `railgatearea_a2_1`.
use serde::{Deserialize,Serialize};
use crate::signals::{DARK,RED,YELLOW};
use em4_formats::e4m::Map;
use std::collections::BTreeMap;

/// Map units to a metre; paths give their speed in metres a second.
const METRE:f64=40.0;
/// Seconds from one train to the next where no `TrainCycle` says it, and before the first, which is a guess.
const PAUSE:[f64;2]=[240.0,20.0];
/// Seconds before a train is there at which its crossing turns yellow, and red with the gates going down. Guesses as well.
const WARNING:[f64;2]=[14.0,10.0];
/// How far from the middle of a crossing the middle of a vehicle is while some of it is on the road: these are 32 metres long.
const REACH:f64=1000.0;
/// How far before its path a train that comes anew begins, so that its engine is off the map.
const AWAY:f64=1000.0;

/// A vehicle of a train: how far it is behind the first and beside the path, and its turn against the path.
#[derive(Serialize,Deserialize)]
struct Car {id:u64,behind:f64,beside:f64,height:f64,turn:f64}
#[derive(Serialize,Deserialize)]
struct Train {line:Vec<[f64;2]>,speed:f64,cars:Vec<Car>,at:f64,wait:f64}
/// A level crossing: its gates, its lights, the areas cars wait at, and what the lights show.
#[derive(Debug,Clone,Default,PartialEq,Serialize,Deserialize)]
pub struct Crossing {pub gates:Vec<u64>,pub lights:Vec<u64>,pub areas:Vec<u64>,pub middle:[f64;2],pub shows:u32,/** Its gates stay open and its lights dark. */pub broken:bool}
#[derive(Default,Serialize,Deserialize)]
pub struct Rails {trains:Vec<Train>,pub crossings:Vec<Crossing>,/** Seconds from one train to the next, if the game says so. */pub cycle:Option<f64>}

/// What changed on the rails.
#[derive(Debug,PartialEq)]
pub enum Event {
 /// A vehicle of a train is somewhere else: its place and the angle it is turned to.
 Moved(u64,[f64;3],f64),
 /// A crossing shows something else.
 Crossing(Crossing),
}

/// The number of the crossing in a name such as `railgate_a2_1`.
fn number(name:&str,prefix:&str)->Option<u32>{
 let (start,rest)=name.split_at_checked(prefix.len())?;
 let rest=rest.strip_prefix(|side:char|side.is_ascii_alphabetic())?;
 start.eq_ignore_ascii_case(prefix).then(||rest.split('_').next()?.parse().ok()).flatten()
}
/// The place `at` units along a line, which goes on straight at both of its ends, and the angle it has there.
pub fn along(line:&[[f64;2]],mut at:f64)->([f64;2],f64){
 let last=line.len()-2;
 for i in 0..=last {
  let (a,b)=(line[i],line[i+1]);
  let length=(b[0]-a[0]).hypot(b[1]-a[1]);
  if at<=length||i==last {
   let angle=(b[1]-a[1]).atan2(b[0]-a[0]);
   return ([a[0]+angle.cos()*at,a[1]+angle.sin()*at],angle);
  }
  at-=length;
 }
 unreachable!("the last stretch goes on")
}
/// How far along a line is the point of it that is nearest to `place`, and how far to the left of the line `place` is.
fn onto(line:&[[f64;2]],place:[f64;2])->(f64,f64){
 let (mut before,mut best)=(0.0,(f64::INFINITY,0.0,0.0));
 for pair in line.windows(2) {
  let (a,way)=(pair[0],[pair[1][0]-pair[0][0],pair[1][1]-pair[0][1]]);
  let (length,from)=(way[0].hypot(way[1]),[place[0]-a[0],place[1]-a[1]]);
  let at=((from[0]*way[0]+from[1]*way[1])/length).clamp(0.0,length);
  let away=(from[0]-way[0]/length*at).hypot(from[1]-way[1]/length*at);
  if away<best.0{best=(away,before+at,(way[0]*from[1]-way[1]*from[0])/length);}
  before+=length;
 }
 (best.1,best.2)
}
pub fn length(line:&[[f64;2]])->f64{line.windows(2).map(|p|(p[1][0]-p[0][0]).hypot(p[1][1]-p[0][1])).sum()}

impl Rails {
 pub fn new(map:&Map)->Rails{
  let trains=map.paths.iter().filter_map(|path|{
   let mut line:Vec<[f64;2]>=path.points.iter().map(|p|[p[0].into(),p[1].into()]).collect();
   if path.course==em4_formats::e4m::Course::Backward{line.reverse();}
   line.dedup();
   let named=map.objects.iter().filter(|object|object.kind==8&&!path.name.is_empty()&&object.name.eq_ignore_ascii_case(&path.name));
   let mut cars:Vec<Car>=if line.len()<2||path.speed<=0.0{Vec::new()}else{named.map(|object|{
    let (at,beside)=onto(&line,[object.position[0].into(),object.position[1].into()]);
    let turn=f64::from(object.rotation[3]).atan2(object.rotation[0].into())-along(&line,at).1;
    Car{id:object.id.into(),behind:at,beside,height:object.position[2].into(),turn}
   }).collect()};
   let first=cars.iter().map(|car|car.behind).reduce(f64::max)?;
   for car in &mut cars{car.behind=first-car.behind;}
   Some(Train{line,speed:f64::from(path.speed)*METRE,cars,at:first,wait:PAUSE[1]})
  }).collect();
  let mut found:BTreeMap<u32,(Crossing,usize)>=BTreeMap::new();
  for object in &map.objects {
   if let Some(gate)=number(&object.name,"railgate_") {
    let (crossing,gates)=found.entry(gate).or_default();
    crossing.gates.push(object.id.into());
    for (sum,at) in crossing.middle.iter_mut().zip(object.position){*sum+=f64::from(at);}
    *gates+=1;
   }
   if let Some(light)=number(&object.name,"railgatelight_"){found.entry(light).or_default().0.lights.push(object.id.into());}
  }
  for area in &map.areas {
   if let Some(line)=number(&area.name,"railgatearea_"){found.entry(line).or_default().0.areas.push(area.id.into());}
  }
  let crossings=found.into_values().filter(|(_,gates)|*gates>0).map(|(mut crossing,gates)|{crossing.middle=crossing.middle.map(|sum|sum/gates as f64);crossing}).collect();
  Rails{trains,crossings,cycle:None}
 }
 /// The vehicles of the trains.
 pub fn cars(&self)->impl Iterator<Item=u64>+'_{self.trains.iter().flat_map(|train|train.cars.iter().map(|car|car.id))}
 /// The vehicle in the middle of each train and the first one.
 pub fn middles(&self)->Vec<(u64,u64)>{
  self.trains.iter().filter_map(|train|{
   let mut cars:Vec<&Car>=train.cars.iter().collect();
   cars.sort_by(|a,b|a.behind.total_cmp(&b.behind));
   Some((cars.get(cars.len()/2)?.id,cars.first()?.id))
  }).collect()
 }
 /// The middles of the crossings that are closed.
 pub fn shut(&self)->impl Iterator<Item=[f64;2]>+'_{self.crossings.iter().filter(|crossing|crossing.shows==RED).map(|crossing|crossing.middle)}
 /// Lets the trains drive on and closes the crossings before them.
 pub fn step(&mut self,dt:f64)->Vec<Event>{
  let mut events=Vec::new();
  for train in &mut self.trains {
   train.wait-=dt;
   if train.wait>0.0{continue;}
   train.at+=train.speed*dt;
   if train.at-train.length()>length(&train.line)+AWAY{(train.at,train.wait)=(-AWAY,self.cycle.unwrap_or(PAUSE[0]));}
   for car in &train.cars {
    let ([x,y],angle)=along(&train.line,train.at-car.behind);
    events.push(Event::Moved(car.id,[x-angle.sin()*car.beside,y+angle.cos()*car.beside,car.height],angle+car.turn));
   }
  }
  for crossing in &mut self.crossings {
   let soon=self.trains.iter().filter_map(|train|{
    let (at,beside)=onto(&train.line,crossing.middle);
    let comes=beside.abs()<REACH&&train.at-train.length()<at+REACH;
    comes.then(||train.wait.max(0.0)+(at-REACH-train.at)/train.speed)
   }).fold(f64::INFINITY,f64::min);
   let shows=if crossing.broken{DARK}else if soon<=WARNING[1]{RED}else if soon<=WARNING[0]{YELLOW}else{DARK};
   if std::mem::replace(&mut crossing.shows,shows)!=shows{events.push(Event::Crossing(crossing.clone()));}
  }
  events
 }
}
impl Train {
 fn length(&self)->f64{self.cars.iter().map(|car|car.behind).fold(0.0,f64::max)}
}

#[cfg(test)]
mod tests {
 use super::*;
 use std::collections::HashMap;
 #[test] fn names_tell_the_crossing(){
  assert_eq!(number("Railgate_b12_1","railgate_"),Some(12));
  assert!(["railgatelight_a1_1","railgate_1","gate_a1_1"].iter().all(|name|number(name,"railgate_").is_none()));
 }
 #[test] fn a_line_goes_on_at_both_ends(){
  let line=[[0.0,0.0],[100.0,0.0],[100.0,50.0]];
  assert_eq!(along(&line,-10.0).0,[-10.0,0.0]);
  let ([x,y],angle)=along(&line,170.0);
  assert!((x-100.0).abs()<1e-9&&(y-70.0).abs()<1e-9&&(angle-std::f64::consts::FRAC_PI_2).abs()<1e-9);
  assert_eq!(onto(&line,[40.0,5.0]),(40.0,5.0));
  assert_eq!(onto(&line,[90.0,20.0]),(120.0,10.0));
 }
 #[test] fn a_crossing_is_closed_while_the_train_passes(){
  let car=|id,behind|Car{id,behind,beside:100.0,height:5.0,turn:0.0};
  let mut rails=Rails{cycle:None,
   trains:vec![Train{line:vec![[0.0,0.0],[-30000.0,0.0]],speed:1000.0,cars:vec![car(1,0.0),car(2,1200.0)],at:2000.0,wait:PAUSE[1]}],
   crossings:vec![Crossing{gates:vec![3],middle:[-10000.0,50.0],..Default::default()}],
  };
  let (mut told,mut places)=(Vec::new(),HashMap::new());
  for second in 1..=60 {
   for event in rails.step(1.0) {
    match event{Event::Moved(id,at,_)=>{if second==21{places.insert(id,at);}},Event::Crossing(crossing)=>told.push((second,crossing.shows))}
   }
  }
  // It leaves after 20 seconds and is 8000 units away then: 7 seconds to where the crossing begins.
  assert_eq!(told,[(13,YELLOW),(17,RED),(30,DARK)]);
  // To the left of a train that drives towards negative x is negative y.
  assert_eq!(places[&1].map(f64::round),[-4000.0,-100.0,5.0]);
  assert_eq!(places[&2].map(f64::round),[-2800.0,-100.0,5.0]);
  assert_eq!((rails.trains[0].at,rails.trains[0].wait>0.0),(-AWAY,true));
  assert_eq!(rails.middles(),[(2,1)]);
 }
}
