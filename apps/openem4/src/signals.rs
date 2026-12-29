//! The traffic lights a map switches by itself. Their names tell how: `traffic_2_3_5` is a light of crossing 2 that is green in its
//! third phase, for 5 seconds, and the area `traffic_2_3` is where cars wait for it.
use serde::{Deserialize,Serialize};
use em4_formats::e4m::{Area,Map};
use std::collections::BTreeMap;

/// What a traffic light shows, as the kinds of its lights in the prototype.
pub const DARK:u32=0;
pub const GREEN:u32=5;
pub const YELLOW:u32=6;
pub const RED:u32=7;
/// The terrain of an area cars wait at. Only the traffic keeps out of it, as `terrain.xml` has it.
pub const STOP:&str="TLRed";
/// Seconds of yellow and those in which every way has red, until the next one gets green. Both are guesses.
const CLEARING:[f32;2]=[2.0,1.0];
/// Seconds of green for an area without a light, of which mission 5 has one.
const UNSAID:f32=4.0;

#[derive(Default,Serialize,Deserialize)]
struct Phase {seconds:Option<f32>,lights:Vec<u64>,areas:Vec<u64>,shows:u32}
#[derive(Serialize,Deserialize)]
pub struct Crossing {phases:Vec<Phase>,turn:usize,since:f32,/** Its lights are out, and nobody waits for them. */pub broken:bool}

/// The numbers after `traffic_`. Lights with 0 for their crossing are off.
fn numbers(name:&str)->Option<Vec<u32>>{
 let (start,rest)=name.split_at_checked(8)?;
 let numbers:Vec<u32>=rest.split('_').filter(|part|!part.is_empty()).map(|part|part.trim().parse().ok()).collect::<Option<_>>()?;
 (start.eq_ignore_ascii_case("traffic_")&&numbers.first()!=Some(&0)).then_some(numbers)
}

pub fn crossings(map:&Map)->Vec<Crossing>{
 let mut found:BTreeMap<u32,BTreeMap<u32,Phase>>=BTreeMap::new();
 for light in &map.objects {
  if let Some([crossing,phase,seconds])=numbers(&light.name).as_deref() {
   let phase=found.entry(*crossing).or_default().entry(*phase).or_default();
   phase.lights.push(light.id.into());
   phase.seconds=Some(*seconds as f32);
  }
 }
 for area in &map.areas {
  if let Some([crossing,phase])=numbers(&area.name).as_deref() {
   // A crossing without any light has nobody to wait for.
   if let Some(phases)=found.get_mut(crossing){phases.entry(*phase).or_default().areas.push(area.id.into());}
  }
 }
 found.into_values().map(|phases|Crossing{phases:phases.into_values().collect(),turn:0,since:0.0,broken:false}).collect()
}

impl Crossing {
 pub fn lights(&self)->Vec<u64>{self.phases.iter().flat_map(|phase|phase.lights.iter().copied()).collect()}
 /// Lets time pass. Gives the lights and the areas whose light changes, and what it shows now.
 pub fn step(&mut self,dt:f32)->Vec<(&[u64],&[u64],u32)>{
  self.since+=dt;
  let mut green=self.phases[self.turn].seconds.unwrap_or(UNSAID);
  if self.since>=green+CLEARING[0]+CLEARING[1] {
   (self.turn,self.since)=((self.turn+1)%self.phases.len(),0.0);
   green=self.phases[self.turn].seconds.unwrap_or(UNSAID);
  }
  let now=if self.since<green{GREEN}else if self.since<green+CLEARING[0]{YELLOW}else{RED};
  let (turn,broken)=(self.turn,self.broken);
  self.phases.iter_mut().enumerate().filter_map(|(i,phase)|{
   let shows=if broken{DARK}else if i==turn{now}else{RED};
   (std::mem::replace(&mut phase.shows,shows)!=shows).then_some((phase.lights.as_slice(),phase.areas.as_slice(),shows))
  }).collect()
 }
}

/// The ground of an area cars wait at, if it is closed for them now.
pub fn closed(area:&Area)->Option<[[f32;2];4]>{area.terrain.eq_ignore_ascii_case(STOP).then(||ground(area))}
pub fn ground(area:&Area)->[[f32;2];4]{
 match area.points.as_slice() {
  &[a,b,c,d]=>[a,b,c,d].map(|[x,y,_]|[x,y]),
  _=>{let ([left,low,_],[right,high,_])=(area.min,area.max);[[left,low],[right,low],[right,high],[left,high]]}
 }
}

#[cfg(test)]
mod tests {
 use super::*;
 #[test] fn names_tell_crossing_phase_and_seconds(){
  assert_eq!(numbers("Traffic_1_2_40"),Some(vec![1,2,40]));
  assert_eq!(numbers("traffic_7_3_"),Some(vec![7,3]));
  assert!(["traffic_0_0_0","trafficobj_1","TrafficAccident","ampel"].iter().all(|name|numbers(name).is_none()));
 }
 #[test] fn one_way_after_the_other_gets_green(){
  let phase=|seconds,id|Phase{seconds:Some(seconds),lights:vec![id],areas:vec![id+10],shows:DARK};
  let mut crossing=Crossing{phases:vec![phase(5.0,1),phase(2.0,2)],turn:0,since:0.0,broken:false};
  let mut told=Vec::new();
  for second in 0..15 {
   told.extend(crossing.step(if second==0{0.0}else{1.0}).into_iter().map(|(lights,areas,shows)|{assert_eq!(areas[0],lights[0]+10);(second,lights[0],shows)}));
  }
  assert_eq!(told,[(0,1,GREEN),(0,2,RED),(5,1,YELLOW),(7,1,RED),(8,2,GREEN),(10,2,YELLOW),(12,2,RED),(13,1,GREEN)]);
  crossing.broken=true;
  assert_eq!(crossing.step(1.0).into_iter().map(|told|told.2).collect::<Vec<_>>(),[DARK,DARK]);
  crossing.broken=false;
  assert_eq!(crossing.step(0.0).len(),2);
 }
}
