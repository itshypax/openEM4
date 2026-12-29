//! What the ground is like for vehicles: obstacles, bridge decks and shortest paths across the map.
use std::{cmp::Reverse,collections::{BinaryHeap,HashMap,VecDeque},rc::Rc};

/// Side of one grid cell in world units, half a heightmap cell.
pub const CELL:f32=32.0;
/// How far `nearest_free` looks for a free cell, in cells.
const SEARCH_RADIUS:usize=60;

/// What a person steps up without a ladder, and how far down the next surface may be: half a metre and two.
pub const STEP:f32=20.0;
const JUMP:f32=80.0;

#[derive(Clone)]
pub struct Grid {width:usize,height:usize,half:[f32;2],blocked:Vec<bool>,
 /// Height of a surface built over the terrain, `f32::MIN` where there is none.
 decks:Vec<f32>,
 /// Heights in a cell where somebody can stand on a thing, such as a roof or a platform.
 storeys:Rc<HashMap<usize,Vec<f32>>>,
 /// The same map for boats, for which everything but the water is in the way.
 pub water:Option<Rc<Grid>>}

impl Grid {
 pub fn new(half:[f32;2])->Self{
  let (width,height)=((half[0]*2.0/CELL).ceil() as usize,(half[1]*2.0/CELL).ceil() as usize);
  Grid{width,height,half,blocked:vec![false;width*height],decks:vec![f32::MIN;width*height],storeys:Rc::default(),water:None}
 }
 /// The ground a vehicle moves on, which for a boat is the water.
 pub fn under(&self,boat:bool)->&Grid{self.water.as_deref().filter(|_|boat).unwrap_or(self)}
 fn cell(&self,p:[f32;2])->Option<usize>{
  let (x,y)=((p[0]+self.half[0])/CELL,(p[1]+self.half[1])/CELL);
  (x>=0.0&&y>=0.0&&(x as usize)<self.width&&(y as usize)<self.height).then(||y as usize*self.width+x as usize)
 }
 fn centre(&self,cell:usize)->[f32;2]{
  [((cell%self.width) as f32+0.5)*CELL-self.half[0],((cell/self.width) as f32+0.5)*CELL-self.half[1]]
 }
 pub fn centres(&self)->impl Iterator<Item=[f32;2]>+'_{(0..self.blocked.len()).map(|c|self.centre(c))}
 pub fn block(&mut self,p:[f32;2]){if let Some(c)=self.cell(p){self.blocked[c]=true;}}
 pub fn open(&mut self,p:[f32;2]){if let Some(c)=self.cell(p){self.blocked[c]=false;}}
 pub fn block_disc(&mut self,p:[f32;2],radius:f32){
  let steps=(radius/CELL).ceil() as i32;
  for dy in -steps..=steps {for dx in -steps..=steps {
   let (x,y)=(dx as f32*CELL,dy as f32*CELL);
   if x.hypot(y)<=radius+CELL/2.0{self.block([p[0]+x,p[1]+y]);}
  }}
 }
 /// Cells per row and the blocked flag of every cell, rows running towards +y.
 pub fn cells(&self)->(usize,&[bool]){(self.width,&self.blocked)}
 /// Records a drivable surface above the terrain; the highest one per cell wins.
 pub fn raise(&mut self,p:[f32;2],z:f32){if let Some(c)=self.cell(p){self.decks[c]=self.decks[c].max(z);}}
 /// Records a surface of a thing to stand on. Ones closer together than a step count as one.
 pub fn floor(&mut self,p:[f32;2],z:f32){
  let Some(cell)=self.cell(p) else{return};
  let storeys=Rc::make_mut(&mut self.storeys).entry(cell).or_default();
  match storeys.iter_mut().find(|storey|(**storey-z).abs()<STEP/2.0){Some(storey)=>*storey=storey.max(z),None=>storeys.push(z)}
 }
 /// The surface somebody at the height `z` stands on: the highest one no more than a step above the feet and no further
 /// below them than one can jump, in the cell or, where it has none, in those around it.
 pub fn storey(&self,p:[f32;2],z:f32)->Option<f32>{
  let cell=self.cell(p)?;
  let of=|cell:usize|self.storeys.get(&cell)?.iter().copied().filter(|&storey|storey<=z+STEP&&storey>=z-JUMP).reduce(f32::max);
  of(cell).or_else(||self.neighbours(cell).filter_map(|(next,_)|of(next)).reduce(f32::max))
 }
 pub fn deck(&self,p:[f32;2])->Option<f32>{self.cell(p).map(|c|self.decks[c]).filter(|&z|z>f32::MIN)}
 /// Blocks every free cell that cannot be reached from the largest connected free area,
 /// such as the inside of buildings and river beds.
 pub fn keep_largest_region(&mut self){
  let mut region=vec![0u32;self.blocked.len()];
  let (mut best,mut best_size,mut next)=(0u32,0usize,0u32);
  for start in 0..self.blocked.len() {
   if self.blocked[start]||region[start]!=0{continue;}
   next+=1;
   region[start]=next;
   let (mut stack,mut size)=(vec![start],0usize);
   while let Some(cell)=stack.pop() {
    size+=1;
    // Only straight neighbours, the way a path may not cut blocked corners either.
    for (n,step) in self.neighbours(cell) {
     if step==10&&!self.blocked[n]&&region[n]==0{region[n]=next;stack.push(n);}
    }
   }
   if size>best_size{best=next;best_size=size;}
  }
  for (blocked,region) in self.blocked.iter_mut().zip(region) {if region!=best{*blocked=true;}}
 }
 /// Points outside the map count as blocked.
 pub fn is_free(&self,p:[f32;2])->bool{self.cell(p).is_some_and(|c|!self.blocked[c])}
 /// Grows every obstacle by `cells`, so a path keeps a vehicle's half width away from it.
 pub fn inflate(&mut self,cells:usize){
  for _ in 0..cells {
   let before=self.blocked.clone();
   for c in 0..before.len() {
    if !before[c]&&self.neighbours(c).any(|(n,_)|before[n]){self.blocked[c]=true;}
   }
  }
 }
 /// The eight surrounding cells with their step cost.
 fn neighbours(&self,cell:usize)->impl Iterator<Item=(usize,u32)>+'_{
  let (x,y)=((cell%self.width) as i32,(cell/self.width) as i32);
  (-1..=1).flat_map(move |dy|(-1..=1).map(move |dx|(dx,dy))).filter(|&d|d!=(0,0)).filter_map(move |(dx,dy)|{
   let (nx,ny)=(x+dx,y+dy);
   (nx>=0&&ny>=0&&(nx as usize)<self.width&&(ny as usize)<self.height)
    .then(||(ny as usize*self.width+nx as usize,if dx!=0&&dy!=0{14}else{10}))
  })
 }
 /// The closest free cell, the cell itself if it is free.
 fn nearest_free(&self,start:usize)->Option<usize>{self.nearest(start,true,|_|true)}
 /// The centre of a free cell near `p` that `accept` lets through, such as one no other vehicle stands on.
 /// The search spreads over free ground only, so a spot behind a wall counts as far as the way round to it.
 pub fn free_near(&self,p:[f32;2],accept:impl Fn([f32;2])->bool)->Option<[f32;2]>{
  let start=self.nearest_free(self.cell(p)?)?;
  self.nearest(start,false,|cell|accept(self.centre(cell))).map(|cell|self.centre(cell))
 }
 fn nearest(&self,start:usize,through_obstacles:bool,accept:impl Fn(usize)->bool)->Option<usize>{
  let mut seen=vec![false;self.blocked.len()];
  let mut queue=VecDeque::from([(start,0usize)]);
  seen[start]=true;
  while let Some((cell,distance))=queue.pop_front() {
   if !self.blocked[cell]&&accept(cell){return Some(cell);}
   if distance>=SEARCH_RADIUS{continue;}
   for (next,_) in self.neighbours(cell) {
    if !seen[next]&&(through_obstacles||!self.blocked[next]){seen[next]=true;queue.push_back((next,distance+1));}
   }
  }
  None
 }
 fn line_free(&self,a:[f32;2],b:[f32;2])->bool{
  let steps=((b[0]-a[0]).hypot(b[1]-a[1])/(CELL/2.0)).ceil().max(1.0) as usize;
  (0..=steps).all(|i|{let t=i as f32/steps as f32;self.is_free([a[0]+(b[0]-a[0])*t,a[1]+(b[1]-a[1])*t])})
 }
 /// Corner points of a short way from `from` to `to` around the obstacles, ending at `to` or at the
 /// free spot closest to it. None if no such way exists.
 pub fn path(&self,from:[f32;2],to:[f32;2])->Option<Vec<[f32;2]>>{
  let start=self.nearest_free(self.cell(from)?)?;
  let wanted=self.cell(to)?;
  let goal=self.nearest_free(wanted)?;
  let column=|c:usize|((c%self.width) as i32,(c/self.width) as i32);
  let estimate=|c:usize|{
   let ((x,y),(gx,gy))=(column(c),column(goal));
   let (dx,dy)=((x-gx).unsigned_abs(),(y-gy).unsigned_abs());
   10*dx.max(dy)+4*dx.min(dy)
  };
  let mut cost=vec![u32::MAX;self.blocked.len()];
  let mut parent=vec![u32::MAX;self.blocked.len()];
  let mut open=BinaryHeap::from([Reverse((estimate(start),start))]);
  cost[start]=0;
  while let Some(Reverse((_,cell)))=open.pop() {
   if cell==goal{break;}
   for (next,step) in self.neighbours(cell) {
    if self.blocked[next]{continue;}
    // A diagonal step must not squeeze between two blocked corners.
    if step==14&&(self.blocked[cell-cell%self.width+next%self.width]||self.blocked[next-next%self.width+cell%self.width]){continue;}
    let total=cost[cell]+step;
    if total<cost[next]{cost[next]=total;parent[next]=cell as u32;open.push(Reverse((total+estimate(next),next)));}
   }
  }
  if cost[goal]==u32::MAX{return None;}
  let mut cells=vec![goal];
  while *cells.last().unwrap()!=start{cells.push(parent[*cells.last().unwrap()] as usize);}
  let mut points:Vec<[f32;2]>=cells.iter().rev().map(|&c|self.centre(c)).collect();
  if goal==wanted{*points.last_mut().unwrap()=to;}
  // Keep only the points where the straight line to the next one would cross an obstacle.
  let (mut corners,mut anchor,mut i)=(Vec::new(),from,0);
  while i<points.len() {
   let mut j=i;
   while j+1<points.len()&&self.line_free(anchor,points[j+1]){j+=1;}
   corners.push(points[j]);
   anchor=points[j];
   i=j+1;
  }
  Some(corners)
 }
}

#[cfg(test)]
mod tests {
 use super::*;
 /// A 640 x 640 map with a wall along x = 0 that leaves a gap at the top (y > 192).
 fn walled()->Grid{
  let mut grid=Grid::new([320.0,320.0]);
  let mut y=-320.0;
  while y<192.0{grid.block([0.0,y]);y+=8.0;}
  grid
 }
 fn length(from:[f32;2],path:&[[f32;2]])->f32{
  path.iter().scan(from,|at,p|{let d=(p[0]-at[0]).hypot(p[1]-at[1]);*at=*p;Some(d)}).sum()
 }
 #[test] fn open_ground_is_one_straight_leg(){
  let grid=Grid::new([320.0,320.0]);
  assert_eq!(grid.path([-200.0,-100.0],[150.0,37.0]),Some(vec![[150.0,37.0]]));
 }
 #[test] fn goes_through_the_gap_in_a_wall(){
  let grid=walled();
  let (from,to)=([-200.0,-200.0],[200.0,-200.0]);
  let path=grid.path(from,to).unwrap();
  assert_eq!(*path.last().unwrap(),to);
  assert!(path.iter().any(|p|p[1]>192.0),"path must pass the gap: {path:?}");
  let mut at=from;
  for p in &path {assert!(grid.line_free(at,*p));at=*p;}
  // Up to the gap and down again, not much more.
  assert!(length(from,&path)<1100.0);
 }
 #[test] fn blocked_goal_ends_at_the_nearest_free_spot(){
  let mut grid=Grid::new([320.0,320.0]);
  grid.block_disc([100.0,100.0],60.0);
  let end=*grid.path([-200.0,0.0],[100.0,100.0]).unwrap().last().unwrap();
  assert!(grid.is_free(end));
  assert!((end[0]-100.0).hypot(end[1]-100.0)<140.0);
  // A second vehicle finds a spot away from the first.
  let taken=grid.free_near([100.0,100.0],|_|true).unwrap();
  let other=grid.free_near([100.0,100.0],|p|(p[0]-taken[0]).hypot(p[1]-taken[1])>200.0).unwrap();
  assert!(grid.is_free(other)&&(other[0]-taken[0]).hypot(other[1]-taken[1])>200.0);
  assert!(grid.free_near([900.0,0.0],|_|true).is_none());
  // Past a wall the search goes the way a vehicle would: the spot right behind it is further than one down the road.
  let grid=walled();
  let spot=grid.free_near([-48.0,-200.0],|p|p[1]< -250.0||p[0]>0.0).unwrap();
  assert!(spot[0]<0.0&&spot[1]< -250.0);
 }
 #[test] fn no_way_into_a_closed_room_and_none_off_the_map(){
  let mut grid=Grid::new([320.0,320.0]);
  let mut y=-320.0;
  while y<320.0{grid.block([0.0,y]);y+=8.0;}
  assert!(grid.path([-200.0,0.0],[200.0,0.0]).is_none());
  assert!(grid.path([-200.0,0.0],[900.0,0.0]).is_none());
 }
 #[test] fn closed_rooms_are_blocked_and_decks_keep_the_highest_surface(){
  let mut grid=Grid::new([320.0,320.0]);
  for i in 0..=20 {
   let t=-100.0+i as f32*10.0;
   for p in [[t,-100.0],[t,100.0],[-100.0,t],[100.0,t]] {grid.block(p);}
  }
  assert!(grid.is_free([0.0,0.0]));
  grid.keep_largest_region();
  assert!(!grid.is_free([0.0,0.0])&&grid.is_free([250.0,250.0]));
  assert_eq!(grid.deck([10.0,10.0]),None);
  grid.raise([10.0,10.0],5.0);
  grid.raise([12.0,12.0],-3.0);
  assert_eq!(grid.deck([10.0,10.0]),Some(5.0));
 }
 #[test] fn a_person_stands_on_the_storey_at_its_feet(){
  let mut grid=Grid::new([320.0,320.0]);
  for z in [100.0,104.0,300.0]{grid.floor([10.0,10.0],z);}
  // A roof over the head does not count, nor one far below the feet; the cell next to it still holds.
  assert_eq!([110.0,85.0,310.0,60.0,250.0].map(|z|grid.storey([10.0,10.0],z)),[Some(104.0),Some(104.0),Some(300.0),None,None]);
  assert_eq!((grid.storey([40.0,10.0],100.0),grid.storey([90.0,10.0],100.0)),(Some(104.0),None));
 }
 #[test] fn inflating_widens_obstacles_by_whole_cells(){
  let mut grid=Grid::new([320.0,320.0]);
  grid.block([16.0,16.0]);
  assert!(grid.is_free([16.0+2.0*CELL,16.0]));
  grid.inflate(2);
  assert!(!grid.is_free([16.0+2.0*CELL,16.0])&&grid.is_free([16.0+3.0*CELL,16.0]));
 }
}
