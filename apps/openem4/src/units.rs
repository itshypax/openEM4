//! Vehicles the player can select and send to a point on the ground.
use std::f32::consts::{PI,TAU};

/// About 40 km/h at roughly 40 world units per metre.
const MAX_SPEED:f32=450.0;
const ACCELERATION:f32=300.0;
const BRAKING:f32=700.0;
const TURN_RATE:f32=1.5;
const ARRIVAL_RADIUS:f32=40.0;

pub struct Unit {
 pub position:[f32;3],
 /// Direction of the model's +x axis on the ground; vehicle models face that way.
 pub heading:f32,
 pub speed:f32,
 pub target:Option<[f32;2]>,
 /// Model-space bounding box, for picking.
 pub bounds:([f32;3],[f32;3]),
 placed_rotation:[f32;9],
 placed_heading:f32,
 /// Height of the model origin above the terrain where the map placed it.
 lift:f32,
}

fn wrap(angle:f32)->f32{(angle+PI).rem_euclid(TAU)-PI}

impl Unit {
 /// `rotation` is row-major as in the map file, `ground_z` the terrain height below `position`.
 pub fn new(position:[f32;3],rotation:[f32;9],ground_z:f32,bounds:([f32;3],[f32;3]))->Self{
  let heading=rotation[3].atan2(rotation[0]);
  Unit{position,heading,speed:0.0,target:None,bounds,placed_rotation:rotation,placed_heading:heading,lift:position[2]-ground_z}
 }
 /// The placed orientation turned about the vertical axis to the current heading.
 pub fn rotation(&self)->[f32;9]{
  let (s,c)=(self.heading-self.placed_heading).sin_cos();
  let r=&self.placed_rotation;
  [c*r[0]-s*r[3],c*r[1]-s*r[4],c*r[2]-s*r[5], s*r[0]+c*r[3],s*r[1]+c*r[4],s*r[2]+c*r[5], r[6],r[7],r[8]]
 }
 pub fn radius(&self)->f32{
  let (low,high)=self.bounds;
  low[0].abs().max(high[0].abs()).max(low[1].abs()).max(high[1].abs())
 }
 /// Drives towards the target; returns whether the unit moved.
 // shortcut: straight line, no roads, no collisions, no steering wheels; replace with pathfinding once roads are read.
 pub fn step(&mut self,dt:f32,ground:impl Fn(f32,f32)->f32)->bool{
  let Some(target)=self.target else{return false};
  let (dx,dy)=(target[0]-self.position[0],target[1]-self.position[1]);
  let distance=dx.hypot(dy);
  if distance<ARRIVAL_RADIUS{self.target=None;self.speed=0.0;return false;}
  let error=wrap(dy.atan2(dx)-self.heading);
  self.heading=wrap(self.heading+error.clamp(-TURN_RATE*dt,TURN_RATE*dt));
  // Crawling through sharp turns and near the goal keeps the turning circle smaller than the arrival radius.
  let wanted=MAX_SPEED*error.cos().clamp(0.15,1.0)*(distance/400.0).clamp(0.2,1.0);
  self.speed+=(wanted-self.speed).clamp(-BRAKING*dt,ACCELERATION*dt);
  self.position[0]+=self.heading.cos()*self.speed*dt;
  self.position[1]+=self.heading.sin()*self.speed*dt;
  self.position[2]=ground(self.position[0],self.position[1])+self.lift;
  true
 }
 /// Distance along the ray to the unit's bounding box, if the ray hits it.
 pub fn hit(&self,origin:[f32;3],direction:[f32;3])->Option<f32>{
  let r=self.rotation();
  let offset=[origin[0]-self.position[0],origin[1]-self.position[1],origin[2]-self.position[2]];
  // The rotation is orthonormal, so its transpose takes world vectors into model space.
  let local=|v:[f32;3],axis:usize|r[axis]*v[0]+r[3+axis]*v[1]+r[6+axis]*v[2];
  let (mut near,mut far)=(0.0f32,f32::MAX);
  for axis in 0..3 {
   let (o,d)=(local(offset,axis),local(direction,axis));
   let (low,high)=(self.bounds.0[axis],self.bounds.1[axis]);
   if d.abs()<1e-6 {
    if o<low||o>high{return None;}
   } else {
    let (a,b)=((low-o)/d,(high-o)/d);
    near=near.max(a.min(b));far=far.min(a.max(b));
   }
  }
  (near<=far).then_some(near)
 }
}

#[cfg(test)]
mod tests {
 use super::*;
 const IDENTITY:[f32;9]=[1.0,0.0,0.0,0.0,1.0,0.0,0.0,0.0,1.0];
 const BOX:([f32;3],[f32;3])=([-150.0,-60.0,0.0],[150.0,60.0,120.0]);
 fn drive(unit:&mut Unit,seconds:f32)->f32{
  let mut top=0.0f32;
  for _ in 0..(seconds*60.0) as usize {unit.step(1.0/60.0,|x,_|x*0.1);top=top.max(unit.speed);}
  top
 }
 #[test] fn drives_ahead_and_follows_the_ground(){
  let mut unit=Unit::new([0.0,0.0,5.0],IDENTITY,0.0,BOX);
  unit.target=Some([3000.0,0.0]);
  let top=drive(&mut unit,20.0);
  assert!(unit.target.is_none()&&unit.speed==0.0);
  assert!((unit.position[0]-3000.0).abs()<ARRIVAL_RADIUS&&unit.position[1].abs()<1.0);
  assert!((unit.position[2]-(unit.position[0]*0.1+5.0)).abs()<1e-3);
  assert!(top>MAX_SPEED*0.9&&top<=MAX_SPEED);
 }
 #[test] fn reaches_a_goal_right_behind_it(){
  for goal in [[-100.0,5.0],[-600.0,-20.0],[0.0,90.0]] {
   let mut unit=Unit::new([0.0;3],IDENTITY,0.0,BOX);
   unit.target=Some(goal);
   drive(&mut unit,40.0);
   assert!(unit.target.is_none(),"never arrived at {goal:?}");
  }
 }
 #[test] fn placed_rotation_gives_the_heading_and_survives_turning(){
  // A quarter turn to the left: the model's +x axis points along world +y.
  let mut unit=Unit::new([0.0;3],[0.0,-1.0,0.0,1.0,0.0,0.0,0.0,0.0,1.0],0.0,BOX);
  assert!((unit.heading-PI/2.0).abs()<1e-6);
  assert_eq!(unit.rotation(),[0.0,-1.0,0.0,1.0,0.0,0.0,0.0,0.0,1.0]);
  unit.heading=PI;
  let r=unit.rotation();
  assert!((r[0]+1.0).abs()<1e-6&&r[3].abs()<1e-6&&(r[8]-1.0).abs()<1e-6);
 }
 #[test] fn rays_hit_the_turned_box_only(){
  let unit=Unit::new([1000.0,0.0,0.0],[0.0,-1.0,0.0,1.0,0.0,0.0,0.0,0.0,1.0],0.0,BOX);
  let down=[0.0,0.0,-1.0];
  // Turned by 90 degrees the box is long in y and narrow in x.
  assert_eq!(unit.hit([1000.0,140.0,500.0],down),Some(380.0));
  assert!(unit.hit([1140.0,0.0,500.0],down).is_none());
  assert!(unit.hit([1000.0,140.0,500.0],[0.0,0.0,1.0]).is_none());
 }
}
