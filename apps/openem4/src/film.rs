//! The camera while a mission shows a scene: flights to the cameras of the map, going along with a thing, and the black bars.
use serde::{Deserialize,Serialize};
use em4_formats::e4m::View;

/// How long the camera takes back to the player where the mission does not say, how long the bars take where it does not
/// say, and how long a picture that went black takes to open again, in seconds.
/// The time of the bars is the one in the settings of the game.
// shortcut: the other two are guesses; watch a scene in the game for them.
const BACK:f64=2.0;
const BARS:f64=3.0;
const OPENS:f64=1.0;
/// How long a scene keeps the camera after the last thing it did with it, in seconds.
// shortcut: some scenes wait for things to collide, which nothing here does, and would never let go; drop this once they end.
const PATIENCE:f64=30.0;
/// The share of half the picture a bar covers in a scene: the settings of the game have it 128 high, in a picture of 768.
const BAR:f64=1.0/3.0;

#[derive(Serialize,Deserialize)]
struct Flight{from:View,to:View,since:f64,lasts:f64,back:bool}
#[derive(Serialize,Deserialize)]
struct Chase{who:u64,off:[f64;3],spin:f64,aims:bool}
#[derive(Default,Serialize,Deserialize)]
struct Bars{from:f64,to:f64,since:f64,lasts:f64,holds:Option<f64>}
#[derive(Default,Serialize,Deserialize)]
pub struct Film {
 pub cameras:Vec<(String,View)>,
 /// Where the camera stands. The world tells while the player moves it, and is told while a scene does.
 pub view:View,
 running:bool,
 /// How fast time goes by, if the scene says so.
 pace:Option<f64>,
 /// When the scene last did something with the camera, `None` once it was given back to the player.
 busy:Option<f64>,
 home:Option<View>,
 flight:Option<Flight>,chase:Option<Chase>,
 /// Until when the ground shakes, and how far.
 shake:(f64,f64),
 bars:Bars,
}
/// Where a camera stands that looks at a place from this height.
pub fn above(at:[f64;3],height:f64,yaw:f64,pitch:f64)->View{
 let ahead=(height-at[2])/pitch.clamp(1.0,90.0).to_radians().tan();
 let (sin,cos)=yaw.to_radians().sin_cos();
 View{eye:[at[0]-cos*ahead,at[1]-sin*ahead,height].map(|v|v as f32),yaw:yaw as f32,pitch:pitch as f32}
}
fn between(a:&View,b:&View,part:f32)->View{
 let turn=(b.yaw-a.yaw+180.0).rem_euclid(360.0)-180.0;
 View{eye:std::array::from_fn(|i|a.eye[i]+(b.eye[i]-a.eye[i])*part),yaw:a.yaw+turn*part,pitch:a.pitch+(b.pitch-a.pitch)*part}
}
impl Film {
 pub fn camera(&self,name:&str)->Option<View>{self.cameras.iter().find(|(own,_)|own.eq_ignore_ascii_case(name)).map(|&(_,view)|view)}
 /// The player's view when the map opens, which the mission did not know yet when it began its first scene.
 pub fn open(&mut self,view:View){
  self.view=view;
  if let Some(home)=&mut self.home{*home=view;}
  if let Some(flight)=&mut self.flight{flight.from=view;}
 }
 pub fn flies(&self)->bool{self.flight.is_some()}
 pub fn running(&self)->bool{self.running}
 pub fn slow(&mut self,pace:f64){self.pace=Some(pace.clamp(0.05,4.0));}
 /// How many seconds pass in a second. No mission sets it back after a scene, so it ends with it.
 pub fn pace(&self)->f64{self.pace.filter(|_|self.running).unwrap_or(1.0)}
 /// Whether a scene moves the camera, not the player.
 pub fn steers(&self)->bool{self.running&&self.busy.is_some()||self.flight.is_some()}
 pub fn begin(&mut self,now:f64){
  self.busy=Some(now);
  if self.running{return;}
  // One that starts while the camera is still on its way back returns to where the last one began.
  self.home=Some(self.flight.as_ref().filter(|flight|flight.back).map_or(self.view,|flight|flight.to));
  self.running=true;
 }
 pub fn end(&mut self,back:bool,seconds:Option<f64>,now:f64){
  // Some missions end a scene twice.
  if !self.running{return;}
  (self.running,self.pace)=(false,None);
  self.release(back,seconds,now);
 }
 fn release(&mut self,back:bool,seconds:Option<f64>,now:f64){
  self.chase=None;self.flight=None;
  // Not every mission takes the bars away itself. A black picture opens on its own.
  if self.bars.holds.is_none()&&self.bars.to>0.0{self.draw_bars(Some(0.0),None,None,now);}
  let Some(home)=self.home.take().filter(|home|back&&*home!=self.view) else{return};
  self.fly(home,seconds.unwrap_or(BACK),now);
  if let Some(flight)=&mut self.flight{flight.back=true;}
 }
 pub fn fly(&mut self,to:View,seconds:f64,now:f64){self.chase=None;self.busy=self.busy.map(|_|now+seconds);self.flight=Some(Flight{from:self.view,to,since:now,lasts:seconds.max(0.01),back:false});}
 pub fn jump(&mut self,to:View){(self.chase,self.flight,self.view)=(None,None,to);}
 /// Goes along with a thing at `at`, and looks at it if `aims`.
 pub fn follow(&mut self,who:u64,at:[f64;3],aims:bool){
  let spin=self.chase.as_ref().filter(|chase|chase.who==who).map_or(0.0,|chase|chase.spin);
  self.chase=Some(Chase{who,off:std::array::from_fn(|i|f64::from(self.view.eye[i])-at[i]),spin,aims});
 }
 /// Circles what it goes along with, in degrees a second.
 pub fn circle(&mut self,spin:f64){if let Some(chase)=&mut self.chase{chase.spin=spin;}}
 pub fn shake(&mut self,seconds:f64,far:f64,now:f64){self.shake=(now+seconds,far);}
 pub fn draw_bars(&mut self,to:Option<f64>,seconds:Option<f64>,holds:Option<f64>,now:f64){
  self.bars=Bars{from:self.bars(now),to:to.unwrap_or(BAR),since:now,lasts:seconds.unwrap_or(BARS).max(0.01),holds};
 }
 /// How much of its half of the picture each bar covers.
 pub fn bars(&self,now:f64)->f64{
  let bars=&self.bars;
  let past=now-bars.since;
  let opened=bars.holds.map_or(0.0,|holds|((past-bars.lasts-holds)/OPENS).clamp(0.0,1.0));
  if bars.lasts==0.0{return 0.0;}
  (bars.from+(bars.to-bars.from)*(past/bars.lasts).clamp(0.0,1.0))*(1.0-opened)
 }
 /// Whom the camera goes along with.
 pub fn chased(&self)->Option<u64>{self.chase.as_ref().map(|chase|chase.who)}
 /// Moves the camera on. `true` when it arrives where the mission sent it.
 pub fn step(&mut self,now:f64,dt:f64,chased:Option<[f64;3]>)->bool{
  if let (Some(chase),Some(at))=(&mut self.chase,chased) {
   let turn=chase.spin*dt;
   let (sin,cos)=turn.to_radians().sin_cos();
   chase.off=[chase.off[0]*cos-chase.off[1]*sin,chase.off[0]*sin+chase.off[1]*cos,chase.off[2]];
   self.view.eye=std::array::from_fn(|i|(at[i]+chase.off[i]) as f32);
   if chase.aims {
    self.view.yaw=(-chase.off[1]).atan2(-chase.off[0]).to_degrees() as f32;
    self.view.pitch=chase.off[2].atan2(chase.off[0].hypot(chase.off[1])).to_degrees() as f32;
   } else {self.view.yaw+=turn as f32;}
  }
  if self.running&&self.busy.is_some_and(|since|now-since>PATIENCE) {
   self.busy=None;
   self.release(true,None,now);
  }
  let Some(flight)=&self.flight else{return false};
  let part=((now-flight.since)/flight.lasts).clamp(0.0,1.0) as f32;
  self.view=between(&flight.from,&flight.to,part*part*(3.0-2.0*part));
  if part<1.0{return false;}
  let told=!flight.back;
  self.flight=None;
  told
 }
 /// What the camera shows now, with the shaking of the ground.
 pub fn seen(&self,now:f64)->View{
  let mut view=self.view;
  for (eye,off) in view.eye.iter_mut().zip(self.tremor(now)){*eye+=off;}
  view
 }
 /// How far the shaking of the ground moves the camera now.
 pub fn tremor(&self,now:f64)->[f32;3]{
  if now<self.shake.0{[31.0,37.0,43.0].map(|pace|((now*pace).sin()*self.shake.1) as f32)}else{[0.0;3]}
 }
}

#[cfg(test)]
mod tests {
 use super::*;
 #[test] fn a_scene_flies_there_and_back(){
  let (start,shot)=(View{eye:[0.0,0.0,1000.0],yaw:170.0,pitch:45.0},View{eye:[400.0,0.0,500.0],yaw:-170.0,pitch:55.0});
  let mut film=Film{view:start,cameras:vec![("CS1".into(),shot)],..Film::default()};
  assert!(!film.steers()&&film.bars(0.0)==0.0);
  film.begin(0.0);film.draw_bars(None,None,None,0.0);
  film.fly(film.camera("cs1").unwrap(),2.0,0.0);
  assert!(!film.step(1.0,1.0,None));
  // The short way round.
  assert!((film.view.yaw-180.0).abs()<0.01&&(film.view.eye[0]-200.0).abs()<0.01,"{:?}",film.view);
  assert!(film.step(2.0,1.0,None)&&film.steers()&&film.bars(3.0)==BAR);
  film.end(true,Some(4.0),2.0);film.end(true,Some(4.0),2.5);
  // Another one on the way back does not take the half-way place for the player's.
  film.step(4.0,2.0,None);film.begin(4.0);film.end(true,Some(1.0),4.0);
  assert!(!film.step(5.0,1.0,None)&&film.view==start&&!film.steers()&&film.bars(5.0)==0.0);
 }
 #[test] fn a_scene_that_never_ends_lets_the_camera_go(){
  let mut film=Film::default();
  film.begin(0.0);film.draw_bars(None,None,None,0.0);
  film.fly(View{eye:[100.0,0.0,0.0],yaw:0.0,pitch:45.0},10.0,0.0);
  film.step(10.0,10.0,None);film.step(39.0,29.0,None);
  film.slow(0.4);
  assert!(film.steers()&&film.pace()==0.4);
  film.step(41.0,2.0,None);film.step(44.0,3.0,None);
  assert!(!film.steers()&&film.running()&&film.view==View::default()&&film.bars(44.0)==0.0);
  film.end(true,None,44.0);film.begin(50.0);
  assert_eq!(film.pace(),1.0);
 }
 #[test] fn a_place_is_looked_at_from_above(){
  let view=above([100.0,50.0,-800.0],200.0,90.0,45.0);
  assert!((view.eye[0]-100.0).abs()<0.01&&(view.eye[1]+950.0).abs()<0.01&&view.eye[2]==200.0,"{view:?}");
 }
 #[test] fn the_camera_circles_what_it_follows(){
  let mut film=Film{view:View{eye:[-100.0,0.0,100.0],yaw:0.0,pitch:45.0},..Film::default()};
  film.follow(7,[0.0,0.0,0.0],false);film.follow(7,[0.0,0.0,0.0],true);film.circle(90.0);
  film.step(1.0,1.0,Some([1000.0,0.0,0.0]));
  assert!((film.view.eye[0]-1000.0).abs()<0.01&&(film.view.eye[1]+100.0).abs()<0.01&&(film.view.yaw-90.0).abs()<0.01,"{:?}",film.view);
 }
 #[test] fn a_black_picture_opens_again(){
  let mut film=Film::default();
  film.draw_bars(Some(1.0),Some(4.0),Some(5.0),10.0);
  assert_eq!([12.0,14.0,19.0,20.5].map(|now|film.bars(now)),[0.5,1.0,1.0,0.0]);
 }
}
