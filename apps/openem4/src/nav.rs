//! What the ground is like for vehicles: obstacles, bridge decks and shortest paths across the map.
use std::{cmp::Reverse,collections::{BinaryHeap,HashMap,VecDeque},sync::Arc};

/// Side of one grid cell in world units, half a heightmap cell.
pub const CELL:f32=32.0;
/// How far `nearest_free` looks for a free cell, in cells.
const SEARCH_RADIUS:usize=60;

/// What a person steps up without a ladder, and how far down the next surface may be: half a metre and two.
pub const STEP:f32=20.0;
const JUMP:f32=80.0;
/// How high above the ground the floor of a house may lie that one walks into: a flight of steps.
pub const STAIR:f32=60.0;
/// Between what heights above its feet something stands in the way of a person.
pub const BODY:(f32,f32)=(25.0,70.0);

#[derive(Clone,Default)]
pub struct Grid {cell:f32,width:usize,height:usize,half:[f32;2],blocked:Vec<bool>,
 /// Height of a surface built over the terrain, `f32::MIN` where there is none.
 decks:Vec<f32>,
 /// Heights in a cell where somebody can stand on a thing, such as a roof or a platform.
 storeys:Arc<HashMap<usize,Vec<f32>>>,
 /// The same map for boats, for which everything but the water is in the way.
 pub water:Option<Arc<Grid>>,
 /// The same map for vehicles made for rough ground, where there are rails that nobody else may cross.
 pub rough:Option<Arc<Grid>>}

impl Grid {
 pub fn new(half:[f32;2])->Self{
  Self::of(half,CELL)
 }
 fn of(half:[f32;2],cell:f32)->Self{
  let (width,height)=((half[0]*2.0/cell).ceil() as usize,(half[1]*2.0/cell).ceil() as usize);
  Grid{cell,width,height,half,blocked:vec![false;width*height],decks:vec![f32::MIN;width*height],storeys:Arc::default(),water:None,rough:None}
 }
 /// The ground a vehicle moves on, which for a boat is the water.
 pub fn under(&self,boat:bool)->&Grid{self.water.as_deref().filter(|_|boat).unwrap_or(self)}
 fn at(&self,p:[f32;2])->Option<usize>{
  let (x,y)=((p[0]+self.half[0])/self.cell,(p[1]+self.half[1])/self.cell);
  (x>=0.0&&y>=0.0&&(x as usize)<self.width&&(y as usize)<self.height).then(||y as usize*self.width+x as usize)
 }
 fn centre(&self,cell:usize)->[f32;2]{
  [((cell%self.width) as f32+0.5)*self.cell-self.half[0],((cell/self.width) as f32+0.5)*self.cell-self.half[1]]
 }
 pub fn centres(&self)->impl Iterator<Item=[f32;2]>+'_{(0..self.blocked.len()).map(|c|self.centre(c))}
 fn set(&mut self,cell:usize,blocked:bool){
  self.blocked[cell]=blocked;
  if let Some(rough)=&mut self.rough{Arc::make_mut(rough).blocked[cell]=blocked;}
 }
 pub fn block(&mut self,p:[f32;2]){if let Some(c)=self.at(p){self.set(c,true);}}
 pub fn open(&mut self,p:[f32;2]){if let Some(c)=self.at(p){self.set(c,false);}}
 pub fn fill(&mut self,cells:&[usize]){for &cell in cells{self.set(cell,true);}}
 /// Closes the rails here to all but the vehicles for rough ground.
 pub fn rail(&mut self,cells:&[[f32;2]]){
  if cells.is_empty(){return;}
  if self.rough.is_none(){self.rough=Some(Arc::new(Grid{water:None,..self.clone()}));}
  for &p in cells{if let Some(c)=self.at(p){self.blocked[c]=true;}}
 }
 /// The same ground with nothing on it.
 pub fn emptied(&self)->Grid{Grid{blocked:vec![false;self.blocked.len()],water:None,rough:None,..self.clone()}}
 pub fn block_disc(&mut self,p:[f32;2],radius:f32){
  let steps=(radius/self.cell).ceil() as i32;
  for dy in -steps..=steps {for dx in -steps..=steps {
   let (x,y)=(dx as f32*self.cell,dy as f32*self.cell);
   if x.hypot(y)<=radius+self.cell/2.0{self.block([p[0]+x,p[1]+y]);}
  }}
 }
 /// Cells per row and the blocked flag of every cell, rows running towards +y.
 pub fn cells(&self)->(usize,&[bool]){(self.width,&self.blocked)}
 /// Records a drivable surface above the terrain; the highest one per cell wins.
 pub fn raise(&mut self,p:[f32;2],z:f32){
  if let Some(c)=self.at(p){self.decks[c]=self.decks[c].max(z);}
  if let Some(rough)=&mut self.rough{Arc::make_mut(rough).raise(p,z);}
 }
 /// Records a surface of a thing to stand on. Ones closer together than a step count as one.
 pub fn floor(&mut self,p:[f32;2],z:f32){
  let Some(cell)=self.at(p) else{return};
  let storeys=Arc::make_mut(&mut self.storeys).entry(cell).or_default();
  match storeys.iter_mut().find(|storey|(**storey-z).abs()<STEP/2.0){Some(storey)=>*storey=storey.max(z),None=>storeys.push(z)}
 }
 /// The surface somebody at the height `z` stands on: the highest one no more than a step above the feet and no further
 /// below them than one can jump, in the cell or, where it has none, in those around it.
 pub fn storey(&self,p:[f32;2],z:f32)->Option<f32>{
  let cell=self.at(p)?;
  let of=|cell:usize|self.storeys.get(&cell)?.iter().copied().filter(|&storey|storey<=z+STEP&&storey>=z-JUMP).reduce(f32::max);
  of(cell).or_else(||self.neighbours(cell).filter_map(|(next,_)|of(next)).reduce(f32::max))
 }
 /// Where one stands who comes in from the ground at the height `z`: on a floor a few steps up, if there is one.
 pub fn entry(&self,p:[f32;2],z:f32)->f32{
  self.at(p).and_then(|cell|self.storeys.get(&cell)).and_then(|storeys|storeys.iter().copied().filter(|&storey|storey>z&&storey<=z+STAIR).reduce(f32::min)).unwrap_or(z)
 }
 /// The surface of the cell next in height to `z`, no more than a step off, unless something on it is in the way of a person:
 /// the top of a parapet or of a box is a surface too.
 // shortcut: a wall that goes on up into the next storey has no top here; look at the faces of the walls once a house has rooms upstairs.
 fn footing(&self,cell:usize,z:f32)->Option<f32>{
  let storeys=self.storeys.get(&cell)?;
  let at=storeys.iter().copied().filter(|storey|(storey-z).abs()<=STEP).min_by(|a,b|(a-z).abs().total_cmp(&(b-z).abs()))?;
  (!storeys.iter().any(|storey|(BODY.0..=BODY.1).contains(&(storey-at)))).then_some(at)
 }
 /// The way of somebody up on a thing at the height `z`, over what one can stand on there: to `to`, or else to where it
 /// comes down to the ground as `ground` tells it, on the side of `to`, which the second value says. None if there is neither.
 pub fn high_path(&self,from:[f32;2],z:f32,to:[f32;2],ground:impl Fn([f32;2])->f32)->Option<(Vec<[f32;2]>,bool)>{
  let (start,goal)=(self.at(from)?,self.at(to)?);
  let first=self.footing(start,z)?;
  let key=|cell:usize,z:f32|(cell,z.to_bits());
  let mut known=HashMap::from([(key(start,first),(0u32,None))]);
  let mut open=BinaryHeap::from([Reverse((0u32,start,first.to_bits()))]);
  let (mut found,mut down):(_,Option<(f32,(usize,u32))>)=(None,None);
  while let Some(Reverse((cost,cell,bits)))=open.pop() {
   if known[&(cell,bits)].0<cost{continue;}
   if cell==goal{found=Some((cell,bits));break;}
   let (z,p)=(f32::from_bits(bits),self.centre(cell));
   if (z-ground(p)).abs()<=STEP*2.0 {
    let whole=cost as f32+(to[0]-p[0]).hypot(to[1]-p[1])*10.0/self.cell;
    if down.is_none_or(|(least,_)|whole<least){down=Some((whole,(cell,bits)));}
   }
   // On a stair one cell has several heights, one above the other.
   let within=self.storeys.get(&cell).into_iter().flatten().filter(|storey|**storey!=z&&(**storey-z).abs()<=STEP).map(|&storey|(cell,storey,1));
   let beside=self.neighbours(cell).filter_map(|(next,step)|{
    let corners=[cell-cell%self.width+next%self.width,next-next%self.width+cell%self.width];
    (step==10||corners.iter().all(|&corner|self.footing(corner,z).is_some())).then(||Some((next,self.footing(next,z)?,step))).flatten()
   });
   for (next,height,step) in within.chain(beside) {
    let total=cost+step;
    let old=known.entry(key(next,height)).or_insert((u32::MAX,None));
    if total<old.0{*old=(total,Some((cell,bits)));open.push(Reverse((total,next,height.to_bits())));}
   }
  }
  let end=found.or(down.map(|(_,node)|node))?;
  let mut nodes=vec![end];
  while let Some(&(_,Some(before)))=known.get(nodes.last()?){nodes.push(before);}
  let mut points:Vec<([f32;2],f32)>=nodes.iter().rev().map(|&(cell,bits)|(self.centre(cell),f32::from_bits(bits))).collect();
  if found.is_some(){points.last_mut()?.0=to;}
  let (mut corners,mut anchor,mut i)=(Vec::new(),(from,first),0);
  while i<points.len() {
   let mut j=i;
   while j+1<points.len()&&self.high_line(anchor,points[j+1]){j+=1;}
   corners.push(points[j].0);
   anchor=points[j];
   i=j+1;
  }
  Some((corners,found.is_some()))
 }
 /// Whether one can walk straight from one place up there to another.
 fn high_line(&self,(a,mut z):([f32;2],f32),(b,end):([f32;2],f32))->bool{
  let steps=((b[0]-a[0]).hypot(b[1]-a[1])/(self.cell/2.0)).ceil().max(1.0) as usize;
  (0..=steps).all(|i|{
   let t=i as f32/steps as f32;
   let next=self.at([a[0]+(b[0]-a[0])*t,a[1]+(b[1]-a[1])*t]).and_then(|cell|self.footing(cell,z));
   z=next.unwrap_or(z);
   next.is_some()
  })&&(z-end).abs()<=STEP
 }
 pub fn deck(&self,p:[f32;2])->Option<f32>{self.at(p).map(|c|self.decks[c]).filter(|&z|z>f32::MIN)}
 /// Blocks every free cell that cannot be reached from the largest connected free area,
 /// such as the inside of buildings and river beds. Only what lies between these corners counts: on a map with cliffs round
 /// where it is played the land beyond them can be larger.
 pub fn keep_largest_region(&mut self,[low,high]:[[f32;2];2]){
  let (region,mut sizes)=self.regions();
  sizes.fill(0);
  for (p,&region) in self.centres().zip(&region){if region>0&&(0..2).all(|i|(low[i]..=high[i]).contains(&p[i])){sizes[region as usize]+=1;}}
  let best=(0..sizes.len()).rev().max_by_key(|&at|sizes[at]).unwrap_or(0) as u32;
  for (blocked,region) in self.blocked.iter_mut().zip(region) {if region!=best{*blocked=true;}}
 }
 /// Which free cells hang together: a number for each, 0 for the blocked ones, and how many cells each number has.
 fn regions(&self)->(Vec<u32>,Vec<u32>){
  let mut region=vec![0u32;self.blocked.len()];
  let (mut sizes,mut next)=(vec![0u32],0u32);
  for start in 0..self.blocked.len() {
   if self.blocked[start]||region[start]!=0{continue;}
   next+=1;
   region[start]=next;
   let (mut stack,mut size)=(vec![start],0u32);
   while let Some(cell)=stack.pop() {
    size+=1;
    // Only straight neighbours, the way a path may not cut blocked corners either.
    for (n,step) in self.neighbours(cell) {
     if step==10&&!self.blocked[n]&&region[n]==0{region[n]=next;stack.push(n);}
    }
   }
   sizes.push(size);
  }
  (region,sizes)
 }
 /// Points outside the map count as blocked.
 pub fn is_free(&self,p:[f32;2])->bool{self.at(p).is_some_and(|c|!self.blocked[c])}
 /// Grows every obstacle by `cells`, so a path keeps a vehicle's half width away from it.
 pub fn inflate(&mut self,cells:usize){
  for _ in 0..cells {
   let before=self.blocked.clone();
   for c in 0..before.len() {
    if !before[c]&&self.neighbours(c).any(|(n,_)|before[n]){self.blocked[c]=true;}
   }
  }
 }
 /// The four cells a cell shares a side with.
 fn beside(&self,cell:usize)->impl Iterator<Item=usize>+'_{self.neighbours(cell).filter(|&(_,step)|step==10).map(|(next,_)|next)}
 /// The cells these points lie in, each once.
 pub fn covered(&self,points:&[[f32;2]])->Vec<usize>{
  let mut cells:Vec<usize>=points.iter().filter_map(|&p|self.at(p)).collect();
  cells.sort_unstable();
  cells.dedup();
  cells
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
  let start=self.nearest_free(self.at(p)?)?;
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
  let steps=((b[0]-a[0]).hypot(b[1]-a[1])/(self.cell/2.0)).ceil().max(1.0) as usize;
  (0..=steps).all(|i|{let t=i as f32/steps as f32;self.is_free([a[0]+(b[0]-a[0])*t,a[1]+(b[1]-a[1])*t])})
 }
 /// Corner points of a short way from `from` to `to` around the obstacles, ending at `to` or at the
 /// free spot closest to it. None if no such way exists.
 pub fn path(&self,from:[f32;2],to:[f32;2])->Option<Vec<[f32;2]>>{
  let start=self.nearest_free(self.at(from)?)?;
  self.way(start,self.nearest_free(self.at(to)?)?,from,to,4)
 }
 /// The same between two cells. With an `eagerness` over 4 the search heads for the goal rather than for the shortest
 /// way, which is then up to that many quarters as long.
 fn way(&self,start:usize,goal:usize,from:[f32;2],to:[f32;2],eagerness:u32)->Option<Vec<[f32;2]>>{
  let wanted=self.at(to)?;
  let column=|c:usize|((c%self.width) as i32,(c/self.width) as i32);
  let estimate=|c:usize|{
   let ((x,y),(gx,gy))=(column(c),column(goal));
   let (dx,dy)=((x-gx).unsigned_abs(),(y-gy).unsigned_abs());
   (10*dx.max(dy)+4*dx.min(dy))*eagerness/4
  };
  // The cost is one more than it is, for 0 to say that nobody was there: memory full of zeros costs nothing until it is
  // touched, and most ways touch few of the cells of a map.
  let (mut cost,mut parent,mut done)=(vec![0u32;self.blocked.len()],vec![0u32;self.blocked.len()],vec![false;self.blocked.len()]);
  let mut open=BinaryHeap::from([Reverse((estimate(start),start))]);
  cost[start]=1;
  while let Some(Reverse((_,cell)))=open.pop() {
   if cell==goal{break;}
   if std::mem::replace(&mut done[cell],true){continue;}
   for (next,step) in self.neighbours(cell) {
    if self.blocked[next]||done[next]{continue;}
    // A diagonal step must not squeeze between two blocked corners.
    if step==14&&(self.blocked[cell-cell%self.width+next%self.width]||self.blocked[next-next%self.width+cell%self.width]){continue;}
    let total=cost[cell]+step;
    if cost[next]==0||total<cost[next]{cost[next]=total;parent[next]=cell as u32;open.push(Reverse((total+estimate(next),next)));}
   }
  }
  if cost[goal]==0{return None;}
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

/// Side of a cell of the ground persons walk on: a door is two or three of them wide.
pub const FOOT_CELL:f32=16.0;
/// How far beside a wall somebody can stand or want to go, in those cells.
const FOOT_SEARCH:i32=40;
/// A person may take a slightly longer way if it is found in a fraction of the time.
const EAGER:u32=6;
/// A gap between things with fewer cells than this is no room.
const POCKET:u32=16;
/// Where persons walk: between walls and through doors, which are too narrow for the grid of the vehicles.
pub struct Footways {pub ground:Grid,
 /// Which cells can be reached from one another, 0 for the blocked ones, and how many there are of each.
 regions:Vec<u32>,sizes:Vec<u32>,
 /// The region each one has become a part of, itself as a rule.
 joined:Vec<u32>}
impl Footways {
 pub fn new(half:[f32;2])->Self{Footways{ground:Grid::of(half,FOOT_CELL),regions:Vec::new(),sizes:Vec::new(),joined:Vec::new()}}
 /// Changes a cell of the vehicles' grid, which is four of these.
 pub fn set(&mut self,p:[f32;2],blocked:bool){
  for (dx,dy) in [(-1.0,-1.0),(1.0,-1.0),(-1.0,1.0),(1.0,1.0)] {
   let at=[p[0]+dx*FOOT_CELL/2.0,p[1]+dy*FOOT_CELL/2.0];
   if blocked{self.ground.block(at);}else{self.ground.open(at);}
  }
 }
 /// The region a cell belongs to, after those that have grown together since.
 fn region(&self,cell:usize)->u32{
  let mut region=self.regions[cell];
  while self.joined[region as usize]!=region{region=self.joined[region as usize];}
  region
 }
 /// Opens a cell that something left. All ground beside it hangs together from then on.
 fn clear(&mut self,cell:usize){
  if !self.ground.blocked[cell]{return;}
  self.ground.blocked[cell]=false;
  let beside:Vec<u32>=self.ground.beside(cell).filter(|&next|!self.ground.blocked[next]).map(|next|self.region(next)).collect();
  let widest=beside.iter().copied().max_by_key(|&region|self.sizes[region as usize]).unwrap_or_else(||{
   self.joined.push(self.sizes.len() as u32);
   self.sizes.push(0);
   self.sizes.len() as u32-1
  });
  for region in beside {
   if region!=widest&&self.joined[region as usize]==region{self.joined[region as usize]=widest;self.sizes[widest as usize]+=self.sizes[region as usize];}
  }
  self.regions[cell]=widest;
  self.sizes[widest as usize]+=1;
 }
 /// Has to follow every other change of the ground.
 pub fn join(&mut self){
  (self.regions,self.sizes)=self.ground.regions();
  self.joined=(0..self.sizes.len() as u32).collect();
 }
 /// The closest cell of a region, as the crow flies, so that nobody next to a wall counts as behind it.
 fn near(&self,p:[f32;2],accept:impl Fn(u32)->bool)->Option<usize>{
  let mut best:Option<(f32,usize)>=None;
  for ring in 0..=FOOT_SEARCH {
   if best.is_some_and(|(far,_)|far<(ring-1) as f32*FOOT_CELL){break;}
   for dy in -ring..=ring {
    let step=if dy.abs()==ring{1}else{2*ring};
    for dx in (-ring..=ring).step_by(step.max(1) as usize) {
     let Some(cell)=self.ground.at([p[0]+dx as f32*FOOT_CELL,p[1]+dy as f32*FOOT_CELL]).filter(|&cell|accept(self.region(cell))) else{continue};
     let at=self.ground.centre(cell);
     let far=(at[0]-p[0]).hypot(at[1]-p[1]);
     if best.is_none_or(|(least,_)|far<least){best=Some((far,cell));}
    }
   }
  }
  best.map(|(_,cell)|cell)
 }
 /// The corners of the way somebody walks. Out of a place that is closed all round, or into one, it goes straight
 /// through the wall: scripts send persons there, and no door says how they get in. None if there is no way at all.
 pub fn path(&self,from:[f32;2],to:[f32;2])->Option<Vec<[f32;2]>>{
  let room=|region:u32|self.sizes[region as usize]>=POCKET;
  let (start,goal)=(self.near(from,room)?,self.near(to,room)?);
  let (a,b)=(self.region(start),self.region(goal));
  if a==b{return self.ground.way(start,goal,from,to,EAGER);}
  let wide=if self.sizes[a as usize]>self.sizes[b as usize]{a}else{b};
  let (start,goal)=(self.near(from,|region|region==wide)?,self.near(to,|region|region==wide)?);
  self.ground.way(start,goal,from,to,EAGER)
 }
}

/// How many cells vehicles keep away from what stands about: two are about the half width of a truck.
pub const CLEARANCE:usize=2;
/// What the things of a map cover, so that the ground is free again once one of them is gone.
#[derive(Default)]
pub struct Covers {
 /// Where things stand, without the room vehicles need beside them.
 pub things:Grid,
 /// Where no vehicle drives even with all things gone: slopes, water and barred areas.
 pub bare:Grid,
 /// The cells each thing covers, of the grid of the vehicles and of the persons.
 of:HashMap<u64,[Vec<usize>;2]>,
 /// How many things cover each cell.
 counts:[Vec<u16>;2]}
impl Covers {
 pub fn new(things:Grid,bare:Grid,of:HashMap<u64,[Vec<usize>;2]>,feet:&Footways)->Self{
  let mut counts=[vec![0;things.blocked.len()],vec![0;feet.ground.blocked.len()]];
  for cells in of.values() {for (counts,cells) in counts.iter_mut().zip(cells) {for &cell in cells{counts[cell]+=1;}}}
  Covers{things,bare,of,counts}
 }
 /// Whether a thing of the map still stands in the way.
 pub fn holds(&self,id:u64)->bool{self.of.contains_key(&id)}
 /// Gives back the ground of a thing that is gone, as far as nothing else stands there and it is not `wet`.
 // shortcut: things that come later or stand in a new place cover nothing; lay them once one is seen that should stop somebody.
 /// Opens the ground of an area for persons again, but for what stands on it.
 pub fn walkable(&self,feet:&mut Footways,p:[f32;2]){
  for (dx,dy) in [(-1.0,-1.0),(1.0,-1.0),(-1.0,1.0),(1.0,1.0)] {
   if let Some(cell)=feet.ground.at([p[0]+dx*FOOT_CELL/2.0,p[1]+dy*FOOT_CELL/2.0]).filter(|&cell|self.counts[1][cell]==0){feet.clear(cell);}
  }
 }
 pub fn lift(&mut self,id:u64,grid:&mut Grid,feet:&mut Footways,wet:impl Fn(&Grid,[f32;2])->bool){
  let Some([wide,fine])=self.of.remove(&id) else{return};
  let left=|counts:&mut Vec<u16>,cells:Vec<usize>|->Vec<usize>{cells.into_iter().filter(|&cell|{counts[cell]-=1;counts[cell]==0}).collect()};
  for cell in left(&mut self.counts[1],fine) {if !wet(grid,feet.ground.centre(cell)){feet.clear(cell);}}
  let wide=left(&mut self.counts[0],wide);
  for &cell in &wide{self.things.blocked[cell]=false;}
  let round=|cell:usize|{
   let (x,y,reach)=(cell%grid.width,cell/grid.width,CLEARANCE);
   let (width,rows)=(grid.width,y.saturating_sub(reach)..=(y+reach).min(grid.height-1));
   rows.flat_map(move |y|(x.saturating_sub(reach)..=(x+reach).min(width-1)).map(move |x|y*width+x))
  };
  let free=|cell:usize|!self.bare.blocked[cell]&&round(cell).all(|near|!self.things.blocked[near]);
  // From the ground that was open it goes on into what the thing closed off, such as a yard behind a wreck.
  let mut stack:Vec<usize>=wide.iter().flat_map(|&cell|round(cell)).filter(|&cell|grid.blocked[cell]&&free(cell)&&grid.beside(cell).any(|next|!grid.blocked[next])).collect();
  let mut opened=std::collections::HashSet::new();
  while let Some(cell)=stack.pop() {
   if opened.insert(cell){stack.extend(grid.beside(cell).filter(|next|grid.blocked[*next]&&!opened.contains(next)&&free(*next)));}
  }
  for cell in opened{grid.set(cell,false);}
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
  let mut inner=grid.clone();
  grid.keep_largest_region([[-400.0;2],[400.0;2]]);
  assert!(!grid.is_free([0.0,0.0])&&grid.is_free([250.0,250.0]));
  // Where the map is only played within the ring, that is what stays open.
  inner.keep_largest_region([[-100.0;2],[100.0;2]]);
  assert!(inner.is_free([0.0,0.0])&&!inner.is_free([250.0,250.0]));
  assert_eq!(grid.deck([10.0,10.0]),None);
  grid.raise([10.0,10.0],5.0);
  grid.raise([12.0,12.0],-3.0);
  assert_eq!(grid.deck([10.0,10.0]),Some(5.0));
 }
 #[test] fn ground_that_is_closed_to_persons_opens_again_but_for_what_stands_on_it(){
  let mut feet=Footways::new([320.0,320.0]);
  let strip:Vec<[f32;2]>=Grid::new([320.0,320.0]).centres().filter(|p|p[0].abs()<CELL).collect();
  let wall:Vec<usize>=(0..feet.ground.blocked.len()).filter(|&cell|{let p=feet.ground.centre(cell);p[0].abs()<CELL&&p[1]>0.0}).collect();
  let covers=Covers::new(Grid::new([320.0,320.0]),Grid::new([320.0,320.0]),[(1,[Vec::new(),wall.clone()])].into(),&feet);
  feet.ground.fill(&wall);
  for &p in &strip{feet.set(p,true);}
  feet.join();
  assert_ne!(feet.region(feet.ground.at([-200.0,0.0]).unwrap()),feet.region(feet.ground.at([200.0,0.0]).unwrap()));
  for &p in &strip{covers.walkable(&mut feet,p);}
  assert_eq!(feet.region(feet.ground.at([-200.0,0.0]).unwrap()),feet.region(feet.ground.at([200.0,0.0]).unwrap()));
  assert!(feet.ground.is_free([0.0,-200.0])&&!feet.ground.is_free([0.0,200.0]));
 }
 #[test] fn rails_stop_all_but_the_vehicles_for_rough_ground(){
  let mut grid=Grid::new([320.0,320.0]);
  let line:Vec<[f32;2]>=grid.centres().filter(|p|p[0].abs()<CELL).collect();
  grid.rail(&line);
  let crosses=|grid:&Grid|(grid.path([-200.0,0.0],[200.0,0.0]).is_some(),grid.rough.as_ref().unwrap().path([-200.0,0.0],[200.0,0.0]).is_some());
  assert_eq!(crosses(&grid),(false,true));
  // What else closes the way, closes it to them too.
  for &p in &line{grid.block(p);}
  assert_eq!(crosses(&grid),(false,false));
  for &p in &line{grid.open(p);}
  assert_eq!(crosses(&grid),(true,true));
 }
 #[test] fn a_person_on_a_roof_walks_round_its_edge_and_down_the_stairs(){
  let mut grid=Grid::new([CELL*20.0;2]);
  let at=|x:usize,y:usize|[(x as f32+0.5)*CELL,(y as f32+0.5)*CELL];
  // A roof like a U with a parapet across one leg but for its last cell, and stairs down at the end of the other.
  for x in 0..9{for y in 0..9{if !(3..6).contains(&x)||y<3{grid.floor(at(x,y),200.0);}}}
  for x in 0..2{grid.floor(at(x,5),240.0);}
  for step in 1..11{grid.floor(at(8+step,8),200.0-step as f32*18.0);}
  let on=|p:[f32;2]|grid.at(p).is_some_and(|cell|grid.storeys.contains_key(&cell));
  let (way,there)=grid.high_path(at(0,8),200.0,at(8,8),|_|0.0).unwrap();
  assert!(there&&way.last()==Some(&at(8,8))&&way.iter().all(|&p|on(p)),"{way:?}");
  let length=std::iter::once(at(0,8)).chain(way.iter().copied()).zip(&way).map(|(a,b)|(b[0]-a[0]).hypot(b[1]-a[1])).sum::<f32>();
  assert!(length>CELL*15.0,"{length}");
  let (way,there)=grid.high_path(at(6,4),200.0,at(19,2),|_|0.0).unwrap();
  assert!(!there&&way.last().unwrap()[0]>at(16,8)[0],"{way:?}");
  // Nobody jumps: with no stairs there is no way.
  assert!(grid.high_path(at(6,4),200.0,at(19,2),|_|-300.0).is_none());
 }
 #[test] fn a_person_stands_on_the_storey_at_its_feet(){
  let mut grid=Grid::new([320.0,320.0]);
  for z in [100.0,104.0,300.0]{grid.floor([10.0,10.0],z);}
  // A roof over the head does not count, nor one far below the feet; the cell next to it still holds.
  assert_eq!([110.0,85.0,310.0,60.0,250.0].map(|z|grid.storey([10.0,10.0],z)),[Some(104.0),Some(104.0),Some(300.0),None,None]);
  assert_eq!((grid.storey([40.0,10.0],100.0),grid.storey([90.0,10.0],100.0)),(Some(104.0),None));
 }
 #[test] fn a_person_goes_through_a_door_and_stays_on_its_side_of_a_wall(){
  let mut ways=Footways::new([800.0,800.0]);
  // A room of 200 by 200 with a door of 48 in the wall on the right, and a chest nobody can get into.
  for i in 0..=26 {
   let t=i as f32*8.0-104.0;
   for p in [[t,-104.0],[t,104.0],[-104.0,t]]{ways.ground.block(p);}
   if t.abs()>24.0{ways.ground.block([104.0,t]);}
  }
  for t in -3..=3{for p in [[t as f32*8.0,24.0],[t as f32*8.0,-24.0],[24.0,t as f32*8.0],[-24.0,t as f32*8.0]]{ways.ground.block(p);}}
  ways.join();
  let straight=|way:&[[f32;2]],from:[f32;2]|way.iter().fold((from,0.0),|(at,length),&next|(next,length+(next[0]-at[0]).hypot(next[1]-at[1]))).1;
  // From behind the room into it: round it and in by the door.
  let way=ways.path([-200.0,0.0],[-60.0,60.0]).unwrap();
  assert!(way.last()==Some(&[-60.0,60.0])&&way.iter().any(|p|p[0]>=80.0&&p[1].abs()<=32.0)&&straight(&way,[-200.0,0.0])>450.0,"{way:?}");
  // Somebody who leans on the outside of the wall is not taken for one inside.
  assert_eq!(ways.path([-113.0,40.0],[-300.0,40.0]).unwrap(),[[-300.0,40.0]]);
  // Into what is closed all round there is no way but up to it.
  let to=ways.path([-60.0,60.0],[0.0,0.0]).unwrap();
  assert!(to.last().is_some_and(|p|p[0].hypot(p[1])<60.0&&*p!=[0.0,0.0]),"{to:?}");
  // A car drives off that stood out there.
  for i in 0..4{ways.ground.block([200.0+i as f32*16.0,0.0]);}
  ways.join();
  for i in 0..4{let cell=ways.ground.at([200.0+i as f32*16.0,0.0]).unwrap();ways.clear(cell);}
  assert_eq!(ways.path([216.0,40.0],[216.0,0.0]).unwrap(),[[216.0,0.0]]);
  // The door shut and joined anew, the room is closed as well.
  for i in -3..=3{ways.ground.block([104.0,i as f32*8.0]);}
  ways.join();
  assert!(straight(&ways.path([200.0,0.0],[60.0,60.0]).unwrap(),[200.0,0.0])<160.0);
 }
 #[test] fn what_is_cleared_away_gives_its_ground_back(){
  // A wall right across with a gap that a wreck fills, which stands against the wall, and a pond in front of it.
  let (mut things,mut feet)=(Grid::new([800.0,800.0]),Footways::new([800.0,800.0]));
  let line=|from:i32,to:i32,x:f32|(from..to).map(|i|[x,i as f32*8.0]).collect::<Vec<[f32;2]>>();
  let wall:Vec<[f32;2]>=[line(-100,-12,0.0),line(12,100,0.0)].concat();
  let wreck=line(-14,14,0.0);
  let of:HashMap<u64,[Vec<usize>;2]>=[(1,&wall),(2,&wreck)].map(|(id,points)|(id,[things.covered(points),feet.ground.covered(points)])).into();
  for &p in wall.iter().chain(&wreck){things.block(p);feet.ground.block(p);}
  feet.join();
  let mut bare=Grid::new([800.0,800.0]);
  bare.block([300.0,0.0]);
  let mut grid=things.clone();
  grid.block([300.0,0.0]);
  grid.inflate(CLEARANCE);
  bare.inflate(CLEARANCE);
  grid.keep_largest_region([[-1e6;2],[1e6;2]]);
  let mut covers=Covers::new(things,bare,of,&feet);
  let (left,right)=([-400.0,300.0],[400.0,300.0]);
  assert!(!(grid.is_free(left)&&grid.is_free(right))&&feet.path(left,right).unwrap().iter().all(|p|p[1].abs()>=280.0));
  covers.lift(2,&mut grid,&mut feet,|_,_|false);
  // Both sides are one again, for vehicles and for persons, and the wall and the pond are as they were.
  assert!(!covers.holds(2)&&grid.is_free(left)&&grid.is_free(right)&&grid.is_free([0.0,0.0])&&!grid.is_free([0.0,300.0])&&!grid.is_free([300.0,0.0])&&!grid.is_free([0.0,100.0]));
  for way in [grid.path(left,right).unwrap(),feet.path(left,right).unwrap()] {assert!(way.iter().any(|p|p[1].abs()<=100.0),"{way:?}");}
 }
 #[test] fn inflating_widens_obstacles_by_whole_cells(){
  let mut grid=Grid::new([320.0,320.0]);
  grid.block([16.0,16.0]);
  assert!(grid.is_free([16.0+2.0*CELL,16.0]));
  grid.inflate(2);
  assert!(!grid.is_free([16.0+2.0*CELL,16.0])&&grid.is_free([16.0+3.0*CELL,16.0]));
 }
}
