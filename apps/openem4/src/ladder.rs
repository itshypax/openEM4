//! The turntable ladder of the fire brigade: a turntable, four lengths that slide in each other and a basket.
//! All places are in the frame of the vehicle, whose front is +x.
use em4_formats::e4p_assembly::Attachment;

/// How the ladder stands: how far it is turned, raised and drawn out.
#[derive(Clone,Copy,Debug,Default,PartialEq)]
pub struct Pose {yaw:f64,pitch:f64,out:f64}
/// The parts of a ladder as the prototype has them at rest.
#[derive(Clone,Debug,PartialEq)]
pub struct Ladder {table:[f64;3],lengths:Vec<[f64;3]>,basket:[f64;3],nozzle:Option<[f64;3]>}
/// How steep it can stand, in radians.
const STEEP:f64=1.4;
/// How far each length slides out of the one before it, which leaves them a little over one another.
const SLIDE:f64=280.0;

fn turned([x,y,z]:[f64;3],yaw:f64,pitch:f64)->[f64;3]{
 let (x,z)=(x*pitch.cos()-z*pitch.sin(),x*pitch.sin()+z*pitch.cos());
 [x*yaw.cos()-y*yaw.sin(),x*yaw.sin()+y*yaw.cos(),z]
}
fn plus(a:[f64;3],b:[f64;3])->[f64;3]{std::array::from_fn(|i|a[i]+b[i])}
fn minus(a:[f64;3],b:[f64;3])->[f64;3]{std::array::from_fn(|i|a[i]-b[i])}
/// How far a stretch of the whole movement has come.
fn stretch(done:f64,from:f64,to:f64)->f64{((done-from)/(to-from)).clamp(0.0,1.0)}

impl Ladder {
 /// The ladder among the parts of a vehicle, if it has one: `base`, `l1` and the lengths that follow, `basket` and `cannon`.
 pub fn new(parts:&[Attachment])->Option<Ladder>{
  let place=|part:&Attachment|part.position.map(f64::from);
  let named=|name:&str|parts.iter().find(|part|part.name.eq_ignore_ascii_case(name)).map(place);
  let lengths:Vec<_>=(1..).map_while(|number|named(&format!("l{number}"))).collect();
  (!lengths.is_empty()).then_some(())?;
  Some(Ladder{table:named("base")?,lengths,basket:named("basket")?,nozzle:named("cannon")})
 }
 /// How it stands once it has come `done` of the way, 0 to 1, to having its basket at a place: first it rises, then it turns, then it is drawn out.
 pub fn reach(&self,to:[f64;3],done:f64)->Pose{
  let foot=self.lengths[0];
  let away=minus(to,self.table);
  let (along,up)=(away[0].hypot(away[1])+self.table[0]-foot[0],to[2]-foot[2]);
  let rest=minus(self.basket,foot);
  let long=(along*along+up*up-rest[2]*rest[2]).max(0.0).sqrt();
  let out=(long-rest[0]).clamp(0.0,SLIDE*(self.lengths.len()-1) as f64);
  let pitch=(up.atan2(along)-rest[2].atan2(rest[0]+out)).clamp(0.0,STEEP);
  Pose{yaw:away[1].atan2(away[0])*stretch(done,0.25,0.6),pitch:pitch*stretch(done,0.0,0.35),out:out*stretch(done,0.5,1.0)}
 }
 fn foot(&self,pose:Pose)->[f64;3]{plus(self.table,turned(minus(self.lengths[0],self.table),pose.yaw,0.0))}
 /// Where the basket is.
 pub fn basket(&self,pose:Pose)->[f64;3]{
  let [x,y,z]=minus(self.basket,self.lengths[0]);
  plus(self.foot(pose),turned([x+pose.out,y,z],pose.yaw,pose.pitch))
 }
 /// Where the part that rests at `at` is now and how it is turned, by yaw and pitch; nothing for what is no part of the ladder.
 pub fn part(&self,at:[f32;3],pose:Pose)->Option<([f32;3],[f32;9])>{
  let at=at.map(f64::from);
  let level=if at==self.table{Some(at)}
   else if at==self.basket{Some(self.basket(pose))}
   else if self.nozzle==Some(at){Some(plus(self.basket(pose),turned(minus(at,self.basket),pose.yaw,0.0)))}
   else{None};
  let (place,pitch)=match level {
   Some(place)=>(place,0.0),
   None=>{
    let number=self.lengths.iter().position(|&length|length==at)?;
    let [x,y,z]=minus(at,self.lengths[0]);
    let slid=pose.out*number as f64/(self.lengths.len()-1).max(1) as f64;
    (plus(self.foot(pose),turned([x+slid,y,z],pose.yaw,pose.pitch)),pose.pitch)
   },
  };
  let axes=[[1.0,0.0,0.0],[0.0,1.0,0.0],[0.0,0.0,1.0]].map(|axis|turned(axis,pose.yaw,pitch));
  Some((place.map(|v|v as f32),std::array::from_fn(|i|axes[i%3][i/3] as f32)))
 }
}

#[cfg(test)]
mod tests {
 use super::*;
 /// The one of the base game.
 fn ladder()->Ladder{
  let part=|name:&str,position:[f32;3]|Attachment{name:name.into(),position,..Attachment::default()};
  Ladder::new(&[part("",[85.9,42.5,20.1]),part("base",[-85.9,-4.3,59.6]),part("l1",[-146.9,-4.5,121.2]),part("l2",[-152.1,-4.8,129.6]),part("l3",[-146.6,-5.2,134.4]),
   part("l4",[-141.8,-4.9,137.3]),part("basket",[185.1,-4.9,144.4]),part("cannon",[205.8,19.8,201.0])]).unwrap()
 }
 #[test] fn the_basket_comes_to_where_it_is_wanted_and_the_parts_come_along(){
  let ladder=ladder();
  let near=|a:[f64;3],b:[f64;3],by:f64|assert!(minus(a,b).iter().all(|v|v.abs()<by),"{a:?} is not {b:?}");
  for to in [[300.0,200.0,868.0],[-500.0,-300.0,400.0],[100.0,-450.0,250.0]] {
   near(ladder.basket(ladder.reach(to,1.0)),to,1.0);
   near(ladder.basket(ladder.reach(to,0.0)),ladder.basket,1e-9);
  }
  let pose=ladder.reach([300.0,200.0,868.0],1.0);
  let part=|at:[f32;3]|ladder.part(at,pose).unwrap();
  // The first length turns about its foot on the turntable, the others slide out along it, and the basket hangs level.
  let (foot,turn)=part([-146.9,-4.5,121.2]);
  let along=|at:[f32;3]|(0..3).map(|i|(at[i]-foot[i])*turn[3*i]).sum::<f32>();
  let slid=[[-152.1,-4.8,129.6],[-146.6,-5.2,134.4],[-141.8,-4.9,137.3]].map(|at|along(part(at).0)-(at[0]+146.9));
  assert!((slid[1]-2.0*slid[0]).abs()<0.1&&(slid[2]-3.0*slid[0]).abs()<0.1&&slid[0]>50.0,"{slid:?}");
  assert_eq!(part([185.1,-4.9,144.4]).1[6..],[0.0,0.0,1.0]);
  assert_eq!(ladder.part([85.9,42.5,20.1],pose),None);
  assert_eq!(ladder.part([-152.1,-4.8,129.6],Pose::default()).map(|(_,turn)|turn),Some([1.0,0.0,0.0,0.0,1.0,0.0,0.0,0.0,1.0]));
 }
}
