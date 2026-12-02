//! The freeplay loop: incidents turn up on the map and the player's vehicles work them off by standing next to them.

/// How close a vehicle has to stand to an incident to work on it, about nine metres.
pub const WORK_RADIUS:f32=350.0;
/// Seconds a single vehicle needs for one incident.
const WORK_SECONDS:f32=20.0;
/// More vehicles than this at one incident do not speed it up further.
const MAX_CREW:usize=3;
pub const MAX_INCIDENTS:usize=3;
const KINDS:[&str;5]=["Verkehrsunfall","PKW-Brand","Auslaufende Betriebsstoffe","Person eingeklemmt","Ölspur"];

pub struct Incident {pub kind:&'static str,pub position:[f32;2],
 /// From 0 to 1, the incident is over at 1.
 pub progress:f32}

pub struct Game {pub incidents:Vec<Incident>,pub finished:u32,next_in:f32,seed:u64}

fn near(a:[f32;2],b:[f32;2])->bool{(a[0]-b[0]).hypot(a[1]-b[1])<=WORK_RADIUS}

/// The radio status of a vehicle as German emergency services number it: 1 free on the radio, 2 free at its
/// station, 3 on the way to an incident, 4 at the incident.
pub fn status(position:[f32;2],destination:Option<[f32;2]>,home:[f32;2],incidents:&[Incident])->u8{
 match destination {
  Some(goal)=>if incidents.iter().any(|i|near(goal,i.position)){3}else{1},
  None if incidents.iter().any(|i|near(position,i.position))=>4,
  None if near(position,home)=>2,
  None=>1,
 }
}

impl Game {
 pub fn new(seed:u64)->Self{Game{incidents:Vec::new(),finished:0,next_in:3.0,seed:seed|1}}
 fn random(&mut self,below:usize)->usize{
  self.seed^=self.seed<<13;self.seed^=self.seed>>7;self.seed^=self.seed<<17;
  (self.seed>>16) as usize%below
 }
 /// Advances the game by `dt` seconds. `sites` are the places an incident may turn up at,
 /// `parked` the positions of the player's vehicles that stand still.
 pub fn step(&mut self,dt:f32,sites:&[[f32;2]],parked:&[[f32;2]]){
  for incident in &mut self.incidents {
   let crew=parked.iter().filter(|&&p|near(p,incident.position)).count().min(MAX_CREW);
   incident.progress+=dt*crew as f32/WORK_SECONDS;
  }
  let open=self.incidents.len();
  self.incidents.retain(|i|i.progress<1.0);
  self.finished+=(open-self.incidents.len()) as u32;
  self.next_in-=dt;
  if self.next_in>0.0||sites.is_empty(){return;}
  self.next_in=20.0+self.random(20) as f32;
  if self.incidents.len()>=MAX_INCIDENTS{return;}
  // A few tries are enough to miss the sites that already have an incident.
  for _ in 0..8 {
   let position=sites[self.random(sites.len())];
   if self.incidents.iter().all(|i|!near(i.position,position)) {
    let kind=KINDS[self.random(KINDS.len())];
    self.incidents.push(Incident{kind,position,progress:0.0});
    return;
   }
  }
 }
}

#[cfg(test)]
mod tests {
 use super::*;
 #[test] fn status_follows_where_a_vehicle_is_and_where_it_goes(){
  let incidents=[Incident{kind:"Test",position:[1000.0,0.0],progress:0.0}];
  let home=[0.0,0.0];
  assert_eq!(status([10.0,0.0],None,home,&incidents),2);
  assert_eq!(status([500.0,0.0],None,home,&incidents),1);
  assert_eq!(status([10.0,0.0],Some([900.0,50.0]),home,&incidents),3);
  assert_eq!(status([10.0,0.0],Some([5000.0,0.0]),home,&incidents),1);
  assert_eq!(status([950.0,0.0],None,home,&incidents),4);
  // The incident counts even when it is next to the station.
  assert_eq!(status([10.0,0.0],None,home,&[Incident{kind:"Test",position:[100.0,0.0],progress:0.0}]),4);
 }
 #[test] fn incidents_turn_up_and_need_vehicles_to_end(){
  let sites=[[0.0,0.0],[5000.0,0.0]];
  let mut game=Game::new(7);
  game.step(1.0,&sites,&[]);
  assert!(game.incidents.is_empty());
  game.step(2.5,&sites,&[]);
  assert_eq!(game.incidents.len(),1);
  let at=game.incidents[0].position;
  // Nobody there: no progress, however long it takes.
  game.step(5.0,&sites,&[[at[0]+2000.0,at[1]]]);
  assert_eq!(game.incidents[0].progress,0.0);
  // Two vehicles need half the time of one.
  game.step(5.0,&sites,&[[at[0]+100.0,at[1]],[at[0],at[1]+100.0]]);
  assert!((game.incidents[0].progress-0.5).abs()<1e-5);
  game.step(5.1,&sites,&[[at[0]+100.0,at[1]],[at[0],at[1]+100.0]]);
  assert_eq!((game.finished,game.incidents.iter().filter(|i|i.position==at).count()),(1,0));
 }
 #[test] fn never_more_than_three_and_never_two_at_one_site(){
  let sites:Vec<[f32;2]>=(0..4).map(|i|[i as f32*1000.0,0.0]).collect();
  let mut game=Game::new(99);
  for _ in 0..400{game.step(1.0,&sites,&[]);}
  assert_eq!(game.incidents.len(),MAX_INCIDENTS);
  for (i,a) in game.incidents.iter().enumerate() {
   assert!(game.incidents[i+1..].iter().all(|b|a.position!=b.position));
  }
  // Without sites nothing happens.
  let mut empty=Game::new(1);
  for _ in 0..100{empty.step(1.0,&[],&[]);}
  assert!(empty.incidents.is_empty());
 }
}
