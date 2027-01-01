//! Vehicles the player can select and send to a point on the ground.
use std::f32::consts::{PI,TAU};
use crate::rails;

/// How fast a vehicle is that nobody gave a speed, in units a second.
pub const MAX_SPEED:f32=750.0;
/// The seconds a vehicle takes to its full speed.
const GAINS:f32=1.0;
/// The game stops a vehicle at once; here it slows down hard, so that those behind see it coming.
const BRAKING:f32=1500.0;
const TURN_RATE:f32=1.5;
/// How far out the bogies of a tram are, as a share of the way from its middle to its ends, and how many corners behind it it keeps.
const BOGIES:f64=0.6;
const TAIL:usize=12;
/// How many seconds before a tram the others keep off its rails.
const COMES:f32=2.5;
const ARRIVAL_RADIUS:f32=40.0;
/// Corners of a route count as reached from this far away, which rounds them off.
const PASSING_RADIUS:f32=90.0;
/// The same for who walks close round a vehicle, whose corner he would cut otherwise.
const CLOSE_RADIUS:f32=20.0;
/// How far the steered wheels turn, about 35 degrees, and how fast.
const MAX_STEER:f32=0.6;
const STEER_RATE:f32=2.0;
/// Room a vehicle keeps to whatever stands ahead of it.
const LANE_GAP:f32=40.0;
/// Half the width of a person, and how far above or below a vehicle somebody is no longer in its way.
const SHOULDERS:f32=8.0;
pub const HEADROOM:f32=80.0;
/// From how far somebody on foot makes way for another, and how much room two need side by side.
const DODGE:(f32,f32)=(160.0,26.0);
/// How far before the ground of a level crossing its gates stand at most, with some room.
const GATE:f32=300.0;
/// How far above or below a laid bridge its banks may be.
const BANK:f32=200.0;
/// How fast a vehicle moves over: this much of its speed, and at least so many units a second.
const SIDEWAYS:(f32,f32)=(0.3,30.0);

/// The corners of a rectangle on the ground, in order round it.
pub type Quad=[[f32;2];4];

/// How far to the right somebody on foot moves over for one of the others, to the left if less than nothing. One who stands,
/// is slower or walks right in front is given all the room, and half of it one who comes the other way and does the same.
// shortcut: how the game keeps passers-by apart is not known, nor is the place beside the path looked at; watch it there.
pub fn dodge<'a>(me:&Unit,others:impl IntoIterator<Item=&'a Unit>)->f32{
 // Where each would be without moving over, or two who made way would see no need for it any more.
 let line=|unit:&Unit|{let (s,c)=unit.heading.sin_cos();[unit.position[0]-s*unit.shifted,unit.position[1]+c*unit.shifted]};
 let ((s,c),from)=(me.heading.sin_cos(),line(me));
 others.into_iter().filter(|other|(other.underside()-me.underside()).abs()<HEADROOM).filter_map(|other|{
  let at=line(other);
  let (dx,dy)=(at[0]-from[0],at[1]-from[1]);
  let (ahead,right)=(c*dx+s*dy,s*dx-c*dy);
  if !(-SHOULDERS..DODGE.0).contains(&ahead)||right.abs()>=DODGE.1{return None;}
  // Two who meet head on both keep to the right.
  let room=if right>1.0{right-DODGE.1}else{right+DODGE.1};
  let meets=(other.heading-me.heading).cos()<0.0;
  if other.speed<me.speed*0.95||!meets&&other.speed<me.speed*1.05&&(0.0..DODGE.1).contains(&ahead){Some(room)}else{meets.then_some(room/2.0)}
 }).fold(0.0,|most:f32,room|if room.abs()>most.abs(){room}else{most})
}
/// How far ahead somebody on foot sees a vehicle that stands on his way, how near he passes its corners, and how much nearer
/// his way may come before he leaves it.
const ROUND:(f32,f32,f32)=(300.0,28.0,10.0);
/// How far from the vehicle the way round it has to be free. Beyond that it is no worse than the one he was sent on.
const BESIDE:f32=60.0;
/// How many vehicles one way round is looked for at once. Nobody has to see further in a full yard.
const TOGETHER:usize=8;
/// Whether a straight line on the ground crosses a rectangle.
fn crosses(quad:&Quad,[a,b]:[[f32;2];2])->bool{
 let (dx,dy)=(b[0]-a[0],b[1]-a[1]);
 let length=dx.hypot(dy).max(1.0);
 let (x,y)=(-dy/length,dx/length);
 overlap(&[[a[0]-x,a[1]-y],[b[0]-x,b[1]-y],[b[0]+x,b[1]+y],[a[0]+x,a[1]+y]],quad)
}
/// The shortest way from the first of these points to the second over any of the others, along lines that are open.
fn shortest(points:&[[f32;2]],open:impl Fn([f32;2],[f32;2])->bool)->Option<Vec<[f32;2]>>{
 let mut reached=vec![(f32::INFINITY,0);points.len()];
 let mut left:Vec<usize>=(0..points.len()).collect();
 reached[0].0=0.0;
 while let Some(next)=(0..left.len()).min_by(|&a,&b|reached[left[a]].0.total_cmp(&reached[left[b]].0)) {
  let at=left.swap_remove(next);
  if reached[at].0.is_infinite(){return None;}
  if at==1 {
   let mut way=vec![1];
   while let Some(&last)=way.last().filter(|&&last|last!=0){way.push(reached[last].1);}
   return Some(way.into_iter().rev().map(|i|points[i]).collect());
  }
  for &to in &left {
   let length=reached[at].0+(points[to][0]-points[at][0]).hypot(points[to][1]-points[at][1]);
   if length<reached[to].0&&open(points[at],points[to]){reached[to]=(length,at);}
  }
 }
 None
}
/// Which of these have to wait at a laid bridge, as only one at a time may be on it. The nearest goes next. Each bridge comes
/// with its height: a motorway may lead over it.
// shortcut: whoever stands still on the bridge is not waited for, so that nobody parked there shuts it; watch the game for what it does.
pub fn queue(bridges:&[(Quad,f32)],units:&[&Unit])->Vec<bool>{
 let mut waits=vec![false;units.len()];
 for (bridge,level) in bridges {
  let level=|unit:&Unit|(unit.position[2]-level).abs()<BANK;
  let far=|unit:&Unit|(unit.position[0]-(bridge[0][0]+bridge[2][0])/2.0).hypot(unit.position[1]-(bridge[0][1]+bridge[2][1])/2.0);
  let coming:Vec<usize>=(0..units.len()).filter(|&i|level(units[i])&&units[i].at_gate(std::slice::from_ref(bridge))).collect();
  let taken=units.iter().any(|unit|unit.moving()&&level(unit)&&overlap(&unit.body(0.0),bridge));
  let next=coming.iter().copied().min_by(|&a,&b|far(units[a]).total_cmp(&far(units[b]))).filter(|_|!taken);
  for i in coming{waits[i]|=Some(i)!=next;}
 }
 waits
}
/// Whether two rectangles overlap: they do unless one lies wholly beyond an edge of the other. Touching is not overlapping.
pub fn overlap(a:&Quad,b:&Quad)->bool{
 [a,b].iter().all(|quad|(0..4).all(|i|{
  let (p,q)=(quad[i],quad[(i+1)%4]);
  let axis=[q[1]-p[1],p[0]-q[0]];
  let span=|quad:&Quad|quad.iter().map(|v|v[0]*axis[0]+v[1]*axis[1]).fold((f32::MAX,f32::MIN),|(low,high),d|(low.min(d),high.max(d)));
  let ((a0,a1),(b0,b1))=(span(a),span(b));
  a0<b1&&b0<a1
 }))
}

/// The radius of the circle a vehicle turns in, as a share of its length. How fast it goes backwards to turn round, how far
/// off its way has to run for that, how much of that is left when it drives on, and how much room it wants behind it.
// shortcut: guesses, and the circle is about half that of a real one so that no vehicle leaves its way at a corner; measure them in the game.
const CIRCLE:f32=0.35;
const BACKWARDS:(f32,f32,f32,f32)=(120.0,2.0,1.0,60.0);

/// How far before a bend a vehicle signals, and how sharp the bend has to be: 15 metres and 35 degrees.
// shortcut: a sharp bend in the road counts as a corner too; tell them apart once the lanes of a map say where roads meet.
const SIGNAL_DISTANCE:f32=600.0;
const SIGNAL_ANGLE:f32=0.6;

pub struct Unit {
 pub position:[f32;3],
 /// Direction of the model's +x axis on the ground; vehicle models face that way.
 pub heading:f32,
 pub speed:f32,
 /// The speed it reaches on a free stretch.
 pub top_speed:f32,
 /// The share of that the ground allows.
 pub pace:f32,
 /// Set while something is in the way ahead: the unit brakes to a stop but keeps its route.
 pub hold:bool,
 /// The radius it turns in, 0 for one that turns on the spot. Whether something stands right behind it, which has it turn
 /// on the spot as well, and which way it turns while it goes backwards.
 pub circle:f32,
 pub penned:bool,
 pub backing:Option<f32>,
 /// How far to the right of its way it is to drive, and how far it does.
 pub aside:f32,
 pub shifted:f32,
 /// Whether it slows down, and which way the road ahead turns: above 0 to the left, below to the right.
 pub braking:bool,
 pub turning:f32,
 /// Angle of the steered wheels against the body, to the left if positive.
 pub steer:f32,
 /// Distance driven, which is what the wheels have rolled.
 pub rolled:f32,
 /// Remaining corner points of the way, the next one last.
 route:Vec<[f32;2]>,
 /// How many of the next corners only lead round a vehicle.
 detour:usize,
 /// The rails a tram keeps to: the line it runs on, with some of what is behind it, and how far along that its middle is.
 rails:Option<(Vec<[f64;2]>,f64)>,
 /// Model-space bounding box, for picking.
 pub bounds:([f32;3],[f32;3]),
 placed_rotation:[f32;9],
 placed_heading:f32,
 /// Height of the model origin above the terrain where the map placed it.
 lift:f32,
}

/// The orientation of a wheel in its vehicle: as attached, rolled about the axle, then steered.
/// Rolling happens in the vehicle's frame, so wheels attached turned round still roll forwards.
pub fn wheel_rotation(attached:&[f32;9],steer:f32,roll:f32)->[f32;9]{
 let times=|a:[f32;9],b:&[f32;9]|->[f32;9]{std::array::from_fn(|i|(0..3).map(|k|a[i/3*3+k]*b[k*3+i%3]).sum())};
 let ((ss,cs),(sr,cr))=(steer.sin_cos(),roll.sin_cos());
 times(times([cs,-ss,0.0,ss,cs,0.0,0.0,0.0,1.0],&[cr,0.0,sr,0.0,1.0,0.0,-sr,0.0,cr]),attached)
}

/// The orientation of a door in its vehicle, turned by an angle in degrees about an axis of its own frame, where its hinge is the origin.
pub fn hinge_rotation(attached:&[f32;9],[x,y,z]:[f32;3],angle:f32)->[f32;9]{
 let (s,c)=angle.to_radians().sin_cos();
 let u=1.0-c;
 let turn=[c+x*x*u,x*y*u-z*s,x*z*u+y*s, y*x*u+z*s,c+y*y*u,y*z*u-x*s, z*x*u-y*s,z*y*u+x*s,c+z*z*u];
 std::array::from_fn(|i|(0..3).map(|k|attached[i/3*3+k]*turn[k*3+i%3]).sum())
}

/// The ground along a way for so far to its left and right, leg by leg.
fn strips(way:&[[f32;2]],side:f32)->Vec<Quad>{
 way.windows(2).map(|leg|{
  let (dx,dy)=(leg[1][0]-leg[0][0],leg[1][1]-leg[0][1]);
  let length=dx.hypot(dy).max(1.0);
  let (x,y)=(-dy/length*side,dx/length*side);
  [[leg[0][0]-x,leg[0][1]-y],[leg[1][0]-x,leg[1][1]-y],[leg[1][0]+x,leg[1][1]+y],[leg[0][0]+x,leg[0][1]+y]]
 }).collect()
}
fn wrap(angle:f32)->f32{(angle+PI).rem_euclid(TAU)-PI}

impl Unit {
 /// `rotation` is row-major as in the map file, `ground_z` the terrain height below `position`.
 pub fn new(position:[f32;3],rotation:[f32;9],ground_z:f32,bounds:([f32;3],[f32;3]))->Self{
  let heading=rotation[3].atan2(rotation[0]);
  Unit{position,heading,speed:0.0,top_speed:MAX_SPEED,pace:1.0,hold:false,circle:0.0,penned:false,backing:None,aside:0.0,shifted:0.0,braking:false,turning:0.0,steer:0.0,rolled:0.0,route:Vec::new(),rails:None,detour:0,bounds,placed_rotation:rotation,placed_heading:heading,lift:position[2]-ground_z}
 }
 /// The placed orientation turned about the vertical axis to the current heading.
 pub fn rotation(&self)->[f32;9]{
  let (s,c)=(self.heading-self.placed_heading).sin_cos();
  let r=&self.placed_rotation;
  [c*r[0]-s*r[3],c*r[1]-s*r[4],c*r[2]-s*r[5], s*r[0]+c*r[3],s*r[1]+c*r[4],s*r[2]+c*r[5], r[6],r[7],r[8]]
 }
 /// Has it turn in a circle that fits its length from now on.
 pub fn wheeled(mut self)->Self{self.circle=(self.bounds.1[0]-self.bounds.0[0])*CIRCLE;self}
 /// Whether it is slow enough to go backwards, or does.
 pub fn slow(&self)->bool{self.circle>0.0&&self.moving()&&self.speed<=BACKWARDS.0}
 /// Where its middle comes to on the first bit of the way backwards, up to where its rear has the room it wants.
 pub fn behind(&self)->Vec<[f32;2]>{
  let (s,c)=self.heading.sin_cos();
  let far=BACKWARDS.3-self.bounds.0[0];
  (1..=8).map(|i|far*i as f32/8.0).map(|d|[self.position[0]-c*d,self.position[1]-s*d]).collect()
 }
 /// The ground behind its rear that has to be empty for it to go backwards.
 pub fn rear(&self)->Quad{let rear=self.bounds.0[0];self.quad(rear-BACKWARDS.3,rear,self.side())}
 pub fn radius(&self)->f32{
  let (low,high)=self.bounds;
  low[0].abs().max(high[0].abs()).max(low[1].abs()).max(high[1].abs())
 }
 /// The ground from `rear` to `front` along the unit and `side` to its left and right.
 fn quad(&self,rear:f32,front:f32,side:f32)->Quad{
  let (s,c)=self.heading.sin_cos();
  let at=|x:f32,y:f32|[self.position[0]+c*x-s*y,self.position[1]+s*x+c*y];
  [at(rear,-side),at(front,-side),at(front,side),at(rear,side)]
 }
 /// Half the width of the unit.
 /// How high its underside is. A suspension railway has its origin on the road below it.
 pub fn underside(&self)->f32{self.position[2]+self.bounds.0[2]}
 pub fn side(&self)->f32{self.bounds.0[1].abs().max(self.bounds.1[1].abs())}
 /// The ground the unit covers, grown by `margin` all round.
 pub fn body(&self,margin:f32)->Quad{self.quad(self.bounds.0[0]-margin,self.bounds.1[0]+margin,self.side()+margin)}
 /// The ground ahead of the nose that has to be empty for the unit to keep going.
 /// It reaches twice the braking distance, since what is in it may be coming the other way.
 pub fn lane(&self)->Quad{
  let nose=self.bounds.1[0];
  self.quad(nose,nose+LANE_GAP+self.speed*self.speed/BRAKING,self.side())
 }
 /// Whether somebody stands or walks on that ground, which is not the case on a bridge above it or in a tunnel below.
 pub fn meets(&self,person:[f32;3])->bool{
  let (dx,dy)=(person[0]-self.position[0],person[1]-self.position[1]);
  let (s,c)=self.heading.sin_cos();
  let (ahead,aside)=(c*dx+s*dy-self.bounds.1[0],c*dy-s*dx);
  (0.0..=LANE_GAP+self.speed*self.speed/BRAKING).contains(&ahead)&&aside.abs()<self.side()+SHOULDERS&&(person[2]-self.underside()).abs()<HEADROOM
 }
 /// Whether its way leads over a closed level crossing it is not on yet, near enough that it has to stop.
 pub fn at_gate(&self,rails:&[Quad])->bool{
  if rails.is_empty()||!self.moving(){return false;}
  let (body,side)=(self.body(0.0),self.side());
  let way=self.ahead(self.bounds.1[0]+GATE+self.speed*self.speed/BRAKING);
  let strips=strips(&way,side);
  rails.iter().any(|crossing|!overlap(&body,crossing)&&strips.iter().any(|strip|overlap(strip,crossing)))
 }
 /// The rails a tram on its way is about to come over, which nobody drives onto before it.
 pub fn track(&self)->Vec<(Quad,f32)>{
  if !self.on_rails()||!self.moving()||self.speed<1.0{return Vec::new();}
  strips(&self.ahead(self.bounds.1[0]+self.speed*COMES),self.side()).into_iter().map(|strip|(strip,self.underside())).collect()
 }
 /// How far `p` is from the ground the unit covers once it has arrived, 0 inside that.
 pub fn clearance(&self,p:[f32;2])->f32{
  // It will stand at the end of its route and face the way the last leg runs.
  let (at,heading)=match self.route.as_slice() {
   []=>(self.place(),self.heading),
   [goal]=>(*goal,(goal[1]-self.position[1]).atan2(goal[0]-self.position[0])),
   [goal,before,..]=>(*goal,(goal[1]-before[1]).atan2(goal[0]-before[0])),
  };
  let (s,c)=heading.sin_cos();
  let (dx,dy)=(p[0]-at[0],p[1]-at[1]);
  let (along,across)=(c*dx+s*dy,c*dy-s*dx);
  (self.bounds.0[0]-along).max(along-self.bounds.1[0]).max(0.0).hypot((across.abs()-self.side()).max(0.0))
 }
 /// Sends the unit along these corner points, the goal last. An empty list stops it.
 pub fn send(&mut self,mut corners:Vec<[f32;2]>){if !corners.is_empty(){self.rails=None;}corners.reverse();(self.route,self.detour)=(corners,0);}
 /// Sends a tram along these corners, on rails from here to the last of them.
 pub fn send_on_rails(&mut self,corners:Vec<[f32;2]>){
  let here=self.place().map(f64::from);
  let mut line=Vec::new();
  if let Some((old,at))=self.rails.take() {
   let (there,mut along)=(rails::along(&old,at).0,0.0);
   // What lies behind it keeps its rear on the rails when it goes on in a bend. One that was put elsewhere begins anew.
   if (there[0]-here[0]).hypot(there[1]-here[1])<PASSING_RADIUS.into() {
    for (i,&corner) in old.iter().enumerate() {
     if i>0{along+=rails::length(&old[i-1..=i]);}
     if along<at-1.0{line.push(corner);}
    }
    if line.len()>TAIL{line.drain(..line.len()-TAIL);}
    line.push(there);
   }
  }
  if line.is_empty(){line.push(here);}
  let at=rails::length(&line);
  // Of two corners in the same place the way between them would have no direction.
  if corners.first().map(|corner|corner.map(f64::from))==line.last().copied(){line.pop();}
  line.extend(corners.iter().map(|corner|corner.map(f64::from)));
  self.send(corners);
  self.rails=(line.len()>1).then_some((line,at));
 }
 pub fn on_rails(&self)->bool{self.rails.is_some()}
 /// Sends it along the line of a lane or a path, which a tram does not leave.
 pub fn set_off(&mut self,line:Vec<[f32;2]>,rails:bool){if rails{self.send_on_rails(line);}else{self.send(line);}}
 /// Lets a tram run on for one step. Without anywhere to go it rolls until it stands.
 fn roll(&mut self,dt:f32,ground:impl Fn(f32,f32)->f32)->bool{
  let Some((line,at))=&mut self.rails else{return false};
  if self.route.is_empty()&&self.speed<=0.0{self.braking=false;return false;}
  let left=(rails::length(line)-*at).max(0.0) as f32;
  let wanted=if self.hold||self.route.is_empty(){0.0}else{self.top_speed.min((2.0*BRAKING*left).sqrt()+20.0)};
  self.braking=wanted+1.0<self.speed;
  self.speed=(self.speed.max(0.0)+(wanted-self.speed.max(0.0)).clamp(-BRAKING*dt,self.top_speed/GAINS*dt)).max(0.0);
  *at+=f64::from(self.speed*dt);
  self.rolled+=self.speed*dt;
  while !self.route.is_empty()&&rails::length(&line[..=line.len()-self.route.len()])<=*at+1.0{self.route.pop();}
  // Its two bogies are on the line, and the body lies between them.
  let [rear,front]=[self.bounds.0[0],self.bounds.1[0]].map(|end|f64::from(end)*BOGIES);
  let [a,b]=[rear,front].map(|bogie|rails::along(line,*at+bogie).0);
  let (dx,dy)=(b[0]-a[0],b[1]-a[1]);
  let long=dx.hypot(dy);
  if long>1.0 {
   self.heading=dy.atan2(dx) as f32;
   let share=-rear/(front-rear);
   (self.position[0],self.position[1])=((a[0]+dx*share) as f32,(a[1]+dy*share) as f32);
  }
  (self.steer,self.turning,self.backing,self.shifted)=(0.0,0.0,None,0.0);
  self.position[2]=ground(self.position[0],self.position[1])+self.lift;
  true
 }
 /// Puts it where somebody else has it drive or walk to, for a frame.
 pub fn shown(&mut self,position:[f32;3],heading:f32,speed:f32,goal:Option<[f32;2]>,dt:f32){
  let turn=wrap(heading-self.heading);
  let steer=if speed>1.0&&dt>0.0{(turn/dt/TURN_RATE).clamp(-1.0,1.0)*MAX_STEER}else{0.0};
  self.steer+=(steer-self.steer).clamp(-STEER_RATE*dt,STEER_RATE*dt);
  self.braking=speed+20.0<self.speed;
  (self.position,self.heading,self.speed)=(position,heading,speed);
  self.rolled+=speed*dt;
  self.route.clear();
  if speed>1.0{self.route.push(goal.unwrap_or([position[0]+heading.cos()*1000.0,position[1]+heading.sin()*1000.0]));}
 }
 pub fn moving(&self)->bool{!self.route.is_empty()}
 /// Where the unit is on the map, without its height.
 pub fn place(&self)->[f32;2]{[self.position[0],self.position[1]]}
 pub fn destination(&self)->Option<[f32;2]>{self.route.first().copied()}
 /// The corners of its way for so far ahead, from where it is.
 pub fn ahead(&self,distance:f32)->Vec<[f32;2]>{
  let (mut way,mut left)=(vec![self.place()],distance);
  for &to in self.route.iter().rev() {
   let from=way[way.len()-1];
   let (dx,dy)=(to[0]-from[0],to[1]-from[1]);
   let part=(left/dx.hypot(dy).max(1.0)).min(1.0);
   way.push([from[0]+dx*part,from[1]+dy*part]);
   left-=dx.hypot(dy);
   if left<=0.0{break;}
  }
  way
 }
 /// Has somebody on foot walk round a vehicle that stands across his way, by the shorter side that is `free`. Who starts
 /// or ends inside of one goes straight, and so does everybody if neither side is free. Gives how many corners of the
 /// way it was sent on are left out.
 pub fn round<'a>(&mut self,standing:impl IntoIterator<Item=&'a Unit>,free:impl Fn([f32;2])->bool)->usize {
  let (from,length)=(self.place(),|way:&[[f32;2]]|way.windows(2).map(|leg|(leg[1][0]-leg[0][0]).hypot(leg[1][1]-leg[0][1])).sum::<f32>());
  let ahead=self.ahead(ROUND.0);
  if ahead.len()<2{return 0;}
  let standing:Vec<&Unit>=standing.into_iter().filter(|other|(other.underside()-self.underside()).abs()<HEADROOM).collect();
  for &other in &standing {
   let near=other.body(ROUND.2);
   // What stands behind the next corner waits until he is there.
   if !crosses(&near,[ahead[0],ahead[1]]){continue;}
   let inside=|p:[f32;2]|crosses(&near,[p,[p[0]+1.0,p[1]]]);
   // Corners under the vehicle give way to those round it.
   let Some(last)=(0..self.route.len()).rev().find(|&i|!inside(self.route[i])) else{continue};
   if inside(from){continue;}
   let to=self.route[last];
   // Where others stand close by, the way round this one must not lead through them.
   let away=|unit:&Unit|(unit.place()[0]-other.place()[0]).hypot(unit.place()[1]-other.place()[1]);
   let mut close=standing.clone();
   close.sort_by(|a,b|away(a).total_cmp(&away(b)));
   close.truncate(TOGETHER);
   close.retain(|unit|{let body=unit.body(ROUND.2);![from,to].iter().any(|&p|crosses(&body,[p,[p[0]+1.0,p[1]]]))});
   let bodies:Vec<Quad>=close.iter().map(|unit|unit.body(ROUND.2)).collect();
   let best=shortest(&[&[from,to][..],&close.iter().flat_map(|unit|unit.body(ROUND.1)).collect::<Vec<_>>()].concat(),|a,b|{
    let steps=(length(&[a,b])/16.0).ceil().max(1.0);
    !bodies.iter().any(|body|crosses(body,[a,b]))&&(1..steps as usize).all(|i|{let t=i as f32/steps;let p=[a[0]+(b[0]-a[0])*t,a[1]+(b[1]-a[1])*t];close.iter().all(|unit|unit.clearance(p)>BESIDE)||free(p)})
   });
   if let Some(way)=best {
    let gone=self.route.len()-last-1;
    let left_out=gone.saturating_sub(self.detour);
    self.detour=self.detour.saturating_sub(gone)+way.len()-2;
    self.route.truncate(last+1);
    self.route.extend(way[1..way.len()-1].iter().rev());
    return left_out;
   }
  }
  0
 }
 /// The direction in which the way runs so far ahead.
 fn bearing(&self,distance:f32)->f32{
  let (mut from,mut left)=(self.place(),distance);
  let mut bearing=self.heading;
  for to in self.route.iter().rev() {
   let (dx,dy)=(to[0]-from[0],to[1]-from[1]);
   let length=dx.hypot(dy);
   if length>0.0{bearing=dy.atan2(dx);}
   left-=length;
   if left<=0.0{break;}
   from=*to;
  }
  bearing
 }
 /// Drives along the route; returns whether the unit moved.
 pub fn step(&mut self,dt:f32,ground:impl Fn(f32,f32)->f32)->bool{
  if self.rails.is_some(){return self.roll(dt,ground);}
  let ahead=|p:[f32;2],at:&[f32;3]|(p[0]-at[0],p[1]-at[1]);
  if self.moving() {
   // shortcut: it slides over, in a queue even while it stands; have it steer there.
   let pace=(self.speed*SIDEWAYS.0).max(SIDEWAYS.1)*dt;
   let change=(self.aside-self.shifted).clamp(-pace,pace);
   self.shifted+=change;
   self.position[0]+=self.heading.sin()*change;
   self.position[1]-=self.heading.cos()*change;
  }
  let (s,c)=self.heading.sin_cos();
  let shifted=self.shifted;
  let beside=|p:[f32;2]|[p[0]+s*shifted,p[1]-c*shifted];
  while let Some(&next)=self.route.last() {
   let (dx,dy)=ahead(beside(next),&self.position);
   if dx.hypot(dy)>=if self.route.len()==1{ARRIVAL_RADIUS}else if self.detour>0{CLOSE_RADIUS}else{PASSING_RADIUS}{break;}
   self.route.pop();
   self.detour=self.detour.saturating_sub(1);
  }
  let Some(&next)=self.route.last() else{(self.speed,self.braking,self.turning,self.backing)=(0.0,false,0.0,None);return false};
  let (dx,dy)=ahead(beside(next),&self.position);
  let distance=dx.hypot(dy);
  let error=wrap(dy.atan2(dx)-self.heading);
  let last=self.route.len()==1;
  // What lies inside the circle it turns in cannot be reached forwards.
  let (along,across)=(distance*error.cos(),distance*error.sin().abs());
  let inside=along.hypot(across-self.circle)<self.circle-ARRIVAL_RADIUS/2.0;
  self.backing=match self.backing {
   _ if self.circle==0.0||self.penned=>None,
   Some(side) if error.abs()>BACKWARDS.2||last&&inside=>Some(side),
   None if self.speed<BACKWARDS.0&&(error.abs()>BACKWARDS.1||last&&inside)=>Some(error.signum()),
   _=>None,
  };
  let rate=if self.circle==0.0||self.penned||inside&&!last{TURN_RATE}else{TURN_RATE.min(self.speed.abs()/self.circle)};
  self.heading=wrap(self.heading+match self.backing{Some(side)=>side*rate*dt,None=>error.clamp(-rate*dt,rate*dt)});
  let wheels=self.backing.map_or(error,|side|-side).clamp(-MAX_STEER,MAX_STEER);
  self.steer+=(wheels-self.steer).clamp(-STEER_RATE*dt,STEER_RATE*dt);
  // Speed allowed at the next point: a crawl at the goal, less the sharper a corner is.
  let at_point=self.top_speed*match self.route.len() {
   1=>0.12,
   n=>{let after=self.route[n-2];wrap((after[1]-next[1]).atan2(after[0]-next[0])-dy.atan2(dx)).cos().clamp(0.15,1.0)},
  };
  // Crawling through sharp turns keeps the turning circle smaller than the radius a point is reached at.
  let wanted=if self.hold{0.0}else{1.0}*self.pace*error.cos().max(0.0).powi(3).max(0.1)*self.top_speed.min((at_point*at_point+BRAKING*(distance-PASSING_RADIUS).max(0.0)).sqrt());
  let wanted=if self.backing.is_some()&&!self.hold{-BACKWARDS.0}else{wanted};
  self.braking=self.hold||wanted.max(0.0)+1.0<self.speed;
  let bend=wrap(self.bearing(SIGNAL_DISTANCE)-self.heading);
  self.turning=if bend.abs()>SIGNAL_ANGLE{bend}else{0.0};
  self.speed+=(wanted-self.speed).clamp(-if self.speed>0.0{BRAKING}else{self.top_speed/GAINS}*dt,self.top_speed/GAINS*dt);
  self.rolled+=self.speed*dt;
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
 #[test] fn a_tram_keeps_to_its_rails_and_rolls_out_at_a_stop(){
  let mut tram=Unit::new([0.0;3],IDENTITY,0.0,([-500.0,-50.0,0.0],[500.0,50.0,150.0]));
  tram.set_off(vec![[2000.0,0.0],[2000.0,2000.0]],true);
  let off=|p:[f32;2]|p[1].abs().min((p[0]-2000.0).abs());
  let mut bend=0.0f32;
  for _ in 0..120 {tram.step(1.0/60.0,|_,_|0.0);}
  // Who comes to the rails before it waits, who is on them already or behind it drives on.
  let crossing=|x:f32,y:f32|{let mut car=Unit::new([x,y,0.0],IDENTITY,0.0,BOX);car.heading=PI/2.0;car.send(vec![[x,3000.0]]);car.at_gate(&tram.track().iter().map(|track|track.0).collect::<Vec<_>>())};
  let nose=tram.place()[0]+500.0;
  assert!(crossing(nose+300.0,-400.0)&&!crossing(nose+300.0,0.0)&&!crossing(nose-1200.0,-400.0)&&!crossing(nose+300.0,-1500.0));
  for _ in 0..120 {tram.step(1.0/60.0,|_,_|0.0);bend=bend.max(off(tram.place()));}
  assert!(tram.speed>MAX_SPEED-1.0);
  // Told to stop, it comes to rest within its braking distance and stays on the line.
  let before=tram.rolled;
  tram.route.clear();
  for _ in 0..120 {tram.step(1.0/60.0,|_,_|0.0);}
  assert!(tram.speed==0.0&&(50.0..200.0).contains(&(tram.rolled-before)),"{} {}",tram.speed,tram.rolled-before);
  tram.set_off(vec![[2000.0,0.0],[2000.0,2000.0]],true);
  for _ in 0..900 {tram.step(1.0/60.0,|_,_|0.0);bend=bend.max(off(tram.place()));}
  // In the bend its middle cuts the corner between the bogies, no further.
  assert!(!tram.moving()&&(tram.place()[1]-2000.0).abs()<60.0,"{:?}",tram.place());
  assert!((tram.heading-PI/2.0).abs()<0.01&&(100.0..155.0).contains(&bend),"{} {bend}",tram.heading);
 }
 const IDENTITY:[f32;9]=[1.0,0.0,0.0,0.0,1.0,0.0,0.0,0.0,1.0];
 const BOX:([f32;3],[f32;3])=([-150.0,-60.0,0.0],[150.0,60.0,120.0]);
 #[test] fn somebody_walks_round_all_that_are_parked_close_together(){
  let body=([-100.0,-40.0,0.0],[100.0,40.0,100.0]);
  // Twenty units are between two of them, too few for anybody.
  let row:Vec<Unit>=[-180.0,-80.0,20.0,120.0].map(|y|Unit::new([300.0,y,0.0],IDENTITY,0.0,body)).into();
  let walks=|free:&dyn Fn([f32;2])->bool|{
   let mut person=Unit::new([0.0;3],IDENTITY,0.0,([-20.0,-20.0,0.0],[20.0,20.0,80.0]));
   person.top_speed=80.0;
   person.send(vec![[600.0,0.0]]);
   let (mut closest,mut side)=(f32::MAX,0.0f32);
   for _ in 0..4000 {
    person.round(&row,free);
    if !person.step(0.02,|_,_|0.0){break;}
    closest=row.iter().map(|unit|unit.clearance(person.place())).fold(closest,f32::min);
    if person.position[1].abs()>side.abs(){side=person.position[1];}
   }
   assert!((person.position[0]-600.0).abs()<60.0,"{:?}",person.position);
   (closest,side)
  };
  let (closest,side)=walks(&|_|true);
  assert!(closest>0.0&&side>160.0,"{closest} {side}");
  let (closest,side)=walks(&|p|p[1]<100.0);
  assert!(closest>0.0&&side< -220.0,"{closest} {side}");
  // With a wall at both ends nobody has to stand there for good.
  assert_eq!(walks(&|p|p[1].abs()<100.0).0,0.0);
 }
 #[test] fn somebody_walks_round_what_is_parked_on_his_way(){
  let level=[1.0,0.0,0.0,0.0,1.0,0.0,0.0,0.0,1.0];
  let truck=Unit::new([300.0,20.0,0.0],level,0.0,([-100.0,-40.0,0.0],[100.0,40.0,100.0]));
  let walks=|way:&[[f32;2]],shut:&dyn Fn([f32;2])->bool|{
   let mut person=Unit::new([0.0;3],level,0.0,([-20.0,-20.0,0.0],[20.0,20.0,80.0]));
   person.top_speed=80.0;
   person.send(way.to_vec());
   let (mut side,mut closest,mut left_out)=(0.0f32,f32::MAX,0);
   for _ in 0..4000 {
    left_out+=person.round([&truck],|p|!shut(p));
    if !person.step(0.02,|_,_|0.0){break;}
    closest=closest.min(truck.clearance(person.place()));
    if (person.position[0]-300.0).abs()<50.0&&(side.abs()..200.0).contains(&person.position[1].abs()){side=person.position[1];}
   }
   assert_eq!(left_out,usize::from(way.len()==2));
   (closest,side,person.place())
  };
  // The way ends behind it, has a corner in the middle of it, or ends inside of it.
  for way in [vec![[600.0,0.0]],vec![[300.0,0.0],[600.0,0.0]],vec![[600.0,0.0],[600.0,300.0],[0.0,300.0],[0.0,0.0],[600.0,0.0]]] {
   let (closest,side,end)=walks(&way,&|_|false);
   assert!(closest>0.0&&side.abs()>20.0&&(end[0]-600.0).abs()<60.0,"{closest} {side} {end:?}");
  }
  let (closest,side,_)=walks(&[[600.0,0.0]],&|p|p[1]< -10.0);
  assert!(closest>0.0&&side>60.0,"{closest} {side}");
  assert_eq!(walks(&[[600.0,0.0]],&|p|p[1].abs()>10.0).0,0.0);
  assert_eq!(walks(&[[300.0,0.0]],&|_|false).0,0.0);
 }
 #[test] fn wheels_roll_forwards_and_steer_left_whichever_way_they_are_attached(){
  let apply=|r:[f32;9],p:[f32;3]|->[f32;3]{std::array::from_fn(|i|r[i*3]*p[0]+r[i*3+1]*p[1]+r[i*3+2]*p[2])};
  let close=|a:[f32;3],b:[f32;3]|a.iter().zip(b).all(|(x,y)|(x-y).abs()<1e-5);
  // A wheel attached turned half round about the vertical, as on the other side of a vehicle.
  let turned=[-1.0,0.0,0.0,0.0,-1.0,0.0,0.0,0.0,1.0];
  for attached in [IDENTITY,turned] {
   // A quarter turn of rolling brings what was on top to the front.
   assert!(close(apply(wheel_rotation(&attached,0.0,PI/2.0),[0.0,0.0,1.0]),[1.0,0.0,0.0]));
  }
  // Steering left points the front of the wheel to the left.
  assert!(close(apply(wheel_rotation(&IDENTITY,PI/2.0,0.0),[1.0,0.0,0.0]),[0.0,1.0,0.0]));
 }
 #[test] fn passers_by_do_not_walk_through_each_other(){
  let walker=|x:f32,to:f32,speed:f32|{let mut unit=Unit::new([x,0.0,0.0],IDENTITY,0.0,([-25.0,-25.0,0.0],[25.0,25.0,80.0]));unit.top_speed=speed;if to!=x{unit.heading=if to>x{0.0}else{PI};unit.send(vec![[to,0.0]]);}unit};
  let nearest=|mut a:Unit,mut b:Unit|{
   let mut nearest=f32::MAX;
   for _ in 0..1200 {
    (a.aside,b.aside)=(dodge(&a,[&b]),dodge(&b,[&a]));
    for unit in [&mut a,&mut b]{unit.step(1.0/60.0,|_,_|0.0);}
    nearest=nearest.min((a.position[0]-b.position[0]).hypot(a.position[1]-b.position[1]));
   }
   assert!(a.shifted.abs()<0.01&&a.position[0]>250.0&&a.position[1].abs()<2.0,"{:?} {}",a.position,a.shifted);
   nearest
  };
  assert!(nearest(walker(-300.0,300.0,70.0),walker(300.0,-300.0,70.0))>20.0);
  assert!(nearest(walker(-300.0,300.0,70.0),walker(0.0,0.0,70.0))>20.0);
  assert!(nearest(walker(-300.0,300.0,90.0),walker(-150.0,600.0,40.0))>20.0);
  // Where the lines lie apart already, they only make up for what is missing.
  let askew=|y:f32|{let mut unit=walker(0.0,0.0,70.0);unit.position[1]=y;unit};
  let mut comes=walker(-100.0,300.0,70.0);
  comes.speed=70.0;
  assert_eq!([askew(-20.0),askew(20.0),askew(30.0)].map(|other|dodge(&comes,[&other]).round()),[-6.0,6.0,0.0]);
  // Two of one pace, one right behind the other, go side by side.
  let (mut a,mut b)=(walker(-300.0,900.0,70.0),walker(-290.0,900.0,70.0));
  for _ in 0..240{(a.aside,b.aside)=(dodge(&a,[&b]),dodge(&b,[&a]));for unit in [&mut a,&mut b]{unit.step(1.0/60.0,|_,_|0.0);}}
  assert!((a.position[1]-b.position[1]).abs()>20.0&&b.shifted==0.0);
 }
 #[test] fn a_vehicle_signals_before_a_corner_and_brakes_into_it(){
  let mut unit=Unit::new([0.0;3],IDENTITY,0.0,BOX);
  unit.send(vec![[2000.0,0.0],[2000.0,-2000.0]]);
  let (mut signalled,mut braked)=(None,false);
  for _ in 0..3600 {
   unit.step(1.0/60.0,|_,_|0.0);
   if unit.turning!=0.0&&signalled.is_none(){signalled=Some((unit.position[0],unit.turning<0.0));}
   braked|=unit.braking&&unit.position[0]<2000.0&&unit.position[1]>-500.0;
   if unit.position[1]< -1000.0{assert_eq!(unit.turning,0.0);}
  }
  let (at,right)=signalled.unwrap();
  assert!(right&&(1350.0..1500.0).contains(&at),"{at}");
  assert!(braked&&!unit.braking&&!unit.moving());
 }
 #[test] fn doors_open_outwards_about_axes_of_their_own_frame(){
  let apply=|r:[f32;9],p:[f32;3]|->[f32;3]{std::array::from_fn(|i|r[i*3]*p[0]+r[i*3+1]*p[1]+r[i*3+2]*p[2])};
  let close=|a:[f32;3],b:[f32;3]|a.iter().zip(b).all(|(x,y)|(x-y).abs()<1e-5);
  // The front door on the right of the base game's ambulance reaches back from its hinge and swings to the right.
  let right=[0.0,1.0,0.0,-1.0,0.0,0.0,0.0,0.0,1.0];
  assert!(close(apply(hinge_rotation(&right,[0.0,0.0,1.0],0.0),[0.0,-45.0,0.0]),[-45.0,0.0,0.0]));
  assert!(close(apply(hinge_rotation(&right,[0.0,0.0,1.0],90.0),[0.0,-45.0,0.0]),[0.0,-45.0,0.0]));
  // The tailgate of a police car stands on its hinge, attached turned half round, and comes down to the rear.
  let rear=[-1.0,0.0,0.0,0.0,-1.0,0.0,0.0,0.0,1.0];
  assert!(close(apply(hinge_rotation(&rear,[0.0,1.0,0.0],90.0),[0.0,0.0,60.0]),[-60.0,0.0,0.0]));
 }
 #[test] fn a_unit_counts_the_way_it_rolls_and_steers_towards_its_route(){
  let mut unit=Unit::new([0.0;3],IDENTITY,0.0,BOX);
  unit.send(vec![[0.0,2000.0]]);
  for _ in 0..30{unit.step(1.0/60.0,|_,_|0.0);}
  assert!(unit.steer>0.5&&unit.steer<=MAX_STEER&&unit.rolled>0.0);
 }
 fn drive(unit:&mut Unit,seconds:f32)->f32{
  let mut top=0.0f32;
  for _ in 0..(seconds*60.0) as usize {unit.step(1.0/60.0,|x,_|x*0.1);top=top.max(unit.speed);}
  top
 }
 #[test] fn drives_ahead_and_follows_the_ground(){
  let mut unit=Unit::new([0.0,0.0,5.0],IDENTITY,0.0,BOX);
  unit.send(vec![[3000.0,0.0]]);
  assert_eq!(unit.destination(),Some([3000.0,0.0]));
  let top=drive(&mut unit,20.0);
  assert!(!unit.moving()&&unit.speed==0.0);
  assert!((unit.position[0]-3000.0).abs()<ARRIVAL_RADIUS&&unit.position[1].abs()<1.0);
  assert!((unit.position[2]-(unit.position[0]*0.1+5.0)).abs()<1e-3);
  assert!(top>MAX_SPEED*0.9&&top<=MAX_SPEED);
 }
 #[test] fn reaches_a_goal_right_behind_it(){
  for goal in [[-100.0,5.0],[-600.0,-20.0],[0.0,90.0]] {
   let mut unit=Unit::new([0.0;3],IDENTITY,0.0,BOX);
   unit.send(vec![goal]);
   drive(&mut unit,40.0);
   assert!(!unit.moving(),"never arrived at {goal:?}");
  }
 }
 #[test] fn a_vehicle_turns_round_backwards_and_never_on_the_spot(){
  for i in 0..400 {
   // Goals all round it and near by, those inside its circle as well.
   let (turn,far)=(i as f32*0.7,60.0+(i%20) as f32*40.0);
   let mut unit=Unit::new([0.0;3],IDENTITY,0.0,BOX).wheeled();
   unit.send(vec![[turn.cos()*far,turn.sin()*far]]);
   let mut back=0.0f32;
   for _ in 0..60*20 {
    let (heading,at)=(unit.heading,unit.place());
    unit.step(1.0/60.0,|_,_|0.0);
    let (turned,moved)=(wrap(unit.heading-heading).abs(),(unit.position[0]-at[0]).hypot(unit.position[1]-at[1]));
    assert!(turned<=moved/unit.circle+0.006,"{turned} {moved}");
    back=back.min(unit.speed);
   }
   assert!(!unit.moving(),"never arrived at {turn} {far}");
   if turn.cos()>0.8&&far>300.0{assert_eq!(back,0.0);}
   if turn.cos()< -0.5&&far>300.0{assert!(back< -100.0);}
  }
  // With a wall behind it turns where it stands.
  let mut unit=Unit::new([0.0;3],IDENTITY,0.0,BOX).wheeled();
  (unit.penned,unit.route)=(true,vec![[-900.0,0.0]]);
  drive(&mut unit,20.0);
  assert!(!unit.moving());
 }
 #[test] fn waits_at_a_closed_level_crossing_its_way_leads_over(){
  let mut unit=Unit::new([0.0;3],IDENTITY,0.0,BOX);
  let rails=[[[2000.0,-300.0],[2400.0,-300.0],[2400.0,300.0],[2000.0,300.0]]];
  unit.send(vec![[4000.0,0.0]]);
  for _ in 0..600 {unit.hold=unit.at_gate(&rails);unit.step(1.0/60.0,|_,_|0.0);}
  let nose=unit.position[0]+unit.bounds.1[0];
  assert!((1500.0..=2000.0-GATE+1.0).contains(&nose),"{nose}");
  // Who is on it already leaves it, and who turns off before it drives on.
  unit.position[0]=2100.0;
  assert!(!unit.at_gate(&rails));
  unit.position[0]=1700.0;
  unit.send(vec![[1700.0,3000.0]]);
  assert!(!unit.at_gate(&rails));
 }
 #[test] fn moves_over_to_the_right_and_back(){
  let mut unit=Unit::new([0.0;3],IDENTITY,0.0,BOX);
  unit.send(vec![[6000.0,0.0]]);
  unit.aside=60.0;
  drive(&mut unit,3.0);
  assert!((unit.position[1]+60.0).abs()<1.0&&unit.heading.abs()<0.01,"{:?}",unit.position);
  unit.aside=0.0;
  drive(&mut unit,3.0);
  assert!(unit.position[1].abs()<1.0&&unit.moving());
 }
 #[test] fn follows_a_route_round_a_corner(){
  let mut unit=Unit::new([0.0;3],IDENTITY,0.0,BOX);
  unit.send(vec![[2000.0,0.0],[2000.0,2000.0],[0.0,2000.0]]);
  let mut furthest=0.0f32;
  for _ in 0..60*60 {unit.step(1.0/60.0,|_,_|0.0);furthest=furthest.max(unit.position[0]).max(unit.position[1]);}
  assert!(!unit.moving());
  assert!((unit.position[0]).hypot(unit.position[1]-2000.0)<ARRIVAL_RADIUS);
  // Corners are cut short, never overshot by much.
  assert!(furthest<2000.0+PASSING_RADIUS);
 }
 #[test] fn the_lane_ahead_holds_only_what_is_in_the_way(){
  let mut unit=Unit::new([0.0;3],IDENTITY,0.0,BOX);
  let parked=|x:f32,y:f32|Unit::new([x,y,0.0],IDENTITY,0.0,BOX).body(0.0);
  // Standing, the lane ends LANE_GAP past the nose at x = 150.
  assert!(overlap(&unit.lane(),&parked(330.0,0.0))&&!overlap(&unit.lane(),&parked(350.0,0.0)));
  assert!(!overlap(&unit.lane(),&parked(330.0,130.0))&&!overlap(&unit.lane(),&parked(-330.0,0.0)));
  // Its own length is not part of it, or a unit could never leave one it stands in.
  assert!(!overlap(&unit.lane(),&parked(0.0,0.0)));
  unit.speed=MAX_SPEED;
  assert!(overlap(&unit.lane(),&parked(600.0,0.0))&&!overlap(&unit.lane(),&parked(740.0,0.0)));
  // Turned to the left it looks along +y.
  unit.heading=PI/2.0;
  assert!(overlap(&unit.lane(),&parked(0.0,400.0))&&!overlap(&unit.lane(),&parked(400.0,0.0)));
 }
 #[test] fn clearance_is_measured_to_where_the_unit_will_stand(){
  let mut unit=Unit::new([0.0;3],IDENTITY,0.0,BOX);
  assert_eq!((unit.clearance([250.0,0.0]),unit.clearance([0.0,-160.0]),unit.clearance([100.0,30.0])),(100.0,100.0,0.0));
  assert!((unit.clearance([190.0,90.0])-50.0).abs()<1e-3);
  // On its way up the map it will stand at the goal, turned to the left.
  unit.send(vec![[1000.0,0.0],[1000.0,2000.0]]);
  assert!(unit.clearance([250.0,0.0])>1000.0);
  assert!((unit.clearance([1000.0,2250.0])-100.0).abs()<1e-3&&(unit.clearance([1160.0,2000.0])-100.0).abs()<1e-3);
 }
 #[test] fn a_held_unit_stops_and_keeps_its_route(){
  let mut unit=Unit::new([0.0;3],IDENTITY,0.0,BOX);
  unit.send(vec![[3000.0,0.0]]);
  drive(&mut unit,3.0);
  let (at,lane)=(unit.position[0],unit.lane());
  unit.hold=true;
  drive(&mut unit,2.0);
  // It comes to rest well inside the lane it had at full speed.
  assert!(unit.speed==0.0&&unit.moving());
  assert!(unit.position[0]+BOX.1[0]<lane[1][0]-LANE_GAP&&unit.position[0]>at);
  unit.hold=false;
  drive(&mut unit,20.0);
  assert!(!unit.moving());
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
