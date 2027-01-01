//! What is left to its weight: how things fall, tip over, roll and come to rest, and what pushes them.
use super::*;

/// The units in a metre: forces, masses and friction of the game are in kilograms and metres.
const METRE:f64=40.0;
/// The longest step in which bodies move, in seconds.
const STEP:f64=1.0/60.0;
/// How often the places a body touches the ground with are gone through, and how near the ground they are for that.
const ROUNDS:usize=10;
const TOUCH:f64=0.1;
/// Below this speed nothing bounces, and what stays below `STILL`, in units and in turns a second, for `RESTS` seconds lies still.
const DULL:f64=30.0;
const STILL:(f64,f64)=(8.0,0.12);
const RESTS:f64=0.4;
/// The most a push gives, in units and in radians a second, so that what weighs next to nothing does not leave the map.
const MOST:(f64,f64)=(900.0,15.0);

/// How far around what moves others are looked for that it may run into.
const REACH:f64=200.0;

/// How something left to its weight moves.
#[derive(Debug,Clone,Default,PartialEq,Serialize,Deserialize)]
pub struct Fall {pub speed:[f64;3],spin:[f64;3],
 /// For how long it has lain still, whether a script holds it, and how well it grips the ground if a script said so.
 rests:f64,pub held:bool,pub grip:Option<f64>,
 /// How deep in the ground it was when it was let go, which does not throw it out.
 sunk:Option<f64>,
 /// What it came to lie on that can be taken away from under it, and where that was.
 #[serde(default)]
 on:Option<(u64,[f64;3])>,
 /// Whether it touched the ground or the water in its last step.
 #[serde(skip)]
 touches:bool}
impl Fall {
 pub fn still(&self)->bool{self.held||self.rests>=RESTS}
 pub fn wake(&mut self){(self.rests,self.sunk)=(0.0,None);}
}
#[derive(Debug,Clone,Copy,Default,PartialEq)]
enum Round {#[default] Point,Box,Ball,Roller(usize)}
/// The body of a prototype: where the middle of its model is, how far that reaches from there and how it is round, how
/// easily it turns about each of its axes, and what the prototype says of its weight.
#[derive(Debug,Clone,Default)]
pub(super) struct Shape {middle:[f64;3],half:[f64;3],round:Round,turns:[f64;3],body:RigidBody}
impl Shape {
 pub(super) fn new([low,high]:[[f64;3];2],body:RigidBody)->Shape{
  let half:[f64;3]=std::array::from_fn(|i|((high[i]-low[i])/2.0).max(1.0));
  let odd=|i:usize|(half[(i+1)%3]/half[(i+2)%3]).ln().abs();
  let round=match body.class {
   0|2=>Round::Ball,
   // It is round about the axis whose two others are most alike.
   3|4=>Round::Roller((0..3).min_by(|&a,&b|(odd(a)-half[a]*1e-6).total_cmp(&(odd(b)-half[b]*1e-6))).unwrap_or(2)),
   _=>Round::Box,
  };
  Shape{middle:std::array::from_fn(|i|(low[i]+high[i])/2.0),half,round,turns:std::array::from_fn(|i|3.0/(half[(i+1)%3].powi(2)+half[(i+2)%3].powi(2))),body}
 }
 /// How far it is from its middle to its sides, taken as a ball: neither its longest nor its shortest way.
 fn wide(&self)->f64{let mut half=self.half;half.sort_by(f64::total_cmp);half[1]}
 fn mass(&self)->f64{if self.body.mass>0.0{self.body.mass.into()}else{10.0}}
 /// What a turning push does to it, for one kilogram, while it is turned like that.
 fn turned(&self,turn:&[f64;9],push:[f64;3])->[f64;3]{
  let own:[f64;3]=std::array::from_fn(|i|(turn[i]*push[0]+turn[3+i]*push[1]+turn[6+i]*push[2])*self.turns[i]);
  std::array::from_fn(|i|dot([turn[3*i],turn[3*i+1],turn[3*i+2]],own))
 }
 /// Where it can touch ground that rises like that, from its middle. What is round touches it right below, so that it rolls.
 fn arms(&self,turn:&[f64;9],up:[f64;3])->Vec<[f64;3]>{
  let half=self.half;
  let out=|local:[f64;3]|world([0.0;3],turn,local.map(|v|v as f32));
  match self.round {
   Round::Point=>vec![[0.0;3]],
   Round::Box=>(0..8).map(|n|out(std::array::from_fn(|i|if n>>i&1==0{-half[i]}else{half[i]}))).collect(),
   Round::Ball=>vec![up.map(|n|-n*half[2])],
   Round::Roller(along)=>{
    let (a,b)=((along+1)%3,(along+2)%3);
    let below=|i:usize|-dot([turn[i],turn[3+i],turn[6+i]],up);
    let first=below(b).atan2(below(a));
    (0..8).map(|n|{
     let (sin,cos)=(first+f64::from(n/2)*std::f64::consts::FRAC_PI_2).sin_cos();
     let mut at=[0.0;3];
     (at[along],at[a],at[b])=(if n%2==0{-half[along]}else{half[along]},cos*half[a],sin*half[b]);
     out(at)
    }).collect()
   },
  }
 }
 fn centre(&self,at:[f64;3],turn:&[f64;9])->[f64;3]{world(at,turn,self.middle.map(|v|v as f32))}
 /// Where it can touch what it lies on, which may be smaller than it is: its corners and the middles between them.
 fn knobs(&self,turn:&[f64;9])->Vec<[f64;3]>{
  (0..27).filter(|&n|n!=13).map(|n|world([0.0;3],turn,std::array::from_fn(|i|((n/[1,3,9][i]%3-1) as f64*self.half[i]) as f32))).collect()
 }
}
/// How high a box reaches up at a place, if it does there.
fn top(solid:&Solid,place:[f64;3])->Option<f64>{
 let (middle,turn,half)=solid;
 let off=plus(place,*middle,-1.0);
 let (mut low,mut high)=(f64::MIN,f64::MAX);
 for i in 0..3 {
  let (at,rises)=(off[0]*turn[i]+off[1]*turn[3+i],turn[6+i]);
  if rises.abs()<1e-6{if at.abs()>half[i]{return None;}continue;}
  let [a,b]=[(-half[i]-at)/rises,(half[i]-at)/rises];
  (low,high)=(low.max(a.min(b)),high.min(a.max(b)));
 }
 (low<=high).then_some(middle[2]+high)
}
/// Half of how high a box is as it is turned.
fn rise(solid:&Solid)->f64{(0..3).map(|i|(solid.1[6+i]*solid.2[i]).abs()).sum()}
/// How much of the height of what lies below something may sink in and still lie on it, not beside it.
const LEDGE:f64=0.4;
fn dot(a:[f64;3],b:[f64;3])->f64{a[0]*b[0]+a[1]*b[1]+a[2]*b[2]}
fn cross(a:[f64;3],b:[f64;3])->[f64;3]{[a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0]]}
fn plus(a:[f64;3],b:[f64;3],share:f64)->[f64;3]{std::array::from_fn(|i|a[i]+b[i]*share)}
fn at_most(v:[f64;3],most:f64)->[f64;3]{let long=dot(v,v).sqrt();if long>most{v.map(|n|n*most/long)}else{v}}

/// Something that ran into something else, or with `None` into the ground or the water. One that is `driven` follows a way a script gave it.
pub(super) struct Strike {pub who:u64,pub whom:Option<u64>,pub driven:bool}
/// How large a person is that something runs into, from the middle.
const BODY:[f64;3]=[10.0,10.0,36.0];
/// How far around what moves others are looked for that it may strike.
const STRIKES:f64=900.0;
type Solid=([f64;3],[f64;9],[f64;3]);
/// Whether two boxes share some room. Each is its middle, how it is turned, and how far it reaches along its own axes.
// shortcut: only the six directions of their sides are tried, so two that pass each other edge to edge count as one step too near; try the edges as well once that matters.
fn meet(a:&Solid,b:&Solid)->bool{
 let apart=plus(a.0,b.0,-1.0);
 let axis=|solid:&Solid,i:usize|[solid.1[i],solid.1[3+i],solid.1[6+i]];
 let reach=|solid:&Solid,way:[f64;3]|(0..3).map(|i|solid.2[i]*dot(axis(solid,i),way).abs()).sum::<f64>();
 [a,b].iter().all(|solid|(0..3).all(|i|{let way=axis(solid,i);dot(apart,way).abs()<reach(a,way)+reach(b,way)}))
}
impl Thing {
 /// Whether others can run into it.
 pub(super) fn solid(&self)->bool{!self.gone&&!self.hidden&&!self.ghost&&!self.carried()&&!self.seated()&&matches!(self.kind,OBJECT|PERSON|VEHICLE|HOUSE|OPEN_HOUSE)}
 fn driven(&self)->bool{self.kind==OBJECT&&matches!(self.actions.front(),Some(Action::Move{going:true,..}))}
 /// Whether it runs into others: what falls, and what a script sends somewhere.
 pub(super) fn strikes(&self)->bool{self.solid()&&(self.driven()||!self.rooted&&self.fall.as_ref().is_some_and(|fall|!fall.still()))}
}
impl Stage {
 fn body(&mut self,id:u64)->Option<Solid>{
  let (kind,at,turn,prototype)=self.thing(id).map(|thing|(thing.kind,thing.position,thing.rotation,thing.prototype.clone()))?;
  if kind==PERSON{return Some((plus(at,[0.0,0.0,BODY[2]],1.0),turn,BODY));}
  let shape=self.shape(&prototype);
  (shape.round!=Round::Point).then(||(shape.centre(at,&turn),turn,shape.half))
 }
 /// What runs into what right now.
 pub(super) fn strikes(&mut self)->Vec<Strike>{
  let moving:Vec<(u64,[f64;3],bool,bool)>=self.things.iter().filter(|thing|thing.strikes()).map(|thing|(thing.id,thing.position,thing.driven(),thing.fall.as_ref().is_some_and(|fall|fall.touches))).collect();
  let mut strikes=Vec::new();
  for (n,&(who,at,driven,touches)) in moving.iter().enumerate() {
   if touches{strikes.push(Strike{who,whom:None,driven});}
   let Some(body)=self.body(who) else{continue};
   let near:Vec<u64>=self.things.iter().filter(|thing|thing.id!=who&&thing.solid()&&distance(at,thing.position)<STRIKES&&!moving[..n].iter().any(|before|before.0==thing.id)).map(|thing|thing.id).collect();
   strikes.extend(near.into_iter().filter(|&other|self.body(other).is_some_and(|other|meet(&body,&other))).map(|other|Strike{who,whom:Some(other),driven}));
  }
  strikes
 }
 /// Takes a thing along that is left to its weight and was run into by something so fast.
 pub(super) fn shove(&mut self,id:u64,speed:[f64;3]){
  let Some(fall)=self.thing_mut(id).filter(|thing|thing.kind==OBJECT&&!thing.rooted).and_then(|thing|thing.fall.as_mut()).filter(|fall|!fall.held) else{return};
  if dot(fall.speed,speed)<dot(speed,speed){fall.speed=at_most(plus(speed,[0.0,0.0,dot(speed,speed).sqrt()],0.3),MOST.0);fall.wake();}
 }
 /// The body of a prototype. One without a model, and one of the persons, is a point: it falls and does not turn.
 fn shape(&mut self,prototype:&str)->Shape{
  if let Some(shape)=self.shapes.get(prototype){return shape.clone();}
  let body=self.prototype(prototype).body.unwrap_or_default();
  let shape=self.root.as_ref().and_then(|root|assets::bounds(root,prototype)).map(|bounds|Shape::new(bounds,body)).unwrap_or(Shape{body,..Shape::default()});
  self.shapes.insert(prototype.to_string(),shape.clone());
  shape
 }
 /// What a script calls the mass of a thing.
 pub(super) fn mass(&mut self,id:u64)->Option<f64>{let prototype=self.thing(id)?.prototype.clone();Some(self.prototype(&prototype).body.map_or(0.0,|body|body.mass.into()))}
 /// Pushes a thing at a place of the world with a force that lasts one step of the physics.
 // shortcut: that a force is in newtons and lasts one step follows from the forces and masses of missions 1, 2, 17 and 20; measure one in the game.
 pub(super) fn push_at(&mut self,id:u64,place:[f64;3],force:[f64;3]){
  let Some(prototype)=self.thing(id).filter(|thing|matches!(thing.kind,OBJECT|HOUSE|OPEN_HOUSE)&&!thing.rooted).map(|thing|thing.prototype.clone()) else{return};
  if force.iter().chain(&place).any(|n|!n.is_finite()){return;}
  let shape=self.shape(&prototype);
  let Some(thing)=self.thing_mut(id) else{return};
  let push=force.map(|n|n/shape.mass()*METRE*PHYSICS.0);
  let lever=plus(place,shape.centre(thing.position,&thing.rotation),-1.0);
  let fall=thing.fall.get_or_insert_with(Fall::default);
  fall.speed=at_most(plus(fall.speed,push,1.0),MOST.0);
  fall.spin=at_most(plus(fall.spin,shape.turned(&thing.rotation,cross(lever,push)),1.0),MOST.1);
  fall.held=false;
  fall.wake();
 }
 /// Throws what lies about near an explosion and is not fixed.
 // shortcut: only what its prototype or a script lets move, and neither walls nor glass break; let them once a scene shows it.
 pub(super) fn throw(&mut self,from:u64,centre:[f64;3],force:f64,radius:f64){
  let near:Vec<(u64,String)>=self.things.iter().filter(|thing|thing.id!=from&&thing.kind==OBJECT&&!thing.gone&&!thing.hidden&&!thing.carried()&&distance(centre,thing.position)<radius).map(|thing|(thing.id,thing.prototype.clone())).collect();
  for (id,prototype) in near {
   let loose=self.thing(id).is_some_and(|thing|thing.fall.as_ref().is_some_and(|fall|!fall.held));
   if !loose&&!self.prototype(&prototype).body.is_some_and(|body|body.movable){continue;}
   let shape=self.shape(&prototype);
   let Some(thing)=self.thing(id) else{continue};
   let middle=shape.centre(thing.position,&thing.rotation);
   let away=plus(middle,centre,-1.0);
   let far=dot(away,away).sqrt().max(1.0);
   let share=force*(1.0-far/radius).max(0.0).powi(2);
   // The blast lifts what stands on the ground, from below its middle, and so turns it.
   let push=[away[0]/far,away[1]/far,(away[2]/far).max(0.0)+0.6].map(|n|n*share);
   let below=plus(middle,[0.0,0.0,-shape.half[2]/3.0],1.0);
   self.push_at(id,below,push);
  }
 }
 /// Lets things move that were left to their weight, down to the ground or, what is buoyant, onto the water.
 // shortcut: they touch the ground, the water, what is loose and vehicles, but fall through roofs; let those hold them once something has to land on one.
 pub(super) fn fall(&mut self,dt:f64){
  // What something lay on is gone or went away.
  let hangs=|thing:&Thing|thing.fall.as_ref().filter(|fall|fall.still()&&!fall.held).and_then(|fall|fall.on).is_some_and(|(below,at)|self.thing(below).is_none_or(|below|below.gone||below.hidden||distance(below.position,at)>1.0));
  for id in self.things.iter().filter(|thing|!thing.gone&&hangs(thing)).map(|thing|thing.id).collect::<Vec<_>>(){if let Some(fall)=self.thing_mut(id).and_then(|thing|thing.fall.as_mut()){fall.wake();}}
  let falling:Vec<(u64,String,bool)>=self.things.iter().filter(|thing|!thing.gone&&!thing.rooted&&thing.fall.as_ref().is_some_and(|fall|!fall.still())).map(|thing|(thing.id,thing.prototype.clone(),thing.kind==PERSON)).collect();
  let steps=(dt/STEP-1e-6).ceil().max(1.0);
  for (id,prototype,person) in falling {
   let shape=if person{Shape::default()}else{self.shape(&prototype)};
   let Some(thing)=self.thing(id) else{continue};
   let (floats,sinks,before)=(thing.floats,thing.sinks,(thing.position,thing.rotation));
   let Some(mut fall)=thing.fall.clone() else{continue};
   let (mut at,mut turn)=before;
   let under=if person||sinks{Vec::new()}else{self.below(id,at)};
   for _ in 0..steps as usize{if !fall.still(){self.tumble(&shape,&mut fall,&mut at,&mut turn,(floats,sinks),&under,dt/steps);}}
   if shape.body.movable{self.knock(id,&shape,&mut fall,&mut at,&turn);}
   let Some(thing)=self.thing_mut(id) else{continue};
   (thing.position,thing.rotation,thing.fall)=(at,turn,Some(fall));
   if (at,turn)!=before{self.changes.push(Change::Moved(id));}
  }
 }
 /// What is near that something can come to lie on: what is loose itself, and vehicles.
 fn below(&mut self,id:u64,at:[f64;3])->Vec<(u64,Solid)>{
  let near:Vec<(u64,String,bool)>=self.things.iter().filter(|thing|thing.id!=id&&thing.solid()&&matches!(thing.kind,OBJECT|VEHICLE)&&!thing.sinks&&distance(at,thing.position)<REACH).map(|thing|(thing.id,thing.prototype.clone(),thing.kind==VEHICLE)).collect();
  near.into_iter().filter_map(|(other,prototype,vehicle)|(vehicle||self.prototype(&prototype).body.is_some_and(|body|body.movable)).then(||Some((other,self.body(other)?)))?).collect()
 }
 /// Keeps a loose thing out of the others beside it, which take over some of its speed.
 fn knock(&mut self,id:u64,shape:&Shape,fall:&mut Fall,at:&mut [f64;3],turn:&[f64;9]){
  let near:Vec<(u64,String)>=self.things.iter().filter(|thing|thing.id!=id&&thing.kind==OBJECT&&!thing.gone&&!thing.hidden&&!thing.rooted&&!thing.carried()&&distance(*at,thing.position)<REACH).map(|thing|(thing.id,thing.prototype.clone())).collect();
  for (other,prototype) in near {
   if !self.prototype(&prototype).body.is_some_and(|body|body.movable){continue;}
   let theirs=self.shape(&prototype);
   let Some(thing)=self.thing_mut(other) else{continue};
   let apart=plus(shape.centre(*at,turn),theirs.centre(thing.position,&thing.rotation),-1.0);
   let (far,wide)=(dot(apart,apart).sqrt(),shape.wide()+theirs.wide());
   let [own,other]=[([0.0;3],*turn,shape.half),([0.0;3],thing.rotation,theirs.half)].map(|solid|rise(&solid));
   // One of them lies on the other.
   if far>=wide||apart[2].abs()>own+other-2.0*LEDGE*own.min(other){continue;}
   let flat=apart[0].hypot(apart[1]);
   let way=if flat>1e-3{[apart[0]/flat,apart[1]/flat,0.0]}else{[1.0,0.0,0.0]};
   *at=plus(*at,way,wide-far);
   let toward=-dot(fall.speed,way);
   if toward<=STILL.0{continue;}
   let share=theirs.mass()/(shape.mass()+theirs.mass());
   fall.speed=plus(fall.speed,way,toward*share);
   let hit=thing.fall.get_or_insert_with(Fall::default);
   hit.speed=plus(hit.speed,way,-toward*(1.0-share));
   hit.wake();
  }
 }
 /// One step of one body.
 fn tumble(&self,shape:&Shape,fall:&mut Fall,at:&mut [f64;3],turn:&mut [f64;9],(floats,sinks):(bool,bool),under:&[(u64,Solid)],dt:f64){
  let mut centre=shape.centre(*at,turn);
  let (origin,height)=(at[2],centre[2]);
  // What the body meets at a place: the ground, or the water it swims on.
  let ground=|place:[f64;3]|{
   let ground=self.floor_height(place[0],place[1]).unwrap_or(origin);
   if sinks{ground-ABYSS}else if floats{self.water_level([place[0],place[1],height]).map_or(ground,|level|level.max(ground))}else{ground}
  };
  let props=|place:[f64;3]|under.iter().filter_map(|(id,solid)|{let top=top(solid,place)?;(place[2]>top-2.0*LEDGE*rise(solid)).then_some((top,*id))}).max_by(|a,b|a.0.total_cmp(&b.0));
  let bed=|place:[f64;3]|{let ground=ground(place);props(place).map_or(ground,|prop|prop.0.max(ground))};
  // What lies on something else lies on its level top.
  let slope=|i:usize|{let mut to=[centre;2];to[0][i]-=METRE/2.0;to[1][i]+=METRE/2.0;(ground(to[0])-ground(to[1]))/METRE};
  let up=[slope(0),slope(1),1.0];
  let up=up.map(|n|n/dot(up,up).sqrt());
  let arms=|turn:&[f64;9]|{let mut arms=shape.arms(turn,up);if !under.is_empty()&&shape.round==Round::Box{arms.extend(shape.knobs(turn));}arms};
  let depth=|centre:[f64;3],arm:[f64;3]|{let place=plus(centre,arm,1.0);bed(place)-place[2]};
  let sunk=*fall.sunk.get_or_insert_with(||arms(turn).into_iter().map(|arm|depth(centre,arm)).fold(0.0,f64::max));
  fall.speed[2]-=PHYSICS.1*dt;
  let touching:Vec<([f64;3],f64)>=arms(turn).into_iter().filter(|&arm|depth(centre,arm)-sunk>-TOUCH)
   .map(|arm|{let onto=fall.speed[2]+cross(fall.spin,arm)[2];(arm,if -onto>DULL{-onto*f64::from(shape.body.bounce)}else{0.0})}).collect();
  fall.touches=!touching.is_empty();
  if fall.touches {
   // Four corners of a box share its weight, and each may hold as much as the friction says.
   let grip=(4.0*fall.grip.unwrap_or(shape.body.friction.into())/(shape.mass()*PHYSICS.1/METRE)).clamp(0.05,1.2);
   let gives=|arm:[f64;3],way:[f64;3]|1.0+dot(cross(shape.turned(turn,cross(arm,way)),arm),way);
   let mut held=vec![(0.0,[0.0;3]);touching.len()];
   for round in 0..ROUNDS {
    // There and back, so that no corner always comes first.
    for i in 0..touching.len() {
     let i=if round%2==0{i}else{touching.len()-1-i};
     let ((arm,bounce),held)=(touching[i],&mut held[i]);
     let push=|fall:&mut Fall,way:[f64;3],much:f64|{fall.speed=plus(fall.speed,way,much);fall.spin=plus(fall.spin,shape.turned(turn,cross(arm,way)),much);};
     let moves=|fall:&Fall|plus(fall.speed,cross(fall.spin,arm),1.0);
     let more=((bounce-dot(moves(fall),up))/gives(arm,up)).max(-held.0);
     push(fall,up,more);
     held.0+=more;
     let along=moves(fall);
     let along=plus(along,up,-dot(along,up));
     let fast=dot(along,along).sqrt();
     if fast<1e-6{continue;}
     let way=along.map(|n|-n/fast);
     // What a corner took too much of in one round it gives back in the next.
     let holds=at_most(plus(held.1,way,fast/gives(arm,way)),grip*held.0);
     push(fall,plus(holds,held.1,-1.0),1.0);
     held.1=holds;
    }
   }
   let slows=(-dt*(0.5+f64::from(shape.body.roll).min(5.0))).exp();
   fall.spin=fall.spin.map(|n|n*slows);
  }
  centre=plus(centre,fall.speed,dt);
  let round=fall.spin.map(|n|n*dt);
  let next:[f64;9]=std::array::from_fn(|i|{let column=i%3;turn[i]+cross(round,[turn[column],turn[3+column],turn[6+column]])[i/3]});
  if dot(round,round)>1e-14{*turn=between(&next,&next,0.0);}
  let deepest=arms(turn).into_iter().map(|arm|depth(centre,arm)).fold(f64::MIN,f64::max)-sunk;
  centre[2]+=deepest.max(0.0);
  let quiet=deepest>-1.0&&dot(fall.speed,fall.speed).sqrt()<STILL.0&&dot(fall.spin,fall.spin).sqrt()<STILL.1;
  fall.rests=if quiet{fall.rests+dt}else{0.0};
  if fall.still(){(fall.speed,fall.spin)=([0.0;3],[0.0;3]);}
  fall.on=arms(turn).into_iter().filter_map(|arm|{let place=plus(centre,arm,1.0);props(place).filter(|prop|prop.0-place[2]>-1.0&&prop.0>ground(place))}).next().and_then(|prop|Some((prop.1,self.thing(prop.1)?.position)));
  let middle=shape.centre([0.0;3],turn);
  *at=plus(centre,middle,-1.0);
 }
}

#[cfg(test)]
mod tests {
 use super::*;
 fn field(raise:impl Fn(usize,usize)->u16)->Stage{
  let mut stage=Stage::default();
  stage.ground=Some((9,9,(0..81).map(|i|raise(i%9,i/9)).collect()));
  stage
 }
 fn put(stage:&mut Stage,id:u64,half:[f64;3],class:u32,at:[f64;3]){
  let body=RigidBody{class,mass:10.0,friction:30.0,bounce:0.2,roll:0.1,movable:true};
  let prototype=format!("{id}.e4p");
  stage.shapes.insert(prototype.clone(),Shape::new([half.map(|n|-n),half],body));
  stage.prototypes.insert(prototype.clone(),Prototype{body:Some(body),..Prototype::default()});
  stage.add(Thing::new(id,"piece",&prototype,OBJECT,at));
  stage.method(id,"EnablePhysicsSimulation",&[]);
 }
 fn rest(stage:&mut Stage,id:u64)->([f64;3],[f64;9]){
  for _ in 0..600{stage.fall(1.0/30.0);}
  assert_eq!(stage.method(id,"IsPhysicsFreezed",&[]).map(|still|still.truth()),Some(true));
  let thing=stage.thing(id).unwrap();
  (thing.position,thing.rotation)
 }
 #[test] fn a_pillar_pushed_at_its_top_tips_over_and_lies_still(){
  let mut stage=field(|_,_|32512);
  for (id,y) in [(1,-200.0),(2,0.0)]{put(&mut stage,id,[10.0,10.0,60.0],1,[0.0,y,61.0]);}
  let vector=|v:[f64;3]|Value::vector(v);
  stage.method(2,"ApplyForce",&[Value::Int(0),vector([0.0,0.0,120.0]),vector([1000.0,0.0,0.0])]);
  let speed=vector([0.0;3]);
  stage.method(2,"GetPhysicsLinearVelocity",&[Value::Int(0),speed.clone()]);
  assert!(speed.as_vector().unwrap()[0]>100.0);
  let (stood,lay)=(rest(&mut stage,1),rest(&mut stage,2));
  assert!((stood.0[2]-60.0).abs()<0.1&&stood.1[8]>0.999,"{stood:?}");
  assert!((lay.0[2]-10.0).abs()<0.5&&lay.1[8].abs()<0.05&&lay.0[0]>25.0,"{lay:?}");
 }
 #[test] fn a_barrel_rolls_down_a_slope_where_a_box_stays(){
  // Eight units down to every sixty-four.
  let mut stage=field(|x,_|32512+1024-128*x as u16);
  put(&mut stage,1,[10.0,30.0,10.0],3,[-150.0,0.0,60.0]);
  put(&mut stage,2,[10.0,30.0,10.0],1,[-150.0,90.0,60.0]);
  let ways=[1,2].map(|id|{for _ in 0..60{stage.fall(1.0/30.0);}stage.thing(id).unwrap().position[0]+150.0});
  assert!(ways[0]>40.0&&ways[1].abs()<15.0,"{ways:?}");
 }
 #[test] fn a_rolling_barrel_pushes_another_and_does_not_end_in_it(){
  let mut stage=field(|_,_|32512);
  for (id,x) in [(1,-80.0),(2,0.0)]{put(&mut stage,id,[10.0,30.0,10.0],3,[x,0.0,10.0]);}
  stage.method(1,"SetPhysicsVelocity",&[200.0,0.0,0.0].map(Value::Float));
  let (first,second)=(rest(&mut stage,1).0,rest(&mut stage,2).0);
  assert!(second[0]>20.0&&second[0]-first[0]>19.0,"{first:?} {second:?}");
 }
 #[test] fn boxes_lie_on_each_other_and_come_down_when_the_lowest_goes(){
  let mut stage=field(|_,_|32512);
  for (id,half,z) in [(1,20.0,20.0),(2,15.0,58.0),(3,30.0,120.0)]{put(&mut stage,id,[half,half,half],1,[id as f64,0.0,z]);}
  let heights=[1,2,3].map(|id|rest(&mut stage,id).0[2]);
  assert!([20.0,55.0,100.0].iter().zip(heights).all(|(want,got)|(want-got).abs()<1.0),"{heights:?}");
  stage.thing_mut(1).unwrap().gone=true;
  let heights=[2,3].map(|id|rest(&mut stage,id).0[2]);
  assert!([15.0,60.0].iter().zip(heights).all(|(want,got)|(want-got).abs()<1.0),"{heights:?}");
 }
 #[test] fn boxes_meet_as_they_are_turned(){
  let (sin,cos)=std::f64::consts::FRAC_PI_4.sin_cos();
  let turned=[cos,-sin,0.0,sin,cos,0.0,0.0,0.0,1.0];
  let still=[1.0,0.0,0.0,0.0,1.0,0.0,0.0,0.0,1.0];
  let long=|turn:[f64;9]|([0.0;3],turn,[100.0,5.0,5.0]);
  let small=([60.0,60.0,0.0],still,[10.0;3]);
  assert!(meet(&long(turned),&small)&&!meet(&long(still),&small));
  assert!(!meet(&long(turned),&([60.0,60.0,30.0],still,[10.0;3])));
 }
 #[test] fn a_blast_throws_what_is_loose_and_nothing_else(){
  let mut stage=field(|_,_|32512);
  for (id,x) in [(1,60.0),(2,-60.0),(3,60.0)]{put(&mut stage,id,[8.0;3],1,[x,0.0,8.0]);stage.method(id,"DisablePhysicsSimulation",&[]);}
  stage.prototypes.get_mut("2.e4p").unwrap().body.as_mut().unwrap().movable=false;
  stage.method(3,"SetPhysicsStatic",&[Value::Int(1)]);
  stage.throw(9,[0.0;3],2000.0,700.0);
  let (thrown,_)=rest(&mut stage,1);
  assert!(thrown[0]>100.0&&thrown[0]<1500.0&&(thrown[2]-8.0).abs()<0.5,"{thrown:?}");
  assert_eq!([2,3].map(|id|stage.thing(id).unwrap().position[0]),[-60.0,60.0]);
 }
}
