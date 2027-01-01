//! Opens a map as a world: terrain, floor texture and every placed object, with a game-style camera.
//! On top of it runs the freeplay loop: the player calls vehicles and sends them to the incidents that turn up.
use std::{collections::{BTreeMap,BTreeSet,HashMap,HashSet,VecDeque},error::Error,fs,ops::Range,path::{Path,PathBuf},sync::{atomic::{AtomicUsize,Ordering},mpsc::{self,Receiver,Sender,TryRecvError},Arc,Mutex},thread,time::{Duration,Instant}};
use em4_formats::{e4m::{self,Area,BridgePoint,Halt,Liquid,Map,View},e4p_lights,eft,emitter::{self,Layer},e4p_assembly::{self,Attachment},v3o_mesh::{self,Frame,Mesh,Shine,Surface,Vertex}};
use em4_render::{camera::{model_matrix,mul,transform_point,Mat4,OrbitCamera},world::{Air,Batch,CloudId,FloorTiles,ModelId,ModelVertex,Particle,Spot,TerrainVertex,TextureId,WorldRenderer}};
use winit::{
 event::{ElementState,Event,MouseButton,MouseScrollDelta,WindowEvent},
 event_loop::{ControlFlow,EventLoop},
 keyboard::{KeyCode,PhysicalKey},
 window::WindowBuilder,
};
use crate::{airlift::Freight,assets,chart::{self,Chart},editor::{Act,Editor},sketch::Eye,coop::{self,Host,Joined,Post,Wish},curtain::Held,loading::STAGES,daylight::{self,Daylight,NOON},game,hud::{self,Hud},ladder::{Ladder,Pose},lamps::{self,Lamps},menu,nav::{self,Covers,Footways,Grid},overlay::Overlay,scripts::{self,Change,Scripts,Stage,Thing},ranking::Ranks,settings::{Level,Settings},signals,units::{dodge,hinge_rotation,overlap,queue,wheel_rotation,Quad,Unit,HEADROOM},voices::{Placed,Reel,Side,Screen,Theatre},weather::Weather};

/// How many incidents are ringed on the ground at once.
const RINGS:usize=16;
/// How far above the ground a strip of light lies, clear of the ground's own unevenness.
const STRIP_ABOVE:f32=6.0;
/// How many things can be pointed out at once.
const NOTICES:usize=32;

/// How often a map that is not shown yet asks whether it may.
const HELD:Duration=Duration::from_millis(10);
#[derive(Default)]
pub struct Options {
 /// Start view: x, y, distance, yaw and pitch in degrees.
 pub camera:Option<[f32;5]>,
 /// Writes the obstacle grid as an image, north up, for checking what blocks vehicles.
 pub nav_image:Option<std::path::PathBuf>,
 /// Names of vehicles that are in service from the start.
 pub call:Vec<String>,
 /// Runs the scripts of the game and of the mod on the map.
 pub scripts:bool,
 pub settings:Settings,
 /// The saved game of the map to take up.
 pub load:Option<PathBuf>,
 /// The port of the menu this map loads behind, which says when to show it.
 pub held:Option<u16>,
 /// Opens the window without taking the keyboard from the window in use, for tests that run beside other work.
 pub background:bool,
 /// Plays a map of the free play as the challenge.
 pub challenge:bool,
 /// Lets others join from the start, on this port, and with `serve` shows nothing of the game here.
 pub host:Option<u16>,
 /// For how many players, and what others read of the game.
 pub players:usize,
 pub title:String,
 pub serve:bool,
 /// What the transport plane of the mission brings. Without it that is the usual.
 pub cargo:Option<Vec<String>>,
 /// Opens the map to change it instead of playing it.
 pub edit:bool,
 /// What others have to know to join.
 pub word:String,
 /// The game of somebody else that was joined, and how it stood then.
 pub join:Option<(Joined,Vec<u8>)>,
}

/// The ground of some rows of the map.
fn terrain_rows(map:&Map,rows:std::ops::Range<usize>)->Vec<TerrainVertex>{
 let (w,h)=(map.width,map.height);
 let z=|ix:usize,iy:usize|map.vertex(ix,iy)[2];
 let mut vertices=Vec::with_capacity(w*rows.len());
 for iy in rows{for ix in 0..w{
  // Central differences; rows run towards -y, so the previous row is the +y neighbour.
  let dx=(z((ix+1).min(w-1),iy)-z(ix.saturating_sub(1),iy))/((ix+1).min(w-1)-ix.saturating_sub(1)) as f32/e4m::CELL;
  let dy=(z(ix,iy.saturating_sub(1))-z(ix,(iy+1).min(h-1)))/((iy+1).min(h-1)-iy.saturating_sub(1)) as f32/e4m::CELL;
  let len=(dx*dx+dy*dy+1.0).sqrt();
  vertices.push(TerrainVertex{pos:map.vertex(ix,iy),normal:[-dx/len,-dy/len,1.0/len]});
 }}
 vertices
}
pub fn terrain_mesh(map:&Map)->(Vec<TerrainVertex>,Vec<u32>){
 let (w,h)=(map.width,map.height);
 let vertices=terrain_rows(map,0..h);
 let mut indices=Vec::with_capacity((w-1)*(h-1)*6);
 for iy in 0..h-1{for ix in 0..w-1{
  let a=(iy*w+ix) as u32;let (b,c,d)=(a+1,a+w as u32,a+w as u32+1);
  indices.extend([a,c,b,b,c,d]);
 }}
 (vertices,indices)
}

fn model_vertices(vertices:&[Vertex])->Vec<ModelVertex>{vertices.iter().map(|v|ModelVertex{pos:v.position,normal:v.normal,uv:v.uv}).collect()}
/// Vertex and index data with the triangles grouped into one index run per surface.
pub fn model_buffers(mesh:&Mesh)->(Vec<ModelVertex>,Vec<u32>,Vec<(Range<u32>,usize)>){
 let vertices=model_vertices(&mesh.vertices);
 let mut order:Vec<usize>=(0..mesh.triangles.len()).collect();
 order.sort_by_key(|&i|mesh.triangles[i].surface_index);
 let mut indices=Vec::with_capacity(order.len()*3);
 let mut runs:Vec<(Range<u32>,usize)>=Vec::new();
 for i in order {
  let t=&mesh.triangles[i];
  let start=indices.len() as u32;
  indices.extend(t.indices);
  match runs.last_mut(){
   Some((range,surface)) if *surface==t.surface_index=>range.end=start+3,
   _=>runs.push((start..start+3,t.surface_index)),
  }
 }
 (vertices,indices,runs)
}

/// Where a ray meets the ground given by `height`, if it does so inside the map.
fn ground_hit(half:[f32;2],height:impl Fn(f32,f32)->f32,origin:[f32;3],direction:[f32;3])->Option<[f32;3]>{
 let at=|t:f32|[origin[0]+direction[0]*t,origin[1]+direction[1]*t,origin[2]+direction[2]*t];
 let above=|t:f32|{let p=at(t);p[2]-height(p[0],p[1])};
 // Steps of half a cell cannot jump over a hill.
 let step=e4m::CELL/2.0;
 let mut t=0.0;
 while t<120_000.0 {
  if above(t+step)<=0.0 {
   let (mut low,mut high)=(t,t+step);
   for _ in 0..12 {let mid=(low+high)/2.0;if above(mid)>0.0{low=mid}else{high=mid}}
   let p=at(high);
   return (p[0].abs()<=half[0]&&p[1].abs()<=half[1]).then_some(p);
  }
  t+=step;
 }
 None
}

/// Height above the ground between which geometry stops a vehicle; kerbs are below it, roofs and overhead wires above.
const OBSTACLE_BAND:(f32,f32)=(25.0,150.0);
/// Top of the band for trees, so that only the trunk counts and vehicles pass under the crown.
const TRUNK_TOP:f32=50.0;

/// Gates and barriers, which the game opens for vehicles.
// shortcut: told by the name of the prototype and always passable, so vehicles drive through one that has no trigger to open it.
fn opens(prototype:&str)->bool{
 let name=prototype.rsplit('/').next().unwrap_or(prototype);
 ["gate","schranke","barrier","tor_"].iter().any(|word|name.contains(word))
}
/// Where one placed model has something between `band.0` and `band.1` above the ground there or above what `floors` have a
/// few steps up, for a grid of such cells.
fn footprint(vertices:&[ModelVertex],indices:&[u32],transform:Mat4,band:(f32,f32),cell:f32,floors:Option<&Grid>,ground:impl Fn(f32,f32)->f32)->Vec<[f32;2]>{
 let mut points=Vec::new();
 let top=band.1+if floors.is_some(){nav::STAIR}else{0.0};
 let world:Vec<[f32;4]>=vertices.iter().map(|v|transform_point(transform,v.pos)).collect();
 for triangle in indices.chunks_exact(3) {
  let [a,b,c]=[world[triangle[0] as usize],world[triangle[1] as usize],world[triangle[2] as usize]];
  let (u,v)=([b[0]-a[0],b[1]-a[1],b[2]-a[2]],[c[0]-a[0],c[1]-a[1],c[2]-a[2]]);
  // Sample the whole face finer than the grid: a long wall has no edge inside the band except at its ends.
  let length=|e:[f32;3]|(e[0]*e[0]+e[1]*e[1]+e[2]*e[2]).sqrt();
  let size=length(u).max(length(v));
  // Most faces are roofs, upper floors and crowns: far above the ground, which rises no faster than they are long.
  let level=ground(a[0],a[1]);
  if a[2].min(b[2]).min(c[2])>level+size+top||a[2].max(b[2]).max(c[2])<level-size+band.0{continue;}
  spread([a,b,c],cell/2.0,length,|p|{
   let above=p[2]-ground(p[0],p[1]);
   if above<band.0||above>top{return;}
   let above=floors.map_or(above,|floors|p[2]-floors.entry([p[0],p[1]],p[2]-above));
   if above>=band.0&&above<=band.1{points.push([p[0],p[1]]);}
  });
 }
 points
}
/// Hands on points of a triangle no further apart than `fine`, measured by `length`.
fn spread(corners:[[f32;4];3],fine:f32,length:impl Fn([f32;3])->f32,mut take:impl FnMut([f32;3])){
 let edge=|from:usize,to:usize|{let (a,b)=(corners[from%3],corners[to%3]);[b[0]-a[0],b[1]-a[1],b[2]-a[2]]};
 // It is gone over from an end of its shortest side, or a wire across the whole map would take as many points as a square that size.
 let first=(0..3).min_by(|&i,&j|length(edge(i,i+2)).total_cmp(&length(edge(j,j+2)))).unwrap_or(0);
 let (a,u,v)=(corners[first],edge(first,first+1),edge(first,first+2));
 let steps=[u,v].map(|side|(length(side)/fine).ceil().max(1.0));
 for i in 0..=steps[0] as usize {
  let s=i as f32/steps[0];
  for j in 0..=((1.0-s)*steps[1]).ceil() as usize {
   let t=(j as f32/steps[1]).min(1.0-s);
   take([a[0]+u[0]*s+v[0]*t,a[1]+u[1]*s+v[1]*t,a[2]+u[2]*s+v[2]*t]);
  }
 }
}
/// What stands about on a map for persons to walk round: a model, the things that have it with their places, and the
/// heights it counts at.
type Wall=(Vec<ModelVertex>,Vec<u32>,Vec<(u64,Mat4)>,(f32,f32));
/// Blocks the ground of the persons where something stands. That takes seconds, so all cores share it.
/// Says which cells each thing covers.
fn wall_off(feet:&mut Footways,walls:&[Wall],grid:&Grid,map:&Map)->Vec<(u64,Vec<usize>)>{
 let (jobs,ground):(Vec<(&Wall,&(u64,Mat4))>,&Grid)=(walls.iter().flat_map(|wall|wall.2.iter().map(move |place|(wall,place))).collect(),&feet.ground);
 let covered=assets::on_all_cores(&jobs,|((vertices,indices,_,band),(id,place))|(*id,ground.covered(&footprint(vertices,indices,*place,*band,nav::FOOT_CELL,Some(grid),|x,y|surface_z(map,grid,x,y)))));
 for (_,cells) in &covered{feet.ground.fill(cells);}
 covered
}
/// Prototypes whose top side vehicles drive on.
// shortcut: told by name, and one level only, so a road under such a bridge is cut; read the real marker once it is known.
pub(crate) fn is_deck(prototype:&str)->bool{
 ["bridge","bruecke","brucke"].iter().any(|word|prototype.contains(word))&&!prototype.contains("railway")
}
/// Hands on points of the upward faces of one placed model, close enough together that no cell under one is missed.
fn upward(vertices:&[ModelVertex],indices:&[u32],transform:Mat4,mut take:impl FnMut([f32;2],f32)){
 let world:Vec<[f32;4]>=vertices.iter().map(|v|transform_point(transform,v.pos)).collect();
 for triangle in indices.chunks_exact(3) {
  let corners=[0,1,2].map(|i|world[triangle[i] as usize]);
  let [a,b,c]=corners;
  let (u,v)=([b[0]-a[0],b[1]-a[1],b[2]-a[2]],[c[0]-a[0],c[1]-a[1],c[2]-a[2]]);
  let normal=[u[1]*v[2]-u[2]*v[1],u[2]*v[0]-u[0]*v[2],u[0]*v[1]-u[1]*v[0]];
  let area=(normal[0].powi(2)+normal[1].powi(2)+normal[2].powi(2)).sqrt();
  if area<1e-3||normal[2].abs()/area<0.7{continue;}
  spread(corners,nav::CELL/2.0,|side|side[0].hypot(side[1]),|p|take([p[0],p[1]],p[2]));
 }
}
/// Height vehicles drive at: the terrain or a bridge deck above it.
fn surface_z(map:&Map,grid:&Grid,x:f32,y:f32)->f32{
 let ground=map.ground_z(x,y);
 grid.deck([x,y]).map_or(ground,|deck|deck.max(ground))
}
/// Where a person at the height `z` has its feet: on the ground, unless it is higher up on something to stand on, or
/// keeps itself on the water.
fn footing(map:&Map,grid:&Grid,x:f32,y:f32,z:f32)->f32{
 let ground=surface_z(map,grid,x,y);
 if !(z>ground+nav::STEP){return ground;}
 let level=grid.under(true).deck([x,y]).filter(|&level|level>ground&&(z-level).abs()<=nav::STEP);
 grid.storey([x,y],z).or(level.map(|_|z)).unwrap_or(ground)
}
/// The same for one that stands still: up on something it keeps the very height it was put at, on the middle of a stair for one.
fn standing(map:&Map,grid:&Grid,x:f32,y:f32,z:f32)->f32{
 let feet=footing(map,grid,x,y,z);
 if feet>surface_z(map,grid,x,y)&&(feet-z).abs()<=nav::STEP{z}else{feet}
}
/// What the camera looks at: the ground, or the water over it, or the camera would dive to the bed of the sea.
fn sight(map:&Map,grid:&Grid,[x,y]:[f32;2])->[f32;3]{[x,y,surface_z(map,grid.under(true),x,y)]}
/// The camera of a scene as the one the player moves: turned about the place on the ground it looks at.
fn orbit(map:&Map,grid:&Grid,view:&View)->OrbitCamera{
 let (yaw,pitch)=(view.yaw.to_radians(),view.pitch.clamp(10.0,89.0).to_radians());
 let mut target=[view.eye[0],view.eye[1],0.0];
 // The ground there is as high as it is under the camera only on flat land.
 for _ in 0..4 {
  let ground=sight(map,grid,[target[0],target[1]])[2].min(view.eye[2]-10.0);
  let ahead=(view.eye[2]-ground)/pitch.tan();
  target=[view.eye[0]+yaw.cos()*ahead,view.eye[1]+yaw.sin()*ahead,ground];
 }
 OrbitCamera{target,yaw:yaw+std::f32::consts::PI,pitch,distance:(view.eye[2]-target[2])/pitch.sin()}
}
/// The same the other way round.
fn viewed(camera:&OrbitCamera)->View{View{eye:camera.eye(),yaw:camera.yaw.to_degrees()-180.0,pitch:camera.pitch.to_degrees()}}
/// Blocks ground too steep to drive on, such as river banks and the edges of bridges.
fn block_slopes(grid:&mut Grid,map:&Map){
 let reach=nav::CELL;
 let steep:Vec<[f32;2]>=grid.centres().filter(|p|{
  let dx=surface_z(map,grid,p[0]+reach,p[1])-surface_z(map,grid,p[0]-reach,p[1]);
  let dy=surface_z(map,grid,p[0],p[1]+reach)-surface_z(map,grid,p[0],p[1]-reach);
  dx.hypot(dy)>2.0*reach*0.6
 }).collect();
 for p in steep{grid.block(p);}
}
/// Blocks the ground that lies under the water of the map. A bridge deck over the water stays open.
fn block_water(grid:&mut Grid,map:&Map){for p in soaked(grid,map){grid.block(p);}}
fn wet(grid:&Grid,map:&Map,p:[f32;2])->bool{
 map.liquids.iter().any(|liquid|liquid.points.first().is_some_and(|level|surface_z(map,grid,p[0],p[1])<level[2])&&liquid.covers(p))
}
fn soaked(grid:&Grid,map:&Map)->Vec<[f32;2]>{
 grid.centres().filter(|&p|wet(grid,map,p)).collect()
}
/// The cells vehicles cross a laid bridge on, with the banks on both sides, which are steep.
fn crossing(place:&BridgePoint)->Vec<[f32;2]>{along(place,nav::CELL)}
/// The cells along a bridge for so far on both sides of its middle.
fn along(place:&BridgePoint,aside:f32)->Vec<[f32;2]>{
 let (half,turn)=(place.half[0]+RAMP,&place.rotation);
 let steps=(half/nav::CELL*2.0).ceil() as i32;
 let wide=(aside/nav::CELL*2.0) as i32;
 (-steps..=steps).flat_map(|i|(-wide..=wide).map(move |j|[i as f32/steps as f32*half,j as f32*nav::CELL/2.0]))
  .map(|[x,y]|[place.position[0]+turn[0]*x+turn[1]*y,place.position[1]+turn[3]*x+turn[4]*y]).collect()
}
/// The ground a bridge covers.
fn deck(place:&BridgePoint)->Quad{
 let (half,turn)=(place.half,&place.rotation);
 [[-1.0,-1.0],[1.0,-1.0],[1.0,1.0],[-1.0,1.0]].map(|[x,y]:[f32;2]|[place.position[0]+turn[0]*x*half[0]+turn[1]*y*half[1],place.position[1]+turn[3]*x*half[0]+turn[4]*y*half[1]])
}
/// Opens the way over a bridge that is laid, and closes it to boats.
fn open_bridge(grid:&mut Grid,map:&Map,place:&BridgePoint){
 let level=map.liquids.iter().filter(|liquid|liquid.covers([place.position[0],place.position[1]])).filter_map(|liquid|liquid.points.first()).map(|p|p[2]).fold(f32::MIN,f32::max);
 for p in crossing(place) {
  grid.open(p);
  if let Some(water)=&mut grid.water{Arc::make_mut(water).block(p);}
 }
 // As wide as it is, or whoever walks along its edge sinks to the bed where the way touches a cell beside it.
 for p in along(place,place.half[1]){if map.ground_z(p[0],p[1])<level+PONTOON_TOP{grid.raise(p,level+PONTOON_TOP);}}
}
/// Where boats go: on the water, clear of the things that stand in it. Its surface is what they float on.
fn waterways(map:&Map,things:&Grid)->Grid{
 let mut water=Grid::new(map.half_extent());
 for p in water.centres().collect::<Vec<_>>() {
  let level=map.liquids.iter().filter(|liquid|liquid.covers(p)).filter_map(|liquid|liquid.points.first()).map(|p|p[2])
   .filter(|&level|level>map.ground_z(p[0],p[1])).reduce(f32::max);
  if let Some(level)=level{water.raise(p,level);}
  if level.is_none()||!things.is_free(p){water.block(p);}
 }
 water.inflate(1);
 water
}
/// Closes the ground that came under water to vehicles, and opens the water to boats.
// shortcut: ground that falls dry stays closed; open it again once a mission lets water go while it runs.
fn rise(grid:&mut Grid,map:&Map,covers:&mut Covers){
 grid.water=Some(waterways(map,&covers.things).into());
 let mut lake=covers.things.emptied();
 block_water(&mut lake,map);
 lake.inflate(nav::CLEARANCE);
 for p in lake.centres().filter(|&p|!lake.is_free(p)){grid.block(p);covers.bare.block(p);}
}
/// Cuts an outline into triangles by taking off, one after the other, a corner that has no other point inside.
fn ears(points:&[[f32;3]])->Vec<u32>{
 let cross=|a:[f32;3],b:[f32;3],c:[f32;3]|(b[0]-a[0])*(c[1]-a[1])-(b[1]-a[1])*(c[0]-a[0]);
 let area:f32=(0..points.len()).map(|i|{let (a,b)=(points[i],points[(i+1)%points.len()]);a[0]*b[1]-b[0]*a[1]}).sum();
 // Counter-clockwise from here on, so that an ear is a corner that turns left.
 let mut left:Vec<u32>=if area>=0.0{(0..points.len() as u32).collect()}else{(0..points.len() as u32).rev().collect()};
 let mut out=Vec::new();
 while left.len()>3 {
  let n=left.len();
  let corner=|i:usize|[left[(i+n-1)%n],left[i],left[(i+1)%n]].map(|k|points[k as usize]);
  // shortcut: an outline that crosses itself runs out of ears; the first corner is cut off then, which can draw a wrong triangle.
  let ear=(0..n).find(|&i|{
   let [a,b,c]=corner(i);
   cross(a,b,c)>0.0&&!left.iter().map(|&k|points[k as usize]).any(|p|p!=a&&p!=b&&p!=c&&cross(a,b,p)>=0.0&&cross(b,c,p)>=0.0&&cross(c,a,p)>=0.0)
  }).unwrap_or(0);
  out.extend([left[(ear+n-1)%n],left[ear],left[(ear+1)%n]]);
  left.remove(ear);
 }
 if left.len()==3{out.extend(left);}
 out
}
/// How many times a second its picture passes a point of a lake, and of a river along its course.
const DRIFT:[f32;3]=[0.006,0.004,0.0];
const CURRENT:[f32;3]=[0.0,0.05,0.0];
/// The surface of a liquid: an outline cut into triangles, or a band along the course of a river. In place of the normals
/// it has how its picture moves.
fn water_mesh(liquid:&Liquid)->(Vec<ModelVertex>,Vec<u32>){
 // shortcut: one repeat of the picture every 512 units and one speed for all; the two numbers a liquid carries may say both.
 let vertex=|p:[f32;3]|ModelVertex{pos:p,normal:DRIFT,uv:[p[0]/512.0,p[1]/512.0]};
 let points=&liquid.points;
 let Some(reach)=liquid.half_width else{return (points.iter().map(|&p|vertex(p)).collect(),ears(points))};
 let (mut vertices,mut along)=(Vec::new(),0.0);
 for (i,p) in points.iter().enumerate() {
  // Across the course: at right angles to the line between the neighbours of the point.
  let (a,b)=(points[i.saturating_sub(1)],points[(i+1).min(points.len()-1)]);
  let (dx,dy)=(b[0]-a[0],b[1]-a[1]);
  let scale=reach/dx.hypot(dy).max(1e-6);
  if i>0{along+=(p[0]-points[i-1][0]).hypot(p[1]-points[i-1][1])/512.0;}
  let bank=|side:f32|ModelVertex{pos:[p[0]-dy*scale*side,p[1]+dx*scale*side,p[2]],normal:CURRENT,uv:[side*reach/512.0,along]};
  vertices.extend([bank(1.0),bank(-1.0)]);
 }
 let indices=(0..points.len().saturating_sub(1) as u32).flat_map(|i|[i*2,i*2+1,i*2+2,i*2+2,i*2+1,i*2+3]).collect();
 (vertices,indices)
}

/// The water of a map as models under the names of the liquids. What does not flow yet lies out of sight.
fn pour(renderer:&mut WorldRenderer,loader:&mut Loader,waters:&[Liquid],flows:impl Fn(&str)->bool)->Vec<(String,ModelId)>{
 waters.iter().filter_map(|liquid|{
  let (vertices,indices)=water_mesh(liquid);
  if indices.is_empty(){return None;}
  let texture=loader.water(renderer,&liquid.material);
  Some((liquid.name.clone(),renderer.add_model(&vertices,&indices,vec![Batch{indices:0..indices.len() as u32,texture}],&[if flows(&liquid.name){SHEET}else{NOWHERE}])))
 }).collect()
}

/// A wheel of a vehicle: its own model, placed in the vehicle as the prototype says.
struct Wheel {model:ModelId,position:[f32;3],rotation:[f32;9],radius:f32,steering:bool}

/// A child of a vehicle that scripts switch on and off by its name.
struct Part {name:String,model:ModelId,position:[f32;3],rotation:[f32;9],shown:bool,door:Option<Door>}
impl Part {
 fn is_cannon(&self)->bool{self.name.eq_ignore_ascii_case("cannon")}
}
/// What makes a part a door: what it is for, and the axis it turns about by so many degrees until it is open. `at` is how
/// far it is open, from 0 to 1.
struct Door {purpose:i64,axis:[f32;3],angle:f32,at:f32,
 /// The prototype of a door that plays an animation of its model in place of turning, and how many vertices the model has.
 played:Option<(String,usize)>,
 /// Whether it is open or on its way there, and what is left to play of that: the seconds so far, the vertices and the frames.
 open:bool,playing:Option<(f32,Vec<Vertex>,Vec<Frame>)>}

/// A matrix of zeros draws nothing.
const NOWHERE:Mat4=[[0.0;4];4];
/// Where the sheet of a water lies, whose points are those of the world.
const SHEET:Mat4=[[1.0,0.0,0.0,0.0],[0.0,1.0,0.0,0.0],[0.0,0.0,1.0,0.0],[0.0,0.0,0.0,1.0]];
/// How far onto the banks the way over a bridge reaches, and how high the bridge stands out of the water.
const RAMP:f32=160.0;
const PONTOON_TOP:f32=34.0;
/// The most ends of bridges that are marked at a time; no map of the game has more than one bridge.
const BANKS:usize=4;
/// How long what a script told the player stays on screen, and how many lines at most.
const MESSAGE_SECONDS:f32=8.0;
// shortcut: scripts seldom take a hint away, and how long the game leaves it is not written anywhere; watch the game for it.
const HINT_SECONDS:f64=8.0;
const MESSAGES:usize=4;

/// The glow of one of the lights of a vehicle: an instance of a corona model.
struct Beacon {model:ModelId,index:u32,light:usize,position:[f32;3]}

/// A square of side 2 in the ground plane, textured once.
fn quad()->[ModelVertex;4]{
 [[-1.0,-1.0],[1.0,-1.0],[1.0,1.0],[-1.0,1.0]].map(|[x,y]:[f32;2]|ModelVertex{pos:[x,y,0.0],normal:[0.0,0.0,1.0],uv:[(x+1.0)/2.0,(y+1.0)/2.0]})
}

/// Most puddles of blood with one picture at a time, and how far one reaches to each side.
// shortcut: the size is a guess; compare with the game.
const POOLS:(usize,f32)=(48,32.0);
/// Places a `quad` at `at` so that it faces the camera, `half` wide to each side. It stands `half` nearer
/// to the camera than `at`, or the body the light sits on would cut it in two.
fn billboard(at:[f32;3],eye:[f32;3],right:[f32;3],up:[f32;3],half:f32)->Mat4{
 let towards:[f32;3]=std::array::from_fn(|i|eye[i]-at[i]);
 let distance=towards.iter().map(|v|v*v).sum::<f32>().sqrt().max(1.0);
 let p:[f32;3]=std::array::from_fn(|i|at[i]+towards[i]/distance*half);
 [[right[0]*half,right[1]*half,right[2]*half,0.0],[up[0]*half,up[1]*half,up[2]*half,0.0],[0.0,0.0,1.0,0.0],[p[0],p[1],p[2],1.0]]
}

/// A particle on its way: where it started, where it heads for, and how many seconds ago it was sent out.
struct Flight<'a> {layer:&'a Layer,start:[f32;3],heading:[f32;3],age:f32,/** How far it is turned in the picture. */roll:f32}
impl Flight<'_> {
 /// Where it is at an age.
 fn at(&self,age:f32)->[f32;3]{
  let (layer,age)=(self.layer,age.max(0.0));
  let way=layer.lifetime*emitter::gained(&layer.speed,age/layer.lifetime);
  std::array::from_fn(|k|self.start[k]+self.heading[k]*way+layer.gravity[k]*age*age/2.0)
 }
 /// As the camera sees it.
 fn drawn(&self,eye:[f32;3],right:[f32;3],up:[f32;3])->Particle{
  let (at,half,tint)=self.shown();
  let (sin,cos)=self.roll.sin_cos();
  let across=|a:f32,b:f32|->[f32;3]{std::array::from_fn(|k|right[k]*a+up[k]*b)};
  Particle{transform:billboard(at,eye,across(cos,sin),across(-sin,cos),half),tint}
 }
 /// Where it is, half its width and its colour.
 fn shown(&self)->([f32;3],f32,[f32;4]){
  let phase=self.age/self.layer.lifetime;
  // The files give colours as the screen shows them, the renderer mixes light.
  let tint=std::array::from_fn(|k|{let value=emitter::sample(&self.layer.colour[k],phase);if k<3{value.powf(2.2)}else{value}});
  (self.at(self.age),emitter::sample(&self.layer.size,phase)/2.0,tint)
 }
}
/// The particles of one layer of an effect that are in the air at `seconds`. `from` says where the effect was so many
/// seconds ago, as one that another particle leaves behind moves with that.
/// Nothing is kept from frame to frame. Every particle is born again once its life is over, and `seed` with its
/// number and the number of its life says where it starts and which way it strays.
/// A layer that ends sends each particle out once, one after the other from its delay after the start of the effect on,
/// which is when `seconds` began.
// shortcut: every life is equally long; give them the variation the files name once it is missed.
// shortcut: the speed they turn at is taken as radians a second, which the files do not say; compare with the smoke of the game.
// shortcut: a layer that goes on is in full swing from the start, whatever its delay says; fill it up over time once that is missed.
fn spray<'a>(layer:&'a Layer,seconds:f32,seed:u64,from:impl Fn(f32)->[f32;3]+'a,turn:&'a [f32;9])->impl Iterator<Item=Flight<'a>>+'a{
 (0..layer.count).filter_map(move |i|{
  let lives=if layer.once{(seconds-layer.delay-i as f32/layer.rate.max(1e-3))/layer.lifetime}else{seconds/layer.lifetime+i as f32/layer.count as f32};
  if layer.once&&!(0.0..1.0).contains(&lives){return None;}
  let age=lives.fract()*layer.lifetime;
  let mut state=((seed^0x9E37_79B9_7F4A_7C15).wrapping_mul(2*i as u64+1).wrapping_add(lives as u64)).wrapping_mul(0x2545_F491_4F6C_DD1D)|1;
  // Xorshift, from -1 to 1.
  let mut draw=||{state^=state<<13;state^=state>>7;state^=state<<17;(state>>40) as f32/8_388_608.0-1.0};
  let start:[f32;3]=std::array::from_fn(|k|layer.center[k]+layer.radius[k]*draw());
  let heading:[f32;3]=std::array::from_fn(|k|layer.direction[k]+layer.spread[k]*draw());
  // Only the way it points counts: rockets burst to all sides from a direction of 0 that strays by a hundredth.
  let long=heading.iter().map(|v|v*v).sum::<f32>().sqrt().max(1e-6);
  let heading=heading.map(|v|v/long);
  let turned=|v:[f32;3]|->[f32;3]{std::array::from_fn(|k|turn[3*k]*v[0]+turn[3*k+1]*v[1]+turn[3*k+2]*v[2])};
  let (at,start)=(from(age),turned(start));
  let first=if layer.turned{draw()*std::f32::consts::PI}else{0.0};
  let [begin,end]=layer.spin.map(|[speed,stray]|speed+stray*draw());
  let roll=first+age*(begin+(end-begin)*age/layer.lifetime/2.0);
  Some(Flight{layer,start:std::array::from_fn(|k|at[k]+start[k]),heading:if layer.world{heading}else{turned(heading)},age,roll})
 })
}

/// A layer of a jet of water as it flies from the nozzle at `from` so that it comes down at `to` when its life is over,
/// and how it is turned for that. What gravity takes from it on the way it is given at the start, as an arc.
// shortcut: the range of the file is not kept and the arc rises a tenth of the way at most; watch a hose in the game for both.
fn aimed(layer:&Layer,from:[f32;3],to:[f32;3])->(Layer,[f32;9]){
 let length=|v:[f32;3]|v.iter().map(|v|v*v).sum::<f32>().sqrt().max(1e-3);
 let along:[f32;3]=std::array::from_fn(|k|to[k]-from[k]);
 let (flat,far)=(along[0].hypot(along[1]).max(1e-3),length(along));
 // Particles start along the first stretch of the jet, none behind the nozzle.
 let first=layer.radius[0].min(far/2.0);
 let way=(layer.lifetime*emitter::gained(&layer.speed,1.0)).max(1e-3);
 let fall=layer.gravity.map(|pull|pull*layer.lifetime*layer.lifetime/2.0);
 // A quarter of the fall is how high the arc rises.
 let tamed=(far/10.0/(length(fall)/4.0)).min(1.0);
 let direction:[f32;3]=std::array::from_fn(|k|(along[k]*(1.0-first/far)-fall[k]*tamed)/way);
 let swift=length(direction);
 (Layer{direction:direction.map(|v|v/swift),speed:layer.speed.iter().map(|speed|speed*swift).collect(),gravity:layer.gravity.map(|pull|pull*tamed),world:true,
   center:[first,layer.center[1],layer.center[2]],radius:[first,layer.radius[1],layer.radius[2]],..layer.clone()},
  [along[0]/flat,-along[1]/flat,0.0,along[1]/flat,along[0]/flat,0.0,0.0,0.0,1.0])
}

/// Stretches a `quad` into a band from `a` to `b` that is `half` wide to each side and level across.
fn band(a:[f32;3],b:[f32;3],half:f32)->Mat4{
 let across=half/(b[0]-a[0]).hypot(b[1]-a[1]).max(2e-3);
 strip(a,b,[(a[1]-b[1])*across,(b[0]-a[0])*across,0.0])
}
/// The same for a band that reaches `side` to one side of its middle and as far to the other.
fn strip(a:[f32;3],b:[f32;3],side:[f32;3])->Mat4{
 let row=|v:[f32;3],w:f32|[v[0],v[1],v[2],w];
 [row(std::array::from_fn(|i|(b[i]-a[i])/2.0),0.0),row(side,0.0),[0.0,0.0,1.0,0.0],row(std::array::from_fn(|i|(a[i]+b[i])/2.0),1.0)]
}

/// From how high above the ground an order on the overview map looks for what it means.
const SKY:f32=5000.0;
/// The keys scripts ask for, by the call they do it with.
// shortcut: that Alt is the priority key is a guess, scripts only show that it is neither Ctrl nor Shift; correct it once somebody tries it in the game.
/// The same for the buttons of the mouse.
const BUTTONS:[(&str,MouseButton);3]=[("Input::LeftButtonPressed",MouseButton::Left),("Input::MiddleButtonPressed",MouseButton::Middle),("Input::RightButtonPressed",MouseButton::Right)];
const KEYS:[(&str,KeyCode);6]=[("Input::LCtrlPressed",KeyCode::ControlLeft),("Input::RCtrlPressed",KeyCode::ControlRight),
 ("Input::LShiftPressed",KeyCode::ShiftLeft),("Input::RShiftPressed",KeyCode::ShiftRight),
 ("Input::PriorityKeyPressed",KeyCode::AltLeft),("Input::PriorityKeyPressed",KeyCode::AltRight)];
const DIGITS:[KeyCode;10]=[KeyCode::Digit0,KeyCode::Digit1,KeyCode::Digit2,KeyCode::Digit3,KeyCode::Digit4,KeyCode::Digit5,KeyCode::Digit6,KeyCode::Digit7,KeyCode::Digit8,KeyCode::Digit9];

/// What is selected once a thing of scripts is: the vehicle that shows it if the player commands that, else the thing itself.
fn pick(vehicles:&[Vehicle],id:u64)->(Option<usize>,Option<u64>){
 match vehicles.iter().position(|v|v.thing==Some(id)&&v.own){Some(i)=>(Some(i),None),None=>(None,Some(id))}
}

/// A unit and the model instances that show it.
/// The ground for a boat, for a vehicle that gets over rails and for all others.
fn drivable(grid:&Grid,boat:bool,class:u32)->&Grid{grid.rough.as_deref().filter(|_|!boat&&class==assets::ROUGH).unwrap_or(grid.under(boat))}
struct Vehicle {unit:Unit,model:ModelId,wheels:Vec<Wheel>,parts:Vec<Part>,beacons:Vec<Beacon>,
 /// Its lights as the prototype has them, and what of its body shines with those of a kind.
 lights:Vec<e4p_lights::Light>,panes:Vec<(u32,ModelId)>,
 /// The object scripts know the vehicle as, if they created it.
 thing:Option<u64>,
 /// Whether the player selects and commands it; the car of an accident is only there.
 own:bool,
 /// Whether any of its lights were shown in the last frame.
 lit:bool,name:String,
 /// The services it belongs to, as the bits of `game`.
 services:u8,
 /// Where the vehicle came into service; standing there it is free at its station.
 home:[f32;2],
 /// The incident it was sent to. It counts as being there once it has arrived, even where the only
 /// room left to park was outside the ring.
 job:Option<[f32;2]>,
 /// Seconds it has been held up by another vehicle ahead.
 wait:f32,
 /// Whether it drives for an action list of scripts, which waits for it to stand.
 sent:bool,
 /// The line of the map it follows for scripts.
 line:Option<usize>,
 /// Whether scripts have its blue lights on.
 blue:bool,
 /// What else they have on.
 switched:scripts::Lights,
 /// Whether it goes on water, and there only.
 boat:bool,
 /// What it is to the ground: a car, a truck or something for rough ground.
 class:u32,
 /// Whether it flies, over whatever is on the ground.
 aloft:bool,
 /// Its turntable ladder and how that stands, once it has been moved.
 ladder:Option<(Ladder,Pose)>,
 /// How far its water cannon is turned from straight ahead.
 cannon:f32,
 /// How far what lies on its bed is on its way down, 0 to 1.
 slid:f32,
 /// The animation of its body scripts last had it in, how many vertices the body has, and how far that is while it runs.
 act:String,count:usize,acting:Option<(f32,Vec<Vertex>,Vec<Frame>)>,supports:Vec<Supports>,rotors:Vec<Rotor>}
/// The rotor of a helicopter, a part of its own or one with the body: how it runs up, turns and runs down, which of the
/// three it does and for how many seconds.
struct Rotor{model:ModelId,still:Vec<Vertex>,frames:[Vec<Frame>;3],does:Option<usize>,at:f32}
impl Rotor {
 fn of(loader:&Loader,prototype:&str,model:ModelId,count:usize)->Option<Self>{
  let load=|name|assets::load_animation(&loader.root,prototype,name).ok().flatten();
  let (mut still,turns)=load("fly")?;
  // The body of most has the animation by name only.
  if turns.iter().all(|frame|frame.moved.is_empty()){return None;}
  still.truncate(count);
  let [up,down]=["start","stop"].map(|name|load(name).map(|(_,frames)|frames).unwrap_or_default());
  Some(Rotor{model,still,frames:[up,turns,down],does:None,at:0.0})
 }
 /// Moves on for a frame, with how far it has run up, 0 to 1. Gives whether anything moved.
 fn go(&mut self,spin:f32,dt:f32)->bool{
  let before=self.does;
  self.does=match spin{s if s>=1.0=>Some(1),s if s>0.0=>Some(0),_=>before.map(|_|2)};
  let Some(now)=self.does else{return false};
  let whole=v3o_mesh::duration(&self.frames[now]);
  self.at=match now {
   0=>spin*whole,
   _ if before!=self.does=>0.0,
   1=>(self.at+dt)%whole.max(f32::EPSILON),
   _=>self.at+dt,
  };
  if now==2&&self.at>=whole{self.does=None;}
  true
 }
 fn pose(&self)->Vec<Vertex>{match self.does{Some(now)=>v3o_mesh::pose(&self.still,&self.frames[now],self.at),None=>self.still.clone()}}
}
/// What a ladder, a crane or a bridge layer puts out to stand on: the model it is part of, how that moves, and how many
/// seconds of it are done.
struct Supports{model:ModelId,still:Vec<Vertex>,frames:Vec<Frame>,at:f32}
/// How the animations are called that put supports out. The last one is for parts, others have it for something else.
const SUPPORTS:[&str;3]=["dlk_support_out","supports_out","out"];
impl Supports {
 fn of(loader:&Loader,prototype:&str,names:&[&str],model:ModelId,count:usize)->Option<Self>{
  let (mut still,frames)=names.iter().find_map(|name|assets::load_animation(&loader.root,prototype,name).ok().flatten())?;
  still.truncate(count);
  Some(Supports{model,still,frames,at:0.0})
 }
 /// Moves on for a frame to how far out they are to be, 0 to 1. Gives whether anything moved.
 fn go(&mut self,out:f32,dt:f32)->bool{
  let whole=v3o_mesh::duration(&self.frames);
  // Those of some mods take longer than a ladder does before it rises.
  let step=dt*(whole/scripts::BRACING).max(1.0);
  let at=self.at+(out*whole-self.at).clamp(-step,step);
  std::mem::replace(&mut self.at,at)!=at
 }
}
/// Where a load is on its way from the first of its places on a truck to the last one, 0 to 1 of it.
fn sliding(places:&[([f32;3],[f32;9])],slid:f32)->Option<([f32;3],[f32;9])>{
 let at=slid*(places.len().checked_sub(1)? as f32);
 let (from,to)=(places[at as usize],places[(at as usize+1).min(places.len()-1)]);
 let part=at.fract();
 // The places differ by a few degrees, over which a straight line between the turns shows no fault.
 Some((std::array::from_fn(|i|from.0[i]+(to.0[i]-from.0[i])*part),std::array::from_fn(|i|from.1[i]+(to.1[i]-from.1[i])*part)))
}
impl Vehicle {
 fn ground<'a>(&self,grid:&'a Grid)->&'a Grid{drivable(grid,self.boat,self.class)}
 /// The places on a truck of the load it shows with this part.
 fn bed(&self,part:&Part)->Vec<([f32;3],[f32;9])>{
  let Some(names)=[scripts::ON_TRUCK,scripts::BOAT_ON_TRUCK].into_iter().find(|names|part.name.eq_ignore_ascii_case(names[0])) else{return Vec::new()};
  names.iter().filter_map(|name|self.parts.iter().find(|p|p.name.eq_ignore_ascii_case(name))).map(|p|(p.position,p.rotation)).collect()
 }
 /// Puts the supports out or takes them in for a frame.
 fn brace(&mut self,renderer:&mut WorldRenderer,out:f32,dt:f32){
  for supports in &mut self.supports {
   if supports.go(out,dt){renderer.set_vertices(supports.model,&model_vertices(&v3o_mesh::pose(&supports.still,&supports.frames,supports.at)));}
  }
 }
 /// Moves the body on for a frame in the animation a script has it in, and leaves it in the last one.
 fn act(&mut self,renderer:&mut WorldRenderer,loader:&Loader,thing:&Thing,dt:f32){
  if self.act!=thing.animation() {
   self.act=thing.animation().into();
   self.acting=assets::load_animation(&loader.root,&thing.prototype,&self.act).ok().flatten().map(|(mut still,frames)|{still.truncate(self.count);(0.0,still,frames)});
  }
  let Some((at,still,frames))=&mut self.acting else{return};
  *at+=dt;
  renderer.set_vertices(self.model,&model_vertices(&v3o_mesh::pose(still,frames,*at)));
  if *at>=v3o_mesh::duration(frames){self.acting=None;}
 }
 /// Where the vehicle is for the game: at its incident if it has one.
 fn post(&self)->[f32;2]{self.job.unwrap_or(self.unit.place())}
 /// The ground it takes up, which is far off for one in the air.
 fn body(&self)->Quad{if self.aloft{[[1e9;2];4]}else{self.unit.body(0.0)}}
 /// Turns the rotors on for a frame.
 fn whirl(&mut self,renderer:&mut WorldRenderer,spin:f32,dt:f32){
  for rotor in &mut self.rotors{if rotor.go(spin,dt){renderer.set_vertices(rotor.model,&model_vertices(&rotor.pose()));}}
 }
 /// Turns the water cannon to a place. Gives where the water leaves it.
 fn aim(&mut self,renderer:&mut WorldRenderer,to:[f32;3])->Option<[f32;3]>{
  let part=self.parts.iter().find(|p|p.is_cannon())?;
  // On a ladder it is up at the basket, which already points at the fire.
  let raised=self.ladder.as_ref().and_then(|(ladder,pose)|ladder.part(part.position,*pose)).map(|(at,_)|at);
  let from=transform_point(model_matrix(self.unit.position,&self.unit.rotation()),raised.unwrap_or(part.position));
  if raised.is_some(){return Some([from[0],from[1],from[2]]);}
  self.cannon=((to[1]-from[1]).atan2(to[0]-from[0])-self.unit.heading).to_degrees();
  self.show(renderer);
  Some([from[0],from[1],from[2]])
 }
 /// Where the rope of a helicopter leaves it: at the end of its arm, or in the middle where it has none.
 fn reel(&self)->[f32;3]{
  let arm=self.parts.iter().find(|part|part.name.eq_ignore_ascii_case("liftarm")).and_then(|part|{
   let arm=self.supports.iter().find(|arm|arm.model==part.model)?;
   let end=v3o_mesh::pose(&arm.still,&arm.frames,arm.at).iter().map(|v|v.position).max_by(|a,b|a[1].abs().total_cmp(&b[1].abs()))?;
   Some(std::array::from_fn(|i|part.position[i]+end[i]))
  });
  let at=transform_point(model_matrix(self.unit.position,&self.unit.rotation()),arm.unwrap_or([0.0;3]));
  [at[0],at[1],at[2]]
 }
 /// From where to where the rope of a crane hangs.
 fn rope(&self)->Option<([f32;3],[f32;3])>{
  let (ladder,pose)=self.ladder.as_ref().filter(|(ladder,_)|ladder.is_crane())?;
  let body=model_matrix(self.unit.position,&self.unit.rotation());
  let place=|at:[f64;3]|{let at=transform_point(body,at.map(|v|v as f32));[at[0],at[1],at[2]]};
  Some((place(ladder.tip(*pose)),place(ladder.basket(*pose))))
 }
 /// Moves the body and the wheels to where the unit is.
 fn show(&self,renderer:&mut WorldRenderer){
  let body=model_matrix(self.unit.position,&self.unit.rotation());
  renderer.set_instance(self.model,0,body);
  for w in &self.wheels {
   let rotation=wheel_rotation(&w.rotation,if w.steering{self.unit.steer}else{0.0},self.unit.rolled/w.radius);
   renderer.set_instance(w.model,0,mul(body,model_matrix(w.position,&rotation)));
  }
  for p in &self.parts {
   let rotation=p.door.as_ref().map_or(p.rotation,|door|hinge_rotation(&p.rotation,door.axis,door.angle*door.at));
   let (position,rotation)=self.ladder.as_ref().and_then(|(ladder,pose)|ladder.part(p.position,*pose)).unwrap_or((p.position,if p.is_cannon(){hinge_rotation(&rotation,[0.0,0.0,1.0],self.cannon)}else{rotation}));
   let (position,rotation)=if self.slid>0.0{sliding(&self.bed(p),self.slid)}else{None}.unwrap_or((position,rotation));
   renderer.set_instance(p.model,0,if p.shown{mul(body,model_matrix(position,&rotation))}else{NOWHERE});
  }
 }
 /// Moves the doors on for a frame to how `open` wants them, by the name of each and what it is for.
 // shortcut: a door told to turn back while its animation plays jumps to the start of the other one; run them backwards once that is seen.
 fn move_doors(&mut self,renderer:&mut WorldRenderer,loader:&Loader,open:impl Fn(&str,i64)->bool,dt:f32){
  let mut turned=false;
  for p in &mut self.parts {
   let Some(door)=&mut p.door else{continue};
   let wanted=open(&p.name,door.purpose);
   let changed=std::mem::replace(&mut door.open,wanted)!=wanted;
   let Some((prototype,count))=&door.played else{
    let at=(door.at+if wanted{dt}else{-dt}/scripts::DOOR_TIME as f32).clamp(0.0,1.0);
    turned|=at!=door.at;
    door.at=at;
    continue;
   };
   if changed {
    let animation=match (door.purpose==scripts::MAST,wanted){(true,true)=>"light_on",(true,false)=>"light_off",(false,true)=>"open",(false,false)=>"close"};
    door.playing=assets::load_animation(&loader.root,prototype,animation).ok().flatten().map(|(mut still,frames)|{
     // The door is shown without parts of its own, which come behind its vertices.
     still.truncate(*count);
     (0.0,still,frames)
    });
   }
   let Some((at,still,frames))=&mut door.playing else{continue};
   *at+=dt;
   renderer.set_vertices(p.model,&model_vertices(&v3o_mesh::pose(still,frames,*at)));
   if *at>=v3o_mesh::duration(frames){door.playing=None;}
  }
  if turned{self.show(renderer);}
 }
 /// Takes over what a script set: the parts it switched, and with `placed` where the vehicle stands and faces.
 /// The height of the model that meets the ground: the lowest point, wherever the origin is, or the waterline of a boat, which is the origin.
 fn keel(&self)->f32{if self.boat{0.0}else{self.unit.bounds.0[2]}}
 fn follow(&mut self,thing:&Thing,placed:bool,ground:impl Fn(f32,f32)->f32){
  for p in &mut self.parts{p.shown=thing.children.get(&p.name.to_lowercase()).copied().unwrap_or(true);}
  // What scripts took out of the way stops nobody, as if it were above them.
  (self.blue,self.switched,self.aloft)=(thing.blue,thing.lights,thing.aloft()||thing.passable);
  self.unit.top_speed=thing.drives().map_or(crate::units::MAX_SPEED,|speed|speed as f32);
  if !placed{return;}
  let (x,y)=(thing.position[0] as f32,thing.position[1] as f32);
  let heading=(thing.rotation[3] as f32).atan2(thing.rotation[0] as f32);
  // AUBPlus divides zero by zero for the turn of a vehicle that has no station.
  if !(x.is_finite()&&y.is_finite()&&heading.is_finite()){return;}
  // The lowest point of the model stands on the ground, whatever height the script gave, unless the script took it off the ground.
  self.unit.position=[x,y,if thing.free{thing.position[2] as f32}else{ground(x,y)-self.keel()}];
  self.unit.heading=heading;
  self.home=[x,y];
 }
 // shortcut: the models of a vehicle that leaves the game stay in the renderer, drawn nowhere; free them once vehicles come and go all game long.
 fn remove(&self,renderer:&mut WorldRenderer){
  let models=[self.model].into_iter().chain(self.wheels.iter().map(|w|w.model)).chain(self.parts.iter().map(|p|p.model));
  for model in models{renderer.set_instance(model,0,NOWHERE);}
  for b in &self.beacons{renderer.set_instance(b.model,b.index,NOWHERE);}
  for &(_,model) in &self.panes{renderer.set_instance(model,0,NOWHERE);}
 }
 /// Whether its lights of a kind are on, apart from their flashing.
 fn on(&self,kind:u32)->bool{
  match kind {
   lamps::BEACON=>self.job.is_some()||self.blue,
   lamps::DRIVING=>self.unit.moving()||self.switched.head,
   lamps::BRAKE=>self.unit.braking||self.switched.brake,
   lamps::SPECIAL=>self.switched.special,
   lamps::LEFT=>self.unit.turning>0.0||self.switched.blinker&scripts::BLINKS_LEFT!=0,
   lamps::RIGHT=>self.unit.turning<0.0||self.switched.blinker&scripts::BLINKS_RIGHT!=0,
   _=>false,
  }
 }
 /// Shows the lights that are on. Gives what they throw on the ground.
 fn flash(&mut self,renderer:&mut WorldRenderer,camera:&OrbitCamera,seconds:f32)->Vec<Spot>{
  let on:Vec<bool>=self.lights.iter().map(|light|self.on(light.light_type)).collect();
  let any=on.contains(&true);
  if !any&&!self.lit{return Vec::new();}
  self.lit=any;
  let night=renderer.night>0.0;
  let shown:Vec<bool>=self.lights.iter().zip(on).map(|(light,on)|on&&(night||light.visibility==lamps::ALWAYS)&&e4p_lights::preview_flash_on(seconds,light.flash_frequency,light.flash_offset)).collect();
  let body=model_matrix(self.unit.position,&self.unit.rotation());
  let ((right,up),eye)=(camera.screen_axes(),camera.eye());
  for b in &self.beacons {
   let p=transform_point(body,b.position);
   renderer.set_instance(b.model,b.index,if shown[b.light]{billboard([p[0],p[1],p[2]],eye,right,up,self.lights[b.light].corona_size/2.0)}else{NOWHERE});
  }
  for &(kind,model) in &self.panes {
   let shines=self.lights.iter().zip(&shown).any(|(light,shown)|*shown&&light.light_type==kind);
   renderer.set_instance(model,0,if shines{body}else{NOWHERE});
  }
  if !night{return Vec::new();}
  self.lights.iter().zip(shown).filter(|(_,shown)|*shown).filter_map(|(light,_)|lamps::spot(light,body)).collect()
 }
}

/// How many times the straight line a person's way may be before it climbs over what stands between.
// shortcut: a guess, for fences without a gate and gaps the grid is too coarse for; drop it once no map needs it.
const DETOUR:f32=8.0;
/// The way a person walks, given the one round all walls.
fn on_foot(mut way:Vec<[f32;2]>,from:[f32;2],to:[f32;2])->Vec<[f32;2]>{
 // The way ends in front of what is closed all round, where a patient may lie all the same.
 if way.last()!=Some(&to){way.push(to);}
 let (length,_)=way.iter().fold((0.0,from),|(length,at),&next|(length+(next[0]-at[0]).hypot(next[1]-at[1]),next));
 if length>DETOUR*(to[0]-from[0]).hypot(to[1]-from[1]){way=vec![to];}
 way
}
/// The short name of a vehicle, which the game has in brackets behind the long one. The line for news has little room.
fn short(label:&str)->&str{label.trim_end().strip_suffix(')').and_then(|label|label.rsplit_once('(')).map_or(label,|(_,short)|short)}
/// Whether a layer of an effect shows: with the least of them fire does, then smoke, and with the most the air over it, too.
fn seen(layer:&Layer,much:u8)->bool{match much{0=>layer.additive&&!layer.haze,1=>!layer.haze,_=>true}}
/// How many fires can show the same effect at once before particles are left out.
const FIRES:u32=16;
/// How often the pointer asks what an order would do, in seconds.
const POINTING:f32=0.1;
/// How many stretches of hoses are drawn at once.
const BANDS:usize=256;
/// The same for ropes, and how thick one is to each side.
const ROPES:usize=8;
const ROPE:f32=1.2;
/// The effects of water in the air, from a hose and from an extinguisher, and how high above the feet of who holds
/// it the water leaves and above those of what burns it comes down.
// shortcut: the effects are picked by their names, the data of the game does not say which it takes; watch it for that.
const JETS:[&str;2]=["waterjet01","useextinguish"];
const NOZZLE:[f32;2]=[45.0,25.0];
/// Room kept between two of the player's vehicles when one is put down or told where to park.
/// More than a vehicle rolling up to its spot looks ahead, or it would stop short of it for the one next to it.
const PARKING_GAP:f32=80.0;
/// A vehicle held up for this long looks for a way round the ones that stand.
const DETOUR_AFTER:f32=1.0;
/// Held up for this long it drives through what is in its way, so that nothing is stuck for good.
const PATIENCE:f32=4.0;
/// How near a vehicle comes to a point of its line before it heads for the next: a little more than where it starts to turn.
const ROUNDED:f32=100.0;
/// How much longer than the direct way a way round standing vehicles may be.
const MAX_DETOUR:f32=1500.0;
/// Room a route keeps to a standing vehicle, beyond the half width of the one driving.
const PASSING_GAP:f32=40.0;
/// Up to this speed a vehicle counts as standing when others plan their way.
const STANDING_SPEED:f32=50.0;

/// A circle for the ground, drawn from `inner` to 0.98 of the way between the centre and the edge of its quad.
fn ring_pixels(colour:[u8;3],inner:f32)->Vec<u8>{
 (0..64*64).flat_map(|i|{
  let d=((i%64) as f32-31.5).hypot((i/64) as f32-31.5)/32.0;
  [colour[0],colour[1],colour[2],if (inner..0.98).contains(&d){255}else{0}]
 }).collect()
}
/// Lays a ring of the given radius just above a point; without a place it waits far below the map.
fn ring_matrix(place:Option<([f32;3],f32)>)->Mat4{
 let (p,r)=place.unwrap_or(([0.0,0.0,-1e6],1.0));
 [[r,0.0,0.0,0.0],[0.0,r,0.0,0.0],[0.0,0.0,1.0,0.0],[p[0],p[1],p[2]+15.0,1.0]]
}

/// What a prototype is made of: its body and the parts that come apart from it.
type Parts=(Mesh,Vec<(Attachment,Mesh)>);
type Picture=Result<assets::Picture,String>;
/// What the textures of a surface go by. The same file can be the glass of one prototype and the shine of another.
fn texture_key(surface:&Surface)->String{
 if surface.shine==Shine::None{surface.texture.clone()}else{format!("{}|{:?}|{}",surface.texture,surface.shine,surface.see_through)}
}
/// A prototype read from its files, with the pictures that were not known yet by their paths.
struct Prepared {parts:Result<Parts,String>,pictures:HashMap<String,Picture>}
/// Reads prototypes on a thread of its own, one after the other, so that the picture does not stand still meanwhile.
struct Workshop {orders:Sender<(String,HashSet<String>)>,done:Receiver<(String,Prepared)>,asked:HashSet<String>,ready:HashMap<String,Prepared>}
impl Workshop {
 fn new(root:PathBuf)->Self{
  let (orders,inbox)=mpsc::channel::<(String,HashSet<String>)>();
  let (outbox,done)=mpsc::channel();
  thread::spawn(move||{
   let mut known=HashSet::new();
   for (prototype,uploaded) in inbox {
    known.extend(uploaded);
    let parts=assets::load_parts(&root,&prototype);
    let mut pictures=HashMap::new();
    for surface in parts.iter().flat_map(|(body,parts)|[body].into_iter().chain(parts.iter().map(|(_,part)|part))).flat_map(|mesh|&mesh.surfaces) {
     if !surface.texture.is_empty()&&known.insert(texture_key(surface)){pictures.entry(surface.texture.clone()).or_insert_with(||assets::picture(Path::new(&surface.texture)));}
    }
    if outbox.send((prototype,Prepared{parts,pictures})).is_err(){break;}
   }
  });
  Workshop{orders,done,asked:HashSet::new(),ready:HashMap::new()}
 }
 /// Whether a prototype lies ready. One that does not is ordered; `uploaded` are the textures that need no reading.
 fn ready(&mut self,prototype:&str,uploaded:impl FnOnce()->HashSet<String>)->bool{
  loop {
   match self.done.try_recv() {
    Ok((name,prepared))=>{self.asked.remove(&name);self.ready.insert(name,prepared);},
    Err(TryRecvError::Empty)=>break,
    // Without the thread the caller reads the files itself.
    Err(TryRecvError::Disconnected)=>return true,
   }
  }
  if self.ready.contains_key(prototype){return true;}
  if self.asked.insert(prototype.into()){let _=self.orders.send((prototype.into(),uploaded()));}
  false
 }
}
/// Reads all a map shows on all cores, while its scripts begin: first the models, then the pictures on them.
struct Ahead {
 /// The prototypes in the order in which they come.
 wanted:Vec<String>,
 models:Receiver<(String,Result<assets::Covered,String>)>,pictures:Receiver<(String,Picture)>,read:HashMap<String,Result<assets::Covered,String>>,arrived:HashSet<String>}
/// How many pictures lie ready at most, so that a large mod is not in memory twice.
const READY:usize=256;
impl Ahead {
 fn new<'a>(root:&Path,prototypes:impl Iterator<Item=&'a str>)->Self{
  let mut seen=HashSet::new();
  let mut wanted:Vec<String>=prototypes.filter(|prototype|seen.insert(prototype.to_ascii_lowercase())).map(str::to_string).collect();
  // In the order in which they are asked for.
  wanted.sort_by_key(|prototype|!is_deck(&prototype.to_ascii_lowercase()));
  let work=Arc::new((root.to_path_buf(),wanted.clone(),AtomicUsize::new(0),Mutex::new((HashSet::<String>::new(),VecDeque::<String>::new()))));
  let (built,models)=mpsc::channel();
  let (decoded,pictures)=mpsc::sync_channel(READY);
  for _ in 0..thread::available_parallelism().map_or(1,usize::from) {
   let (work,built,decoded)=(work.clone(),built.clone(),decoded.clone());
   thread::spawn(move||{
    let (root,wanted,next,shelf)=&*work;
    while let Some(prototype)=wanted.get(next.fetch_add(1,Ordering::Relaxed)) {
     let covered=assets::load_covered(root,prototype);
     {
      let (known,queue)=&mut *shelf.lock().unwrap();
      for path in covered.iter().flat_map(worn) {if known.insert(path.into()){queue.push_back(path.into());}}
     }
     if built.send((prototype.clone(),covered)).is_err(){return;}
    }
    // Whoever is still at a model takes the pictures of that one, too.
    loop {
     let Some(path)=shelf.lock().unwrap().1.pop_front() else{return};
     let picture=assets::picture(Path::new(&path));
     if decoded.send((path,picture)).is_err(){return;}
    }
   });
  }
  Ahead{wanted,models,pictures,read:HashMap::new(),arrived:HashSet::new()}
 }
 /// A prototype with all its pictures, which go to `pictures`. Without the threads the caller reads what is missing.
 fn take(&mut self,prototype:&str,pictures:&mut HashMap<String,Picture>)->Option<Result<assets::Covered,String>>{
  while !self.read.contains_key(prototype) {let (name,covered)=self.models.recv().ok()?;self.read.insert(name,covered);}
  let covered=self.read.remove(prototype)?;
  for path in covered.iter().flat_map(worn) {
   while !self.arrived.contains(path) {
    let Ok((name,picture))=self.pictures.recv() else{break};
    self.arrived.insert(name.clone());
    pictures.insert(name,picture);
   }
  }
  Some(covered)
 }
}
/// The files of the pictures on a prototype.
fn worn((body,cover,doors):&assets::Covered)->impl Iterator<Item=&str>{
 [body].into_iter().chain(cover).chain(doors.iter().map(|(_,door)|door)).flat_map(|mesh|&mesh.surfaces).map(|surface|surface.texture.as_str()).filter(|path|!path.is_empty())
}
/// A prototype and what covers it as models, and its doors.
type Covered=Result<([Option<((Vec<ModelVertex>,Vec<u32>,Vec<Batch>),Option<Sway>)>;2],Vec<(Attachment,Mesh)>),String>;
/// Turns prototypes into models for the renderer and remembers the textures already uploaded.
struct Loader {root:PathBuf,textures:HashMap<String,TextureId>,fallback:TextureId,loaded:usize,missing:usize,warnings:BTreeSet<String>,
 /// What shows on surfaces that shine by their alpha, and on those that shine everywhere.
 skies:[TextureId;2],
 /// The effects read so far by name: each layer with the cloud it is drawn in and its particles of this frame.
 emitters:HashMap<String,Vec<(Layer,CloudId,Vec<Particle>)>>,
 workshop:Workshop,
 /// The pictures the workshop decoded for the prototype that is being built.
 pictures:HashMap<String,Picture>,
 /// The models built so far that move all the time.
 sways:Vec<Swaying>,
 /// The things persons have held so far by the file of their model, with nothing for one that cannot be read.
 tools:HashMap<String,Option<ModelId>>,
 /// The names of the parts of the prototypes scripts switched parts of.
 part_names:HashMap<String,Vec<String>>,
 /// The animations of persons that do not go round.
 single:HashSet<String>}

impl Loader {
 fn new(renderer:&mut WorldRenderer,root:PathBuf)->Result<Self,String>{
  let fallback=renderer.add_texture(2,2,&[220,220,220,255,120,120,120,255,120,120,120,255,220,220,220,255])?;
  let mut sky=|name:&str|{
   // Without the picture nothing shines.
   let (width,height,pixels)=assets::resolve_game_ref(&root,&format!("Textures/{name}.dds")).and_then(|path|assets::decode_image(&path).ok()).unwrap_or((1,1,vec![0,0,0,255]));
   renderer.add_texture(width,height,&pixels)
  };
  let skies=[sky("alpha_spec")?,sky("reflection_spec")?];
  Ok(Loader{workshop:Workshop::new(root.clone()),pictures:HashMap::new(),sways:Vec::new(),tools:HashMap::new(),part_names:HashMap::new(),single:assets::single_animations(&root),skies,root,textures:HashMap::new(),fallback,loaded:0,missing:0,warnings:BTreeSet::new(),emitters:HashMap::new()})
 }
 /// Whether a prototype can be built without reading files. If not, it is read beside the game from now on.
 fn prepared(&mut self,prototype:&str)->bool{self.workshop.ready(prototype,||self.textures.keys().cloned().collect())}
 fn parts(&mut self,prototype:&str)->Result<Parts,String>{
  let Some(prepared)=self.workshop.ready.remove(prototype) else{return assets::load_parts(&self.root,prototype)};
  self.pictures=prepared.pictures;
  prepared.parts
 }
 /// A corona texture by its file name.
 fn corona(&mut self,renderer:&mut WorldRenderer,name:&str)->Option<TextureId>{self.glow(renderer,&format!("Textures/Coronas/{name}"))}
 /// A picture that lights up what is behind it, by its place in the data of the game.
 fn glow(&mut self,renderer:&mut WorldRenderer,file:&str)->Option<TextureId>{
  let key=format!("glow:{file}");
  if let Some(&id)=self.textures.get(&key){return Some(id);}
  let path=assets::resolve_game_ref(&self.root,file)?;
  let (width,height,pixels)=assets::decode_image(&path).ok()?;
  let id=renderer.add_glow_texture(width,height,&pixels).ok()?;
  self.textures.insert(key,id);
  Some(id)
 }
 /// Surfaces that shine: their outlines, colours and whether by day too.
 fn windows<'a>(&mut self,renderer:&mut WorldRenderer,windows:impl Iterator<Item=(&'a [[f32;3]],u32,bool)>)->(Vec<ModelVertex>,Vec<u32>,Vec<Batch>){
  let (mut vertices,mut indices,mut batches)=(Vec::new(),Vec::new(),Vec::<Batch>::new());
  for (outline,colour,always) in windows {
   // Some rooms have a pane as large as the room under the ceiling, which seen from above would cover them in white.
   // shortcut: that it brightens what lies below is a guess; compare with the game, where the training has such a house.
   let pane=always&&outline.iter().all(|corner|(corner[2]-outline[0][2]).abs()<1.0);
   let key=format!("lamp:{colour:x}:{always}:{pane}");
   let texture=match self.textures.get(&key){Some(&id)=>id,None=>{
    let Ok(id)=(if pane{renderer.add_pane_texture(colour)}else{renderer.add_lamp_texture(colour,always)}) else{continue};
    self.textures.insert(key,id);id
   }};
   let (first,start)=(vertices.len() as u32,indices.len() as u32);
   vertices.extend(outline.iter().map(|&pos|ModelVertex{pos,normal:[0.0,0.0,1.0],uv:[0.5;2]}));
   indices.extend((1..outline.len() as u32-1).flat_map(|i|[first,first+i,first+i+1]));
   match batches.last_mut().filter(|batch|batch.texture==texture) {
    Some(batch)=>batch.indices.end=indices.len() as u32,
    None=>batches.push(Batch{indices:start..indices.len() as u32,texture}),
   }
  }
  (vertices,indices,batches)
 }
 /// The layers of an effect by the name of its emitter. One the game has no file for has none.
 fn emitter(&mut self,renderer:&mut WorldRenderer,name:&str)->&mut Vec<(Layer,CloudId,Vec<Particle>)>{
  if !self.emitters.contains_key(name) {
   let text=assets::resolve_game_ref(&self.root,&format!("Emitters/{name}.xml")).and_then(|file|assets::read_text(&file).ok()).unwrap_or_default();
   // A cloud draws its picture its own way, whatever the texture is uploaded as.
   let layers=emitter::layers(&text).into_iter().filter_map(|layer|{
    let texture=self.glow(renderer,&layer.texture)?;
    let cloud=renderer.add_cloud(texture,if layer.haze{Air::Bends}else if layer.additive{Air::Adds}else{Air::Covers},layer.count as u32*FIRES);
    Some((layer,cloud,Vec::new()))
   }).collect();
   self.emitters.insert(name.to_string(),layers);
  }
  self.emitters.get_mut(name).unwrap()
 }
 /// The picture of a liquid by the name of its look.
 fn water(&mut self,renderer:&mut WorldRenderer,look:&str)->TextureId{
  let key=format!("liquid:{look}");
  if let Some(&id)=self.textures.get(&key){return id;}
  // `Liquid10` and `River2` are the pictures `liquid10` and `liquid2`.
  let number=look.trim_start_matches(|c:char|!c.is_ascii_digit());
  let picture=assets::resolve_game_ref(&self.root,&format!("Textures/liquid{number}.dds")).and_then(|path|assets::decode_image(&path).ok());
  // Puddles have no picture: they darken what is under them and show the sky.
  let (width,height,pixels)=picture.unwrap_or((1,1,vec![14,17,18,120]));
  let id=renderer.add_water_texture(width,height,&pixels,self.skies[1]).unwrap_or(self.fallback);
  self.textures.insert(key,id);
  id
 }
 fn model(&mut self,renderer:&mut WorldRenderer,prototype:&str)->Result<((Vec<ModelVertex>,Vec<u32>,Vec<Batch>),Option<Sway>),String>{
  let mesh=assets::load_static(&self.root,prototype)?;
  Ok((self.buffers(renderer,&mesh)?,Sway::of(mesh)))
 }
 /// A prototype that does not move, and apart from it what covers a house that can be entered and the doors of that.
 fn covered(&mut self,renderer:&mut WorldRenderer,prototype:&str,ahead:&mut Ahead)->Covered{
  let (mesh,cover,doors)=ahead.take(prototype,&mut self.pictures).unwrap_or_else(||assets::load_covered(&self.root,prototype))?;
  Ok(([Some((self.buffers(renderer,&mesh)?,Sway::of(mesh))),cover.and_then(|cover|Some((self.buffers(renderer,&cover).ok()?,Sway::of(cover))))],doors))
 }
 /// All a map shows, by prototype in small letters. `tell` hears how much of it is done, from 0 to 1.
 fn everything(&mut self,renderer:&mut WorldRenderer,mut ahead:Ahead,tell:&mut dyn FnMut(f32))->HashMap<String,Covered>{
  let wanted=std::mem::take(&mut ahead.wanted);
  let count=wanted.len() as f32;
  wanted.into_iter().enumerate().map(|(i,prototype)|{
   tell(i as f32/count);
   (prototype.to_ascii_lowercase(),self.covered(renderer,&prototype,&mut ahead))
  }).collect()
 }
 /// The parts of a thing that scripts switched off, by name. They switch many a thing by names its prototype has no part for.
 fn off(&mut self,thing:&Thing)->Vec<String>{
  if thing.children.values().all(|&shown|shown){return Vec::new();}
  let names=self.part_names.entry(thing.prototype.clone()).or_insert_with(||assets::part_names(&self.root,&thing.prototype));
  let mut off:Vec<String>=thing.children.iter().filter(|(name,shown)|!**shown&&names.contains(name)).map(|(name,_)|name.clone()).collect();
  off.sort();
  off
 }
 /// A prototype without some of its parts, see `assets::load_less`.
 fn less(&mut self,renderer:&mut WorldRenderer,prototype:&str,apart:bool,off:&[String])->Result<((Vec<ModelVertex>,Vec<u32>,Vec<Batch>),Option<Sway>),String>{
  let mesh=assets::load_less(&self.root,prototype,apart,off)?;
  Ok((self.buffers(renderer,&mesh)?,Sway::of(mesh)))
 }
 fn burnt(&mut self,renderer:&mut WorldRenderer,prototype:&str,full:bool)->Result<(Vec<ModelVertex>,Vec<u32>,Vec<Batch>),String>{
  let mesh=assets::load_burnt(&self.root,prototype,full)?;
  self.buffers(renderer,&mesh)
 }
 /// The mesh as the renderer takes it, with its textures loaded.
 /// The model of something persons hold, with room for all who hold one.
 fn tool(&mut self,renderer:&mut WorldRenderer,path:&str)->Option<ModelId>{
  if let Some(&known)=self.tools.get(path){return known;}
  let built=assets::load_tool(&self.root,path).and_then(|mesh|self.buffers(renderer,&mesh))
   .map(|(vertices,indices,batches)|renderer.add_model(&vertices,&indices,batches,&[NOWHERE;PROPS]))
   .map_err(|error|eprintln!("in the hand: {path}: {error}")).ok();
  self.tools.insert(path.to_string(),built);
  built
 }
 fn buffers(&mut self,renderer:&mut WorldRenderer,mesh:&Mesh)->Result<(Vec<ModelVertex>,Vec<u32>,Vec<Batch>),String>{
  self.warnings.extend(mesh.warnings.iter().cloned());
  let (vertices,indices,runs)=model_buffers(mesh);
  if indices.is_empty(){return Err("model has no triangles".into());}
  let mut batches=Vec::with_capacity(runs.len());
  for (range,surface) in runs {
   let &Surface{texture:ref path,see_through,shine,..}=&mesh.surfaces[surface];
   let key=texture_key(&mesh.surfaces[surface]);
   let texture=match self.textures.get(&key){
    Some(&id)=>id,
    None=>{
     let loaded=if path.is_empty(){None}else{
      // What shines all over must not be seen through, whatever its picture says.
      let whole=shine==Shine::Full&&!see_through;
      self.pictures.remove(path).unwrap_or_else(||assets::picture(Path::new(path))).and_then(|picture|match picture {
        assets::Picture::Blocks(_,_,false) if whole=>assets::decode_image(Path::new(path)).map(|(w,h,pixels)|assets::Picture::Pixels(w,h,pixels)),
        picture=>Ok(picture),
       }).and_then(|picture|match picture {
        assets::Picture::Blocks(blocks,blended,_)=>renderer.add_block_texture(blocks.width,blocks.height,blocks.kind,&blocks.levels,blended),
        assets::Picture::Pixels(w,h,mut pixels)=>{
         if whole{for pixel in pixels.chunks_exact_mut(4){pixel[3]=255;}}
         renderer.add_texture(w,h,&pixels)
        }
       })
       .inspect(|&id|match shine {Shine::None=>{},Shine::Alpha=>renderer.make_shiny(id,self.skies[0],false),Shine::Full=>renderer.make_shiny(id,self.skies[1],see_through)})
       .map_err(|e|self.warnings.insert(format!("texture unreadable: {path}: {e}"))).ok()};
     if loaded.is_some(){self.loaded+=1;}else{self.missing+=1;}
     let id=loaded.unwrap_or(self.fallback);
     self.textures.insert(key,id);id
    }
   };
   batches.push(Batch{indices:range,texture});
  }
  Ok((vertices,indices,batches))
 }
}

/// What moves of a model all the time, like a tree in the wind or a fan: its vertices when it is still, and the frames of each part with the seconds it has been in them.
#[derive(Clone)]
struct Sway {still:Vec<Vertex>,parts:Vec<(Arc<Vec<Frame>>,f32)>}
impl Sway {
 fn of(mesh:Mesh)->Option<Self>{(!mesh.sways.is_empty()).then(||Sway{still:mesh.vertices,parts:mesh.sways.into_iter().map(|frames|(Arc::new(frames),0.0)).collect()})}
 /// The same, so far ahead in every animation: 0.5 is half of it.
 fn ahead(&self,share:f32)->Self{
  let mut sway=self.clone();
  for (frames,at) in &mut sway.parts{*at=share*v3o_mesh::duration(frames);}
  sway
 }
 /// How far from its place the model reaches at most.
 fn reach(&self)->f32{
  let longest=|all:&mut dyn Iterator<Item=[f32;3]>|all.map(|[x,y,z]|x*x+y*y+z*z).fold(0.0,f32::max).sqrt();
  longest(&mut self.still.iter().map(|vertex|vertex.position))+longest(&mut self.parts.iter().flat_map(|(frames,_)|frames.iter()).flat_map(|frame|&frame.moved).map(|moved|moved.1))
 }
 fn pass(&mut self,dt:f32){for (frames,at) in &mut self.parts{*at=(*at+dt)%v3o_mesh::duration(frames);}}
 fn vertices(&self)->Vec<Vertex>{self.parts.iter().fold(self.still.clone(),|vertices,(frames,at)|v3o_mesh::pose(&vertices,frames,*at))}
}
/// Of the objects of a kind that move all the time, every so-manieth moves in step.
const STEPS:usize=4;
/// A model that moves all the time, and how far its instances reach from their places.
struct Swaying {model:ModelId,sway:Sway,reach:f32}
impl Swaying {
 fn new(model:ModelId,sway:Sway)->Self{let reach=sway.reach();Swaying{model,sway,reach}}
 /// Moves on, an animation starts over at its end. It is drawn anew only where the camera looks.
 fn blow(&mut self,renderer:&mut WorldRenderer,view_proj:Mat4,dt:f32){
  self.sway.pass(dt);
  if renderer.in_view(self.model,self.reach,view_proj){renderer.set_vertices(self.model,&model_vertices(&self.sway.vertices()));}
 }
}
/// Adds the model of so many objects, and says which instance of what each of them is. Those that move are spread
/// over a few models, so that they do not all move in step.
fn add_objects(renderer:&mut WorldRenderer,sways:&mut Vec<Swaying>,(vertices,indices,batches):&(Vec<ModelVertex>,Vec<u32>,Vec<Batch>),sway:Option<Sway>,drawn:&[Mat4])->Vec<(ModelId,u32)>{
 let steps=if sway.is_some(){STEPS.min(drawn.len())}else{1};
 let models:Vec<ModelId>=(0..steps).map(|step|{
  let model=renderer.add_model(vertices,indices,batches.clone(),&drawn.iter().skip(step).step_by(steps).copied().collect::<Vec<_>>());
  sways.extend(sway.as_ref().map(|sway|Swaying::new(model,sway.ahead(step as f32/steps as f32))));
  model
 }).collect();
 (0..drawn.len()).map(|n|(models[n%steps],(n/steps) as u32)).collect()
}

/// How near to the hinge of a door somebody who walks has it open.
// shortcut: a guess, and one who passes by outside that near opens it too; ask for the way he takes once that is seen.
const DOORSTEP:f32=60.0;
/// A door of a house that can be entered: the house, what draws it, and how far it is open, from 0 to 1.
struct HouseDoor {house:u64,model:ModelId,slot:u32,place:Attachment,at:f32,shown:bool}
impl HouseDoor {
 /// Moves the door on for a frame. `house` is where the house is drawn, or `None` while it is not.
 fn swing(&mut self,renderer:&mut WorldRenderer,house:Option<Mat4>,open:bool,dt:f32){
  let at=(self.at+if open{dt}else{-dt}/scripts::DOOR_TIME as f32).clamp(0.0,1.0);
  if (std::mem::replace(&mut self.at,at),std::mem::replace(&mut self.shown,house.is_some()))==(at,house.is_some()){return;}
  let rotation=hinge_rotation(&self.place.rotation,self.place.door_axis.unwrap_or_default(),self.place.open_angle.unwrap_or(0.0)*at);
  renderer.set_instance(self.model,self.slot,house.map_or(NOWHERE,|house|mul(house,model_matrix(self.place.position,&rotation))));
 }
}
/// What flashes or glows of a light on a map while it shows `kind`: a surface, or a glow of half that size at a place on it.
struct Blinker {thing:u64,kind:u32,by_day:bool,model:ModelId,slot:u32,glow:Option<([f32;3],f32)>,flash:[f32;2]}
impl Blinker {
 /// Whether the light is on: some are always, some at night, a warning light when a script says so.
 fn on(&self,thing:&Thing,night:f32)->bool{
  thing.visible()&&match self.kind{lamps::PLAIN=>self.by_day||night>0.0,lamps::SPECIAL=>thing.lights.special,kind=>thing.signal==kind}
 }
}
struct LoadReport {grid:Grid,feet:Footways,covers:Covers,
 /// Where each object of the map is drawn, by its id: the model, the instance and its place.
 placed:HashMap<u64,(ModelId,u32,Mat4)>,
 /// What covers each house that can be entered, by the id of the house: the model and the instance.
 lids:HashMap<u64,(ModelId,u32)>,
 house_doors:Vec<HouseDoor>,
 /// What shines of each object by itself: the model and the instance.
 shining:HashMap<u64,(ModelId,u32)>,
 /// What shines of a traffic light for each thing it can show, by the id of the object.
 signals:HashMap<u64,Vec<(u32,ModelId,u32)>>,
 blinkers:Vec<Blinker>,
 objects:usize,models:usize,failed:Vec<(String,usize,String)>}

/// Bars or opens the ground of an area whose terrain a script has changed.
// shortcut: what else stands in an area that is opened is driven through; keep what blocks each cell once one is seen to.
fn reshape(grid:&mut Grid,area:&Area,grounds:&assets::Grounds){
 let flooded=scripts::floods(area);
 for p in ground_of(grid,area) {
  if !bridged(grid,area,p){if flooded||grounds.bars(area){grid.block(p);}else{grid.open(p);}}
  // What the water took no longer stands in the way of boats.
  if let Some(water)=grid.water.as_mut().filter(|_|flooded){Arc::make_mut(water).open(p);}
 }
}
/// Whether a bridge leads over an area here. The maps bar the river under theirs, and the traffic drives across.
fn bridged(grid:&Grid,area:&Area,p:[f32;2])->bool{grid.deck(p).is_some_and(|z|z>area.max[2])}
/// The cells an area covers, with those its outline only cuts.
fn ground_of(grid:&Grid,area:&Area)->Vec<[f32;2]>{
 let outline=area.points.iter().zip(area.points.iter().cycle().skip(1)).flat_map(|(a,b)|{
  let steps=((b[0]-a[0]).hypot(b[1]-a[1])/nav::CELL*2.0).ceil().max(1.0) as usize;
  (0..steps).map(move |i|{let t=i as f32/steps as f32;[a[0]+(b[0]-a[0])*t,a[1]+(b[1]-a[1])*t]})
 });
 let within=grid.centres().filter(|p|(0..2).all(|i|(area.min[i]..=area.max[i]).contains(&p[i]))&&area.contains([p[0],p[1],area.min[2]]));
 outline.chain(within).collect()
}
/// The lights for pedestrians on the mast of a traffic light, which are parts of it, in the frame of the mast.
// shortcut: those on posts of their own stay dark, nothing in a map says which crossing they belong to; switch them once that is found.
fn for_walkers(root:&Path,prototype:&str)->Vec<e4p_lights::Light>{
 let parts=assets::resolve_game_ref(root,prototype).and_then(|file|em4_formats::e4p_assembly::parse_file(&file).ok()).map(|all|all.attachments).unwrap_or_default();
 parts.iter().flat_map(|part|{
  let at=model_matrix(part.position,&part.rotation);
  let mut lights=assets::resolve_game_ref(root,&part.prototype).and_then(|file|fs::read(file).ok()).map(|bytes|e4p_lights::parse(&bytes)).unwrap_or_default();
  for corner in lights.iter_mut().flat_map(|light|&mut light.windows).flat_map(|(outline,_)|outline){let [x,y,z,_]=transform_point(at,*corner);*corner=[x,y,z];}
  lights
 }).collect()
}

/// `unseen` are the objects the mission hid before the game started: they are neither drawn nor in the way.
fn load_objects(renderer:&mut WorldRenderer,loader:&mut Loader,mut built:HashMap<String,Covered>,map:&Map,grounds:&assets::Grounds,unseen:&HashSet<u64>,tell:&mut dyn FnMut(f32))->Result<LoadReport,String>{
 let seen=|i:&usize|!unseen.contains(&(map.objects[*i].id as u64));
 let mut report=LoadReport{grid:Grid::new(map.half_extent()),feet:Footways::new(map.half_extent()),covers:Covers::default(),placed:HashMap::new(),lids:HashMap::new(),house_doors:Vec::new(),shining:HashMap::new(),signals:HashMap::new(),blinkers:Vec::new(),objects:0,models:0,failed:Vec::new()};
 let mut instances:HashMap<String,(String,Vec<usize>)>=HashMap::new();
 let mut order=Vec::new();
 for (index,object) in map.objects.iter().enumerate() {
  let key=object.prototype.to_ascii_lowercase();
  instances.entry(key.clone()).or_insert_with(||{order.push(key);(object.prototype.clone(),Vec::new())})
   .1.push(index);
 }
 // Decks go first: what stands under a bridge must not block the road on top of it.
 order.sort_by_key(|key|!is_deck(key));
 // shortcut: what a lamp throws is there for the whole game, so it stays when the lamp is gone; draw it anew once many burn down.
 renderer.sources.clear();
 let mut lamps=Lamps::new(map.half_extent());
 let mut pictures:HashMap<String,Option<(u32,u32,Vec<u8>)>>=HashMap::new();
 // Where the houses are that can be entered: the ground a map closes there is not that of their rooms.
 let mut indoors:Vec<[[f32;2];2]>=Vec::new();
 let (mut walls,mut entries,mut covering)=(Vec::new(),Vec::new(),HashMap::<u64,[Vec<usize>;2]>::new());
 let mut solids:Vec<(&str,Vec<ModelVertex>,Vec<u32>,Vec<(u64,Mat4)>)>=Vec::new();
 for (done,key) in order.iter().enumerate() {
  tell(done as f32/order.len() as f32);
  let (prototype,placed)=&instances[key];
  let transforms:Vec<Mat4>=placed.iter().map(|&i|model_matrix(map.objects[i].position,&map.objects[i].rotation)).collect();
  let ((buffers,sway),cover,doors)=match built.remove(key).unwrap_or_else(||Err("not read".into())){
   Ok(([Some(model),cover],doors))=>(model,cover,doors),
   Ok(_)=>continue,
   Err(e)=>{report.failed.push((prototype.clone(),transforms.len(),e));continue;}
  };
  let drawn:Vec<Mat4>=placed.iter().zip(&transforms).map(|(i,&transform)|if seen(i){transform}else{NOWHERE}).collect();
  let lights=assets::resolve_game_ref(&loader.root,prototype).filter(|_|!key.contains("/persons/")&&!key.contains("/vehicles/")).and_then(|file|fs::read(file).ok()).map(|bytes|e4p_lights::parse(&bytes)).unwrap_or_default();
  renderer.airy=key.contains("/trees/")||key.contains("/lanterns/");
  let slots=add_objects(renderer,&mut loader.sways,&buffers,sway,&drawn);
  renderer.airy=false;
  report.placed.extend(placed.iter().zip(&transforms).zip(slots).map(|((&i,&transform),(model,slot))|(map.objects[i].id as u64,(model,slot,transform))));
  if let Some((buffers,sway))=cover {
   let slots=add_objects(renderer,&mut loader.sways,&buffers,sway,&drawn);
   report.lids.extend(placed.iter().zip(slots).map(|(&i,slot)|(map.objects[i].id as u64,slot)));
  }
  for (place,mesh) in doors {
   let Ok((vertices,indices,batches))=loader.buffers(renderer,&mesh) else{continue};
   let at=model_matrix(place.position,&place.rotation);
   let model=renderer.add_model(&vertices,&indices,batches,&drawn.iter().map(|&house|mul(house,at)).collect::<Vec<_>>());
   report.house_doors.extend(placed.iter().enumerate().map(|(slot,&i)|HouseDoor{house:map.objects[i].id as u64,model,slot:slot as u32,place:place.clone(),at:0.0,shown:seen(&i)}));
  }
  // shortcut: a car the map has standing about is dark; give it lights once one is seen to have them on in the game.
  if !key.contains("/persons/")&&!key.contains("/vehicles/") {
   let out=|i:usize,light:&e4p_lights::Light|map.objects[i].condition.dark.contains(&light.id);
   let mut alike:BTreeMap<(usize,&[u32]),Vec<usize>>=BTreeMap::new();
   for (n,&i) in placed.iter().enumerate(){alike.entry((n%STEPS,&map.objects[i].condition.dark)).or_default().push(n);}
   for ((kind,dark),alike) in alike {
    let (vertices,indices,batches)=loader.windows(renderer,lamps::windows(&lights,kind,dark));
    if indices.is_empty(){continue;}
    let model=renderer.add_model(&vertices,&indices,batches,&alike.iter().map(|&n|drawn[n]).collect::<Vec<_>>());
    report.shining.extend(alike.iter().enumerate().map(|(slot,&n)|(map.objects[placed[n]].id as u64,(model,slot as u32))));
   }
   let walk=if lights.iter().any(|light|light.light_type==signals::GREEN){for_walkers(&loader.root,prototype)}else{Vec::new()};
   for shows in [signals::GREEN,signals::YELLOW,signals::RED] {
    // They face across the way of the cars, so those who read them cross the road this light is for.
    let across=if shows==signals::RED{signals::GREEN}else{signals::RED};
    let (vertices,indices,batches)=loader.windows(renderer,lamps::signal(&lights,shows).chain(lamps::signal(&walk,across)));
    if indices.is_empty(){continue;}
    let model=renderer.add_model(&vertices,&indices,batches,&vec![NOWHERE;placed.len()]);
    // shortcut: a colour flashes as its first light does; give each light a model of its own once a prototype has two that differ.
    let flash=lights.iter().find(|light|light.light_type==shows).map_or([0.0;2],|light|[light.flash_frequency,light.flash_offset]);
    for (slot,&i) in placed.iter().enumerate() {
     let thing=map.objects[i].id as u64;
     if flash[0]>0.0{report.blinkers.push(Blinker{thing,kind:shows,by_day:true,model,slot:slot as u32,glow:None,flash});}
     else{report.signals.entry(thing).or_default().push((shows,model,slot as u32));}
    }
   }
   for light in lights.iter().filter(|light|light.corona&&[lamps::PLAIN,lamps::SPECIAL,signals::GREEN,signals::YELLOW,signals::RED].contains(&light.light_type)) {
    let Some(texture)=loader.corona(renderer,&light.corona_texture) else{continue};
    let model=renderer.add_model(&quad(),&[0,1,2,0,2,3],vec![Batch{indices:0..6,texture}],&vec![NOWHERE;placed.len()]);
    report.blinkers.extend(placed.iter().enumerate().filter(|(_,&i)|!out(i,light)).map(|(slot,&i)|Blinker{thing:map.objects[i].id as u64,kind:light.light_type,by_day:light.visibility==lamps::ALWAYS,model,slot:slot as u32,
     glow:Some((light.position,light.corona_size/2.0)),flash:[light.flash_frequency,light.flash_offset]}));
   }
   renderer.sources.extend(placed.iter().zip(&transforms).filter(|(i,_)|seen(i)).flat_map(|(&i,&transform)|lamps::sources(lights.iter().filter(|light|!out(i,light)),transform)));
   for light in lights.iter().filter(|light|light.radiates) {
    let picture=pictures.entry(light.lightmap.to_lowercase()).or_insert_with_key(|name|assets::resolve_game_ref(&loader.root,&format!("Textures/Lightmaps/{name}")).and_then(|file|assets::decode_image(&file).ok()));
    let Some((width,height,pixels))=picture else{continue};
    for (_,&transform) in placed.iter().zip(&transforms).filter(|(i,_)|seen(i)&&!out(**i,light)){lamps.shine(light,transform,(*width,*height,pixels));}
   }
  }
  report.models+=1;report.objects+=placed.iter().filter(|i|seen(i)).count();
  solids.push((key.as_str(),buffers.0,buffers.1,placed.iter().zip(&transforms).filter(|(i,_)|seen(i)).map(|(&i,&place)|(map.objects[i].id as u64,place)).collect()));
 }
 for (_,vertices,indices,places) in solids.iter().filter(|(key,..)|is_deck(key)) {
  for &(_,place) in places {upward(vertices,indices,place,|p,z|report.grid.raise(p,z));}
 }
 // shortcut: trees are told by their folder, a tree model elsewhere blocks with its whole crown.
 let band=|key:&str|(OBSTACLE_BAND.0,if key.contains("/trees/"){TRUNK_TOP}else{OBSTACLE_BAND.1});
 // The vehicles a map comes with are scenery: they stand in the way and incidents happen at them.
 let stands=|key:&str|!is_deck(key)&&!opens(key)&&!key.contains("/persons/");
 let things:Vec<_>=solids.iter().flat_map(|solid|solid.3.iter().map(move |&(id,place)|(solid,id,place))).collect();
 let found=assets::on_all_cores(&things,|&((key,vertices,indices,_),_,place)|{
  let mut floors=Vec::new();
  // Persons stand where vehicles drive; they are no wall. They do stand on roofs, platforms and the floors of houses, but in no tree.
  if !key.contains("/persons/")&&!key.contains("/trees/") {
   // The small faces of a model meet the same spot again and again, which takes seconds on a large map unless it is told once.
   let mut told=[i32::MAX;3];
   upward(vertices,indices,place,|p,z|{
    let spot=[p[0]/nav::CELL,p[1]/nav::CELL,z*2.0/nav::STEP].map(|v|v.floor() as i32);
    if spot!=told&&z>surface_z(map,&report.grid,p[0],p[1])+nav::STEP{floors.push((p,z));}
    told=spot;
   });
  }
  let blocks=if stands(key){footprint(vertices,indices,place,band(key),nav::CELL,None,|x,y|surface_z(map,&report.grid,x,y))}else{Vec::new()};
  (floors,report.grid.covered(&blocks))
 });
 for (&((key,..),id,_),(floors,cells)) in things.iter().zip(found) {
  for (p,z) in floors{report.grid.floor(p,z);}
  if stands(key){report.grid.fill(&cells);covering.entry(id).or_default()[0]=cells;}
 }
 for (key,vertices,indices,places) in solids {
  if !stands(key){continue;}
  if key.contains("/openhouses/") {
   let ways=assets::resolve_game_ref(&loader.root,&instances[key].0).and_then(|file|fs::read(file).ok()).map(|bytes|e4p_assembly::entrances(&bytes)).unwrap_or_default();
   indoors.extend(places.iter().map(|&(_,place)|vertices.iter().map(|v|transform_point(place,v.pos)).fold([[f32::MAX;2],[f32::MIN;2]],|[low,high],p|[[low[0].min(p[0]),low[1].min(p[1])],[high[0].max(p[0]),high[1].max(p[1])]])));
   entries.extend(places.iter().flat_map(|&(_,place)|ways.iter().map(move |&door|transform_point(place,door))));
  }
  walls.push((vertices,indices,places,(nav::BODY.0,nav::BODY.1.min(band(key).1))));
 }
 renderer.set_lamps(Lamps::SIDE as u32,&lamps.pixels);
 let things=report.grid.clone();
 let water=waterways(map,&things);
 let mut bare=things.emptied();
 block_slopes(&mut bare,map);
 block_water(&mut bare,map);
 for grid in [&mut bare,&mut report.grid]{grid.inflate(nav::CLEARANCE);}
 for p in bare.centres().filter(|&p|!bare.is_free(p)){report.grid.block(p);}
 // Scripts open some of the barred places, so what lies behind one is no closed off corner either.
 let closed=|grid:&Grid,closes:&dyn Fn(&Area)->bool|->Vec<[f32;2]>{map.areas.iter().filter(|area|closes(area)).flat_map(|area|{
  // Roads of AUBPlus lie as open areas over ground that is closed to vehicles. A barricade closes them all the same.
  let over:Vec<&Area>=map.areas.iter().filter(|other|!area.terrain.eq_ignore_ascii_case("Barricade")&&assets::OPEN.iter().any(|open|other.terrain.eq_ignore_ascii_case(open))).collect();
  ground_of(grid,area).into_iter().filter(|&p|!bridged(grid,area,p)&&!over.iter().any(|open|open.contains([p[0],p[1],open.min[2]]))).collect::<Vec<_>>()
 }).collect()};
 let barred=closed(&report.grid,&|area|grounds.bars(area));
 for &p in &barred{report.grid.open(p);}
 // What a bridge can still be laid to is no closed off corner.
 let shut:Vec<[f32;2]>=map.bridge_points.iter().flat_map(crossing).filter(|&p|!report.grid.is_free(p)).collect();
 for &p in &shut{report.grid.open(p);}
 report.grid.keep_largest_region(map.bounds());
 for p in shut.into_iter().chain(barred){report.grid.block(p);bare.block(p);}
 let rails=closed(&report.grid,&|area|grounds.rails(area));
 report.grid.rail(&rails);
 for p in rails{bare.block(p);}
 report.grid.water=Some(water.into());
 for (id,cells) in wall_off(&mut report.feet,&walls,&things,map){covering.entry(id).or_default()[1]=cells;}
 report.covers=Covers::new(things,bare,covering,&report.feet);
 for p in closed(&report.covers.things,&|area|grounds.afoot(area)) {
  if !indoors.iter().any(|[low,high]|(0..2).all(|i|(low[i]..=high[i]).contains(&p[i]))){report.feet.set(p,true);}
 }
 // Some doors have a sill or a frame that is too narrow for the grid. A flat upstairs has its door up there.
 for door in entries.iter().filter(|door|door[2]<surface_z(map,&report.grid,door[0],door[1])+nav::STAIR) {
  for dx in -1..=1 {for dy in -1..=1 {report.feet.ground.open([door[0]+dx as f32*nav::FOOT_CELL,door[1]+dy as f32*nav::FOOT_CELL]);}}
 }
 for p in soaked(&report.covers.things,map){report.feet.set(p,true);}
 report.feet.join();
 Ok(report)
}

/// Gives the ground of a thing of the map back that is gone.
fn lift(covers:&mut Covers,id:u64,grid:&mut Grid,feet:&mut Footways,map:&Map){covers.lift(id,grid,feet,|grid,p|wet(grid,map,p));}
/// The free spot closest to `goal` where a vehicle of this radius, whichever way it ends up facing, touches
/// none of the others, neither where they stand nor where they are heading.
fn parking(grid:&Grid,vehicles:&[Vehicle],except:Option<usize>,goal:[f32;2],radius:f32)->Option<[f32;2]>{
 grid.free_near(goal,|p|vehicles.iter().enumerate().filter(|(i,_)|Some(*i)!=except).all(|(_,v)|v.aloft||v.unit.clearance(p)>radius+PARKING_GAP))
}
/// Points that cover a rectangle, no further apart than half a grid cell.
fn fill(quad:&Quad)->Vec<[f32;2]>{
 let edge=|to:[f32;2]|[to[0]-quad[0][0],to[1]-quad[0][1]];
 let (u,v)=(edge(quad[1]),edge(quad[3]));
 let steps=|e:[f32;2]|(e[0].hypot(e[1])/(nav::CELL/2.0)).ceil().max(1.0) as usize;
 let (nu,nv)=(steps(u),steps(v));
 (0..=nu).flat_map(|i|(0..=nv).map(move |j|(i as f32/nu as f32,j as f32/nv as f32)))
  .map(|(s,t)|[quad[0][0]+u[0]*s+v[0]*t,quad[0][1]+u[1]*s+v[1]*t]).collect()
}
fn length(from:[f32;2],path:&[[f32;2]])->f32{
 path.iter().scan(from,|at,p|{let d=(p[0]-at[0]).hypot(p[1]-at[1]);*at=*p;Some(d)}).sum()
}
/// Where a vehicle in a garage comes out into the open: straight ahead, for all else about it is walls.
fn out_of_garage(grid:&Grid,unit:&Unit)->Option<[f32;2]>{
 const DEPTH:f32=1500.0;
 let at=unit.place();
 let near=grid.free_near(at,|_|true)?;
 if (near[0]-at[0]).hypot(near[1]-at[1])<=nav::CELL*(nav::CLEARANCE+1) as f32{return None;}
 let (s,c)=unit.heading.sin_cos();
 (1..).map(|i|i as f32*nav::CELL/2.0).take_while(|&d|d<DEPTH).map(|d|[at[0]+c*d,at[1]+s*d]).find(|&p|grid.is_free(p))
}
/// The way to `goal` round the vehicles that stand. Where that is a long way round or there is none, the
/// direct way: on it the vehicle waits behind them and in the end drives through.
fn route(grid:&Grid,vehicles:&[Vehicle],traffic:&[&Unit],index:usize,goal:[f32;2])->Option<Vec<[f32;2]>>{
 let unit=&vehicles[index].unit;
 let out=out_of_garage(grid,unit);
 let from=out.unwrap_or(unit.place());
 let whole=|way:Vec<[f32;2]>|out.into_iter().chain(way).collect();
 let direct=grid.path(from,goal)?;
 let standing:Vec<&Unit>=vehicles.iter().enumerate().filter(|(i,v)|*i!=index&&!v.aloft).map(|(_,v)|&v.unit).chain(traffic.iter().copied()).filter(|other|other.speed<=STANDING_SPEED).collect();
 if standing.is_empty(){return Some(whole(direct));}
 let mut around=grid.clone();
 for other in standing {for p in fill(&other.body(unit.side()+PASSING_GAP)){around.block(p);}}
 let detour=around.path(from,goal)
  .filter(|detour|detour.last()==direct.last()&&length(from,detour)<=length(from,&direct)+MAX_DETOUR);
 Some(whole(detour.unwrap_or(direct)))
}
/// Pulls the end of a route back along its last leg until the nose of the vehicle is clear of what the grid blocks.
fn stop_short(grid:&Grid,route:&mut [[f32;2]],from:[f32;2],nose:f32){
 let Some(&end)=route.last() else{return};
 let before=if route.len()>1{route[route.len()-2]}else{from};
 let (dx,dy)=(end[0]-before[0],end[1]-before[1]);
 let leg=dx.hypot(dy);
 if leg<1.0{return;}
 let ahead=|d:f32|[end[0]+dx/leg*d,end[1]+dy/leg*d];
 let step=nav::CELL/2.0;
 let reach=(1..).map(|i|i as f32*step).take_while(|&d|d<nose+step).find(|&d|!grid.is_free(ahead(d)));
 if let Some(reach)=reach{*route.last_mut().unwrap()=ahead(-(nose+step-reach).min(leg-1.0));}
}
/// Sends a vehicle to the parking spot closest to `goal`, if there is a way there. A goal inside the ring of
/// an incident sends it to that incident.
fn order(grid:&Grid,incidents:&[game::Incident],vehicles:&mut [Vehicle],index:usize,goal:[f32;2]){
 let grid=vehicles[index].ground(grid);
 let unit=&vehicles[index].unit;
 let (from,nose,radius)=(unit.place(),unit.bounds.1[0],unit.radius());
 let route=parking(grid,vehicles,Some(index),goal,radius).and_then(|spot|route(grid,vehicles,&[],index,spot));
 let Some(mut route)=route else{return};
 stop_short(grid,&mut route,from,nose);
 vehicles[index].unit.send(route);
 vehicles[index].job=incidents.iter().map(|i|i.position).find(|p|(p[0]-goal[0]).hypot(p[1]-goal[1])<=game::WORK_RADIUS);
}
/// The ground as the player's vehicles see it, who keep off the road blocks that lie there.
fn skirting<'a>(grid:&'a Grid,spikes:&[[f32;2]])->std::borrow::Cow<'a,Grid>{
 if spikes.is_empty(){return std::borrow::Cow::Borrowed(grid);}
 let mut grid=grid.clone();
 for &p in spikes{grid.block_disc(p,nav::CELL*nav::CLEARANCE as f32);}
 std::borrow::Cow::Owned(grid)
}
/// Has the player's vehicle drive there, or the host if it is him who has the game.
fn drive(joined:&mut Option<Joined>,grid:&Grid,incidents:&[game::Incident],vehicles:&mut [Vehicle],index:usize,to:[f32;2]){
 match (joined,vehicles[index].thing){(Some(joined),Some(who))=>joined.ask(&Wish::Drive{who,to}),(Some(_),None)=>{},(None,_)=>order(grid,incidents,vehicles,index,to)}
}
/// Sends a vehicle back to the base with the command of the game for it, or where there is none to where it came to first.
fn go_home(joined:&mut Option<Joined>,scripts:&mut Option<Scripts>,grid:&Grid,incidents:&[game::Incident],vehicles:&mut [Vehicle],index:usize){
 const GO_HOME:&str="GoHome";
 let who=vehicles[index].thing.zip(scripts.as_mut()).and_then(|(id,scripts)|scripts.offers(id).iter().any(|offer|offer.0==GO_HOME).then_some((id,scripts)));
 match (joined.as_mut(),who) {
  (Some(joined),Some((id,_)))=>joined.ask(&Wish::Order{who:vec![id],command:GO_HOME.into()}),
  (None,Some((id,scripts)))=>{scripts.order(id,GO_HOME);},
  (_,None)=>{let home=vehicles[index].home;drive(joined,grid,incidents,vehicles,index,home);},
 }
}
/// Holds every vehicle that has another one, a car of the traffic or somebody who walks in the lane ahead of it.
fn give_way(grid:&Grid,vehicles:&mut [Vehicle],traffic:&[&Unit],walkers:&[[f32;3]],rails:&[Quad],dt:f32){
 let bodies:Vec<Quad>=vehicles.iter().map(Vehicle::body).collect();
 for i in 0..vehicles.len() {
  let lane=vehicles[i].unit.lane();
  let ahead:Vec<usize>=if vehicles[i].unit.moving(){(0..bodies.len()).filter(|&j|j!=i&&overlap(&lane,&bodies[j])).collect()}else{Vec::new()};
  let mut in_traffic=traffic.iter().filter(|car|vehicles[i].unit.moving()&&overlap(&lane,&car.body(0.0))).peekable();
  let walked=vehicles[i].unit.moving()&&!vehicles[i].aloft&&walkers.iter().any(|&walker|vehicles[i].unit.meets(walker));
  let blocked=!ahead.is_empty()||in_traffic.peek().is_some()||walked;
  let jam=in_traffic.any(|car|car.speed<=STANDING_SPEED);
  let waited=vehicles[i].wait;
  vehicles[i].wait=if blocked{waited+dt}else{0.0};
  // Those on one line of the map stay behind each other, as the trucks of a convoy do however long the first one stands.
  let queued=vehicles[i].line.is_some()&&ahead.iter().any(|&j|vehicles[j].line==vehicles[i].line);
  let gate=!vehicles[i].aloft&&!vehicles[i].boat&&!vehicles[i].unit.on_rails()&&vehicles[i].unit.at_gate(rails);
  if vehicles[i].unit.slow() {
   let person=|p:&[f32;3]|[[-1.0,-1.0],[1.0,-1.0],[1.0,1.0],[-1.0,1.0]].map(|[x,y]:[f32;2]|[p[0]+x*PERSON_BOUNDS.1[0],p[1]+y*PERSON_BOUNDS.1[0]]);
   let (unit,ground)=(&vehicles[i].unit,vehicles[i].ground(grid));
   let rear=unit.rear();
   let penned=unit.behind().iter().any(|&p|!ground.is_free(p))||bodies.iter().enumerate().any(|(j,body)|j!=i&&overlap(&rear,body))
    ||traffic.iter().any(|car|overlap(&rear,&car.body(0.0)))||walkers.iter().any(|p|overlap(&rear,&person(p)));
   vehicles[i].unit.penned=penned;
  }
  // What is ahead does not keep it from going backwards.
  vehicles[i].unit.hold=blocked&&vehicles[i].unit.backing.is_none()&&(queued||vehicles[i].wait<PATIENCE)||gate;
  // Of two vehicles on their way that hold each other up only the later one goes round, or both would swerve to the same side.
  let turn_out=!queued&&!vehicles[i].unit.on_rails()&&(jam||ahead.iter().any(|&j|j<i||!vehicles[j].unit.moving()));
  // Again and again, since what stands in the way may only just have come to a stop.
  if turn_out&&(waited/DETOUR_AFTER).floor()<(vehicles[i].wait/DETOUR_AFTER).floor() {
   let way=vehicles[i].unit.destination().and_then(|goal|route(vehicles[i].ground(grid),vehicles,traffic,i,goal));
   if let Some(way)=way{vehicles[i].unit.send(way);}
  }
 }
}
/// Tells the scripts of a vehicle the player called, so that it has a crew and the commands of its prototype.
fn enlist(scripts:&mut Option<Scripts>,vehicle:&mut Vehicle,unit:&assets::UnitSpec,way:&[[f64;3]]){
 let Some(scripts)=scripts else{return};
 vehicle.thing=Some(scripts.send_in(unit,vehicle.unit.position.map(f64::from),vehicle.unit.rotation().map(f64::from),way));
}
/// Puts a vehicle into the world: on free ground close to `near`, or with `exact` right there.
fn spawn(renderer:&mut WorldRenderer,loader:&mut Loader,map:&Map,grid:&Grid,others:&[Vehicle],spec:&assets::UnitSpec,near:[f32;2],exact:bool)->Result<Vehicle,String>{
 let (body,parts)=loader.parts(&spec.prototype)?;
 let (vertices,indices,batches)=loader.buffers(renderer,&body)?;
 let mut bounds=vertices.iter().fold(([f32::MAX;3],[f32::MIN;3]),|(low,high),v|
  (std::array::from_fn(|i|low[i].min(v.pos[i])),std::array::from_fn(|i|high[i].max(v.pos[i]))));
 let (mut wheels,mut named,mut supports,mut rotors)=(Vec::new(),Vec::new(),Vec::new(),Vec::new());
 for (place,mesh) in parts {
  let Ok((vertices,indices,batches))=loader.buffers(renderer,&mesh) else{continue};
  if place.category!="wheel" {
   let transform=model_matrix(place.position,&place.rotation);
   let model=renderer.add_model(&vertices,&indices,batches,&[transform]);
   loader.sways.extend(Sway::of(mesh).map(|sway|Swaying::new(model,sway)));
   if place.prototype.to_lowercase().contains("rotor"){rotors.extend(Rotor::of(loader,&place.prototype,model,vertices.len()));}
   if ["support","liftarm"].iter().any(|name|place.name.to_lowercase().starts_with(name)){supports.extend(Supports::of(loader,&place.prototype,&SUPPORTS,model,vertices.len()));}
   // A shut door is part of the body; other parts can be switched off and do not count.
   if place.name.is_empty(){for v in &vertices{let at=transform_point(transform,v.pos);for i in 0..3{bounds.0[i]=bounds.0[i].min(at[i]);bounds.1[i]=bounds.1[i].max(at[i]);}}}
   // A mast moves as a door does that plays an animation.
   let mast=place.door_axis.is_none()&&place.prototype.to_lowercase().contains("light")&&assets::load_animation(&loader.root,&place.prototype,"light_on").is_ok_and(|frames|frames.is_some());
   let door=if mast{Some(Door{purpose:scripts::MAST,axis:[0.0,0.0,1.0],angle:0.0,at:0.0,played:Some((place.prototype.clone(),vertices.len())),open:false,playing:None})}else{place.door_axis.map(|axis|Door{purpose:place.purpose.into(),axis,angle:if place.played{0.0}else{place.open_angle.unwrap_or(0.0)},at:0.0,
    played:place.played.then_some((place.prototype,vertices.len())),open:false,playing:None})};
   named.push(Part{name:place.name,model,position:place.position,rotation:place.rotation,shown:true,door});
   continue;
  }
  let radius=vertices.iter().fold(1.0f32,|r,v|r.max(v.pos[2].abs()));
  // The vehicle stands on its wheels, which reach below the body.
  bounds.0[2]=bounds.0[2].min(place.position[2]-radius);
  let model=renderer.add_model(&vertices,&indices,batches,&[model_matrix(place.position,&place.rotation)]);
  wheels.push(Wheel{model,position:place.position,rotation:place.rotation,radius,steering:place.steering});
 }
 // The lights of one corona texture share a model, each as an instance of it.
 let bytes=assets::resolve_game_ref(&loader.root,&spec.prototype).and_then(|p|fs::read(p).ok()).unwrap_or_default();
 let kind=e4p_assembly::task_type(&bytes);
 let boat=kind.is_some_and(|kind|scripts::BOATS.contains(&kind));
 let class=e4p_assembly::terrain(&bytes).unwrap_or(1);
 let grid=drivable(grid,boat,class);
 let lights=e4p_lights::parse(&bytes);
 let mut coronas:HashMap<String,Vec<usize>>=HashMap::new();
 for (n,light) in lights.iter().enumerate().filter(|(_,light)|light.corona&&light.light_type!=lamps::PLAIN){coronas.entry(light.corona_texture.to_lowercase()).or_default().push(n);}
 let mut beacons=Vec::new();
 for (name,those) in coronas {
  let Some(texture)=loader.corona(renderer,&name) else{continue};
  let model=renderer.add_model(&quad(),&[0,1,2,0,2,3],vec![Batch{indices:0..6,texture}],&vec![NOWHERE;those.len()]);
  beacons.extend(those.iter().enumerate().map(|(i,&light)|Beacon{model,index:i as u32,light,position:lights[light].position}));
 }
 let mut panes=Vec::new();
 for kind in [lamps::BRAKE,lamps::BEACON,lamps::DRIVING,lamps::SPECIAL,lamps::LEFT,lamps::RIGHT] {
  let windows=lights.iter().filter(|light|light.light_type==kind).flat_map(|light|light.windows.iter().map(|(outline,colour)|(outline.as_slice(),*colour,light.visibility==lamps::ALWAYS)));
  let (vertices,indices,batches)=loader.windows(renderer,windows);
  if !indices.is_empty(){panes.push((kind,renderer.add_model(&vertices,&indices,batches,&[NOWHERE])));}
 }
 // Many mod vehicles mark no wheel as steered; then the front axle steers.
 if !wheels.iter().any(|w|w.steering) {
  let front=wheels.iter().fold(f32::MIN,|x,w|x.max(w.position[0]));
  for w in &mut wheels{w.steering=w.position[0]>front-w.radius;}
 }
 let unit=Unit::new([0.0;3],[1.0,0.0,0.0,0.0,1.0,0.0,0.0,0.0,1.0],0.0,bounds).wheeled();
 let home=if exact{near}else{parking(grid,others,None,near,unit.radius()).ok_or(if boat{"no free water nearby"}else{"no free ground nearby"})?};
 // shortcut: every vehicle uploads its own copy of the model; share one through instances once fleets grow.
 let model=renderer.add_model(&vertices,&indices,batches,&[model_matrix(unit.position,&unit.rotation())]);
 loader.sways.extend(Sway::of(body).map(|sway|Swaying::new(model,sway)));
 supports.extend(Supports::of(loader,&spec.prototype,&SUPPORTS[..2],model,vertices.len()));
 if scripts::HELICOPTERS.iter().any(|heli|kind.map(i64::from)==Some(heli.0)){rotors.extend(Rotor::of(loader,&spec.prototype,model,vertices.len()));}
 let mut vehicle=Vehicle{unit,model,wheels,parts:named,beacons,lights,panes,thing:None,own:true,lit:false,name:spec.name.clone(),services:game::services(&spec.name),home,job:None,wait:0.0,sent:false,line:None,blue:false,switched:Default::default(),boat,class,aloft:false,ladder:None,cannon:0.0,slid:0.0,act:String::new(),count:vertices.len(),supports,rotors,acting:None};
 vehicle.unit.position=[home[0],home[1],surface_z(map,grid,home[0],home[1])-vehicle.keel()];
 renderer.set_instance(model,0,model_matrix(vehicle.unit.position,&vehicle.unit.rotation()));
 vehicle.show(renderer);
 Ok(vehicle)
}

/// Once a frame has spent this long on what scripts changed, further vehicles come with the next one.
const BUILD_TIME:Duration=Duration::from_millis(5);
/// Most cars a spawn point keeps on its path, so that a jam does not fill the map with them.
const LANE_CARS:usize=16;
/// World units a second for each unit of speed a path gives: metres a second, at about 40 units a metre.
const PATH_SPEED:f32=40.0;
/// Nothing appears while something is this close to the start of a lane.
const START_GAP:f32=300.0;
/// How many seconds a called vehicle waits for whoever stands in the gate.
const GATE_WAIT:f32=10.0;

/// The traffic one spawn point sends down its path.
struct Lane {
 /// The name of the spawn point, which scripts know its cars by, and its number on the map.
 name:String,
 number:usize,
 /// The path, which two spawn points can share.
 path:u32,
 /// Where a car appears.
 start:[f32;2],
 /// The points it drives to from there, the end of the path last.
 route:Vec<[f32;2]>,
 /// All points of the path in the direction it is driven.
 line:Vec<[f32;2]>,
 /// How high each of those points lies, and whether ships go there.
 heights:Vec<f32>,
 afloat:bool,
 speed:f32,
 interval:f32,
 /// Seconds until the next car is due.
 due:f32,
 prototypes:Vec<String>,
 chances:Vec<f32>,
 /// The last of the numbers that pick a prototype.
 pick:u32,
}
/// A car of the traffic. It drives its lane to the end and waits there, drawn nowhere, to be sent again.
struct Car {vehicle:Vehicle,lane:usize,prototype:String,rounds:Rounds,
 /// What the scripts know it as while it is on the road.
 thing:Option<u64>}

/// How long a bus and a taxi stand at a stop, in seconds. A guess.
const STANDS:[f32;2]=[10.0,6.0];
/// How far ahead of a stop they pull in, and how far from their lane it may lie: up to 302 units on the maps of the game.
const PULL_IN:(f32,f32)=(700.0,320.0);
/// A bus or a taxi on its way from stop to stop: the one it was at last and how long it still stands there.
#[derive(Default)]
struct Rounds {taxi:Option<bool>,last:Option<usize>,left:f32,
 /// How far to the right it pulls in, for the stop it comes to or stands at.
 aside:f32}
impl Rounds {
 fn of(root:&Path,prototype:&str)->Self{
  let kind=assets::resolve_game_ref(root,prototype).and_then(|path|fs::read(path).ok()).and_then(|bytes|e4p_assembly::task_type(&bytes));
  Self{taxi:match kind{Some(25)=>Some(true),Some(26)=>Some(false),_=>None},..Self::default()}
 }
 /// The stop it stands at now, if it does.
 fn at(&self)->Option<usize>{self.last.filter(|_|self.left>0.0)}
 /// Has it pull in where one of these is ahead on its side of the road, and stand there.
 fn step(&mut self,unit:&Unit,halts:&[Halt],dt:f32){
  self.left-=dt;
  let Some(taxi)=self.taxi.filter(|_|self.left<=0.0) else{return};
  let ([x,y],(s,c))=(unit.place(),unit.heading.sin_cos());
  let next=halts.iter().enumerate().filter(|&(number,halt)|halt.taxi==taxi&&self.last!=Some(number)).find_map(|(number,halt)|{
   let own=|p:[f32;3]|((p[0]-x)*c+(p[1]-y)*s,(p[0]-x)*s-(p[1]-y)*c+unit.shifted);
   let ((ahead,over),(_,kerb))=(own(halt.road),own(halt.kerb));
   ((-40.0..PULL_IN.0).contains(&ahead)&&(-60.0..PULL_IN.1).contains(&over)&&kerb>over+100.0).then_some((number,ahead,over))
  });
  self.aside=next.map_or(0.0,|next|next.2);
  if let Some((number,..))=next.filter(|next|next.1<unit.speed*0.2){(self.last,self.left)=(Some(number),STANDS[usize::from(taxi)]);}
 }
}

/// The lanes of a map: each spawn point for vehicles with the path it names.
fn spawn_lanes(map:&Map)->Vec<Lane>{
 map.spawn_points.iter().enumerate().filter(|(_,s)|s.vehicles&&!s.path.is_empty()&&!s.prototypes.is_empty()&&s.interval>0.0).filter_map(|(number,s)|{
  let path=map.paths.iter().find(|p|p.name.eq_ignore_ascii_case(&s.path)&&p.speed>0.0)?;
  let (mut points,mut beside):(Vec<[f64;3]>,_)=(path.points.iter().map(|p|p.map(f64::from)).collect(),path.beside.clone());
  if path.course==e4m::Course::Backward{beside=e4m::turned(&beside,points.len());points.reverse();}
  let heights=points.iter().map(|p|p[2] as f32).collect();
  let mut points:Vec<[f32;2]>=e4m::right_of(&points,&beside).iter().map(|p|[p[0] as f32,p[1] as f32]).collect();
  let (line,start)=(points.clone(),[s.position[0],s.position[1]]);
  let off=|p:[f32;2]|(p[0]-start[0]).hypot(p[1]-start[1]);
  // A car joins the path at the point closest to where it appears, or at the one after it if that point lies behind it.
  let near=(0..points.len()).min_by(|&a,&b|off(points[a]).total_cmp(&off(points[b])))?;
  let behind=points.get(near+1).is_some_and(|next|(next[0]-points[near][0])*(start[0]-points[near][0])+(next[1]-points[near][1])*(start[1]-points[near][1])>0.0);
  let route=points.split_off(near+behind as usize);
  if route.is_empty(){return None;}
  Some(Lane{name:s.name.clone(),number,path:path.id,start,route,line,heights,afloat:afloat(map,start),speed:path.speed*PATH_SPEED,interval:s.interval,due:0.0,prototypes:s.prototypes.clone(),chances:s.chances.clone(),pick:s.id})
 }).collect()
}
/// The points of a line that are still ahead of somebody who is on it at a place, and how far off it that is.
fn rest_of(line:&[[f32;2]],p:[f32;2])->Option<(&[[f32;2]],f32)>{
 line.windows(2).enumerate().filter_map(|(i,leg)|nearest(leg,p).map(|(at,_)|(&line[i+1..],(at[0]-p[0]).hypot(at[1]-p[1])))).min_by(|a,b|a.1.total_cmp(&b.1))
}
/// How far away a lane may run that a car changes to when the police turn it round.
const ACROSS:f32=900.0;
/// Turns a car round: into the nearest lane that leads the other way, or back the way it came.
fn turn_round(lanes:&[Lane],car:&mut Car){
 let (p,(s,c))=(car.vehicle.unit.place(),car.vehicle.unit.heading.sin_cos());
 let back=lanes.iter().enumerate().filter_map(|(i,lane)|{
  let (at,along)=nearest(&lane.line,p)?;
  let gap=(at[0]-p[0]).hypot(at[1]-p[1]);
  (gap<ACROSS&&along[0]*c+along[1]*s< -0.7).then_some((gap,i))
 }).min_by(|a,b|a.0.total_cmp(&b.0));
 let route=match back {
  Some((_,lane))=>{car.lane=lane;rest_of(&lanes[lane].line,p).map(|(route,_)|route.to_vec())},
  None=>{
   let mut line=lanes[car.lane].line.clone();
   line.reverse();
   rest_of(&line,p).map(|(route,_)|route.to_vec())
  },
 };
 if let Some(route)=route.filter(|route|!route.is_empty()){car.vehicle.unit.send(route);}
}
/// The water over a place, if there is some.
fn water(map:&Map,at:[f32;2])->Option<f32>{map.liquids.iter().filter(|liquid|liquid.covers(at)).filter_map(|liquid|liquid.points.first()).map(|p|p[2]).reduce(f32::max)}
fn afloat(map:&Map,at:[f32;2])->bool{water(map,at).is_some_and(|z|z>map.ground_z(at[0],at[1]))}
impl Lane {
 /// How high the path lies beside a place.
 fn level(&self,p:[f32;2])->Option<f32>{
  let gap=|at:[f32;2]|(at[0]-p[0]).hypot(at[1]-p[1]);
  self.line.windows(2).zip(self.heights.windows(2)).filter_map(|(leg,high)|{
   let (at,_)=nearest(leg,p)?;
   let long=(leg[1][0]-leg[0][0]).hypot(leg[1][1]-leg[0][1]).max(1.0);
   Some((gap(at),high[0]+(high[1]-high[0])*((at[0]-leg[0][0]).hypot(at[1]-leg[0][1])/long).min(1.0)))
  }).min_by(|a,b|a.0.total_cmp(&b.0)).map(|near|near.1)
 }
 /// How high something of this lane drives that comes from the height `z`: on a bridge, or below it if its path leads there.
 /// The points of a path lie on the ground even where a bridge leads over it, so both have to say so.
 fn drives_at(&self,map:&Map,grid:&Grid,[x,y]:[f32;2],z:f32)->f32{
  let high=float_z(map,grid,x,y);
  let ground=map.ground_z(x,y);
  let water=water(map,[x,y]).filter(|&water|water>ground);
  let below=|deck:f32|deck>z+HEADROOM&&self.level([x,y]).is_some_and(|level|deck>level+HEADROOM)&&(self.afloat||water.is_none());
  if grid.deck([x,y]).is_some_and(below){water.unwrap_or(ground)}else{high}
 }
}
/// The height traffic moves at: the ground, or the water where it lies over the ground, for the ships.
fn float_z(map:&Map,grid:&Grid,x:f32,y:f32)->f32{
 map.liquids.iter().filter(|liquid|liquid.covers([x,y])).filter_map(|liquid|liquid.points.first())
  .fold(surface_z(map,grid,x,y),|z,p|z.max(p[2]))
}
/// What holds each car up: something it queues behind (one of the player's vehicles, a car on its own path or going the same way),
/// and a car of another path that is in its way.
fn held_up(cars:&[Car],lanes:&[Lane],units:&[(Quad,f32)])->Vec<(bool,bool)>{
 let on_road:Vec<Option<(Quad,Quad,f32)>>=cars.iter().map(|c|c.vehicle.unit.moving().then(||(c.vehicle.unit.lane(),c.vehicle.unit.body(0.0),c.vehicle.unit.underside()))).collect();
 on_road.iter().enumerate().map(|(i,car)|{
  let Some((lane,body,z))=car else{return (false,false)};
  let mut held=(units.iter().any(|(unit,high)|(high-z).abs()<HEADROOM&&overlap(lane,unit)),false);
  for (j,other) in on_road.iter().enumerate() {
   let Some((other_lane,other_body,high))=other else{continue};
   // Of two cars in each other's way the earlier one goes.
   if j==i||(high-z).abs()>=HEADROOM||!overlap(lane,other_body)||i<j&&overlap(other_lane,body){continue;}
   let same_way=(cars[i].vehicle.unit.heading-cars[j].vehicle.unit.heading).cos()>0.7;
   if same_way||lanes[cars[i].lane].path==lanes[cars[j].lane].path{held.0=true;}else{held.1=true;}
  }
  held
 }).collect()
}
/// Whether a red light is ahead. Who has crossed the line already drives on.
fn stopped(unit:&Unit,closed:&[Quad])->bool{
 let (lane,body)=(unit.lane(),unit.body(0.0));
 closed.iter().any(|line|overlap(&lane,line)&&!overlap(&body,line))
}
/// How far ahead of a vehicle with its blue lights on the cars make way for it, and how far to each side of its way.
const ALARM:(f32,f32)=(1600.0,240.0);
/// How far to the side a car moves over at most, and the room it leaves between itself and who passes.
const ASIDE:(f32,f32)=(110.0,25.0);
/// Where a line comes closest to a point, and the direction it runs in there.
fn nearest(line:&[[f32;2]],p:[f32;2])->Option<([f32;2],[f32;2])>{
 let gap=|at:[f32;2]|(at[0]-p[0]).hypot(at[1]-p[1]);
 line.windows(2).map(|leg|{
  let (way,from)=([leg[1][0]-leg[0][0],leg[1][1]-leg[0][1]],[p[0]-leg[0][0],p[1]-leg[0][1]]);
  let long=way[0].hypot(way[1]).max(1.0);
  let part=((way[0]*from[0]+way[1]*from[1])/(long*long)).clamp(0.0,1.0);
  ([leg[0][0]+way[0]*part,leg[0][1]+way[1]*part],[way[0]/long,way[1]/long])
 }).min_by(|a,b|gap(a.0).total_cmp(&gap(b.0)))
}
/// In how many frames everybody on foot looks once for vehicles on his way.
const LOOKS:usize=12;
/// How near its goal somebody of the squad no longer makes way for others.
const KEEPS_ON:f32=200.0;
/// How far a car can move over to the right where it is, or to the left below 0, when it wants to go so far.
fn room(grid:&Grid,unit:&Unit,wanted:f32)->f32{
 let ([x,y],(s,c))=(unit.place(),unit.heading.sin_cos());
 (0..=4).rev().map(|quarter|wanted*quarter as f32/4.0).find(|over|grid.is_free([x+s*(over-unit.shifted),y-c*(over-unit.shifted)])).unwrap_or(0.0)
}
/// How far a car moves over for a vehicle of half that width on its way with blue lights on, before it stops for it.
/// Nothing where the two do not meet.
// shortcut: how the original makes way was not seen; compare once a recording of it is at hand.
fn make_way(grid:&Grid,unit:&Unit,way:&[[f32;2]],half:f32)->Option<f32>{
 let ([x,y],(s,c))=(unit.place(),unit.heading.sin_cos());
 // From the middle of its own way, or the side it goes to would change as it goes.
 let middle=[x-s*unit.shifted,y+c*unit.shifted];
 let (at,along)=nearest(way,middle)?;
 let to=[at[0]-middle[0],at[1]-middle[1]];
 if to[0].hypot(to[1])>ALARM.1{return None;}
 let (ahead,right)=(to[0]*c+to[1]*s,to[0]*s-to[1]*c);
 // Where the ways cross it stops short of the other one, and clears it when it is on it already.
 if (along[0]*c+along[1]*s).abs()<0.7{return (ahead>unit.bounds.1[0]+half).then_some(unit.aside);}
 let need=(half+unit.side()+ASIDE.1-right.abs()).clamp(0.0,ASIDE.0);
 // To the right as a rule, but not into the way of who comes along there.
 Some(room(grid,unit,if right>ASIDE.1{-need}else{need}))
}
/// Runs the traffic for a frame: sends cars down the lanes, stops those with something ahead and takes
/// those that reached the end of their path off the road.
#[allow(clippy::too_many_arguments)]
fn drive_traffic(renderer:&mut WorldRenderer,loader:&mut Loader,map:&Map,grid:&Grid,lanes:&mut [Lane],cars:&mut Vec<Car>,units:&[(Quad,f32)],persons:&[[f32;3]],closed:&[Quad],tracks:&[(Quad,f32)],calls:&[(Vec<[f32;2]>,f32)],told:&[Option<scripts::Direct>],failed:&mut HashSet<String>,dt:f32){
 for (index,lane) in lanes.iter_mut().enumerate() {
  lane.due-=dt;
  let close=|quad:&Quad|quad.iter().any(|c|(c[0]-lane.start[0]).hypot(c[1]-lane.start[1])<START_GAP);
  // A car that is due waits until the start is free.
  if lane.due>0.0||units.iter().any(|unit|close(&unit.0))||cars.iter().any(|c|c.vehicle.unit.moving()&&close(&c.vehicle.unit.body(0.0))){continue;}
  lane.due=lane.interval;
  let mut car=cars.iter().position(|c|c.lane==index&&!c.vehicle.unit.moving());
  if car.is_none()&&cars.iter().filter(|c|c.lane==index).count()<LANE_CARS {
   let pick=lane.pick.wrapping_mul(1664525).wrapping_add(1013904223);
   let prototype=&lane.prototypes[e4m::lot(&lane.chances,lane.prototypes.len(),pick)];
   // The car comes as soon as its files are read.
   if !failed.contains(prototype)&&!loader.prepared(prototype){lane.due=0.0;continue;}
   lane.pick=pick;
   // A prototype that cannot be built is tried once.
   if failed.contains(prototype){continue;}
   let spec=assets::UnitSpec{name:String::new(),group:String::new(),prototype:prototype.clone(),..Default::default()};
   match spawn(renderer,loader,map,grid,&[],&spec,lane.start,true) {
    Ok(vehicle)=>{cars.push(Car{vehicle,lane:index,prototype:prototype.clone(),rounds:Rounds::of(&loader.root,prototype),thing:None});car=Some(cars.len()-1);},
    Err(error)=>{eprintln!("traffic {prototype}: {error}");failed.insert(prototype.clone());},
   }
  }
  let Some(car)=car else{continue};
  cars[car].rounds.last=None;
  let rails=scripts::runs_on_rails(&cars[car].prototype);
  let (unit,first)=(&mut cars[car].vehicle.unit,lane.route[0]);
  unit.position=[lane.start[0],lane.start[1],lane.drives_at(map,grid,lane.start,lane.heights[0])];
  unit.heading=(first[1]-lane.start[1]).atan2(first[0]-lane.start[0]);
  (unit.speed,unit.top_speed,unit.aside,unit.shifted)=(0.0,lane.speed,0.0,0.0);
  unit.set_off(lane.route.clone(),rails);
 }
 let held=held_up(cars,lanes,units);
 for (index,(car,(queued,crossed))) in cars.iter_mut().zip(held).enumerate() {
  let told=told.get(index).copied().flatten();
  if told==Some(scripts::Direct::TurnCars){turn_round(lanes,car);}
  let v=&mut car.vehicle;
  if !v.unit.moving(){continue;}
  // Two paths that block each other where they cross must not stand for good, nor a street where somebody lies.
  let crossed=crossed||persons.iter().any(|&person|v.unit.meets(person));
  v.wait=if crossed{v.wait+dt}else{0.0};
  car.rounds.step(&v.unit,&map.halts,dt);
  let z=v.unit.position[2];
  let under=v.unit.underside();
  let near:Vec<Quad>=tracks.iter().filter(|track|(track.1-under).abs()<HEADROOM).map(|track|track.0).collect();
  v.unit.hold=told==Some(scripts::Direct::StopCars)||car.rounds.at().is_some()||queued||crossed&&v.wait<PATIENCE||stopped(&v.unit,closed)||!v.unit.on_rails()&&v.unit.at_gate(&near);
  let yielding=calls.iter().find_map(|(way,half)|make_way(grid,&v.unit,way,*half));
  v.unit.aside=yielding.unwrap_or(car.rounds.aside);
  v.unit.hold|=yielding.is_some()&&(v.unit.aside-v.unit.shifted).abs()<1.0;
  // shortcut: a car of the traffic never goes backwards, as nothing looks behind it; let it once cars turn round in narrow streets.
  v.unit.penned=true;
  let lane=&lanes[car.lane];
  v.unit.step(dt,|x,y|lane.drives_at(map,grid,[x,y],z));
  if v.unit.moving(){v.show(renderer);}else{v.remove(renderer);}
 }
}

/// Tells the scripts which cars of the traffic are on the road and where. Gives the cars a script took away or hid, which leave the road.
// shortcut: the world alone drives a car, a script that moves or stops one is not followed; let scripts steer traffic once a mod's traffic lights are to hold it.
fn report_traffic(stage:&mut Stage,lanes:&[Lane],cars:&mut [Car])->Vec<usize>{
 let mut taken=Vec::new();
 for (index,car) in cars.iter_mut().enumerate() {
  let unit=&car.vehicle.unit;
  match (unit.moving(),car.thing) {
   (true,None)=>car.thing=Some(stage.drive_in(&lanes[car.lane].name,&car.prototype,unit.position.map(f64::from))),
   (true,Some(id)) if stage.thing(id).is_none_or(|thing|thing.hidden)=>{car.thing=None;taken.push(index);},
   (true,Some(id))=>stage.place(id,unit.position.map(f64::from),unit.rotation().map(f64::from)),
   (false,Some(id))=>{car.thing=None;stage.drive_out(id);},
   (false,None)=>{},
  }
 }
 taken
}

/// A person's model in every pose of an animation, with the place of the right hand in it, and the seconds one cycle of them takes.
/// One that is played `once` stays in its last pose.
struct Gait {poses:Vec<ModelId>,hands:Vec<Option<Mat4>>,cycle:f32,once:bool}
fn gait(renderer:&mut WorldRenderer,loader:&mut Loader,prototype:&str,animation:&str,count:usize)->Result<Gait,String>{
 let (mut mesh,poses,cycle)=assets::load_poses(&loader.root,prototype,animation)?;
 let (mut models,mut hands)=(Vec::with_capacity(poses.len()),Vec::with_capacity(poses.len()));
 for (vertices,hand) in poses {
  // The file has its matrices by rows.
  hands.push(hand.map(|hand|std::array::from_fn(|column|std::array::from_fn(|row|hand[row*4+column]))));
  mesh.vertices=vertices;
  let (vertices,indices,batches)=loader.buffers(renderer,&mesh)?;
  models.push(renderer.add_model(&vertices,&indices,batches,&vec![NOWHERE;count]));
 }
 if models.is_empty(){return Err("the animation has no poses".into());}
 Ok(Gait{poses:models,hands,cycle,once:loader.single.contains(&animation.to_lowercase())})
}
/// Most persons of one prototype that scripts have standing in the world at a time.
const FIGURES:usize=48;
/// World units a second a person of scripts walks.
pub(crate) const PERSON_SPEED:f32=70.0;
/// How fast somebody runs who flees.
const RUN_SPEED:f32=160.0;
/// How near a corner of its path somebody goes on to the next one.
const CORNER:f32=20.0;
/// The box a click has to hit to select a person, wider than the person so that it can be hit from far away.
const PERSON_BOUNDS:([f32;3],[f32;3])=([-25.0,-25.0,0.0],[25.0,25.0,80.0]);
/// How the persons of one prototype look: standing, in the poses of their walk if they have one, and in those of the
/// animations scripts asked for so far, each by its name and with nothing if the model has no poses for it.
struct Look {prototype:String,still:Option<ModelId>,gait:Option<Gait>,moves:Vec<(String,Option<Gait>)>}
impl Look {
 /// Where the right hand is in the pose that one of its models shows.
 fn hand(&self,model:ModelId)->Option<Mat4>{
  self.gait.iter().chain(self.moves.iter().filter_map(|(_,gait)|gait.as_ref())).find_map(|gait|gait.hands[gait.poses.iter().position(|&pose|pose==model)?])
 }
}
/// A person scripts created: which look shows it, which instance of that, and where it is. `sent` while it walks.
/// `drawn` is the model that shows it now and `place` where, `held` the model in its hand and which instance of that, `playing` the animation of its look it stands in and `since` the seconds it has.
struct Figure {thing:u64,kind:usize,slot:u32,unit:Unit,sent:bool,drawn:Option<ModelId>,place:Mat4,held:Option<(ModelId,u32)>,playing:Option<usize>,since:f32,
 /// What it plays before that, each once: getting up from the last and down to this. `up` is one who was on his feet a frame ago.
 before:Vec<usize>,up:bool}
impl Figure {
 /// Shows it as this model of its look, and takes it out of the one that showed it before.
 fn show(&mut self,renderer:&mut WorldRenderer,model:Option<ModelId>,place:Mat4){
  if let Some(old)=self.drawn.filter(|&old|Some(old)!=model){renderer.set_instance(old,self.slot,NOWHERE);}
  if let Some(model)=model{renderer.set_instance(model,self.slot,place);}else{self.let_go(renderer);}
  (self.drawn,self.place)=(model,place);
 }
 /// Stands in no animation of its own for now, on its feet if it is `up`.
 fn rest(&mut self,up:bool){self.playing=None;self.up=up;self.before.clear();}
 fn let_go(&mut self,renderer:&mut WorldRenderer){if let Some((model,slot))=self.held.take(){renderer.set_instance(model,slot,NOWHERE);}}
}
/// Draws a person of scripts where it stands, or takes it away: `thing` is `None` for one that is gone, hidden or in a vehicle.
/// Returns whether that ended a walk, which scripts then have to hear of.
fn stand(renderer:&mut WorldRenderer,loader:&mut Loader,looks:&mut Vec<Look>,figures:&mut Vec<Figure>,id:u64,thing:Option<&Thing>,ground:impl Fn(f32,f32,f32)->f32)->bool{
 let mut known=figures.iter().position(|f|f.thing==id);
 // One a script gave another prototype, as a stretcher team that takes up a patient, gets a new figure below.
 if let Some(at)=known.filter(|&at|thing.is_some_and(|thing|looks[figures[at].kind].prototype!=thing.prototype)) {
  figures.remove(at).show(renderer,None,NOWHERE);
  known=None;
 }
 let Some(thing)=thing else{
  let Some(mut f)=known.map(|at|figures.remove(at)) else{return false};
  f.show(renderer,None,NOWHERE);
  return f.sent;
 };
 let (x,y,rotation)=(thing.position[0] as f32,thing.position[1] as f32,thing.rotation.map(|v|v as f32));
 if !(x.is_finite()&&y.is_finite()&&rotation.iter().all(|v|v.is_finite())){return false;}
 // In a house it stands on the floor the script or the map put it on, which the ground under the house is not. A bird is in the air.
 let position=[x,y,if thing.free||thing.house().is_some(){thing.position[2] as f32}else{ground(x,y,thing.position[2] as f32)}];
 let unit=||{let mut unit=Unit::new(position,rotation,position[2],PERSON_BOUNDS);unit.top_speed=PERSON_SPEED;unit};
 let at=known.or_else(||{
  let kind=looks.iter().position(|look|look.prototype==thing.prototype).unwrap_or_else(||{
   // A prototype that cannot be built is tried once, not for every person of it.
   let still=loader.model(renderer,&thing.prototype).map(|((vertices,indices,batches),sway)|{
    let model=renderer.add_model(&vertices,&indices,batches,&[NOWHERE;FIGURES]);
    loader.sways.extend(sway.map(|sway|Swaying::new(model,sway)));
    model
   })
    .map_err(|error|eprintln!("script person {}: {error}",thing.prototype)).ok();
   let gait=still.and_then(|_|gait(renderer,loader,&thing.prototype,"walk",FIGURES).ok());
   looks.push(Look{prototype:thing.prototype.clone(),still,gait,moves:Vec::new()});
   looks.len()-1
  });
  looks[kind].still?;
  let slot=(0..FIGURES as u32).find(|slot|!figures.iter().any(|f|f.kind==kind&&f.slot==*slot))?;
  figures.push(Figure{thing:id,kind,slot,unit:unit(),sent:false,drawn:None,place:NOWHERE,held:None,playing:None,since:0.0,before:Vec::new(),up:false});
  Some(figures.len()-1)
 });
 let Some(f)=at.map(|at|&mut figures[at]) else{return false};
 // One that walks keeps its way and is drawn by its walk; scripts may have put it somewhere else all the same.
 if f.sent{f.unit.position=position;return false;}
 f.unit=unit();
 // One that stands in an animation keeps the pose it is in.
 let model=f.drawn.filter(|_|f.playing.is_some()).or(looks[f.kind].still);
 f.show(renderer,model,model_matrix(position,&rotation));
 false
}
/// Most objects of one prototype that scripts have in the world at a time, and most of the map that show as another model.
// shortcut: the 65th tree of a kind that burns down keeps its leaves; let instances grow once a fire gets that far in play.
const PROPS:usize=64;
/// The stretcher helicopters let down on the rope, empty and with somebody on it, and how many can hang at a time.
const LITTERS:([&str;2],usize)=(["mod:Models/Objects/ObjectChildren/fgr_t_stretcher01.V3O","mod:Models/Objects/ObjectChildren/fgr_t_stretcher02.V3O"],4);
/// An object scripts created: which model shows it and which instance of that.
struct Prop {thing:u64,kind:usize,slot:u32}
/// How an object of a prototype shows: as it is, without the parts that are objects of their own or are switched off, as a
/// model only the thing with this id shows as, because it moves, half burnt down, burnt out, or the model a script named.
// shortcut: each mix of parts is a model of its own, read when it first shows; draw parts one by one, as with vehicles, once a thing goes through dozens.
#[derive(Debug)]
enum Shape {Whole,Less{apart:bool,off:Vec<String>},Own(u64),HalfBurnt,Burnt,Remade(String)}
/// A thing in an animation of its model, a gate that opens: `at` is the seconds it has been in it, `kind` the model it
/// shows as meanwhile, or nothing if its model has no such animation. `frames` is empty once it has come to its end.
struct Swing {prototype:String,animation:String,at:f32,kind:Option<usize>,still:Vec<Vertex>,frames:Vec<Frame>}
/// Where among `kinds` the model is that a thing shows as while scripts have it in an animation. A new one starts here.
fn swing(renderer:&mut WorldRenderer,loader:&mut Loader,kinds:&mut Vec<(String,Option<ModelId>)>,swings:&mut HashMap<u64,Swing>,thing:&Thing)->Option<usize>{
 let name=thing.animation();
 if name.is_empty(){swings.remove(&thing.id);return None;}
 // The world hears of every change of a thing; a gate that stands open does not open again for that.
 if let Some(known)=swings.get(&thing.id).filter(|swing|swing.animation==name&&swing.prototype==thing.prototype){return known.kind;}
 let (still,frames)=assets::load_animation(&loader.root,&thing.prototype,name).ok().flatten().unwrap_or_default();
 let kind=(!frames.is_empty()).then(||kind(renderer,loader,kinds,&thing.prototype,Shape::Own(thing.id))).filter(|&at|kinds[at].1.is_some());
 swings.insert(thing.id,Swing{prototype:thing.prototype.clone(),animation:name.into(),at:0.0,kind,still,frames});
 kind
}
/// Moves on all that is in an animation, and leaves it in the last frame.
// shortcut: one that ends as it began, a wave of water, runs once as well; repeat those once it is known which the game repeats.
fn swing_on(renderer:&mut WorldRenderer,kinds:&[(String,Option<ModelId>)],swings:&mut HashMap<u64,Swing>,dt:f32){
 for swing in swings.values_mut().filter(|swing|!swing.frames.is_empty()) {
  let Some(model)=swing.kind.and_then(|at|kinds[at].1) else{continue};
  swing.at+=dt;
  renderer.set_vertices(model,&model_vertices(&v3o_mesh::pose(&swing.still,&swing.frames,swing.at)));
  if swing.at>=v3o_mesh::duration(&swing.frames){swing.frames.clear();swing.still.clear();}
 }
}
/// Where among `kinds` a prototype in this shape is. It is built when first asked for, with `PROPS` instances, and is
/// nothing for a prototype that has no model for it.
fn kind(renderer:&mut WorldRenderer,loader:&mut Loader,kinds:&mut Vec<(String,Option<ModelId>)>,prototype:&str,shape:Shape)->usize{
 let key=if let Shape::Own(id)=shape{format!("{prototype}\n{id}")}else{format!("{prototype}\n{shape:?}")};
 if let Some(at)=kinds.iter().position(|(known,_)|*known==key){return at;}
 let buffers=match &shape {
  Shape::Whole=>loader.model(renderer,prototype).ok(),
  // Scripts have it in an animation, which is not to be mixed with the one it has from the start.
  Shape::Own(_)=>loader.model(renderer,prototype).ok().map(|(buffers,_)|(buffers,None)),
  Shape::Less{apart,off}=>loader.less(renderer,prototype,*apart,off).ok(),
  Shape::Remade(file)=>assets::load_tool(&loader.root,file).and_then(|mesh|loader.buffers(renderer,&mesh)).map_err(|error|eprintln!("changed model: {file}: {error}")).ok().map(|buffers|(buffers,None)),
  Shape::HalfBurnt|Shape::Burnt=>loader.burnt(renderer,prototype,matches!(shape,Shape::Burnt)).ok().map(|buffers|(buffers,None)),
 };
 // Scripts create many objects that are only there to run commands; their prototype has no model.
 let model=buffers.filter(|((vertices,..),_)|!vertices.is_empty()).map(|((vertices,indices,batches),sway)|{
  let model=renderer.add_model(&vertices,&indices,batches,&[NOWHERE;PROPS]);
  loader.sways.extend(sway.map(|sway|Swaying::new(model,sway)));
  model
 });
 kinds.push((key,model));
 kinds.len()-1
}
/// Where among `kinds` the model is that a thing shows in place of its own, if it has one for that: burnt as far as it is,
/// the one a script named, or in the animation scripts gave it, see `Swing`.
fn changed(renderer:&mut WorldRenderer,loader:&mut Loader,kinds:&mut Vec<(String,Option<ModelId>)>,swings:&mut HashMap<u64,Swing>,thing:&Thing)->Option<usize>{
 let burnt=match thing.burnt(){scripts::BURNT=>Some(Shape::Burnt),scripts::HALF_BURNT=>Some(Shape::HalfBurnt),_=>thing.remade.clone().map(Shape::Remade)};
 burnt.map(|shape|kind(renderer,loader,kinds,&thing.prototype,shape)).filter(|&at|kinds[at].1.is_some())
  .or_else(||swing(renderer,loader,kinds,swings,thing))
}
/// Draws an object of scripts where they put it, or takes it away: `thing` is `None` for one that is gone or hidden.
/// `kinds` holds the models seen so far, see `kind`.
// shortcut: it stands in nobody's way; block the grid under it once scripts build barriers.
fn put(renderer:&mut WorldRenderer,loader:&mut Loader,kinds:&mut Vec<(String,Option<ModelId>)>,swings:&mut HashMap<u64,Swing>,props:&mut Vec<Prop>,id:u64,thing:Option<&Thing>){
 let wanted=thing.map(|thing|changed(renderer,loader,kinds,swings,thing).unwrap_or_else(||{
  let (apart,off)=(thing.apart(),loader.off(thing));
  kind(renderer,loader,kinds,&thing.prototype,if apart||!off.is_empty(){Shape::Less{apart,off}}else{Shape::Whole})
 }));
 let mut known=props.iter().position(|p|p.thing==id);
 // One that is gone leaves its place, and so does one that shows as another model now: that follows below.
 if let Some(at)=known.filter(|&at|wanted!=Some(props[at].kind)) {
  let p=props.remove(at);
  if let Some(model)=kinds[p.kind].1{renderer.set_instance(model,p.slot,NOWHERE);}
  known=None;
 }
 let Some((thing,kind))=thing.zip(wanted) else{return};
 let (position,rotation)=(thing.position.map(|v|v as f32),thing.rotation.map(|v|v as f32));
 if !position.iter().chain(&rotation).all(|v|v.is_finite()){return;}
 let at=known.or_else(||{
  kinds[kind].1?;
  let slot=(0..PROPS as u32).find(|slot|!props.iter().any(|p|p.kind==kind&&p.slot==*slot))?;
  props.push(Prop{thing:id,kind,slot});
  Some(props.len()-1)
 });
 if let Some((p,model))=at.map(|at|&props[at]).and_then(|p|Some((p,kinds[p.kind].1?))){renderer.set_instance(model,p.slot,model_matrix(position,&rotation));}
}
/// How far from its origin a click still means an object of scripts, in map units.
// shortcut: 2.5 m round the origin, which fits what lies flat on the ground; use the bounds of the model once objects are tall or large.
const REACH:f64=100.0;
/// The object a click on a place on the ground means, of those within `REACH` of it: the nearest that is wanted, or else
/// the nearest of those that count without that as well.
fn object_at(objects:impl Iterator<Item=(u64,[f64;3],bool)>,at:[f64;3],mut wanted:impl FnMut(u64)->bool)->Option<u64>{
 let mut near:Vec<(f64,u64,bool)>=objects.map(|(id,place,counts)|((place[0]-at[0]).hypot(place[1]-at[1]),id,counts)).filter(|near|near.0<=REACH).collect();
 near.sort_by(|a,b|a.0.total_cmp(&b.0));
 near.iter().find(|near|wanted(near.1)).or(near.iter().find(|near|near.2)).map(|near|near.1)
}
/// Where among the animations of a look the one of this name is. It is built when first asked for.
fn animation(renderer:&mut WorldRenderer,loader:&mut Loader,look:&mut Look,name:&str)->usize{
 look.moves.iter().position(|(known,_)|known.eq_ignore_ascii_case(name)).unwrap_or_else(||{
  // An animation the model has no poses for is tried once, not with every frame.
  let built=gait(renderer,loader,&look.prototype,name,FIGURES).map_err(|error|eprintln!("script person {}: {name}: {error}",look.prototype)).ok();
  look.moves.push((name.to_string(),built));
  look.moves.len()-1
 })
}
/// The pose of an animation that is due after so many seconds of it.
fn pose(gait:&Gait,seconds:f32)->ModelId{gait.poses[due(seconds/gait.cycle,gait.poses.len(),gait.once)]}
/// Which of `count` poses is due after so many cycles.
fn due(cycles:f32,count:usize,once:bool)->usize{
 let part=if once{cycles.min(1.0)}else{cycles.fract()};
 ((part*count as f32) as usize).min(count-1)
}
/// The animations that lead into some others and out of them again, which the poses at their ends show.
const LEADS:[(&str,&str,&str);5]=[(scripts::TREATING,"kneeldown","standup"),("scout_work","scout_sitdown","scout_standup"),("targetrifle","kneelrifle","standrifle"),
 ("shootrifle","kneelrifle","standrifle"),(scripts::DIVING_DOWN,"","diverup")];
/// What somebody plays between two animations. One who was still on the way into the last has nothing to get up from.
fn between(last:&str,next:&str,up:bool,settled:bool)->[Option<&'static str>;2]{
 if next==scripts::LYING{return [up.then_some(assets::FALLS),None];}
 let lead=|name:&str|LEADS.iter().find(|lead|lead.0.eq_ignore_ascii_case(name));
 let (from,to)=(lead(last),lead(next));
 if from.map(|lead|lead.2)==to.map(|lead|lead.2){return [None;2];}
 [from.filter(|_|settled).map(|lead|lead.2),to.map(|lead|lead.1).filter(|name|!name.is_empty())]
}
/// The pair of animations in which this person takes somebody over the shoulder or down from there, if it does.
fn heaves(stage:&Stage,id:u64)->Option<(&'static str,&'static str,f32)>{
 let animation=stage.thing(id)?.animation();
 scripts::HEAVES.into_iter().find(|pair|pair.0==animation)
}
/// Walks the persons scripts sent somewhere, and tells scripts where they are and when they are there.
/// The others stand in the animation scripts gave them. With `led` it is a host who moves them.
// shortcut: they walk through each other and through vehicles; give them ground of their own once crowds are looked at.
fn walk_figures(renderer:&mut WorldRenderer,loader:&mut Loader,looks:&mut [Look],figures:&mut [Figure],stage:&mut Stage,led:bool,ground:impl Fn(f32,f32,f32)->f32,water:impl Fn(f32,f32)->f32,dt:f32){
 // Who has somebody over the shoulder walks and stands with it, and the one carried hangs there in the pose that goes
 // with his: the animations of the game come in such pairs. It is where he was a frame ago.
 let carried:Vec<(u64,u64)>=figures.iter().filter_map(|f|Some((stage.thing(f.thing)?.shouldered()?,f.thing))).collect();
 let bearers:Vec<(u64,Mat4,bool,f32,&str)>=figures.iter().filter(|f|carried.iter().any(|pair|pair.0==f.thing)).map(|f|{
  // The pair starts together, so one who has only now been told to begins this frame.
  let heaves=heaves(stage,f.thing).filter(|_|!f.sent);
  let begun=heaves.is_none_or(|pair|f.playing.is_some_and(|at|looks[f.kind].moves[at].0==pair.0));
  (f.thing,model_matrix(f.unit.position,&f.unit.rotation()),f.sent,if f.sent{f.unit.rolled/f.unit.top_speed}else if begun{f.since}else{0.0},heaves.map_or("idleinjured02",|pair|pair.1))
 }).collect();
 let roped=stage.roped();
 // Who is under arrest walks behind the one who leads it, in step with him.
 let guards:Vec<(u64,Mat4,[f32;9],bool,f32)>=figures.iter().filter(|f|figures.iter().any(|led|stage.thing(led.thing).and_then(|led|led.guard())==Some(f.thing)))
  .map(|f|(f.thing,model_matrix(f.unit.position,&f.unit.rotation()),f.unit.rotation(),f.sent,f.unit.rolled/f.unit.top_speed)).collect();
 for f in figures.iter_mut() {
  let look=&mut looks[f.kind];
  let place=|f:&Figure|model_matrix(f.unit.position,&f.unit.rotation());
  let bearer=carried.iter().find(|pair|pair.1==f.thing).and_then(|pair|bearers.iter().find(|bearer|bearer.0==pair.0));
  if let Some(&(_,mut at,walking,seconds,rests))=bearer {
   for axis in 0..3{at[3][axis]+=at[0][axis]*scripts::BURDEN_AHEAD;}
   let hangs=animation(renderer,loader,look,if walking{"walkinjured02"}else{rests});
   let model=look.moves[hangs].1.as_ref().map(|gait|pose(gait,seconds)).or(look.still);
   f.show(renderer,model,at);
   f.rest(false);
   continue;
  }
  let guard=stage.thing(f.thing).and_then(|thing|thing.guard());
  if let Some(&(_,mut at,turn,walking,seconds))=guard.and_then(|guard|guards.iter().find(|known|known.0==guard)) {
   let [ahead,aside,_]=guard.and_then(|guard|stage.thing(guard)).map_or([0.0;3],Thing::led);
   for axis in 0..3{at[3][axis]+=at[0][axis]*ahead+at[1][axis]*aside;}
   let position=[at[3][0],at[3][1],at[3][2]];
   f.unit=Unit::new(position,turn,position[2],PERSON_BOUNDS);
   let stands=animation(renderer,loader,look,if stage.thing(f.thing).is_some_and(|led|led.animation()==scripts::ARRESTED){scripts::ARRESTED}else{"idle"});
   let gait=if walking{look.gait.as_ref()}else{look.moves[stands].1.as_ref()};
   if !walking{f.since+=dt;}
   let model=gait.map(|gait|pose(gait,if walking{seconds}else{f.since})).or(look.still);
   f.show(renderer,model,at);
   f.rest(true);
   continue;
  }
  if let Some(&(_,hangs))=roped.iter().find(|roped|roped.0==f.thing) {
   let mut at=place(f);
   at[3][2]+=scripts::HARNESS as f32;
   f.since+=dt;
   let model=hangs.map(|hangs|animation(renderer,loader,look,hangs)).map(|at|look.moves[at].1.as_ref().map(|gait|pose(gait,f.since)).or(look.still));
   f.show(renderer,model.flatten(),at);
   f.rest(false);
   continue;
  }
  let bears=bearers.iter().any(|bearer|bearer.0==f.thing);
  if f.sent {
   let feet=f.unit.position[2];
   let free=stage.thing(f.thing).is_some_and(|thing|thing.free);
   let dives=stage.dives(f.thing);
   f.unit.top_speed=if stage.thing(f.thing).is_some_and(Thing::flees){RUN_SPEED}else{stage.stride(f.thing).map_or(PERSON_SPEED,|speed|speed as f32)};
   if !led{f.unit.step(dt,|x,y|if free{feet}else if dives{ground(x,y,feet).max(water(x,y))}else{ground(x,y,feet)});}
   let walking=f.unit.moving();
   if !led{stage.place(f.thing,f.unit.position.map(f64::from),f.unit.rotation().map(f64::from));}
   let swims=stage.swims(f.thing).map(|(_,swim)|animation(renderer,loader,look,swim));
   let burdened=swims.or_else(||bears.then(||animation(renderer,loader,look,"walkinjured")));
   let laden=burdened.or_else(||stage.thing(f.thing).and_then(Thing::stance).map(|(_,walk)|animation(renderer,loader,look,walk)));
   let gait=laden.and_then(|at|look.moves[at].1.as_ref()).or(look.gait.as_ref());
   // The legs go as far as the person has come, so they slow down with it in a turn.
   let pose=gait.filter(|_|walking&&!(f.unit.hold&&f.unit.speed<1.0)).map(|gait|pose(gait,f.unit.rolled/f.unit.top_speed));
   f.show(renderer,pose.or(look.still),place(f));
   f.rest(true);
   if led{continue;}
   let corner=stage.thing(f.thing).is_some_and(Thing::passes).then(||stage.goal(f.thing)).flatten();
   if !walking{f.sent=false;stage.arrived(f.thing);}
   else if corner.is_some_and(|to|(to[0] as f32-f.unit.position[0]).hypot(to[1] as f32-f.unit.position[1])<CORNER+f.unit.shifted.abs()){stage.arrived(f.thing);}
   continue;
  }
  let name=stage.thing(f.thing).map_or("",|thing|match thing.animation(){"" =>thing.stance().map_or("",|(stand,_)|stand),name=>name});
  let name=match stage.swims(f.thing){Some((idle,_)) if name.is_empty()||bears=>idle,_ if bears=>heaves(stage,f.thing).map_or("idleinjured",|pair|pair.0),_=>name};
  let playing=(!name.is_empty()).then(||animation(renderer,loader,look,name));
  if playing!=f.playing {
   let last=f.playing.map_or("",|at|look.moves[at].0.as_str());
   let between=if bears{[None;2]}else{between(last,name,f.up,f.before.is_empty())};
   f.before=between.into_iter().flatten().map(|name|animation(renderer,loader,look,name)).collect();
   (f.playing,f.since)=(playing,0.0);
  }
  f.up=name!=scripts::LYING;
  // The next shot is the same animation from its start.
  if let Some(since)=stage.since_shot(f.thing){f.since=since as f32-dt;f.before.clear();}
  while let Some(&at)=f.before.first() {
   f.since+=dt;
   if let Some(gait)=look.moves[at].1.as_ref().filter(|gait|f.since<gait.cycle){let model=pose(gait,f.since);f.show(renderer,Some(model),place(f));break;}
   f.before.remove(0);
   f.since=0.0;
  }
  if !f.before.is_empty(){continue;}
  let model=match playing.and_then(|at|look.moves[at].1.as_ref()) {
   Some(gait)=>{
    f.since+=dt;
    Some(pose(gait,f.since))
   },
   None=>look.still,
  };
  if model!=f.drawn{f.show(renderer,model,place(f));}
 }
 hold(renderer,loader,looks,figures,stage);
}
/// How something lies in the hand, by the file of its model. Most tools hang upright at their grip while the arm hangs
/// down. Others are made to lie in it as they are, and some to reach over to the left hand.
fn grip(model:&str)->Mat4{
 const AS_IT_IS:[&str;11]=["gun","gun_big","rifle","dummyrifle","jumppad01","roadblock","scoop","starterflag","flashgrenade","bottle","tvcamera"];
 const ACROSS:[&str;3]=["fireextinguisher","chainsaw","fireaxe"];
 let file=model.rsplit(['/','\\']).next().unwrap_or_default().to_ascii_lowercase();
 let is=|names:&[&str]|file.strip_suffix(".v3o").is_some_and(|stem|names.contains(&stem));
 let end=[0.0,0.0,0.0,1.0];
 if is(&AS_IT_IS){[[1.0,0.0,0.0,0.0],[0.0,1.0,0.0,0.0],[0.0,0.0,1.0,0.0],end]}
 else if is(&ACROSS){[[0.0,0.0,-1.0,0.0],[-1.0,0.0,0.0,0.0],[0.0,1.0,0.0,0.0],end]}
 else{[[0.0,0.0,1.0,0.0],[0.0,1.0,0.0,0.0],[-1.0,0.0,0.0,0.0],end]}
}
/// Puts what persons hold in their hands as they are drawn now, and takes away what they no longer hold.
fn hold(renderer:&mut WorldRenderer,loader:&mut Loader,looks:&[Look],figures:&mut [Figure],stage:&Stage){
 for at in 0..figures.len() {
  let f=&figures[at];
  let held=f.drawn.and_then(|model|Some((stage.thing(f.thing)?.held()?,looks[f.kind].hand(model)?)))
   .and_then(|(path,hand)|Some((loader.tool(renderer,&path)?,mul(mul(f.place,hand),grip(&path)))));
  let Some((model,place))=held else{figures[at].let_go(renderer);continue};
  if figures[at].held.is_none_or(|(old,_)|old!=model) {
   figures[at].let_go(renderer);
   let free=(0..PROPS as u32).find(|&slot|!figures.iter().any(|f|f.held==Some((model,slot))));
   figures[at].held=free.map(|slot|(model,slot));
  }
  if let Some((model,slot))=figures[at].held{renderer.set_instance(model,slot,place);}
 }
}
/// How loud a sample is that sounds this far from the camera, of 1: full up close, fading from 50 m on, silent beyond 400 m.
fn loudness(distance:f32)->f32{
 const NEAR:f32=2000.0;
 const FAR:f32=16000.0;
 NEAR/distance.max(NEAR)*(1.0-distance/FAR).max(0.0)
}

/// How loud the sound of the surroundings is this far outside its outline, of 1.
// shortcut: the 30 m over which it fades are a guess; compare them with the game.
fn nearby(distance:f32)->f32{(1.0-distance/1200.0).max(0.0)}

/// The voices of the samples scripts play and of the surroundings; one that could not be read stays silent.
/// How far to one side something lies that is that far off, from -1 for the left. The far ear always hears a bit of it.
fn aside(there:[f32;3],right:[f32;2])->f32{0.8*(there[0]*right[0]+there[1]*right[1])/there.iter().map(|v|v*v).sum::<f32>().sqrt().max(1.0)}
struct Speaker {device:rodio::MixerDeviceSink,volume:f32,films:f32,voices:HashMap<i64,Option<(rodio::Player,Side)>>,around:HashMap<usize,Option<rodio::Player>>,jukebox:crate::music::Jukebox,music:f32}
impl Speaker {
 /// Starts what scripts started, ends what they ended and sets each as loud as it is heard at `ear`.
 /// `right` is the way to the right of the picture, along the ground. The surroundings sound as they do at `place`, where the camera looks. While the game is `held` all of it waits.
 fn follow(&mut self,stage:&Stage,ear:[f32;3],right:[f32;2],place:[f32;2],held:bool){
  let Speaker{device,volume,films,voices,around,..}=self;
  for (i,(ambience,strength)) in stage.ambience.iter().enumerate() {
   let loud=*strength as f32*nearby(ambience.distance(place));
   if loud<=0.0{around.remove(&i);continue;}
   let voice=around.entry(i).or_insert_with(||{
    let file=fs::File::open(assets::resolve_game_ref(stage.root.as_deref()?,&format!("Audio/Ambient/{}",ambience.file))?).ok()?;
    let voice=rodio::Player::connect_new(device.mixer());
    voice.append(rodio::Decoder::new_looped(std::io::BufReader::new(file)).ok()?);
    Some(voice)
   });
   if let Some(voice)=voice{voice.set_volume(*volume*loud);}
  }
  for (id,sound,at) in stage.sounds() {
   let voice=voices.entry(id).or_insert_with(||{
    let path=assets::resolve_game_ref(stage.root.as_deref()?,&sound.file)?;
    let (voice,side)=(rodio::Player::connect_new(device.mixer()),Side::default());
    if crate::voices::is_film(&sound.file){voice.append(crate::voices::film(&path)?);return Some((voice,side));}
    let file=fs::File::open(path).ok()?;
    match (sound.looped,at.is_some()) {
     (true,true)=>voice.append(Placed::new(rodio::Decoder::new_looped(std::io::BufReader::new(file)).ok()?,side.clone())),
     (true,false)=>voice.append(rodio::Decoder::new_looped(std::io::BufReader::new(file)).ok()?),
     (false,true)=>voice.append(Placed::new(rodio::Decoder::try_from(file).ok()?,side.clone())),
     (false,false)=>voice.append(rodio::Decoder::try_from(file).ok()?),
    }
    Some((voice,side))
   });
   let there=at.map(|at|std::array::from_fn(|i|at[i] as f32-ear[i]));
   let near=there.map_or(1.0,|[x,y,z]:[f32;3]|loudness((x*x+y*y+z*z).sqrt()));
   if let Some((voice,side))=voice {
    voice.set_volume(if crate::voices::is_film(&sound.file){*films}else{*volume}*sound.volume as f32*near);
    side.store(there.map_or(0.0,|there|aside(there,right)).to_bits(),std::sync::atomic::Ordering::Relaxed);
   }
  }
  voices.retain(|id,_|stage.sounds().any(|(sounding,..)|sounding==*id));
  for voice in voices.values().flatten().map(|voice|&voice.0).chain(around.values().flatten()){if held{voice.pause();}else{voice.play();}}
 }
}

/// How long a game that only others see waits between two steps.
const SERVED:Duration=Duration::from_millis(16);
/// How near to the edge of the window the pointer moves the picture, in pixels.
const EDGE:f64=3.0;
/// Most of those selected at once that get a ring.
const CHOSEN:usize=24;
/// Whether the mission has taken this from the player: a movement of the camera, or `pick` for choosing somebody.
fn shut(scripts:&mut Option<Scripts>,what:&str)->bool{scripts.as_mut().is_some_and(|scripts|scripts.stage().desk.shut(what))}
/// The persons of the map a ray hits, with how far off. They have no figure until they do something.
fn bystanders(scripts:Option<&mut Scripts>,placed:&HashMap<u64,(ModelId,u32,Mat4)>,origin:[f32;3],direction:[f32;3])->Vec<(f32,u64)>{
 let Some(scripts)=scripts else{return Vec::new()};
 let hits:Vec<(f32,u64)>=scripts.stage().things().filter(|thing|thing.kind==scripts::PERSON&&thing.visible()).filter_map(|thing|{
  let at=placed.get(&thing.id)?.2[3];
  Some((Unit::new([at[0],at[1],at[2]],thing.rotation.map(|v|v as f32),at[2],PERSON_BOUNDS).hit(origin,direction)?,thing.id))
 }).collect();
 hits.into_iter().filter(|hit|!scripts.stage().roofed(hit.1)).collect()
}
/// What is in the picture, as far as a click can be about it, and who is selected.
struct Sight<'a>{map:&'a Map,grid:&'a Grid,vehicles:&'a [Vehicle],figures:&'a [Figure],placed:&'a HashMap<u64,(ModelId,u32,Mat4)>,props:&'a [Prop],selected:Option<usize>,person:Option<u64>}
/// What an order by a click is aimed at: the place on the ground, the vehicles there, the nearest first and each with its
/// number among all, and what else a command may take.
struct Goal{at:[f32;3],vehicles:Vec<(usize,u64)>,other:Option<u64>}
impl Goal {
 /// The vehicle under the click, other than the one that is ordered about.
 fn vehicle(&self,but:Option<usize>)->Option<u64>{self.vehicles.iter().find(|(number,_)|Some(*number)!=but).map(|&(_,thing)|thing)}
}
impl Sight<'_> {
 /// Who gets the order, with its number among the vehicles if it is one.
 fn ordered(&self)->Option<(u64,Option<usize>)>{self.person.map(|id|(id,None)).or_else(||self.selected.and_then(|i|self.vehicles[i].thing.map(|id|(id,Some(i)))))}
 /// What a click along a ray means to who is selected, or to the command that waits for its target.
 fn goal(&self,mut scripts:Option<&mut Scripts>,command:Option<&str>,origin:[f32;3],direction:[f32;3])->Option<Goal>{
  let (map,grid,half,ordered)=(self.map,self.grid,self.map.half_extent(),self.ordered());
  // What is seen of a river is its surface, not the bed. A boat passes under bridges, so for it only a quay hides the water.
  let water=|x:f32,y:f32|surface_z(map,grid.under(true),x,y);
  let shown=ground_hit(half,|x,y|surface_z(map,grid,x,y).max(water(x,y)),origin,direction);
  let afloat=self.person.is_none()&&self.selected.is_some_and(|i|self.vehicles[i].boat);
  let p=match shown {
   Some(p) if afloat&&!scripts.as_mut().is_some_and(|scripts|scripts.stage().quay(p.map(f64::from)))=>ground_hit(half,water,origin,direction),
   // Who swims finds the surface by itself, from the bed up.
   Some([x,y,_]) if self.person.is_some()=>Some([x,y,surface_z(map,grid,x,y)]),
   shown=>shown,
  }?;
  // The ground hides what is below it: AUBPlus keeps a marker vehicle under each thing that is to be worked on.
  let reach=(0..3).map(|i|(p[i]-origin[i])*direction[i]).sum::<f32>()/direction.iter().map(|d|d*d).sum::<f32>();
  let mut vehicles:Vec<_>=self.vehicles.iter().enumerate().filter_map(|(i,v)|Some((v.unit.hit(origin,direction)?,i,v.thing?))).filter(|hit|hit.0<=reach).collect();
  vehicles.sort_by(|a,b|a.0.total_cmp(&b.0));
  // Commands of scripts also take a person under the click, or an object of scripts lying where it meets the ground,
  // or one the map came with. The nearest that a command of the one ordered about asks for goes first, then the
  // nearest of scripts, a hydrant or whatever burns.
  let bystanders=bystanders(scripts.as_deref_mut(),self.placed,origin,direction);
  // What stands behind the wall of a house on the ground is out of sight, and so is what lies in it.
  let wall=scripts.as_mut().and_then(|scripts|scripts.stage().house_under(origin.map(f64::from),direction.map(f64::from),true)
   .filter(|&(far,house)|far<=reach.into()&&ordered.is_some_and(|(who,_)|scripts.wants(who,command,house))));
  let other=self.figures.iter().filter(|f|Some(f.thing)!=self.person).filter_map(|f|Some((f.unit.hit(origin,direction)?,f.thing))).filter(|hit|scripts.as_mut().is_none_or(|scripts|!scripts.stage().roofed(hit.1))).chain(bystanders.into_iter().filter(|near|Some(near.1)!=self.person)).filter(|hit|wall.is_none_or(|wall|f64::from(hit.0)<wall.0)).min_by(|a,b|a.0.total_cmp(&b.0)).map(|(_,id)|id)
   .or(wall.map(|wall|wall.1)).or_else(||scripts.as_mut().and_then(|scripts|{
    let stage=scripts.stage();
    let near:Vec<(u64,[f64;3],bool)>=self.placed.keys().map(|&id|(id,false)).chain(self.props.iter().map(|prop|(prop.thing,true))).filter_map(|(id,theirs)|{
     let thing=stage.thing(id).filter(|thing|theirs||thing.visible())?;
     Some((id,stage.grip(thing,p.map(f64::from)),theirs||thing.hydrant()||thing.burning()))
    }).collect();
    object_at(near.into_iter(),p.map(f64::from),|id|ordered.is_some_and(|(who,_)|scripts.wants(who,command,id)))
     // A house that takes a ladder to get into is under the click where its wall is.
     .or_else(||scripts.stage().house_under(origin.map(f64::from),direction.map(f64::from),false).filter(|(far,_)|*far<=reach.into()).map(|(_,house)|house))
   }));
  Some(Goal{at:p,vehicles:vehicles.into_iter().map(|(_,i,thing)|(i,thing)).collect(),other})
 }
}
/// The name of the pointer that says what an order here would do, where it would do something.
fn pointer(scripts:&mut Scripts,sight:&Sight,goal:&Goal,command:Option<&str>)->Option<String>{
 let (id,but)=sight.ordered()?;
 let at=goal.at.map(f64::from);
 if let Some(command)=command {
  return Some(if scripts.fits(id,command,goal.vehicle(but).or(goal.other),at).is_some(){scripts.pointer(command)}else{"missing".into()});
 }
 let meant=scripts.meant(id,goal.vehicle(None).or(goal.other),at).or_else(||(goal.other.is_some()&&goal.vehicle(None).is_none()).then(||scripts.meant(id,None,at))?);
 match meant {
  Some(command)=>Some(scripts.pointer(&command)),
  None if scripts.stage().desk.teaches=>None,
  None=>Some(if but.is_none()&&goal.vehicle(None).is_some(){"entercar"}else{"moveto"}.into()),
 }
}
/// Has these do what a click on the map means for them, or the command that waited for it. Gives what the player is told if
/// one of them cannot.
fn obey(scripts:&mut Scripts,grid:&Grid,incidents:&[game::Incident],vehicles:&mut [Vehicle],who:&[u64],command:Option<&str>,goal:&Goal)->Option<String>{
 let (p,other)=(goal.at,goal.other);
 let at=p.map(f64::from);
 let mut problem=None;
 for &id in who {
  let but=vehicles.iter().position(|v|v.thing==Some(id));
  if let Some(command)=command {
   problem=(!scripts.aim(id,command,goal.vehicle(but).or(other),at)).then(||format!("{} nimmt dieses Ziel nicht.",scripts.title(command)));
   continue;
  }
  // Without a command the scripts of the thing say what the click means, which may be on the thing itself. Where none
  // of them takes it, it means the ground below, and where that is nothing to them either, a person walks there or gets
  // into the vehicle it hit, and a vehicle drives there. The training wants none of that last: it refuses on purpose
  // what is not in the lesson.
  if scripts.default_command(id,goal.vehicle(None).or(other),at)
   .or_else(||(other.is_some()&&goal.vehicle(None).is_none()).then(||scripts.default_command(id,None,at))?).is_some()||scripts.stage().desk.teaches{continue;}
  match (but,goal.vehicle(None)) {
   // A ladder is taken in before it drives, which the script side sees to.
   (Some(_),_) if scripts.stage().stands(id)||scripts.stage().flies(id).is_some()=>scripts.stage().send(id,at),
   (Some(i),_)=>order(grid,incidents,vehicles,i,[p[0],p[1]]),
   (None,Some(vehicle))=>scripts.stage().enter(id,vehicle),
   (None,None)=>scripts.stage().send(id,at),
  }
 }
 problem
}
/// A vehicle a guest calls: which of the catalog, its crew, near where and where to.
/// The last is the number of who called it.
type Called=(usize,Vec<String>,[f32;2],Option<[f32;2]>,u32);
/// Does what those who play along ask for, as far as the player could do it too. Gives the vehicles they call.
fn grant(scripts:&mut Scripts,grid:&Grid,incidents:&[game::Incident],vehicles:&mut [Vehicle],catalog:&[assets::UnitSpec],host:&mut Host,wishes:Vec<(u32,Wish)>,said:&mut Vec<String>)->Vec<Called>{
 let mut calls=Vec::new();
 let place=|name:&str,prototype:&str|catalog.iter().position(|unit|unit.name==name&&unit.prototype==prototype);
 for (by,wish) in wishes {
  let obeying=|stage:&mut scripts::Stage,who:&[u64]|{let mut who=coop::units(stage,who);who.retain(|&id|host.lets(by,id));who};
  // Scripts ask who is selected, and for this order that is whom the guest has.
  let before=scripts.stage().selected.clone();
  match wish {
   Wish::Order{who,command}=>{
    let who=obeying(scripts.stage(),&who);
    scripts.stage().selected=who.clone();
    for id in who{if scripts.offers(id).iter().any(|offer|offer.0==command){scripts.order(id,&command);}}
   },
   Wish::Click{who,command,vehicles:hit,other,at}=>{
    if !at.iter().all(|v|v.is_finite()){continue;}
    let mut who=obeying(scripts.stage(),&who);
    if let Some(command)=&command{who.retain(|&id|scripts.offers(id).iter().any(|offer|offer.0==*command));}
    scripts.stage().selected=who.clone();
    let hit=hit.into_iter().take(16).filter_map(|id|Some((vehicles.iter().position(|v|v.thing==Some(id))?,id))).collect();
    let goal=Goal{at,vehicles:hit,other:other.filter(|&id|scripts.stage().thing(id).is_some())};
    obey(scripts,grid,incidents,vehicles,&who,command.as_deref(),&goal);
   },
   Wish::Call{..}|Wish::Trade{buy:true,..} if !host.may(by)=>{let waits=host.waits();host.inform(by,&waits);},
   Wish::Call{name,prototype,crew,near,to}=>if near.iter().chain(to.iter().flatten()).all(|v|v.is_finite())&&crew.len()<=32 {
    let rides=|unit:&assets::UnitSpec|crew.iter().all(|person|unit.crew.contains(person)||unit.choices.iter().any(|choice|choice.1==*person));
    if let Some(i)=place(&name,&prototype).filter(|&i|rides(&catalog[i])){calls.push((i,crew,near,to,by));}
   },
   Wish::Drive{who,to}=>if to.iter().all(|v|v.is_finite()) {
    if let Some(i)=vehicles.iter().position(|v|v.own&&v.thing==Some(who)).filter(|_|host.lets(by,who)){order(grid,incidents,vehicles,i,to);}
   },
   Wish::Trade{name,prototype,buy}=>if let Some((unit,funds))=place(&name,&prototype).map(|i|&catalog[i]).zip(scripts.stage().freeplay.funds.as_mut().filter(|funds|funds.trades())) {
    if buy{said.push(funds.buy(unit).map_or_else(|why|why,|()|format!("{} hat {} gekauft.",host.called(by),unit.label)));}
    else if funds.offer(unit).ready>0{funds.sell(unit);said.push(format!("{} hat {} verkauft.",host.called(by),unit.label));}
   },
   Wish::Out(who)=>for who in obeying(scripts.stage(),&[who]){alight(scripts,vehicles,who);},
   Wish::Look(_)|Wish::Prove(_)|Wish::Join(_)|Wish::Choose(_)|Wish::Say(_)|Wish::Ready(_)|Wish::Pass=>{},
  }
  scripts.stage().selected=before;
 }
 calls
}
/// Shows vehicles and persons where the host has them.
fn imitate(renderer:&mut WorldRenderer,vehicles:&mut [Vehicle],figures:&mut [Figure],stage:&Stage,joined:&Joined,dt:f32){
 let at=|id|stage.thing(id).map(|thing|(thing.position.map(|v|v as f32),(thing.rotation[3] as f32).atan2(thing.rotation[0] as f32))).filter(|(at,turn)|at.iter().chain([turn]).all(|v|v.is_finite()));
 for v in vehicles {
  let Some(id)=v.thing else{continue};
  let post=joined.posts.iter().find(|post|post.thing==id);
  if let Some(post)=post{v.name.clone_from(&post.name);(v.job,v.home)=(post.job,post.home);}
  let speed=joined.speed(id);
  if speed.is_none()&&!v.unit.moving(){continue;}
  let Some((at,turn))=at(id) else{continue};
  v.unit.shown(at,turn,speed.unwrap_or(0.0),post.and_then(|post|post.goal),dt);
  v.show(renderer);
 }
 for f in figures {
  let speed=joined.speed(f.thing);
  if speed.is_none()&&!f.sent{continue;}
  f.sent=speed.is_some_and(|speed|speed>1.0);
  let Some((at,turn))=at(f.thing) else{continue};
  // The host has one that only turns on the ground his window found for it.
  let place=if f.sent{at}else{[at[0],at[1],f.unit.position[2]]};
  f.unit.shown(place,turn,speed.unwrap_or(0.0),None,dt);
  let drawn=f.drawn;
  f.show(renderer,drawn,model_matrix(f.unit.position,&f.unit.rotation()));
 }
}
/// Has somebody get out of the vehicle he sits in, once that stands.
fn alight(scripts:&mut Scripts,vehicles:&[Vehicle],who:u64){
 let stage=scripts.stage();
 let Some(ride)=stage.seat(who).filter(|&ride|!vehicles.iter().any(|v|v.thing==Some(ride)&&v.unit.moving())) else{return};
 stage.get_out(who,ride);
}
/// Has the game wait or go on. The voice of the briefing falls silent once the player begins.
fn resume(paused:&mut bool,fresh:&mut bool,scripts:&mut Option<Scripts>){
 *paused=!*paused;
 if std::mem::take(fresh){if let Some(scripts)=scripts{scripts.stage().hush();}}
}
/// Saves the game and gives what the player is told about it.
/// `shot` gets the file the next picture of the map belongs to, and how long the game was played.
fn keep(map:&Path,name:&str,scripts:&Option<Scripts>,vehicles:&[Vehicle],cars:&[Car],saved:&mut Vec<menu::Kept>,shot:&mut Option<(PathBuf,u32)>)->String{
 let Some(scripts)=scripts else{return "Ohne Skripte gibt es nichts zu speichern.".into()};
 if scripts.challenged(){return "In der Herausforderung gibt es keine Spielstände.".into();}
 if scripts.outcome.is_some(){return "Der Einsatz ist vorbei und lässt sich nicht mehr speichern.".into();}
 // Those that drive for an action of theirs have their goal with it.
 let driving=vehicles.iter().filter(|v|!v.sent).filter_map(|v|{let to=v.unit.destination()?;Some((v.thing?,[to[0],to[1],v.unit.position[2]].map(f64::from)))}).collect();
 let on_road=cars.iter().filter(|car|car.vehicle.unit.moving()).map(|car|(car.lane,car.prototype.clone(),car.vehicle.unit.position,car.vehicle.unit.heading)).collect();
 match scripts.save(driving,Some(on_road)).and_then(|game|menu::keep_game(map,name,&game).map_err(|error|error.to_string())) {
  Ok(())=>{*saved=menu::games(map);*shot=saved.first().map(|game|(game.file.clone(),scripts.seconds() as u32));"Spielstand gespeichert.".into()},
  Err(error)=>format!("Der Spielstand lässt sich nicht speichern ({error})."),
 }
}
pub fn run(map_path:&Path,options:Options)->Result<(),Box<dyn Error>>{
 let started=Instant::now();
 let held_back=options.held.map(Held::new).transpose()?;
 let tell=held_back.as_ref().map(Held::teller).transpose()?;
 let root=assets::data_root(map_path)?;
 let bytes=fs::read(map_path)?;
 let mut map=e4m::parse(&bytes)?;
 for warning in &map.warnings{eprintln!("warning: {warning}");}
 let floor_path=assets::floor(&root,map_path,&map.floor_texture).ok_or_else(||format!("floor texture not found: {}",map.floor_texture))?;
 let floor=eft::parse(&fs::read(&floor_path)?)?;
 println!("Map {}: {}x{} grid, {} objects",map_path.display(),map.width,map.height,map.objects.len());
 let name=assets::map_name(map_path);
 let ahead=Ahead::new(&root,map.objects.iter().map(|object|object.prototype.as_str()));
 let event_loop=EventLoop::new()?;
 let fullscreen=(options.settings.fullscreen&&!options.background&&!options.serve).then_some(winit::window::Fullscreen::Borderless(None));
 let window=Arc::new(WindowBuilder::new().with_title(format!("openEM4 - {name}"))
  .with_inner_size(winit::dpi::LogicalSize::new(1600.0,900.0)).with_active(!options.background).with_visible(!options.serve&&options.held.is_none())
  .with_fullscreen(fullscreen.clone().filter(|_|options.held.is_none())).build(&event_loop)?);
 // The models go to the graphics card while the scripts begin.
 let (shown,data)=(window.clone(),root.clone());
 let models=thread::spawn(move||{
  let mut renderer=pollster::block_on(WorldRenderer::new(shown))?;
  let mut loader=Loader::new(&mut renderer,data)?;
  let mut tell=tell;
  let built=loader.everything(&mut renderer,ahead,&mut |share|if let Some(tell)=&mut tell{tell(share*STAGES[0]);});
  Ok::<_,String>((renderer,loader,built,tell))
 });
 // The mission sets the map up before anything is shown: what it hides is never drawn.
 let mut scripts=(options.scripts||options.join.is_some()||options.edit).then(||Scripts::load_for(&root,&map,map_path,options.challenge));
 // Without a sound device the game runs silent.
 let mut speaker=(!options.serve&&!options.edit&&!options.background).then(rodio::DeviceSinkBuilder::open_default_sink).and_then(Result::ok).map(|mut device|{device.log_on_drop(false);Speaker{device,volume:options.settings.volume,films:options.settings.films,voices:HashMap::new(),around:HashMap::new(),jukebox:Default::default(),music:options.settings.music}});
 let mut unseen=HashSet::new();
 // What the player is told once the window is there.
 let mut told=None;
 let mut taken_up=false;
 if let Some((playing,game))=scripts.as_mut().zip(options.load.as_ref()) {
  match fs::read(game).map_err(|error|error.to_string()).and_then(|game|playing.restore(&game)) {
   Ok(())=>taken_up=true,
   Err(error)=>{
    eprintln!("the saved game cannot be loaded: {error}");
    told=Some("Der Spielstand lässt sich nicht laden, die Karte beginnt von vorn.".to_string());
    *playing=Scripts::load(&root,&map,map_path);
   },
  }
 }
 let mut joined=None;
 if let Some((playing,(with,game)))=scripts.as_mut().zip(options.join) {
  playing.restore(&game)?;
  // Whom the host has selected is his affair.
  playing.stage().selected.clear();
  (joined,taken_up)=(Some(with),true);
 }
 // What belongs to somebody else in the game, and to whom.
 let mut theirs:BTreeMap<u64,String>=BTreeMap::new();
 let mut host=options.host.filter(|_|joined.is_none()).map(|port|Host::open(map_path,port,&options.word)).transpose()?;
 if let Some(host)=&mut host{host.name=menu::Together::load().name;host.started=options.serve;host.most=options.players.clamp(2,4);host.title=options.title.clone();}
 // What was said and told last, for the waiting room.
 let mut talk:Vec<String>=Vec::new();
 if let Some(host)=&host{println!("others can join on port {}",host.port);}
 let mut landed=false;
 if let Some(scripts)=&mut scripts {
  if !taken_up&&!options.edit {
   if let Some(freight)=Freight::of(map_path).filter(|_|scripts.campaign) {
    landed=true;
    scripts.unload(&freight,options.cargo.as_ref().unwrap_or(&freight.usual),&map.areas);
   }
   if options.settings.level==Level::Easy{scripts.ease();}
   scripts.start();
  }
  unseen=scripts.stage().things().filter(|thing|thing.hidden).map(|thing|thing.id).collect();
  println!("{} commands of scripts, the mission hides {} objects",scripts.commands(),unseen.len());
 }
 // What went wrong in scripts or with what they asked for, so that each is said once.
 let mut reported:HashSet<String>=HashSet::new();

 let (mut renderer,mut loader,built,mut tell)=models.join().map_err(|_|"the graphics card cannot be used")??;
 let mut tell=|share:f32|if let Some(tell)=&mut tell{tell(share);};
 let mut daylight=Daylight::load(&root,&map.light);
 let (vertices,indices)=terrain_mesh(&map);
 renderer.set_terrain(&vertices,&indices,map.half_extent(),
  FloorTiles{side:floor.side,cells:&floor.cells,tile_size:eft::TILE_SIZE,bc1:&floor.tiles,smaller:&floor.smaller()})?;
 tell(STAGES[1]);
 if let Some((width,height,pixels))=assets::resolve_game_ref(&root,&format!("Textures/Lightmaps/{}",lamps::BEAM)).and_then(|file|assets::decode_image(&file).ok()){renderer.set_beam(width,height,&pixels);}
 // In the city of the campaign there are those of the mission that is to come. Who joins somebody there has no goals of his own.
 let chapter=scripts.as_mut().filter(|_|joined.is_none()).and_then(|scripts|scripts.stage().freeplay.city.as_ref().map(|city|city.mission));
 let mission=chapter.or_else(||Some(assets::mission(&root,&assets::map_name(map_path)).filter(|_|scripts.as_ref().is_some_and(|scripts|scripts.campaign))?.index));
 let new=mission.filter(|_|joined.is_none()).map_or_else(Vec::new,|mission|assets::new_units(&root,mission));
 let mut catalog=mission.map_or_else(||assets::units(&root),|mission|assets::mission_units(&root,mission));
 let schools=if mission.is_some(){assets::schools(&root)}else{Vec::new()};
 if let Some(scripts)=&mut scripts{assets::train(&mut catalog,&schools,&scripts.stage().freeplay.levels);}
 // How many goals of the city were reached when it was last saved.
 let mut reached=scripts.as_mut().map_or(0,|scripts|scripts.stage().reached());
 // A hose is a grey band on the ground.
 let mut water=Vec::new();
 for (colour,half,lift) in [([150u8,150,140],4.0,[4.0,4.0])] {
  let texture=renderer.add_texture(2,2,&[colour[0],colour[1],colour[2],255].repeat(4))?;
  water.push((renderer.add_model(&quad(),&[0,1,2,0,2,3],vec![Batch{indices:0..6,texture}],&[NOWHERE;BANDS]),half,lift));
 }
 let mut wet=false;
 // The blood under the hurt. The game has three pictures of it, and who lies there has always the same.
 let mut pools=Vec::new();
 for number in 1..=3 {
  let Some((width,height,pixels))=assets::resolve_game_ref(&loader.root,&format!("Textures/bloodspot0{number}.tga")).and_then(|path|assets::decode_image(&path).ok()) else{continue};
  let texture=renderer.add_texture(width,height,&pixels)?;
  pools.push(renderer.add_model(&quad(),&[0,1,2,0,2,3],vec![Batch{indices:0..6,texture}],&[NOWHERE;POOLS.0]));
 }
 // The ropes of cranes, which have no end like the bands: they are seen from every side.
 let texture=renderer.add_texture(2,2,&[45,45,45,255].repeat(4))?;
 let ropes=renderer.add_model(&quad(),&[0,1,2,0,2,3],vec![Batch{indices:0..6,texture}],&[NOWHERE;ROPES]);
 // From here on the map has only the waters that are there.
 let waters=std::mem::take(&mut map.liquids);
 map.liquids=waters.iter().filter(|liquid|scripts.as_mut().is_none_or(|scripts|scripts.stage().flows(&liquid.name))).cloned().collect();
 let mut sheets=pour(&mut renderer,&mut loader,&waters,|name|map.liquids.iter().any(|liquid|liquid.name==name));
 let grounds=assets::Grounds::load(&loader.root);
 let report=load_objects(&mut renderer,&mut loader,built,&map,&grounds,&unseen,&mut |share|tell(STAGES[1]+(STAGES[2]-STAGES[1])*share))?;
 tell(STAGES[2]);
 println!("Loaded {} objects as {} models, {} textures ({} missing), in {:.1} s",
  report.objects,report.models,loader.loaded,loader.missing,started.elapsed().as_secs_f32());
 if !report.failed.is_empty(){
  eprintln!("{} prototypes ({} objects) could not be loaded:",report.failed.len(),report.failed.iter().map(|f|f.1).sum::<usize>());
  for (prototype,count,error) in report.failed.iter().take(12){eprintln!("  {count}x {prototype}: {error}");}
 }
 for warning in std::mem::take(&mut loader.warnings){eprintln!("warning: {warning}");}
 let mut covers=report.covers;
 let mut feet=report.feet;
 let (mut grid,mut placed,lids,mut house_doors,shining,lights,mut blinkers)=(report.grid,report.placed,report.lids,report.house_doors,report.shining,report.signals,report.blinkers);
 // The lights round an area a mission warns of: strips on the ground that flash.
 // shortcut: only those made before the window opened, which all missions of the game do, and in the plain colour of the
 // light, as its picture is all white; read the picture and watch for later ones once a mod has others.
 if let Some(scripts)=&mut scripts {
  let edge:Vec<u64>=scripts.stage().things().filter(|thing|thing.prototype==scripts::AREA_LIGHT).map(|thing|thing.id).collect();
  let lights=assets::resolve_game_ref(&loader.root,scripts::AREA_LIGHT).filter(|_|!edge.is_empty()).and_then(|file|fs::read(file).ok()).map(|bytes|e4p_lights::parse(&bytes)).unwrap_or_default();
  for light in lights.iter().filter(|light|light.radiates&&light.points.len()==4) {
   let texture=renderer.add_lamp_texture(light.color&0xffffff,true)?;
   let strip:Vec<ModelVertex>=quad().into_iter().zip(&light.points).map(|(corner,p)|ModelVertex{pos:[p[0],p[1],STRIP_ABOVE],..corner}).collect();
   let model=renderer.add_model(&strip,&[0,1,2,0,2,3],vec![Batch{indices:0..6,texture}],&vec![NOWHERE;edge.len()]);
   blinkers.extend(edge.iter().enumerate().map(|(slot,&thing)|Blinker{thing,kind:light.light_type,by_day:true,model,slot:slot as u32,glow:None,flash:[light.flash_frequency,light.flash_offset]}));
  }
 }
 // The houses whose cover is off.
 let mut open=BTreeSet::new();
 if let Some(path)=&options.nav_image {
  let (width,cells)=grid.cells();
  let pixels:Vec<u8>=cells.chunks(width).rev().flatten().map(|&blocked|if blocked{0}else{255}).collect();
  image::save_buffer(path,&pixels,width as u32,(cells.len()/width) as u32,image::ColorType::L8)?;
 }
 println!("{} vehicles to call",catalog.len());
 let quad=quad();
 let green=renderer.add_texture(64,64,&ring_pixels([90,255,120],0.8))?;
 let red=renderer.add_texture(64,64,&ring_pixels([255,70,50],0.9))?;
 let selection_ring=renderer.add_model(&quad,&[0,1,2,0,2,3],vec![Batch{indices:0..6,texture:green}],&[ring_matrix(None);CHOSEN]);
 let bank_rings=renderer.add_model(&quad,&[0,1,2,0,2,3],vec![Batch{indices:0..6,texture:green}],&[ring_matrix(None);BANKS]);
 let yellow=renderer.add_texture(64,64,&ring_pixels([255,215,60],0.8))?;
 let notice_rings=renderer.add_model(&quad,&[0,1,2,0,2,3],vec![Batch{indices:0..6,texture:yellow}],&[ring_matrix(None);NOTICES]);
 let incident_rings=renderer.add_model(&quad,&[0,1,2,0,2,3],vec![Batch{indices:0..6,texture:red}],&[ring_matrix(None);RINGS]);

 let mut overlay=Overlay::new(&window,renderer.device(),renderer.format());
 let mut hud=Hud::new(options.call.is_empty()&&scripts.is_none());
 hud.ranks=Ranks::of(map_path);
 (hud.manual,hud.skin)=(crate::manual::Manual::load(&loader.root),crate::skin::Skin::load(&loader.root));
 tell(STAGES[3]);
 let (mut incidents,mut finished)=(Vec::new(),0);
 let mut vehicles:Vec<Vehicle>=Vec::new();
 // The traffic is that of the host.
 let (mut lanes,mut cars)=(if joined.is_none()&&!options.edit{spawn_lanes(&map)}else{Vec::new()},Vec::<Car>::new());
 let (mut looks,mut figures)=(Vec::<Look>::new(),Vec::<Figure>::new());
 // What is to be done about vehicles that are still being read.
 let mut waiting:Vec<Change>=Vec::new();
 let (mut kinds,mut swings,mut props)=(Vec::new(),HashMap::new(),Vec::<Prop>::new());
 // The person of scripts the player has selected, in place of a vehicle.
 let mut person:Option<u64>=None;
 // Who else is selected, by the ids scripts have for them.
 let mut also:Vec<u64>=Vec::new();
 // Who scripts had as selected when they were last asked.
 let mut marked:Vec<u64>=Vec::new();
 let mut rolling:Vec<(u64,String,usize)>=map.objects.iter().filter(|_|joined.is_none()).filter_map(|object|{
  let path=scripts::lane_of(&map,object)?;
  let lane=map.paths.iter().find(|known|known.name.eq_ignore_ascii_case(path))?.id;
  Some((object.id.into(),object.prototype.clone(),lanes.iter().position(|known|known.path==lane)?))
 }).collect();
 // Those of a saved game are put back where they were. Another version of the map may have fewer lanes.
 let mut returning=scripts.as_mut().map(|scripts|std::mem::take(&mut scripts.on_road)).unwrap_or_default();
 returning.retain(|car|car.0<lanes.len());
 println!("{} lanes of traffic, {} cars on them",lanes.len(),rolling.len()+returning.len());
 let mut problem:Option<String>=None;
 // What scripts told the player, each with its age in seconds.
 let mut messages:Vec<(String,f32)>=told.into_iter().map(|text|(text,0.0)).collect();
 // The film of the one who speaks; nothing for one that cannot be read.
 let mut screen:Option<Result<Screen,i64>>=None;
 let mut saved=menu::games(map_path);
 let mut shot:Option<(PathBuf,u32)>=None;
 // What scripts offer the selected vehicle, asked anew twice a second.
 let (mut offers,mut offered,mut offer_age)=(Vec::<(String,bool)>::new(),None::<u64>,0.0f32);
 // What the player reads of the commands seen so far, by the name of the command, and their pictures; `None` where there is no file to read.
 let mut faces:HashMap<String,(String,Option<String>)>=HashMap::new();
 // How many times as fast as usual the player has the game run.
 let mut haste=1u8;
 // The pace a key asked for, until the next frame takes it up.
 let mut pace=None;
 // What the control display says about a mission of the campaign, and since when the last hint of a script shows.
 let lesson=assets::mission(&loader.root,&name).filter(|_|scripts.as_ref().is_some_and(|scripts|scripts.campaign));
 let mut site=lesson.as_ref().and_then(|mission|assets::site(&loader.root,mission.index));
 let tips=lesson.as_ref().map_or(String::new(),|mission|hud.skin.word(&format!("m{:02}_tips",mission.index),"").to_string());
 let mut hinted=None;
 // The command the player clicked that waits for a target on the map.
 let mut armed:Option<String>=None;
 // What the pointer shows an order would do, how long ago that was found out, and the pictures of the game for it.
 let (mut pointing,mut pointed):(Option<String>,f32)=(None,0.0);
 let mut pointers:HashMap<String,Option<egui::TextureHandle>>=HashMap::new();
 let mut right_press:Option<(f64,f64)>=None;
 // A vehicle called to a place on the map, and where the last one that was called came to stand.
 let mut called:Option<(usize,Vec<String>,[f32;2])>=None;
 let mut gathers:Option<[f32;2]>=None;
 // Whom the player and his guests called and who has not come yet, with the seconds that is ago.
 let mut coming:Vec<((hud::Action,Option<([f32;2],u32)>),f32)>=Vec::new();

 let mut bridges:Vec<u32>=Vec::new();
 let (mut decks,mut turns):(Vec<(Quad,f32)>,Vec<usize>)=Default::default();
 let kept_view=scripts.as_mut().filter(|_|taken_up).map(|scripts|scripts.stage().film.view);
 let mut camera=match (options.camera,&kept_view.or(map.view)) {
  (None,Some(view))=>orbit(&map,&grid,view),
  (own,_)=>{
   let c=own.unwrap_or([0.0,0.0,2500.0,-90.0,50.0]);
   OrbitCamera{target:sight(&map,&grid,[c[0],c[1]]),distance:c[2],yaw:c[3].to_radians(),pitch:c[4].to_radians()}
  },
 };
 if let Some(scripts)=scripts.as_mut().filter(|_|!taken_up){scripts.stage().film.open(viewed(&camera));}
 for wanted in &options.call {
  let named=|exact:bool|catalog.iter().find(|spec|{
   let name=spec.name.to_lowercase();
   if exact{name==wanted.to_lowercase()}else{name.contains(&wanted.to_lowercase())}
  });
  match named(true).or_else(||named(false)) {
   Some(unit)=>match spawn(&mut renderer,&mut loader,&map,&grid,&vehicles,unit,[camera.target[0],camera.target[1]],false){
    Ok(mut vehicle)=>{enlist(&mut scripts,&mut vehicle,unit,&[]);vehicles.push(vehicle);},
    Err(e)=>eprintln!("--call {wanted}: {e}"),
   },
   None=>eprintln!("--call {wanted}: no vehicle of that name"),
  }
 }
 let mut selected=vehicles.len().checked_sub(1);
 let bounds=map.bounds();
 let mut chart=Chart::new(&overlay.context,&loader.root,&assets::home(map_path),bounds);
 // What stands on the overview map, looked up anew four times a second.
 let (mut signs,mut sign_age)=(Vec::new(),f32::MAX);
 let mut held:HashSet<KeyCode>=HashSet::new();
 let mut clicked:HashSet<MouseButton>=HashSet::new();
 let (mut rotating,mut cursor)=(false,(0.0f64,0.0f64));
 // The pointer moves the picture at its edges while the window has the keys and the pointer is in it.
 let (mut focused,mut within)=(window.has_focus(),false);
 // Where the camera stood when the game was paused.
 let mut still=None;
 let (mut started,mut last_frame,mut fps_since,mut frames)=(Instant::now(),Instant::now(),Instant::now(),0u32);
 // The player reads what the mission is about before it begins.
 let mut editor=options.edit.then(||Editor::new(&loader.root,map_path,&map,bytes));
 let mut fresh=!options.background&&!options.serve&&!options.edit&&!taken_up&&scripts.as_mut().is_some_and(|scripts|scripts.stage().briefing.is_some());
 let (mut paused,mut noted,mut awards,mut following)=(fresh,false,Vec::new(),None);
 // Whether the campaign is won as a whole, and whether the player knows of the vehicles that are new here.
 let (mut ended,mut introduced)=(false,taken_up||options.edit||new.is_empty());
 // The films on textures of the map, each with its name and the second of the game this round of it began at.
 let mut reels:HashMap<String,(String,f64,f64,Option<Reel>)>=HashMap::new();
 // The film that has the window to itself. The one of the mission comes before its briefing.
 let mut theatre:Option<Theatre>=None;
 if fresh{if let Some(scripts)=&mut scripts{scripts.stage().cinema.extend(assets::mission(&loader.root,&name).and_then(|mission|mission.video));}}
 let mut settings=options.settings;
 if !fresh&&!taken_up{if let Some(scripts)=&mut scripts{scripts.stage().hush();}}
 let map_path=map_path.to_path_buf();
 event_loop.set_control_flow(ControlFlow::Poll);
 let serve=options.serve;
 let mut looked=0;
 // Whether a host that was lost is there again.
 let mut seeking:Option<std::sync::mpsc::Receiver<Result<(),String>>>=None;
 let addresses=coop::addresses();
 let mut hidden=held_back.map(Held::loaded).transpose()?;
 event_loop.run(move |event,target|{
 if let Some(menu)=&mut hidden {
  match menu.wanted() {
   None=>if matches!(event,Event::AboutToWait){thread::sleep(HELD);},
   Some(false)=>target.exit(),
   Some(true)=>{
    window.set_fullscreen(fullscreen.clone());
    window.set_visible(true);
    if !options.background{window.focus_window();}
    (started,last_frame,fps_since)=(Instant::now(),Instant::now(),Instant::now());
    hidden=None;
   },
  }
  return;
 }
 match if serve&&matches!(event,Event::AboutToWait) {
  // A window nobody sees is never asked to draw itself.
  thread::sleep(SERVED);
  Event::WindowEvent{window_id:window.id(),event:WindowEvent::RedrawRequested}
 }else{event} {
  Event::WindowEvent{window_id,event} if window_id==window.id()=>{
   // The interface sees every event first; what its windows use must not reach the map below them.
   // Tab would have the interface go from button to button, which the space bar then presses.
   let tab=matches!(&event,WindowEvent::KeyboardInput{event,..} if event.physical_key==PhysicalKey::Code(KeyCode::Tab))&&!overlay.context.wants_keyboard_input();
   let used=!tab&&overlay.takes(&window,&event)||matches!(event,WindowEvent::MouseInput{..})&&{let scale=overlay.context.pixels_per_point();hud.skin.holds(egui::pos2(cursor.0 as f32/scale,cursor.1 as f32/scale))};
   if let WindowEvent::MouseInput{state,button,..}=event{if state==ElementState::Released{clicked.remove(&button);}else if !used{clicked.insert(button);}}
   match event {
    WindowEvent::CloseRequested=>target.exit(),
    WindowEvent::Resized(size)=>renderer.resize(size.width,size.height),
    WindowEvent::KeyboardInput{event,is_synthetic,..}=>if let PhysicalKey::Code(code)=event.physical_key {
     if theatre.is_some() {
      if !is_synthetic&&Theatre::skips(&event){theatre=None;}
      return;
     }
     // Keys already down when the window gains focus belong to another program.
     if event.state==ElementState::Pressed{if !is_synthetic&&!used{held.insert(code);}}else{held.remove(&code);}
     let pressed=event.state==ElementState::Pressed&&!is_synthetic&&!used;
     if pressed&&code==KeyCode::KeyT&&(joined.is_some()||host.as_ref().is_some_and(|host|!host.names().is_empty())){hud.chat=Some(String::new());held.clear();}
     if pressed&&code==KeyCode::F8 {
      settings.modern=!settings.modern;
      messages.push((if settings.modern{"Neue Grafik mit Schatten"}else{"Originalgrafik"}.into(),0.0));
      if let Err(error)=settings.save(){problem=Some(format!("Die Einstellungen lassen sich nicht merken ({error})."));}
     }
     if let Some((editor,scripts))=editor.as_mut().zip(scripts.as_mut()) {
      let either=|a,b|held.contains(&a)||held.contains(&b);
      let (control,shift)=(either(KeyCode::ControlLeft,KeyCode::ControlRight),either(KeyCode::ShiftLeft,KeyCode::ShiftRight));
      // The letter moves the camera only by itself.
      if pressed&&editor.key(scripts.stage(),&map,code,control,shift)&&control{held.remove(&code);}
      return;
     }
     let closes=pressed&&code==KeyCode::Escape&&hud.dismiss();
     if pressed&&code==KeyCode::Escape&&!paused&&!closes{hud.menu(scripts.as_mut().is_some_and(|scripts|scripts.outcome.is_none()&&{let play=&scripts.stage().freeplay;play.runs&&play.city.is_none()}));}
     if pressed&&!closes&&matches!(code,KeyCode::Escape|KeyCode::KeyP){resume(&mut paused,&mut fresh,&mut scripts);}
     if pressed&&code==KeyCode::Tab{if fresh{resume(&mut paused,&mut fresh,&mut scripts);}else{hud.control.toggle();}}
     // The manual has the police before the ambulances, the bar after them.
     if let Some(fleet)=[KeyCode::F1,KeyCode::F3,KeyCode::F2,KeyCode::F4].iter().position(|&key|pressed&&key==code).filter(|fleet|!shut(&mut scripts,&format!("list:{fleet}"))){hud.list_fleet(fleet);}
     if let Some(fast)=[KeyCode::Numpad1,KeyCode::Numpad2,KeyCode::Numpad3].iter().position(|&key|pressed&&key==code){pace=Some(fast as u8+1);}
     // N goes through all of the player's, the space bar through those with nothing to do.
     let rests=matches!(code,KeyCode::Space|KeyCode::KeyM);
     if pressed&&(rests||code==KeyCode::KeyN)&&!shut(&mut scripts,"pick") {
      let now=person.or(selected.and_then(|i|vehicles[i].thing));
      let drives=|id:u64|vehicles.iter().any(|v|v.thing==Some(id)&&v.unit.moving());
      let all:Vec<(u64,[f64;3])>=scripts.as_mut().map_or(Vec::new(),|scripts|scripts.stage().things().filter(|thing|thing.unit()&&(!rests||thing.idle()&&!drives(thing.id))).map(|thing|(thing.id,thing.position)).collect());
      if let Some(&(id,at))=all.iter().find(|one|now.is_none_or(|now|one.0>now)).or(all.first()) {
       (selected,person)=pick(&vehicles,id);
       also.clear();
       if !shut(&mut scripts,"move"){camera.target=sight(&map,&grid,[at[0] as f32,at[1] as f32]);}
      }
      return;
     }
     // The keys the game has for it.
     if pressed&&code==KeyCode::F5&&joined.is_none(){messages.push((keep(&map_path,&chapter.map(menu::chapter).unwrap_or_default(),&scripts,&vehicles,&cars,&mut saved,&mut shot),0.0));}
     if let Some(last)=saved.first().filter(|_|pressed&&code==KeyCode::F9&&joined.is_none()&&!scripts.as_ref().is_some_and(Scripts::challenged)){match menu::take_up(&map_path,&last.file,host.as_ref()){Ok(())=>target.exit(),Err(error)=>messages.push((format!("Der Spielstand lässt sich nicht laden ({error})."),0.0))}}
     // A number key selects what scripts put on it, as AUBPlus puts its dispatch desks on 4 and 5.
     let digit=DIGITS.iter().position(|&key|key==code).filter(|_|pressed);
     if let Some((key,scripts))=digit.zip(scripts.as_mut()).filter(|_|held.contains(&KeyCode::ControlLeft)||held.contains(&KeyCode::ControlRight)) {
      let stage=scripts.stage();
      let who=stage.selected.clone();
      stage.gather(key as i64,who);
      return;
     }
     let mut grouped=digit.zip(scripts.as_mut()).map_or(Vec::new(),|(key,scripts)|scripts.stage().group(key as i64));
     if pressed&&code==KeyCode::Home {
      if let Some(at)=gathers{camera.target=sight(&map,&grid,at);}
      if let Some(scripts)=&mut scripts{scripts.went_home();}
     }
     if let Some(id)=grouped.pop(){(selected,person)=pick(&vehicles,id);also=grouped;}
     else if let Some(unit)=selected.filter(|_|pressed&&matches!(code,KeyCode::KeyH|KeyCode::Numpad0)){go_home(&mut joined,&mut scripts,&grid,&incidents,&mut vehicles,unit);}
    },
    WindowEvent::Focused(on)=>{focused=on;if !on{held.clear();clicked.clear();rotating=false;}},
    WindowEvent::CursorLeft{..}=>within=false,
    WindowEvent::MouseWheel{delta,..} if !used&&!shut(&mut scripts,"zoom")=>{
     let steps=match delta{MouseScrollDelta::LineDelta(_,y)=>y,MouseScrollDelta::PixelDelta(p)=>p.y as f32/40.0};
     camera.distance=(camera.distance*0.88f32.powf(steps)).clamp(150.0,30_000.0);
    },
    WindowEvent::MouseInput{state,button,..}=>{
     // Releases always count, so a drag that ends over a window does not keep turning the camera.
     // A window under the pointer takes the press even if the interface has not seen the pointer there yet.
     let scale=overlay.context.pixels_per_point();
     let over=overlay.context.layer_id_at(egui::pos2(cursor.0 as f32/scale,cursor.1 as f32/scale)).is_some_and(|layer|layer.order!=egui::Order::Background);
     let pressed=state==ElementState::Pressed&&!used&&!over;
     let (w,h)=renderer.size();
     let mut ray=camera.ray([(cursor.0/w as f64*2.0-1.0) as f32,(1.0-cursor.1/h as f64*2.0) as f32],renderer.aspect());
     // A right click on the overview map counts for the place it shows.
     let charted=hud.charted(&chart,[cursor.0 as f32/scale,cursor.1 as f32/scale]).filter(|_|over&&button==MouseButton::Right);
     if let Some([x,y])=charted{ray=([x,y,surface_z(&map,&grid,x,y)+SKY],[0.0,0.0,-1.0]);}
     let (origin,direction)=ray;
     if let Some((editor,scripts))=editor.as_mut().zip(scripts.as_mut()).filter(|_|button==MouseButton::Left) {
      if pressed{let height=|x:f32,y:f32|surface_z(&map,&grid,x,y);editor.press(scripts.stage(),&map,[cursor.0 as f32/scale,cursor.1 as f32/scale],(origin,direction),ground_hit(map.half_extent(),height,origin,direction),height);}
      else if state==ElementState::Released{editor.release(scripts.stage(),&map);}
      return;
     }
     match button {
      MouseButton::Left if pressed&&!shut(&mut scripts,"pick")=>{
       let mut free=|id:u64|scripts.as_mut().is_none_or(|scripts|scripts.stage().thing(id).is_none_or(|thing|thing.selectable)&&!scripts.stage().roofed(id));
       let vehicle=vehicles.iter().enumerate().filter(|(_,v)|v.own&&v.thing.is_none_or(&mut free)).filter_map(|(i,v)|v.unit.hit(origin,direction).map(|t|(t,i))).min_by(|a,b|a.0.total_cmp(&b.0));
       let figure=figures.iter().filter(|f|free(f.thing)).filter_map(|f|f.unit.hit(origin,direction).map(|t|(t,f.thing))).collect::<Vec<_>>().into_iter()
        .chain(bystanders(scripts.as_mut(),&placed,origin,direction).into_iter().filter(|hit|scripts.as_mut().is_some_and(|scripts|scripts.stage().unit(hit.1)))).min_by(|a,b|a.0.total_cmp(&b.0));
       // A person goes before a vehicle, which leaves plenty of itself to click on: of who gets out on the far side only the head shows.
       let new=figure.map_or((vehicle.map(|(_,i)|i),None),|(_,id)|(None,Some(id)));
       let id_of=|(selected,person):(Option<usize>,Option<u64>)|person.or_else(||vehicles[selected?].thing);
       if let Some((scripts,id))=scripts.as_mut().zip(new.1.filter(|id|placed.contains_key(id))){scripts.stage().changes.push(Change::Child(id));}
       // With Ctrl held the click adds one to those that are selected, or takes it out again.
       if held.contains(&KeyCode::ControlLeft)||held.contains(&KeyCode::ControlRight) {
        if let Some(id)=id_of(new) {
         if let Some(at)=also.iter().position(|&other|other==id){also.remove(at);}
         else if id_of((selected,person))==Some(id){(selected,person)=also.pop().map_or((None,None),|id|pick(&vehicles,id));}
         else{also.extend(id_of((selected,person)));(selected,person)=new;}
        }
       }else{(selected,person)=new;also.clear();}
      },
      MouseButton::Right=>{
       // A right click is an order to the selected vehicle or person; dragging with the button held turns the camera.
       if pressed||charted.is_some()&&state==ElementState::Pressed{right_press=Some(cursor);}
       else if let Some(start)=right_press.take() {
        let sight=Sight{map:&map,grid:&grid,vehicles:&vehicles,figures:&figures,placed:&placed,props:&props,selected,person};
        let goal=sight.goal(scripts.as_mut(),armed.as_deref(),origin,direction).filter(|_|(cursor.0-start.0).hypot(cursor.1-start.1)<5.0);
        if let Some(goal)=goal.filter(|goal|hud.aimed(&catalog).is_none_or(|(i,crew)|{
         // The click is for the vehicle that waits for its goal.
         let p=goal.at;
         if scripts.as_mut().is_none_or(|scripts|scripts.lets_send(p.map(f64::from))){hud.sent();called=Some((i,crew,[p[0],p[1]]));}
         false
        })) {
         let (p,other,ordered,command)=(goal.at,goal.other,sight.ordered(),armed.take());
         // Water goes on to the next fire without another click on the button. A click on the bare ground ends that.
         armed=command.clone().filter(|command|(other.is_some()||!goal.vehicles.is_empty())&&scripts.as_ref().is_some_and(|scripts|scripts.stays(command)));
         // The others that are selected get the same order.
         let everyone:Vec<u64>=also.iter().copied().chain(ordered.map(|(id,_)|id)).collect();
         match (&mut joined,&mut scripts) {
          // shortcut: the host picks what a plain click means, so after one a guest keeps his selection; have the host say which command it was.
          (Some(joined),scripts)=>{
           if command.as_ref().zip(scripts.as_ref()).is_some_and(|(command,scripts)|armed.is_none()&&scripts.frees(command)){also.clear();(selected,person)=(None,None);}
           joined.ask(&Wish::Click{who:everyone,command,vehicles:goal.vehicles.iter().map(|&(_,id)|id).collect(),other,at:p});
          },
          (None,Some(scripts)) if !everyone.is_empty()=>problem=obey(scripts,&grid,&incidents,&mut vehicles,&everyone,command.as_deref(),&goal),
          _=>if let Some(i)=selected{order(&grid,&incidents,&mut vehicles,i,[p[0],p[1]]);},
         }
        }
       }
       rotating=pressed;
      },
      MouseButton::Middle=>rotating=pressed,
      _=>{},
     }
    },
    WindowEvent::CursorMoved{position,..}=>{
     within=true;
     if rotating&&!shut(&mut scripts,"turn") {
      camera.yaw-=(position.x-cursor.0) as f32*0.005;
      camera.pitch=(camera.pitch+(position.y-cursor.1) as f32*0.005).clamp(0.2,1.5);
     }
     cursor=(position.x,position.y);
     if let Some((editor,scripts))=editor.as_mut().zip(scripts.as_mut()) {
      let (w,h)=renderer.size();
      let (origin,direction)=camera.ray([(cursor.0/w as f64*2.0-1.0) as f32,(1.0-cursor.1/h as f64*2.0) as f32],renderer.aspect());
      let height=|x:f32,y:f32|surface_z(&map,&grid,x,y);
      editor.drag(scripts.stage(),ground_hit(map.half_extent(),height,origin,direction),height);
     }
    },
    WindowEvent::RedrawRequested=>{
     let dt=last_frame.elapsed().as_secs_f32().min(0.1);last_frame=Instant::now();
     let view_proj=camera.view_proj(renderer.aspect());
     for sway in &mut loader.sways{sway.blow(&mut renderer,view_proj,dt);}
     let down=|keys:&[KeyCode]|keys.iter().any(|k|held.contains(k)) as i32 as f32;
     let (wide,high)=renderer.size();
     let roams=!paused||settings.level==Level::Easy;
     let edge=if focused&&within&&roams{[cursor.0,f64::from(wide)-1.0-cursor.0,cursor.1,f64::from(high)-1.0-cursor.1].map(|far|(far<EDGE) as i32 as f32)}else{[0.0;4]};
     let steers=[!shut(&mut scripts,"move"),!shut(&mut scripts,"turn"),!shut(&mut scripts,"zoom")].map(|free|free as i32 as f32);
     let ahead=(down(&[KeyCode::KeyW,KeyCode::ArrowUp]).max(edge[2])-down(&[KeyCode::KeyS,KeyCode::ArrowDown]).max(edge[3]))*steers[0];
     let side=(down(&[KeyCode::KeyD,KeyCode::ArrowRight]).max(edge[1])-down(&[KeyCode::KeyA,KeyCode::ArrowLeft]).max(edge[0]))*steers[0];
     camera.yaw+=(down(&[KeyCode::KeyE])-down(&[KeyCode::KeyQ]))*1.5*dt*steers[1];
     camera.distance=(camera.distance*((down(&[KeyCode::NumpadSubtract])-down(&[KeyCode::NumpadAdd]))*1.2*dt*steers[2]).exp()).clamp(150.0,30_000.0);
     let (forward,right)=camera.ground_axes();
     let speed=camera.distance*1.2*dt*settings.scroll;
     let x=(camera.target[0]+(forward[0]*ahead+right[0]*side)*speed).clamp(bounds[0][0],bounds[1][0]);
     let y=(camera.target[1]+(forward[1]*ahead+right[1]*side)*speed).clamp(bounds[0][1],bounds[1][1]);
     camera.target=sight(&map,&grid,[x,y]);
     if roams||editor.is_some(){still=None;}else{camera=*still.get_or_insert(camera);}
     if theatre.as_mut().is_some_and(|theatre|!theatre.follow()){theatre=None;}
     // What a script has the player read stops the game, after the film before it.
     if !options.background&&!options.serve&&scripts.as_mut().is_some_and(|scripts|std::mem::take(&mut scripts.stage().recap)){(paused,fresh)=(true,true);}
     if !introduced&&!fresh&&theatre.is_none() {
      introduced=true;
      let names:Vec<&str>=catalog.iter().filter(|unit|new.contains(&unit.name)).map(|unit|short(&unit.label)).collect();
      if settings.news&&!names.is_empty(){messages.push((format!("Neu verfügbar: {}",names.join(", ")),0.0));}
     }
     while let Some(file)=scripts.as_mut().filter(|_|theatre.is_none()).and_then(|scripts|scripts.stage().cinema.pop_front()) {
      theatre=assets::resolve_game_ref(&loader.root,&file).and_then(|path|Theatre::open(&path,&overlay.context,speaker.as_ref().map(|speaker|speaker.device.mixer()),settings.films));
     }
     // The world stands still in the editor, but not who works in it.
     let real=dt;
     // Slow motion is for the world and not for the player: the missions reckon their timers in it.
     // With others in the game nobody decides for them how fast it runs.
     let alone=joined.is_none()&&host.as_ref().is_none_or(|host|host.names().is_empty());
     // The training goes on while its pupil looks for the vehicle it speaks of.
     let chooses=alone&&settings.level!=Level::Hard&&hud.lists()&&scripts.as_mut().is_some_and(|scripts|!scripts.stage().desk.teaches);
     let waits=paused||chooses||theatre.is_some()||editor.is_some()||host.as_ref().is_some_and(|host|!host.started||serve&&host.names().is_empty());
     let dt=if joined.as_ref().map_or(waits,|joined|joined.held){0.0}else{scripts.as_mut().map_or(dt,|scripts|(dt*scripts.stage().film.pace() as f32*if alone{f32::from(haste)}else{1.0}).min(0.1))};
     let mut summons:Vec<Called>=Vec::new();
     if let Some(scripts)=&mut scripts {
      let mut said=Vec::new();
      if let Some(joined)=joined.as_mut().filter(|joined|!joined.lost){if let Err(error)=joined.follow(scripts,&mut said,dt){(joined.lost,joined.held,joined.room.started)=(true,true,true);if joined.expelled{problem=Some(error);}else{seeking=Some(joined.seek(&map_path));problem=Some(format!("Die Verbindung zum Gastgeber ist abgerissen ({error}). Ich suche ihn wieder."));}}}
      if let Some(host)=&mut host {
       let wishes=host.wishes(scripts,&mut said);
       summons=grant(scripts,&grid,&incidents,&mut vehicles,&catalog,host,wishes,&mut said);
       for text in &said{host.say(text);}
      }
      talk.extend(said.iter().cloned());
      messages.extend(said.into_iter().map(|text|(text,0.0)));
      for v in vehicles.iter_mut().filter(|_|joined.is_none()&&editor.is_none()) {
       let Some(id)=v.thing else{continue};
       scripts.stage().place(id,v.unit.position.map(f64::from),v.unit.rotation().map(f64::from));
       let thing=scripts.stage().thing(id);
       v.line=thing.and_then(Thing::line);
       let passes=thing.is_some_and(Thing::passes).then(||scripts.stage().goal(id)).flatten();
       let there=!v.unit.moving()||passes.is_some_and(|to|(to[0] as f32-v.unit.position[0]).hypot(to[1] as f32-v.unit.position[1])<ROUNDED);
       if v.sent&&there&&scripts.stage().arrived(id){v.sent=false;}
      }
      // A script that heard of a vehicle that came may have selected it since.
      if scripts.stage().selected!=marked {
       also=scripts.stage().selected.clone();
       (selected,person)=also.pop().map_or((None,None),|id|pick(&vehicles,id));
      }
      // Who was called by somebody else obeys only him.
      theirs=match (&joined,&host){(Some(joined),_)=>joined.others.clone(),(None,Some(host))=>host.others(0),_=>BTreeMap::new()};
      if !theirs.is_empty() {
       let taken=person.or(selected.and_then(|i|vehicles[i].thing)).and_then(|id|theirs.get(&id));
       if let Some(owner)=taken{problem=Some(format!("Gehört {owner}."));(selected,person)=(None,None);}
       also.retain(|id|!theirs.contains_key(id));
       if person.is_none()&&selected.is_none(){(selected,person)=also.pop().map_or((None,None),|id|pick(&vehicles,id));}
      }
      // A person is selected while it stands in the world; other things of scripts, such as a hidden dispatch desk, while they exist.
      person=person.filter(|id|figures.iter().any(|f|f.thing==*id)||placed.contains_key(id)||scripts.stage().thing(*id).is_some_and(|thing|thing.kind!=scripts::PERSON));
      let chosen=person.or(selected.and_then(|i|vehicles[i].thing));
      also.retain(|&id|Some(id)!=chosen&&scripts.stage().thing(id).is_some_and(|thing|thing.visible()&&!thing.seated()));
      let all:Vec<u64>=also.iter().copied().chain(chosen).collect();
      scripts.stage().select(&all);
      scripts.stage().desk.armed=armed.clone().unwrap_or_default();
      scripts.stage().keys=KEYS.iter().filter(|(_,key)|held.contains(key)).map(|&(call,_)|call).chain(BUTTONS.iter().filter(|(_,button)|clicked.contains(button)).map(|&(call,_)|call)).collect();
      scripts.stage().mouse=[cursor.0,cursor.1];
      if !scripts.stage().film.steers(){scripts.stage().film.view=viewed(&camera);}
      if let Some(joined)=&mut joined{joined.choose(&all);}else if editor.is_none(){
       if joined.is_none(){scripts.stage().freeplay.level=settings.level;}
       scripts.update();
       scripts.step(dt);
      }
      let stage=scripts.stage();
      if stage.film.steers(){camera=orbit(&map,&grid,&stage.film.seen(stage.seconds()));}
      for span in scripts.stage().spans.iter().filter(|span|span.done()) {
       if !bridges.contains(&span.place.id){bridges.push(span.place.id);for grid in [&mut grid,&mut covers.bare]{open_bridge(grid,&map,&span.place);}decks.push((deck(&span.place),surface_z(&map,&grid,span.place.position[0],span.place.position[1])));for p in crossing(&span.place){feet.set(p,false);}feet.join();}
      }
      // Scripts select and deselect too: AUBPlus selects the object that starts the shift.
      if scripts.stage().selected!=all {
       also=scripts.stage().selected.clone();
       (selected,person)=also.pop().map_or((None,None),|id|pick(&vehicles,id));
      }
      marked=scripts.stage().selected.clone();
      if let Some(speaker)=&mut speaker{
       // The briefing is spoken before the game begins.
       speaker.follow(scripts.stage(),camera.eye(),camera.ground_axes().1,[camera.target[0],camera.target[1]],theatre.is_some()||paused&&!fresh);
       let stage=scripts.stage();
       speaker.jukebox.follow(&mut stage.music,stage.root.as_deref(),speaker.device.mixer(),if theatre.is_some(){0.0}else{speaker.volume*speaker.music},dt);
      }
      pointed+=dt;
      if pointed>POINTING {
       pointed=0.0;
       pointing=if !within||rotating||paused||theatre.is_some(){None}else if hud.aimed(&catalog).is_some(){Some("send".into())}else{
        let (w,h)=renderer.size();
        let (origin,direction)=camera.ray([(cursor.0/w as f64*2.0-1.0) as f32,(1.0-cursor.1/h as f64*2.0) as f32],renderer.aspect());
        let sight=Sight{map:&map,grid:&grid,vehicles:&vehicles,figures:&figures,placed:&placed,props:&props,selected,person};
        sight.ordered().and_then(|_|sight.goal(Some(&mut *scripts),armed.as_deref(),origin,direction)).and_then(|goal|pointer(scripts,&sight,&goal,armed.as_deref()))
       };
       if let Some(name)=&pointing {
        if !pointers.contains_key(name) {
         let picture=assets::resolve_game_ref(&loader.root,&format!("UI/Game/Icons/Cursor/{name}.dds")).and_then(|path|chart::load(&overlay.context,&path));
         pointers.insert(name.clone(),picture);
        }
       }
      }
      sign_age+=dt;
      if sign_age>0.25{
       let chosen:Vec<u64>=also.iter().copied().chain(person).chain(selected.and_then(|i|vehicles[i].thing)).collect();
       (signs,sign_age)=(scripts.stage().signs(&chosen,&theirs),0.0);
      }
      if let Some(file)=scripts.stage().radar.clone().filter(|file|chart.other.as_ref()!=Some(file)){chart.swap(&overlay.context,&loader.root,&file);}
      offer_age+=dt;
      if chosen!=offered{armed=None;scripts.stage().desk.gear=false;}
      if chosen!=offered||offer_age>0.5 {
       (offered,offer_age)=(chosen,0.0);
       offers=match &joined {
        Some(joined)=>if joined.offers.0==all{joined.offers.1.clone()}else{Vec::new()},
        None=>scripts.shared(&all),
       };
       offers=scripts.buttons(std::mem::take(&mut offers));
       for (name,_) in &offers {
        if faces.contains_key(name){continue;}
        let picture=scripts.picture(name).map(|path|path.to_string_lossy().into_owned());
        faces.insert(name.clone(),(scripts.title(name),picture));
       }
      }
      for line in scripts.stage().log.drain(..){println!("script: {line}");}
      scripts.stage().reading=!messages.is_empty();
      for text in scripts.stage().messages.drain(..){if let Some(host)=&mut host{host.say(&text);}messages.push((text,0.0));}
      if let Some(map)=scripts.stage().onward.take() {
       // shortcut: others would be left behind, have them follow once a mod does this in a shared game.
       if host.is_some(){problem=Some("Die Karte lässt sich nur wechseln, solange niemand mitspielt.".into());}
       else{match menu::open(Some(&map)){Ok(())=>target.exit(),Err(error)=>problem=Some(format!("Die Karte lässt sich nicht öffnen ({error})."))}}
      }
      for problem in std::mem::take(&mut scripts.problems){if reported.insert(problem.clone()){eprintln!("script problem: {problem}");}}
      let changes_since=Instant::now();
      let changes=std::mem::take(&mut scripts.stage().changes);
      if let Some(host)=&mut host{host.hear(&changes);}
      for change in std::mem::take(&mut waiting).into_iter().chain(changes) {
       if change==Change::Water {
        let stage=scripts.stage();
        let there:Vec<Liquid>=waters.iter().filter(|liquid|stage.flows(&liquid.name)).cloned().collect();
        if there==map.liquids{continue;}
        map.liquids=there;
        for (name,sheet) in &sheets{renderer.set_instance(*sheet,0,if stage.flows(name){SHEET}else{NOWHERE});}
        rise(&mut grid,&map,&mut covers);
        for p in soaked(&covers.things,&map){feet.set(p,true);}
        feet.join();
        continue;
       }
       let (Change::Created(id)|Change::Moved(id)|Change::Child(id)|Change::Hidden(id)|Change::Deleted(id)|Change::Sent(id)|Change::Ground(id))=change else{continue};
       if let Change::Ground(_)=change {
        if let Some(area)=scripts.stage().areas.iter().find(|area|u64::from(area.id)==id){
         for grid in [&mut grid,&mut covers.bare]{reshape(grid,area,&grounds);}
         let shut=grounds.afoot(area);
         for p in ground_of(&grid,area).into_iter().filter(|&p|!bridged(&grid,area,p)){if shut{feet.set(p,true);}else if !self::wet(&grid,&map,p){covers.walkable(&mut feet,p);}}
         // All ways are joined anew only where one may have been cut, as that takes a tenth of a second.
         if shut{feet.join();}
        }
        continue;
       }
       if scripts.stage().thing(id).is_some_and(|thing|thing.passable)&&covers.holds(id){lift(&mut covers,id,&mut grid,&mut feet,&map);}
       // A vehicle of the map is scenery until it drives or the player has it.
       let drives=matches!(change,Change::Sent(_))&&scripts.stage().goal(id).is_some();
       let wakes=scripts.stage().thing(id).is_some_and(|thing|thing.kind==scripts::VEHICLE&&(drives||thing.yours()||joined.as_ref().is_some_and(|joined|joined.speed(id).is_some_and(|speed|speed>1.0))));
       if let Some((model,instance,_))=wakes.then(||placed.remove(&id)).flatten() {
        renderer.set_instance(model,instance,NOWHERE);
        lift(&mut covers,id,&mut grid,&mut feet,&map);
        waiting.push(Change::Created(id));
        if let Change::Sent(_)=change{waiting.push(change);}
        continue;
       }
       let seen=|thing:&&Thing|!thing.hidden&&!thing.seated()&&(!thing.carried()||thing.shouldered().is_some());
       // A person of the map stands there as scenery until scripts do something with it. From then on it is one of
       // theirs, which lies down, walks and is carried.
       let person=scripts.stage().thing(id).is_some_and(|thing|thing.kind==scripts::PERSON)||figures.iter().any(|f|f.thing==id);
       if let Some(&(model,instance,_))=placed.get(&id).filter(|_|person) {
        renderer.set_instance(model,instance,NOWHERE);
        if !figures.iter().any(|f|f.thing==id){stand(&mut renderer,&mut loader,&mut looks,&mut figures,id,scripts.stage().thing(id).filter(seen),|x,y,z|standing(&map,&grid,x,y,z));}
       }
       if let Change::Sent(_)=change {
        // It sets off once it is there.
        if waiting.contains(&Change::Created(id)){
         if !waiting.contains(&change){waiting.push(change);}
         continue;
        }
        let goal=scripts.stage().goal(id).map(|to|[to[0] as f32,to[1] as f32]);
        match (vehicles.iter().position(|v|v.thing==Some(id)),figures.iter_mut().find(|f|f.thing==id),goal) {
         (Some(i),_,Some(to))=>{
          // The lines of a map are drawn to be driven as they are.
          let line=scripts.stage().thing(id).filter(|thing|thing.line().is_some()).map(|thing|(thing.way(),thing.on_rails()));
          if let Some((line,rails))=line{vehicles[i].unit.set_off(line,rails);}else{
           let spikes=if scripts.stage().thing(id).is_some_and(Thing::yours){scripts.stage().spikes(f64::from(nav::CELL))}else{Vec::new()};
           order(&skirting(&grid,&spikes),&incidents,&mut vehicles,i,to);
          }
          vehicles[i].sent=true;
         },
         (Some(i),_,None)=>vehicles[i].unit.send(Vec::new()),
         (None,Some(f),_)=>{
          let goal=scripts.stage().goal(id);
          let line=scripts.stage().thing(id).filter(|thing|goal.is_some()&&thing.line().is_some()).map(Thing::way);
          f.unit.send(line.unwrap_or_else(||goal.map_or(Vec::new(),|goal|{
           let (from,to)=(f.unit.place(),[goal[0] as f32,goal[1] as f32]);
           // shortcut: up on something a person that finds no way walks straight, over its edge too, and by the door of a house as the crow flies; let it stay once no mission needs it down.
           let raised=f.unit.position[2]>grid.entry(from,surface_z(&map,&grid,from[0],from[1]))+nav::STEP;
           let doors=if raised{scripts.stage().doors(f.unit.position.map(f64::from),goal).iter().chain([&goal]).map(|stop|[stop[0] as f32,stop[1] as f32]).collect()}else{Vec::new()};
           if doors.len()>1{return doors;}
           let high=raised.then(||grid.high_path(from,f.unit.position[2],to,|p|surface_z(&map,&grid,p[0],p[1]))).flatten();
           match high {
            Some((way,true))=>way,
            Some((mut way,false))=>{let below=*way.last().unwrap_or(&from);way.extend(on_foot(feet.path(below,to).unwrap_or_default(),below,to));way},
            None if raised=>doors,
            None=>on_foot(feet.path(from,to).unwrap_or_default(),from,to),
           }
          })));
          f.sent=true;
         },
         // What the world does not show, such as a person in a vehicle, counts as there at once.
         (None,None,_)=>{scripts.stage().arrived(id);},
        }
        continue;
       }
       // The traffic is the world's own to draw.
       if cars.iter().any(|car|car.thing==Some(id)){continue;}
       let thing=scripts.stage().thing(id);
       // An object of the map is drawn or not; a vehicle scripts created is in the world while it can be seen.
       if let Some(&(model,instance,transform))=placed.get(&id).filter(|_|!person) {
        // A gate of the map that scripts opened and a tree that burnt down show as another model, in the place of their own.
        let shown=thing.filter(|thing|thing.visible());
        if covers.holds(id)&&shown.is_none_or(|thing|(0..3).any(|i|(thing.position[i] as f32-transform[3][i]).abs()>nav::STEP)){lift(&mut covers,id,&mut grid,&mut feet,&map);}
        // Scripts move some of them too, a crane for one.
        let transform=shown.map_or(transform,|thing|model_matrix(thing.position.map(|v|v as f32),&thing.rotation.map(|v|v as f32)));
        // A house that can be entered keeps its model, which its ceiling comes off.
        let posed=shown.filter(|thing|changed(&mut renderer,&mut loader,&mut kinds,&mut swings,thing).is_some()||!lids.contains_key(&id)&&!loader.off(thing).is_empty());
        put(&mut renderer,&mut loader,&mut kinds,&mut swings,&mut props,id,posed);
        let stands_in=props.iter().any(|p|p.thing==id);
        renderer.set_instance(model,instance,if shown.is_some()&&!stands_in{transform}else{NOWHERE});
        let shows=shown.map_or(signals::DARK,|thing|thing.signal);
        for &(kind,model,slot) in lights.get(&id).into_iter().flatten(){renderer.set_instance(model,slot,if kind==shows&&!stands_in{transform}else{NOWHERE});}
        if let Some(&(lit,slot))=shining.get(&id){renderer.set_instance(lit,slot,if shown.is_some()&&!stands_in{transform}else{NOWHERE});}
        if let Some(&(lid,slot))=lids.get(&id){renderer.set_instance(lid,slot,if shown.is_some()&&!stands_in&&!open.contains(&id){transform}else{NOWHERE});}
        continue;
       }
       if thing.is_some_and(|thing|thing.kind==scripts::PERSON)||figures.iter().any(|f|f.thing==id) {
        let dives=scripts.stage().dives(id);
        let thing=scripts.stage().thing(id);
        let walked=stand(&mut renderer,&mut loader,&mut looks,&mut figures,id,thing.filter(seen),|x,y,z|{
         let feet=standing(&map,&grid,x,y,z);
         if dives{feet.max(surface_z(&map,grid.under(true),x,y))}else{feet}
        });
        if walked{scripts.stage().arrived(id);}
        continue;
       }
       if thing.is_some_and(|thing|matches!(thing.kind,scripts::OBJECT|scripts::HOUSE|scripts::OPEN_HOUSE))||props.iter().any(|p|p.thing==id) {
        put(&mut renderer,&mut loader,&mut kinds,&mut swings,&mut props,id,thing.filter(|thing|thing.visible()&&!thing.covers().is_some_and(|house|open.contains(&house))));
        continue;
       }
       let wanted=thing.filter(|thing|thing.kind==scripts::VEHICLE&&thing.visible());
       match (vehicles.iter().position(|v|v.thing==Some(id)),wanted) {
        (Some(i),None)=>{
         vehicles[i].remove(&mut renderer);
         vehicles.remove(i);
         selected=selected.filter(|&s|s!=i).map(|s|if s>i{s-1}else{s});
        },
        (Some(i),Some(thing))=>{
         let ground=vehicles[i].ground(&grid);
         vehicles[i].follow(thing,matches!(change,Change::Moved(_)),|x,y|surface_z(&map,ground,x,y));
         vehicles[i].show(&mut renderer);
         vehicles[i].own=scripts.stage().unit(id);
        },
        (None,Some(thing))=>{
         // A prototype that cannot be built is tried once, not at every change.
         if reported.contains(&thing.prototype){continue;}
         if !loader.prepared(&thing.prototype)||changes_since.elapsed()>BUILD_TIME {
          let later=Change::Created(id);
          if !waiting.contains(&later){waiting.push(later);}
          continue;
         }
         let mut title=scripts.stage().title(id);
         let Some(thing)=scripts.stage().thing(id) else{continue};
         // One the player had called before the game was saved comes back as what he called.
         let called=catalog.iter().find(|unit|(taken_up||landed)&&unit.name==thing.name&&unit.prototype.eq_ignore_ascii_case(&thing.prototype));
         if let Some(unit)=called{title=unit.name.clone();}
         let spec=assets::UnitSpec{name:title.clone(),group:String::new(),prototype:thing.prototype.clone(),..Default::default()};
         match spawn(&mut renderer,&mut loader,&map,&grid,&vehicles,&spec,[thing.position[0] as f32,thing.position[1] as f32],!landed||called.is_none()) {
          Ok(mut vehicle)=>{
           vehicle.thing=Some(id);
           // Vehicles of one name are told apart by a number, such as the four dispatch desks of AUBPlus.
           let same=vehicles.iter().filter(|v|v.thing.is_some()&&(v.name==title||v.name.starts_with(&format!("{title} (")))).count();
           if landed&&called.is_some(){vehicle.home=vehicle.unit.place();}
           else if let Some(home)=thing.home.filter(|_|called.is_some()){vehicle.home=[home[0] as f32,home[1] as f32];}
           else if same>0{vehicle.name=format!("{title} ({})",same+1);}
           // Several come out of a transport plane at the same place.
           let moved=vehicle.unit.position.map(f64::from);
           let turned=thing.rotation;
           if landed&&called.is_some(){scripts.stage().place(id,moved,turned);}
           let Some(thing)=scripts.stage().thing(id) else{continue};
           let ground=vehicle.ground(&grid);
           vehicle.follow(thing,true,|x,y|surface_z(&map,ground,x,y));
           vehicle.show(&mut renderer);
           vehicle.own=scripts.stage().unit(id);
           vehicles.push(vehicle);
          },
          Err(error)=>{eprintln!("script vehicle {}: {error}",thing.prototype);reported.insert(thing.prototype.clone());},
         }
        },
        (None,None)=>{},
       }
      }
      swing_on(&mut renderer,&kinds,&mut swings,dt);
      for vehicle in &mut vehicles {
       let Some(id)=vehicle.thing else{continue};
       let stage=scripts.stage();
       if let Some(thing)=stage.thing(id){vehicle.act(&mut renderer,&loader,thing,dt);}
       let slid=stage.thing(id).map_or(0.0,Thing::slid);
       if std::mem::replace(&mut vehicle.slid,slid)!=slid{vehicle.show(&mut renderer);}
       vehicle.brace(&mut renderer,stage.braced(id),dt);
       vehicle.whirl(&mut renderer,stage.thing(id).map_or(0.0,Thing::spin),dt);
       vehicle.move_doors(&mut renderer,&loader,|name,purpose|stage.door_open(id,name,purpose),dt);
       if stage.stands(id)||vehicle.ladder.is_some() {
        let ladder=stage.ladder(id).map(|(ladder,pose)|(ladder.clone(),pose));
        if ladder!=vehicle.ladder{vehicle.ladder=ladder;vehicle.show(&mut renderer);}
        if !stage.stands(id){vehicle.ladder=None;}
       }
      }
      let stage=scripts.stage();
      let strolls:Vec<usize>=(0..figures.len()).filter(|&i|stage.thing(figures[i].thing).is_some_and(|thing|thing.line().is_some()&&thing.visible()&&!thing.flees())).collect();
      // Whoever stands about is walked round too, but nobody makes way for those who lie there.
      let upright:Vec<usize>=(0..figures.len()).filter(|&i|stage.thing(figures[i].thing).is_some_and(Thing::upright)).collect();
      // The squad goes straight where it has work to do, and inside, where a wall may be next to it.
      let squad=upright.iter().copied().filter(|&i|figures[i].sent&&!strolls.contains(&i)&&stage.thing(figures[i].thing).is_some_and(|thing|thing.house().is_none()&&!thing.flees()));
      let asides:Vec<(usize,f32)>=strolls.iter().map(|&i|(i,true)).chain(squad.map(|i|(i,false))).map(|(i,strolls)|{
       let unit=&figures[i].unit;
       let ([x,y],to)=(unit.place(),unit.destination());
       if !strolls&&to.is_none_or(|to|(to[0]-x).hypot(to[1]-y)<KEEPS_ON){return (i,0.0);}
       let aside=dodge(unit,upright.iter().filter(|&&j|j!=i).map(|&j|&figures[j].unit));
       (i,if strolls||aside==0.0{aside}else{room(&feet.ground,unit,aside)})
      }).collect();
      for (i,aside) in asides.into_iter().filter(|_|joined.is_none()){figures[i].unit.aside=aside;}
      if joined.is_none() {
       let standing:Vec<&Unit>=vehicles.iter().filter(|v|!v.aloft&&!v.boat&&v.unit.speed.abs()<=STANDING_SPEED).map(|v|&v.unit).collect();
       looked=(looked+1)%LOOKS;
       for &i in upright.iter().filter(|&&i|i%LOOKS==looked) {
        let f=&mut figures[i];
        if f.sent&&f.unit.moving()&&stage.swims(f.thing).is_none()&&stage.thing(f.thing).is_some_and(|thing|thing.house().is_none()) {
         let left_out=f.unit.round(standing.iter().copied(),|p|feet.ground.is_free(p));
         if stage.thing(f.thing).is_some_and(Thing::passes){for _ in 0..left_out{stage.arrived(f.thing);}}
        }
       }
      }
      if !decks.is_empty()&&joined.is_none() {
       // Who swims passes below it.
       let (afoot,driving)=((0..figures.len()).filter(|&i|figures[i].sent&&stage.swims(figures[i].thing).is_none()).collect::<Vec<_>>(),(0..vehicles.len()).filter(|&i|!vehicles[i].aloft&&!vehicles[i].boat).collect::<Vec<_>>());
       let waits=queue(&decks,&afoot.iter().map(|&i|&figures[i].unit).chain(driving.iter().map(|&i|&vehicles[i].unit)).collect::<Vec<_>>());
       for (&i,&wait) in afoot.iter().zip(&waits){figures[i].unit.hold=wait;}
       turns=driving.into_iter().zip(waits.into_iter().skip(afoot.len())).filter(|turn|turn.1).map(|turn|turn.0).collect();
      }
      if let Some(joined)=&joined{imitate(&mut renderer,&mut vehicles,&mut figures,scripts.stage(),joined,dt);}
      walk_figures(&mut renderer,&mut loader,&mut looks,&mut figures,scripts.stage(),joined.is_some()||editor.is_some(),|x,y,z|footing(&map,&grid,x,y,z),|x,y|surface_z(&map,grid.under(true),x,y),dt);
      for door in &mut house_doors {
       let stage=scripts.stage();
       let Some(house)=stage.thing(door.house) else{door.swing(&mut renderer,None,false,dt);continue};
       let drawn=(house.visible()&&!props.iter().any(|p|p.thing==door.house)).then(||model_matrix(house.position.map(|v|v as f32),&house.rotation.map(|v|v as f32)));
       let hinge=transform_point(drawn.unwrap_or(NOWHERE),door.place.position);
       let open=stage.door_open(door.house,&door.place.name,door.place.purpose.into())
        ||figures.iter().any(|f|f.unit.moving()&&(f.unit.position[0]-hinge[0]).hypot(f.unit.position[1]-hinge[1])<DOORSTEP&&(f.unit.position[2]-hinge[2]).abs()<DOORSTEP&&stage.lets_through(door.house,f.thing));
       door.swing(&mut renderer,drawn,open,dt);
      }
      // The cover of a house is off while somebody of the squad is in it, so that the player sees them at work.
      let entered=scripts.stage().entered();
      for house in entered.symmetric_difference(&open) {
       let shown=scripts.stage().thing(*house).is_some_and(|thing|!thing.hidden)&&!entered.contains(house);
       if let (Some(&(lid,slot)),Some(&(_,_,transform)))=(lids.get(house),placed.get(house)){renderer.set_instance(lid,slot,if shown{transform}else{NOWHERE});}
       waiting.extend(scripts.stage().things().filter(|part|part.covers()==Some(*house)).map(|part|Change::Hidden(part.id)));
      }
      open=entered;
     }
     let on_road:Vec<&Unit>=cars.iter().filter(|c|c.vehicle.unit.moving()).map(|c|&c.vehicle.unit).collect();
     let tracks:Vec<(Quad,f32)>=vehicles.iter().map(|v|&v.unit).chain(on_road.iter().copied()).flat_map(Unit::track).collect();
     let rails:Vec<Quad>=scripts.as_mut().map(|scripts|scripts.stage().shut_crossings()).unwrap_or_default().into_iter().chain(tracks.iter().map(|track|track.0)).collect();
     // Only those who walk, as they are out of the way soon: who stands or lies there is often whom it was sent to.
     let walkers:Vec<[f32;3]>=figures.iter().filter(|f|f.unit.moving()).map(|f|f.unit.position).collect();
     if joined.is_none(){give_way(&grid,&mut vehicles,&on_road,&walkers,&rails,dt);}
     for &i in &turns{vehicles[i].unit.hold=true;}
     for v in vehicles.iter_mut().filter(|_|joined.is_none()) {
      if let Some(scripts)=scripts.as_mut().filter(|_|v.unit.moving()&&!v.boat&&!v.aloft){v.unit.pace=grounds.pace(&scripts.stage().areas,v.unit.place(),v.class);}
      let ground=v.ground(&grid);
      if v.unit.step(dt,|x,y|surface_z(&map,ground,x,y)){v.show(&mut renderer);}
     }
     let units:Vec<(Quad,f32)>=vehicles.iter().map(|v|(v.body(),v.unit.underside())).collect();
     let closed:Vec<Quad>=scripts.as_mut().map(|scripts|scripts.stage().areas.iter().filter_map(signals::closed).collect()).unwrap_or_default();
     let calls:Vec<(Vec<[f32;2]>,f32)>=vehicles.iter().filter(|v|v.unit.moving()&&!v.aloft&&!v.boat&&v.on(lamps::BEACON)).map(|v|(v.unit.ahead(ALARM.0),v.unit.side())).collect();
     let told:Vec<_>=scripts.as_mut().map(|scripts|{let stage=scripts.stage();cars.iter().map(|car|car.thing.and_then(|id|stage.directed(id))).collect()}).unwrap_or_default();
     // The cars the map begins with set off as soon as their files are read.
     let since=Instant::now();
     returning.retain(|(lane,prototype,at,heading)|{
      if reported.contains(prototype){return false;}
      if since.elapsed()>BUILD_TIME||!loader.prepared(prototype){return true;}
      let spec=assets::UnitSpec{name:String::new(),group:String::new(),prototype:prototype.clone(),..Default::default()};
      let place=[at[0],at[1]];
      match spawn(&mut renderer,&mut loader,&map,&grid,&[],&spec,place,true) {
       Ok(mut vehicle)=>{
        let unit=&mut vehicle.unit;
        (unit.position,unit.heading,unit.top_speed)=(*at,*heading,lanes[*lane].speed);
        unit.set_off(rest_of(&lanes[*lane].line,place).map(|(route,_)|route.to_vec()).unwrap_or_default(),scripts::runs_on_rails(prototype));
        cars.push(Car{vehicle,lane:*lane,prototype:prototype.clone(),rounds:Rounds::of(&loader.root,prototype),thing:None});
       },
       Err(error)=>{eprintln!("traffic {prototype}: {error}");reported.insert(prototype.clone());},
      }
      false
     });
     rolling.retain(|(id,prototype,lane)|{
      if reported.contains(prototype){return false;}
      if since.elapsed()>BUILD_TIME||!loader.prepared(prototype){return true;}
      let Some(&(model,instance,transform))=placed.get(id) else{return false};
      if scripts.as_mut().is_some_and(|scripts|!scripts.stage().join_traffic(*id)){return false;}
      let (at,turn)=([transform[3][0],transform[3][1]],transform[0][1].atan2(transform[0][0]));
      let spec=assets::UnitSpec{name:String::new(),group:String::new(),prototype:prototype.clone(),..Default::default()};
      match spawn(&mut renderer,&mut loader,&map,&grid,&[],&spec,at,true) {
       Ok(mut vehicle)=>{
        let unit=&mut vehicle.unit;
        (unit.position,unit.heading,unit.top_speed)=([at[0],at[1],lanes[*lane].drives_at(&map,&grid,at,transform[3][2])],turn,lanes[*lane].speed);
        unit.set_off(rest_of(&lanes[*lane].line,at).map(|(route,_)|route.to_vec()).unwrap_or_default(),scripts::runs_on_rails(prototype));
        lift(&mut covers,*id,&mut grid,&mut feet,&map);
        renderer.set_instance(model,instance,NOWHERE);
        placed.remove(id);
        cars.push(Car{vehicle,lane:*lane,prototype:prototype.clone(),rounds:Rounds::of(&loader.root,prototype),thing:scripts.is_some().then_some(*id)});
       },
       Err(error)=>{eprintln!("traffic {prototype}: {error}");reported.insert(prototype.clone());},
      }
      false
     });
     // shortcut: how long the cars of the game wait for somebody was not seen, and nobody waits for the cars; let persons look before they cross once they are seen to walk into them.
     let persons:Vec<[f32;3]>=scripts.as_mut().map(|scripts|scripts.stage().things().filter(|thing|thing.kind==scripts::PERSON&&thing.visible()&&!thing.seated()).map(|thing|thing.position.map(|v|v as f32)).collect()).unwrap_or_default();
     // One that a script keeps shut is never due.
     if let Some(scripts)=&mut scripts{for lane in lanes.iter_mut().filter(|lane|scripts.stage().rests(lane.number)){lane.due=2.0*dt;}}
     drive_traffic(&mut renderer,&mut loader,&map,&grid,&mut lanes,&mut cars,&units,&persons,&closed,&tracks,&calls,&told,&mut reported,dt);
     if let Some(scripts)=&mut scripts {
      scripts.stage().boarding=cars.iter().filter(|car|car.vehicle.unit.moving()&&car.vehicle.unit.speed<1.0).filter_map(|car|car.rounds.at()).collect();
      for car in report_traffic(scripts.stage(),&lanes,&mut cars){cars[car].vehicle.unit.send(Vec::new());cars[car].vehicle.remove(&mut renderer);}
     }
     if let Some((host,scripts))=host.as_mut().zip(scripts.as_mut()) {
      let posts=||vehicles.iter().filter_map(|v|Some(Post{thing:v.thing?,name:v.name.clone(),job:v.job,home:v.home,goal:v.unit.destination()})).collect();
      host.tick(scripts,posts,waits);
     }
     let parked:Vec<([f32;2],u8)>=vehicles.iter().filter(|v|!v.unit.moving()).map(|v|(v.post(),v.services)).collect();
     if let Some(scripts)=&mut scripts {
      let play=&scripts.stage().freeplay;
      (incidents,finished)=(play.incidents.clone(),play.finished);
     }
     game::attend(&mut incidents,&parked);
     // Those nearest to what the camera looks at come first, as there is only room for some.
     let mut spots=Vec::new();
     for car in cars.iter_mut().filter(|car|car.vehicle.unit.moving()){spots.extend(car.vehicle.flash(&mut renderer,&camera,started.elapsed().as_secs_f32()));}
     for v in vehicles.iter_mut() {
      if v.job.is_some_and(|job|incidents.iter().all(|i|i.position!=job)){v.job=None;}
      spots.extend(v.flash(&mut renderer,&camera,started.elapsed().as_secs_f32()));
     }
     let away=|spot:&Spot|(spot.origin[0]-camera.target[0]).hypot(spot.origin[1]-camera.target[1]);
     spots.sort_by(|a,b|away(a).total_cmp(&away(b)));
     renderer.spots=spots;
     if let Some(scripts)=&mut scripts {
      let ((right,up),eye,seconds)=(camera.screen_axes(),camera.eye(),started.elapsed().as_secs_f32());
      for blinker in &blinkers {
       let shown=scripts.stage().thing(blinker.thing).filter(|thing|blinker.on(thing,renderer.night)&&e4p_lights::preview_flash_on(seconds,blinker.flash[0],blinker.flash[1]));
       renderer.set_instance(blinker.model,blinker.slot,shown.map_or(NOWHERE,|thing|{
        let place=model_matrix(thing.position.map(|v|v as f32),&thing.rotation.map(|v|v as f32));
        blinker.glow.map_or(place,|(at,half)|{let [x,y,z,_]=transform_point(place,at);billboard([x,y,z],eye,right,up,half)})
       }));
      }
      let stage:&scripts::Stage=scripts.stage();
      for (seed,effect,at,turn,since) in stage.effects() {
       let (at,turn)=(at.map(|v|v as f32),turn.map(|v|v as f32));
       // The number of an effect begins with that of its thing.
       let faded=stage.thing(seed>>16).map_or(0.0,|thing|thing.faded) as f32;
       let drawn=|flight:Flight|{let mut particle=flight.drawn(eye,right,up);particle.tint[3]*=1.0-faded;particle};
       let trails:Vec<(Layer,String)>=loader.emitter(&mut renderer,effect).iter().filter_map(|(layer,..)|Some((layer.clone(),layer.trail.clone()?))).collect();
       for (layer,_,particles) in loader.emitter(&mut renderer,effect).iter_mut().filter(|layer|seen(&layer.0,settings.particles)){particles.extend(spray(layer,since as f32,seed,|_|at,&turn).map(drawn));}
       // shortcut: what a trail leaves behind has no trail of its own; the game has none that would.
       for (layer,trail) in &trails {
        for (i,flight) in spray(layer,since as f32,seed,|_|at,&turn).enumerate() {
         for (layer,_,particles) in loader.emitter(&mut renderer,trail).iter_mut().filter(|layer|seen(&layer.0,settings.particles)){particles.extend(spray(layer,flight.age,seed^(i as u64+1)<<40,|ago|flight.at(flight.age-ago),&turn).map(drawn));}
        }
       }
      }
      for (seed,(who,from,to,hose)) in scripts.stage().jets().into_iter().enumerate() {
       let to=[to[0] as f32,to[1] as f32,to[2] as f32+NOZZLE[1]];
       let from=vehicles.iter_mut().find(|v|v.thing==Some(who)).and_then(|v|v.aim(&mut renderer,to)).unwrap_or([from[0] as f32,from[1] as f32,from[2] as f32+NOZZLE[0]]);
       for (layer,_,particles) in loader.emitter(&mut renderer,JETS[usize::from(!hose)]) {
        let (layer,turn)=aimed(layer,from,to);
        particles.extend(spray(&layer,seconds,seed as u64,|_|from,&turn).map(|flight|flight.drawn(eye,right,up)));
       }
      }
      for (_,cloud,particles) in loader.emitters.values_mut().flatten() {
       // What is behind comes first, so that smoke in front covers it.
       let away=|particle:&Particle|{let [x,y,z,_]=particle.transform[3];(x-eye[0]).powi(2)+(y-eye[1]).powi(2)+(z-eye[2]).powi(2)};
       particles.sort_by(|a,b|away(b).total_cmp(&away(a)));
       renderer.set_cloud(*cloud,particles);
       particles.clear();
      }
     }

     if let Some(scripts)=&mut scripts {
      let (right,_)=camera.screen_axes();
      let stage=scripts.stage();
      let mut hanging:Vec<_>=vehicles.iter().filter(|vehicle|vehicle.thing.is_some_and(|id|stage.stands(id))).filter_map(Vehicle::rope).collect();
      hanging.extend(vehicles.iter().filter_map(|vehicle|Some((vehicle.reel(),stage.hook_end(vehicle.thing?)?.map(|v|v as f32)))));
      let litters:Vec<(bool,Mat4)>=vehicles.iter().filter_map(|vehicle|{
       let (full,mut at)=(stage.litter(vehicle.thing?)?,stage.hook_end(vehicle.thing?)?.map(|v|v as f32));
       at[2]-=scripts::LITTER as f32;
       Some((full,model_matrix(at,&vehicle.unit.rotation())))
      }).collect();
      for (full,path) in LITTERS.0.into_iter().enumerate() {
       let mut shown=litters.iter().filter(|litter|usize::from(litter.0)==full).map(|litter|litter.1);
       // Nothing is read for one that never hung on a rope.
       if litters.is_empty()&&!loader.tools.contains_key(path){continue;}
       let Some(model)=loader.tool(&mut renderer,path) else{continue};
       for slot in PROPS-LITTERS.1..PROPS{renderer.set_instance(model,slot as u32,shown.next().unwrap_or(NOWHERE));}
      }
      for (number,&model) in pools.iter().enumerate() {
       let mut lying=figures.iter().filter(|f|f.thing as usize%pools.len()==number&&stage.thing(f.thing).is_some_and(Thing::bleeds)).map(|f|{
        let ([x,y,z],(s,c))=(f.unit.position,(f.thing as f32).sin_cos());
        [[c*POOLS.1,s*POOLS.1,0.0,0.0],[-s*POOLS.1,c*POOLS.1,0.0,0.0],[0.0,0.0,1.0,0.0],[x,y,z+1.5,1.0]]
       });
       for slot in 0..POOLS.0{renderer.set_instance(model,slot as u32,lying.next().unwrap_or(NOWHERE));}
      }
      let mut hanging=hanging.into_iter();
      for i in 0..ROPES{renderer.set_instance(ropes,i as u32,hanging.next().map_or(NOWHERE,|(a,b)|strip(a,b,right.map(|v|v*ROPE))));}
      let bands=[scripts.stage().hoses()];
      if wet||bands.iter().any(|bands|!bands.is_empty()) {
       for ((model,half,lift),bands) in water.iter().zip(&bands) {
        for i in 0..BANDS {
         renderer.set_instance(*model,i as u32,bands.get(i).map_or(NOWHERE,|(a,b)|band([a[0] as f32,a[1] as f32,a[2] as f32+lift[0]],[b[0] as f32,b[1] as f32,b[2] as f32+lift[1]],*half)));
        }
       }
       wet=bands.iter().any(|bands|!bands.is_empty());
      }
     }

     if let Some(scripts)=&mut scripts {
      let stage=&*scripts.stage();
      screen=stage.speaker().map(|(voice,file,since)|{
       let mut screen=screen.take().filter(|screen|voice==*screen.as_ref().map_or_else(|lost|lost,Screen::voice)).unwrap_or_else(||
        stage.root.as_deref().and_then(|root|assets::resolve_game_ref(root,file)).and_then(|path|Screen::open(voice,&path,&overlay.context)).ok_or(voice));
       if let Ok(screen)=&mut screen{screen.follow(since);}
       screen
      });
     }
     if let Some(scripts)=&mut scripts {
      let stage=&*scripts.stage();
      let open=|film:&str|assets::resolve_game_ref(&loader.root,film).and_then(|path|Reel::open(&path));
      for (texture,(film,again,since)) in &stage.screens {
       let reel=reels.entry(texture.clone()).or_insert_with(||(String::new(),0.0,0.0,None));
       if (reel.0.as_str(),reel.1)!=(film.as_str(),*since){*reel=(film.clone(),*since,*since,open(film));}
       let (_,_,round,Some(playing))=reel else{continue};
       let (new,runs)=playing.follow(stage.seconds()-*round);
       if new {
        let worn=|key:&str|key.replace('\\',"/").to_lowercase();
        let file=assets::resolve_game_ref(&loader.root,texture).map(|path|worn(&path.to_string_lossy()));
        if let Some((_,&id))=loader.textures.iter().find(|(key,_)|Some(worn(key))==file) {
         if let Err(error)=renderer.replace_texture(id,playing.film.width as u32,playing.film.height as u32,&playing.film.rgba()){reported.insert(error);}
        }
       }
       if !runs&&*again{(reel.2,reel.3)=(stage.seconds(),open(film));}
      }
     }
     if let Some((joined,found))=joined.as_ref().zip(seeking.as_ref()).and_then(|(joined,seeking)|Some((joined,seeking.try_recv().ok()?))) {
      seeking=None;
      let view=[camera.target[0],camera.target[1],camera.distance,camera.yaw.to_degrees(),camera.pitch.to_degrees()];
      match found.and_then(|()|menu::join(&map_path,joined.host(),&joined.name,&joined.word,Some(view)).map_err(|error|error.to_string())) {
       Ok(())=>target.exit(),
       Err(error)=>problem=Some(format!("Der Gastgeber ist nicht wiederzufinden ({error}).")),
      }
     }
     // Whoever lost the game he had joined is to know that for good.
     if joined.as_ref().is_none_or(|joined|!joined.lost){messages.extend(problem.take().map(|text|(text,0.0)));}
     let chosen=person.or(selected.and_then(|i|vehicles[i].thing)).and_then(|id|scripts.as_mut()?.stage().chosen(id));
     // What is said stays to be read until it is over.
     // No time has passed for those that are new.
     for (text,age) in &mut messages{if *age==0.0{hud.control.say(text);*age=f32::MIN_POSITIVE;}}
     if screen.is_none(){for (_,age) in &mut messages{*age+=dt;}}
     messages.retain(|(_,age)|*age<MESSAGE_SECONDS);
     let first=messages.len().saturating_sub(MESSAGES);
     if let Some(scripts)=&mut scripts {
      let stage=scripts.stage();
      if stage.hint.as_ref().is_some_and(|hint|stage.seconds()-hint.1>HINT_SECONDS){stage.hint=None;}
      let since=stage.hint.as_ref().map(|hint|hint.1);
      if since!=hinted{if let Some((host,hint))=host.as_mut().zip(stage.hint.as_ref()){host.say(&hint.0);}}
      hinted=since;
     }
     let named=person.and_then(|id|scripts.as_mut()?.stage().thing(id).map(|thing|thing.kind==scripts::PERSON).map(|walks|(scripts.as_mut().map_or(String::new(),|scripts|scripts.stage().title(id)),walks)));
     if let Some(scripts)=&mut scripts{if std::mem::take(&mut scripts.stage().desk.close){hud.close();}}
     // Once the goals of the city are reached its next mission shows on the map of the region. What was reached is saved.
     if let Some(number)=chapter.filter(|_|following.is_none()&&scripts.as_mut().is_some_and(|scripts|scripts.stage().freeplay.city.as_ref().is_some_and(|city|city.done))) {
      (following,site)=(menu::map_of(&loader.root,number),assets::site(&loader.root,number));
     }
     let now=scripts.as_mut().map_or(0,|scripts|scripts.stage().reached());
     if let Some(number)=chapter.filter(|_|now>reached) {
      reached=now;
      let told=keep(&map_path,&menu::chapter(number),&scripts,&vehicles,&cars,&mut saved,&mut shot);
      messages.push((told,0.0));
     }
     let goals=scripts.as_mut().map(|scripts|scripts.stage().goals()).filter(|_|chapter.is_some());
     let (outcome,mission)=scripts.as_mut().map_or((None,None),|scripts|(scripts.outcome.clone(),Some(&*scripts.stage())));
     let labels:Vec<Option<String>>=vehicles.iter().map(|v|Some(format!("{} ({})",v.name,theirs.get(&v.thing?)?))).collect();
     if talk.len()>20{talk.drain(..talk.len()-20);}
     let room=match (&joined,&host){(Some(joined),_)=>Some(&joined.room).filter(|room|!room.seats.is_empty()).cloned(),(None,Some(host))=>(!host.started||!host.names().is_empty()).then(||host.room(0)),_=>None};
     let view=hud::View{room:room.as_ref(),talk:&talk,grant:mission.and_then(|stage|stage.freeplay.grant.as_deref()),joined:joined.is_some(),open:host.as_ref().map(|host|(&addresses[..],host.port,host.names())),chart:Some((&chart,&signs,chart::Look::of(&camera))),paused,fresh,new:&new,saved:&saved,settings,briefing:mission.and_then(|stage|stage.briefing.as_ref()).map(|(title,text)|(title.as_str(),text.as_str())),bars:mission.map_or(0.0,|stage|stage.film.bars(stage.seconds()) as f32),incidents:&incidents,objectives:mission.map_or(Vec::new(),|stage|stage.objectives.iter().map(|objective|(objective.text.as_str(),objective.done)).collect()),
      countdown:mission.and_then(|stage|Some((stage.countdown()?,stage.alarm))),tally:mission.and_then(|stage|stage.tally()),outcome:outcome.as_ref(),challenge:mission.map(|stage|&stage.freeplay).filter(|play|play.challenge).map(|play|(play.funds.as_ref().map_or(0,|funds|funds.points),play.played)),next:following.is_some(),awards:&awards,
      finished,selected,catalog:&catalog,funds:mission.and_then(|stage|stage.freeplay.funds.as_ref()),person:named.as_ref().map(|(name,walks)|(name.as_str(),*walks)),commands:&offers,armed:armed.as_deref(),
      faces:offers.iter().map(|(name,_)|faces.get(name).map_or((name.as_str(),None),|(title,picture)|(title.as_str(),picture.as_deref()))).collect(),
      chosen,hour:mission.map_or(crate::daylight::NOON,|stage|stage.hour()),since:mission.filter(|_|lesson.is_some()).map(|stage|stage.seconds()),victims:mission.map_or(0,|stage|stage.casualties()),
      speed:alone.then_some(haste),groups:std::array::from_fn(|i|mission.is_some_and(|stage|!stage.group(i as i64+1).is_empty())),
     desk:mission.map(|stage|&stage.desk),
      cinema:theatre.as_ref().map(|theatre|(theatre.picture().id(),theatre.picture().aspect_ratio())),
      speaker:screen.as_ref().and_then(|screen|screen.as_ref().ok()).map(|screen|(screen.picture().id(),screen.picture().aspect_ratio())),
      messages:messages[first..].iter().map(|(text,_)|text.as_str()).collect(),problem:problem.as_deref(),
      hint:mission.and_then(|stage|stage.hint.as_ref()).map(|hint|hint.0.as_str()),goals:goals.as_deref(),instruction:mission.and_then(|stage|stage.instruction.as_deref()),tips:if settings.level==Level::Hard{""}else{&tips},site,
      units:vehicles.iter().zip(&labels).map(|(v,label)|hud::UnitRow{name:label.as_deref().unwrap_or(&v.name),
       status:game::status(v.post(),v.unit.destination().map(|goal|v.job.unwrap_or(goal)),v.home,&incidents)}).collect()};
     let mut actions=Vec::new();
     let picture=pointing.as_ref().and_then(|name|pointers.get(name)?.as_ref());
     let drawn=if editor.is_some() {
      let Some((editor,scripts))=editor.as_mut().zip(scripts.as_mut()) else{return};
      let mut act=None;
      if let Some(rows)=editor.sketch.shape(&mut map,editor.aim,real) {
       // The slope of a row depends on its neighbours.
       let rows=rows.start.saturating_sub(1)..(rows.end+1).min(map.height);
       renderer.reshape_terrain(rows.start*map.width,&terrain_rows(&map,rows));
      }
      if let Some(floor)=editor.relaid.take() {
       let (vertices,indices)=terrain_mesh(&map);
       if let Err(error)=renderer.set_terrain(&vertices,&indices,map.half_extent(),FloorTiles{side:floor.side,cells:&floor.cells,tile_size:eft::TILE_SIZE,bc1:&floor.tiles,smaller:&floor.smaller()}){editor.say(error);}
      }
      if let Some(waters)=editor.sketch.wet() {
       // shortcut: the models of the water before stay in the memory of the card until the map is left; take them back once somebody edits for hours.
       for (_,sheet) in sheets.drain(..){renderer.set_instance(sheet,0,NOWHERE);}
       sheets=pour(&mut renderer,&mut loader,&waters,|_|true);
       map.liquids=waters;
      }
      if let Some(light)=editor.sketch.relit(){daylight=Daylight::load(&loader.root,light);}
      let (wide,high)=renderer.size();
      let scale=overlay.context.pixels_per_point();
      let eye=Eye{view_proj,size:[wide as f32/scale,high as f32/scale],look:viewed(&camera)};
      let drawn=overlay.lay_out(&window,|ctx|act=act.take().or(editor.draw(ctx,scripts.stage(),&map,eye)));
      let next=match act {
       Some(Act::Menu)=>Some(menu::open(None)),
       Some(Act::Try(map))=>Some(menu::open(Some(&map))),
       Some(Act::See(view))=>{camera=orbit(&map,&grid,&view);None},
       Some(Act::Look(at))=>{camera.target=sight(&map,&grid,[at[0],at[1]]);None},
       None=>None,
      };
      match next{Some(Ok(()))=>target.exit(),Some(Err(error))=>editor.say(format!("Das lässt sich nicht öffnen ({error}).")),None=>{}}
      drawn
     }else{overlay.lay_out(&window,|ctx|{
      actions=hud.draw(ctx,&view);
      if let Some(fast)=pace.take().filter(|_|alone){actions.push(hud::Action::Speed(fast));}
      if view.desk.is_some_and(|desk|desk.shut("pointer"))&&view.bars>0.0{ctx.set_cursor_icon(egui::CursorIcon::None);return;}
      // The game's own pointer takes the place of the system's, with its tip where that has it.
      let Some((picture,at))=picture.zip(ctx.pointer_latest_pos().filter(|_|!ctx.is_pointer_over_area())) else{return};
      ctx.set_cursor_icon(egui::CursorIcon::None);
      ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip,egui::Id::new("pointer"))).image(picture.id(),egui::Rect::from_min_size(at,picture.size_vec2()),egui::Rect::from_min_max(egui::Pos2::ZERO,egui::pos2(1.0,1.0)),egui::Color32::WHITE);
     })};
     if let Some(speaker)=speaker.as_ref().filter(|_|drawn.clicked){crate::music::click(&loader.root,speaker.device.mixer(),speaker.volume);}
     if let Some(scripts)=&mut scripts{hud.report(&mut scripts.stage().desk,&catalog);}
     actions.extend(called.take().into_iter().flat_map(|(i,crew,to)|std::iter::repeat_with(move ||hud::Action::Spawn(i,crew.clone(),Some(to)))).take(hud.many));
     if let Some(won)=outcome.as_ref().filter(|outcome|!noted&&outcome.won) {
      noted=true;
      ended=assets::mission(&loader.root,&name).is_some_and(|mission|mission.last);
      if let Some(scripts)=scripts.as_mut().filter(|_|ended){scripts.stage().cinema.push_back("base:Video/outro.mpg".into());}
      match menu::remember_won(&map_path,won.score.map_or(0,|score|score.percent())){Ok(new)=>awards=new,Err(error)=>eprintln!("the won mission is not remembered: {error}")}
      following=menu::next(&map_path);
     }
     // The mission says which one follows, as the training does with the first.
     if let Some(next)=scripts.as_mut().and_then(|scripts|scripts.stage().desk.next.take()) {
      let map=assets::campaign(&loader.root).into_iter().find(|mission|!mission.tutorial&&i64::from(mission.index)==next).and_then(|mission|assets::resolve_game_ref(&loader.root,&mission.map));
      match menu::open(map.as_deref()){Ok(())=>target.exit(),Err(error)=>problem=Some(format!("Die nächste Mission lässt sich nicht öffnen ({error})."))}
     }
     let summons:Vec<_>=summons.into_iter().map(|(i,crew,near,to,who)|(hud::Action::Spawn(i,crew,to),Some((near,who)))).collect();
     let (calls,others):(Vec<_>,Vec<_>)=actions.into_iter().map(|action|(action,None)).chain(summons).partition(|(action,_)|joined.is_none()&&matches!(action,hud::Action::Spawn(..)));
     coming.extend(calls.into_iter().map(|call|(call,0.0)));
     // Those who are called come in one after the other, each once the one before it has left the gate.
     let next=coming.iter_mut().position(|((action,by),waited)|{
      *waited+=dt;
      let hud::Action::Spawn(i,_,to)=action else{return true};
      let near=to.or(by.map(|by|by.0)).unwrap_or([camera.target[0],camera.target[1]]).map(f64::from);
      let gate=scripts.as_mut().and_then(|scripts|scripts.stage().gate(&catalog[*i].prototype,false,near));
      gate.is_none_or(|gate|*waited>GATE_WAIT||vehicles.iter().all(|v|{let at=v.unit.place();v.aloft!=(gate.medium==e4m::Medium::Air)||(at[0]-gate.position[0]).hypot(at[1]-gate.position[1])>v.unit.radius()+START_GAP}))
     }).map(|next|coming.remove(next).0);
     for (action,by) in others.into_iter().chain(next) {
      // Nothing follows the last mission but what the main menu opens with then.
      let action=if ended&&matches!(action,hud::Action::Next){hud::Action::Menu}else{action};
      match action {
       hud::Action::Told(told)=>if let Some(scripts)=scripts.as_mut().filter(|_|joined.is_none()) {
        if let Some(words)=told.typed{if let Some(dialog)=scripts.stage().desk.dialogs.get_mut(told.number){dialog.write(&told.part,words);}}
        else{scripts.clicked(told.number,&told.window,&told.part,told.toggles);}
       },
       hud::Action::Answer(yes)=>if let Some(scripts)=&mut scripts{scripts.stage().desk.answer(yes);},
       hud::Action::Skip=>theatre=None,
       hud::Action::Speed(fast)=>{
        haste=fast;
        if paused{resume(&mut paused,&mut fresh,&mut scripts);}
       },
       hud::Action::Gather(group)=>if let Some(scripts)=&mut scripts{let who=scripts.stage().selected.clone();scripts.stage().gather(group as i64,who);},
       hud::Action::Group(group)=>if !shut(&mut scripts,"pick") {
        let mut who=scripts.as_mut().map_or(Vec::new(),|scripts|scripts.stage().group(group as i64));
        if let Some(id)=who.pop(){(selected,person)=pick(&vehicles,id);also=who;}
       },
       hud::Action::Out(who)=>match &mut joined{Some(joined)=>joined.ask(&Wish::Out(who)),None=>if let Some(scripts)=&mut scripts{alight(scripts,&vehicles,who);}},
       hud::Action::Pause=>resume(&mut paused,&mut fresh,&mut scripts),
       hud::Action::Set(new)=>{
        if let Some(speaker)=&mut speaker{(speaker.volume,speaker.music,speaker.films)=(new.volume,new.music,new.films);}
        if new.fullscreen!=settings.fullscreen{window.set_fullscreen(new.fullscreen.then_some(winit::window::Fullscreen::Borderless(None)));}
        settings=new;
        if let Err(error)=settings.save(){problem=Some(format!("Die Einstellungen lassen sich nicht merken ({error})."));}
       },
       hud::Action::Again|hud::Action::Next=>{
        let map=following.as_deref().filter(|_|matches!(action,hud::Action::Next)).unwrap_or(&map_path);
        match menu::open(Some(map)){Ok(())=>target.exit(),Err(error)=>problem=Some(format!("Die Karte lässt sich nicht öffnen ({error})."))}
       },
       hud::Action::Quit=>target.exit(),
       // Who leaves a challenge sees what came of it first.
       hud::Action::Menu if joined.is_none()&&scripts.as_mut().is_some_and(|scripts|scripts.outcome.is_none()&&scripts.stage().freeplay.challenge)=>{
        if let Some(scripts)=&mut scripts{scripts.finish("ID_FREEPLAY_FINISHED_BY_USER");}
        paused=false;
       },
       // The campaign ends with those who made it.
       hud::Action::Menu=>match if ended{menu::finale()}else{menu::open(None)}{Ok(())=>target.exit(),Err(error)=>problem=Some(format!("Das Hauptmenü lässt sich nicht öffnen ({error})."))},
       hud::Action::Say(text)=>{
        let text=coop::line(&text);
        if text.is_empty(){}
        else if let Some(joined)=&mut joined{joined.ask(&Wish::Say(text));}
        else if let Some(host)=&mut host{let text=format!("{}: {text}",host.called(0));host.say(&text);talk.push(text.clone());messages.push((text,0.0));}
       },
       hud::Action::Ready(ready)=>if let Some(joined)=&mut joined{joined.ask(&Wish::Ready(ready));},
       hud::Action::Pass=>match (&mut joined,&mut host){(Some(joined),_)=>joined.ask(&Wish::Pass),(None,Some(host))=>host.pass(),_=>{}},
       hud::Action::Expel(seat)=>if let Some(name)=host.as_mut().and_then(|host|host.expel(seat)){talk.push(format!("{name} wurde ausgeschlossen."));},
       hud::Action::Begin=>if let Some(host)=&mut host {
        (host.started,paused)=(true,false);
        // The game has rules of its own for two, three and four. What has already begun keeps those it has.
        if let Some(stage)=scripts.as_mut().filter(|scripts|!scripts.campaign).map(Scripts::stage).filter(|stage|stage.freeplay.runs&&stage.freeplay.city.is_none()&&stage.freeplay.played==0.0) {
         stage.freeplay_for(&assets::map_name(&map_path),host.names().len()+1);
        }
       },
       // Who opened a game that already ran goes on with it, and others can still join.
       hud::Action::Alone if options.host.is_none()&&joined.is_none()=>if let Some(host)=&mut host{host.started=true;},
       hud::Action::Alone=>match menu::open(None){Ok(())=>target.exit(),Err(error)=>problem=Some(format!("Das Hauptmenü lässt sich nicht öffnen ({error})."))},
       hud::Action::Host(word)=>match Host::open(&map_path,coop::PORT,&word){Ok(mut open)=>{open.name=menu::Together::load().name;host=Some(open);},Err(error)=>problem=Some(format!("Das Spiel lässt sich nicht öffnen ({error})."))},
       hud::Action::Save(name,before)=>{
        let told=keep(&map_path,&name,&scripts,&vehicles,&cars,&mut saved,&mut shot);
        // The one before goes only once there is another in its place.
        if let Some(before)=before.filter(|before|shot.as_ref().is_some_and(|(new,_)|new!=before)&&before.exists()){let _=menu::forget(&before);saved=menu::games(&map_path);}
        messages.push((told,0.0));
       },
       hud::Action::Load(game)=>match menu::take_up(&map_path,&game,host.as_ref()){Ok(())=>target.exit(),Err(error)=>messages.push((format!("Der Spielstand lässt sich nicht laden ({error})."),0.0))},
       hud::Action::Forget(game)=>{
        if let Err(error)=menu::forget(&game){problem=Some(format!("Der Spielstand lässt sich nicht löschen ({error})."));}
        saved=menu::games(&map_path);
       },
       hud::Action::Command(c)=>if let (Some(scripts),Some(id),Some((command,direct)))=(&mut scripts,offered,offers.get(c)) {
        // A second click on a command that waits for its target takes it back.
        if command==scripts::FETCH {
         let gear=&mut scripts.stage().desk.gear;
         (*gear,offer_age)=(!*gear,f32::MAX);
        }else if let Some(joined)=joined.as_mut().filter(|_|*direct) {
         joined.ask(&Wish::Order{who:also.iter().copied().chain([id]).collect(),command:command.clone()});
         if scripts.frees(command){also.clear();(selected,person)=(None,None);}
         scripts.stage().desk.gear=false;
         armed=None;
        }else if *direct {
         for id in also.iter().copied().chain([id]) {
          if scripts.offers(id).iter().any(|offer|offer.0==*command){scripts.order(id,command);}
         }
         scripts.stage().desk.gear=false;
         armed=None;
        }else{armed=(armed.as_deref()!=Some(command.as_str())).then(||command.clone());}
       },
       hud::Action::ShowUnit(i)=>if !shut(&mut scripts,"move"){camera.target=sight(&map,&grid,vehicles[i].unit.place());},
       hud::Action::ShowIncident(i)=>{let p=incidents[i].at;camera.target=sight(&map,&grid,[p[0],p[1]]);},
       hud::Action::Look(look)=>if !shut(&mut scripts,"move"){
        let clamped=[0,1].map(|i|look.at[i].clamp(bounds[0][i],bounds[1][i]));
        camera=OrbitCamera{target:sight(&map,&grid,clamped),distance:look.distance,yaw:look.yaw,pitch:look.pitch};
       },
       hud::Action::Buy(i)|hud::Action::Sell(i) if joined.is_some()=>if let Some(joined)=&mut joined {
        joined.ask(&Wish::Trade{name:catalog[i].name.clone(),prototype:catalog[i].prototype.clone(),buy:matches!(action,hud::Action::Buy(_))});
       },
       hud::Action::Buy(_)|hud::Action::Spawn(..) if by.is_none()&&host.as_ref().is_some_and(|host|!host.may(0))=>problem=host.as_ref().map(Host::waits),
       hud::Action::Buy(i)=>if let Some(funds)=scripts.as_mut().and_then(|scripts|scripts.stage().freeplay.funds.as_mut()){problem=funds.buy(&catalog[i]).err();},
       hud::Action::Noted=>if let Some(scripts)=&mut scripts{scripts.stage().freeplay.grant=None;},
       hud::Action::Reach(goal)=>if let Some(scripts)=&mut scripts {
        problem=scripts.stage().acquire(goal).err();
        assets::train(&mut catalog,&schools,&scripts.stage().freeplay.levels);
       },
       hud::Action::Sell(i)=>if let Some(funds)=scripts.as_mut().and_then(|scripts|scripts.stage().freeplay.funds.as_mut()){funds.sell(&catalog[i]);},
       hud::Action::Spawn(i,crew,to) if joined.is_some()=>if let Some(joined)=&mut joined {
        joined.ask(&Wish::Call{name:catalog[i].name.clone(),prototype:catalog[i].prototype.clone(),crew,near:[camera.target[0],camera.target[1]],to});
       },
       hud::Action::Spawn(i,crew,to)=>{
        let near=by.map(|by|by.0).unwrap_or([camera.target[0],camera.target[1]]);
        let gate=scripts.as_mut().and_then(|scripts|scripts.stage().gate(&catalog[i].prototype,false,to.unwrap_or(near).map(f64::from)));
        let there=gate.as_ref().map_or(near,|gate|[gate.position[0],gate.position[1]]);
        match scripts.as_mut().and_then(|scripts|scripts.stage().freeplay.funds.as_ref()).map_or(Ok(()),|funds|funds.sends(&catalog[i],&crew)).and_then(|()|spawn(&mut renderer,&mut loader,&map,&grid,&vehicles,&catalog[i],there,gate.is_some()).map_err(|e|format!("{} lässt sich nicht rufen ({e}).",catalog[i].label))){
        Ok(mut vehicle)=>{
         let sent=crew.clone();
         let gathering=gate.as_ref().map_or(vehicle.unit.place(),|gate|gate.gathers());
         if let Some(gate)=&gate {
          vehicle.unit.heading=gate.towards[1].atan2(gate.towards[0]);
          if gate.medium==e4m::Medium::Air{vehicle.unit.position[2]+=scripts::FLIGHT.0 as f32;}
          vehicle.home=gathering;
          vehicle.show(&mut renderer);
         }
         let way:Vec<[f64;3]>=gate.map(|_|gathering).into_iter().chain(to).map(|to|sight(&map,&grid,to).map(f64::from)).collect();
         enlist(&mut scripts,&mut vehicle,&assets::UnitSpec{crew,..catalog[i].clone()},&way);
         if let Some((scripts,id))=scripts.as_mut().zip(vehicle.thing){
          if let Some(host)=&mut host{host.calls(by.map_or(0,|by|by.1));host.give(by.map_or(0,|by|by.1),scripts.stage().riders(id).into_iter().chain([id]));}
          scripts.stage().answer(id,"Spawn");if let Some(funds)=&mut scripts.stage().freeplay.funds{funds.sent(id,&catalog[i],&sent);}}
         if by.is_none(){(gathers,problem)=(Some(gathering),None);}
         vehicles.push(vehicle);
         // Choosing it is a lesson of its own in the training.
         if by.is_none()&&!scripts.as_mut().is_some_and(|scripts|scripts.stage().desk.teaches){(selected,person)=(Some(vehicles.len()-1),None);also.clear();}
        },
        Err(e)=>match host.as_mut().filter(|_|by.is_some()){Some(host)=>host.say(&e),None=>problem=Some(e)},
        }
       },
      }
     }
     let ringed=editor.as_mut().and_then(|editor|editor.ring(scripts.as_mut()?.stage())).or(selected.map(|i|(vehicles[i].unit.position,vehicles[i].unit.radius()*1.15))
      .or_else(||figures.iter().find(|f|Some(f.thing)==person).map(|f|(f.unit.position,PERSON_BOUNDS.1[0]*1.5))));
     for slot in 0..CHOSEN {
      let place=if slot==0{ringed}else{also.get(slot-1).and_then(|&id|vehicles.iter().find(|v|v.thing==Some(id)).map(|v|(v.unit.position,v.unit.radius()*1.15))
       .or_else(||figures.iter().find(|f|f.thing==id).map(|f|(f.unit.position,PERSON_BOUNDS.1[0]*1.5))))};
      renderer.set_instance(selection_ring,slot as u32,ring_matrix(place));
     }
     // The banks where the selected bridge layer can still lay its bridge.
     if let Some(scripts)=&mut scripts {
      let lays=selected.and_then(|i|vehicles[i].thing).is_some_and(|id|scripts.stage().can_bridge(id));
      for (slot,(span,side)) in scripts.stage().spans.iter().flat_map(|span|[(span,1.0),(span,-1.0)]).take(BANKS).enumerate() {
       let at=span.spot(side*f64::from(span.place.half[0]));
       let place=(lays&&!span.done()).then(||([at[0] as f32,at[1] as f32,surface_z(&map,&grid,at[0] as f32,at[1] as f32)+PONTOON_TOP],span.place.half[1]*2.0));
       renderer.set_instance(bank_rings,slot as u32,ring_matrix(place));
      }
     }
     // shortcut: a ring that flashes is a guess from the names in the scripts (`BlinkHydrants`); watch mission 1 in the game for how it shows them.
     if let Some(scripts)=&mut scripts {
      let lit=started.elapsed().as_secs_f32().fract()<0.6;
      let mut noted=scripts.stage().things().filter(|thing|lit&&thing.highlighted&&thing.visible()).map(|thing|(thing.position.map(|v|v as f32),if thing.kind==scripts::VEHICLE{200.0}else{70.0}));
      for slot in 0..NOTICES{renderer.set_instance(notice_rings,slot as u32,ring_matrix(noted.next()));}
     }
     for slot in 0..RINGS {
      let place=incidents.get(slot).map(|i|([i.at[0],i.at[1],surface_z(&map,&grid,i.at[0],i.at[1])],game::WORK_RADIUS));
      renderer.set_instance(incident_rings,slot as u32,ring_matrix(place));
     }

     let size=renderer.size();
     renderer.weather=scripts.as_mut().map_or_else(||Weather::new(&map.sky).drawn(),|scripts|scripts.stage().weather.drawn());
     let hour=scripts.as_mut().map_or(NOON,|scripts|scripts.stage().hour());
     if let Some(daylight)=&daylight{renderer.light=daylight.at(hour);}
     renderer.night=lamps::night(hour);
     renderer.flow+=dt;
     renderer.flames=scripts.as_mut().filter(|_|settings.modern).map_or_else(Vec::new,|scripts|lamps::fires(scripts.stage().flames(),camera.target,renderer.flow));
     renderer.set_modern(settings.modern);
     renderer.brightness=settings.brightness;
     (renderer.shine,renderer.shaded)=(settings.shine,settings.shaded);
     let (sun,hard)=daylight::sun(hour);
     // Clouds, which the picture does not show, take most of the shadows.
     let sky=renderer.weather;
     renderer.sun=(sun,hard*(1.0-0.8*sky.rain.max(sky.fog).max(sky.snow).min(1.0)));
     renderer.ground=camera.target[2];
     // In a scene the camera has it already. What the player looks at stays, so that nothing is clicked beside.
     let mut camera=camera;
     if let Some(stage)=scripts.as_mut().map(|scripts|scripts.stage()).filter(|stage|!stage.film.steers()){for (at,off) in camera.target.iter_mut().zip(stage.film.tremor(stage.seconds())){*at+=off;}}
     renderer.glimpses=shot.is_some();
     let shown=renderer.render(camera.view_proj(renderer.aspect()),camera.eye(),camera.ahead(),|device,queue,encoder,frame|overlay.paint(&drawn,size,device,queue,encoder,frame));
     if let Some((picture,(file,seconds)))=renderer.glimpse.take().zip(shot.take()){if let Err(error)=menu::remember(&file,seconds,picture){eprintln!("the picture of the saved game is not kept: {error}");}}
     match shown {
      Ok(())=>{},
      Err(wgpu::SurfaceError::Lost|wgpu::SurfaceError::Outdated)=>{let s=window.inner_size();renderer.resize(s.width,s.height);},
      Err(wgpu::SurfaceError::OutOfMemory)=>target.exit(),
      Err(wgpu::SurfaceError::Timeout)=>log::warn!("GPU surface timeout"),
     }
     frames+=1;
     if fps_since.elapsed().as_secs_f32()>=1.0 {
      window.set_title(&format!("openEM4 - {name} | {:.0} fps",frames as f32/fps_since.elapsed().as_secs_f32()));
      frames=0;fps_since=Instant::now();
     }
    },
    _=>{},
   }
  },
  Event::AboutToWait=>window.request_redraw(),
  _=>{},
 }})?;
 Ok(())
}

#[cfg(test)]
mod tests {
 use super::*;
 use em4_formats::v3o_mesh::{Surface,Triangle,Vertex};
 #[test] fn a_vehicle_leaves_its_garage_by_the_door(){
  let mut grid=Grid::new([4000.0;2]);
  // The garage takes in 1000 units ahead and 500 to the sides, and is open to the front only.
  for x in -50..50{for y in -25..=25{grid.block([x as f32*20.0,y as f32*20.0]);}}
  let mut unit=Unit::new([0.0;3],[1.0,0.0,0.0,0.0,1.0,0.0,0.0,0.0,1.0],0.0,([-100.0,-50.0,0.0],[100.0,50.0,100.0]));
  let out=out_of_garage(&grid,&unit).unwrap();
  assert!((950.0..1100.0).contains(&out[0])&&out[1]==0.0,"{out:?}");
  // One that stands in the open, or only close to a wall, needs no such way.
  unit.position=[2000.0,0.0,0.0];
  assert_eq!(out_of_garage(&grid,&unit),None);
  unit.position=[0.0,-450.0,0.0];
  assert_eq!(out_of_garage(&grid,&unit),None);
 }
 #[test] fn a_bus_stands_at_each_stop_once(){
  let halt=|x:f32,y:f32,taxi:bool|Halt{name:String::new(),id:0,taxi,kerb:[x,y-250.0,0.0],road:[x,y,0.0]};
  let halts=[halt(500.0,0.0,true),halt(1000.0,-150.0,false),halt(1500.0,300.0,false)];
  let mut unit=Unit::new([0.0;3],[1.0,0.0,0.0,0.0,1.0,0.0,0.0,0.0,1.0],0.0,PERSON_BOUNDS);
  unit.speed=240.0;
  let mut rounds=Rounds{taxi:Some(false),..Rounds::default()};
  let (mut stood,mut over)=(Vec::new(),0.0f32);
  // It stands ten of them at the bus stop, the taxis and the other side are nothing to it.
  let mut x=0.0;
  for second in 0..40 {
   unit.position[0]=x;
   rounds.step(&unit,&halts,1.0);
   over=over.max(rounds.aside);
   if rounds.at().is_some(){stood.push(second);}else{x+=50.0;}
  }
  assert_eq!((stood,rounds.last,rounds.aside,over),((20..30).collect(),Some(1),0.0,150.0));
 }
 #[test] fn particles_fly_grow_and_fade_over_their_lives_and_turn_with_their_object(){
  let mut layer=Layer{texture:String::new(),additive:true,haze:false,count:2,lifetime:2.0,once:false,delay:0.0,rate:1.0,radius:[0.0;3],center:[0.0,0.0,1.0],direction:[1.0,0.0,0.0],spread:[0.0;3],
   gravity:[0.0,0.0,4.0],world:false,speed:vec![10.0,30.0],size:vec![100.0,200.0],colour:[vec![1.0],vec![1.0],vec![0.0],vec![0.0,1.0,0.0]],spin:[[0.0;2];2],turned:false,trail:None};
  let quarter=[0.0,-1.0,0.0,1.0,0.0,0.0,0.0,0.0,1.0];
  // After a second one is half through its life and the other is just born again.
  assert_eq!(spray(&layer,1.0,7,|_|[100.0,200.0,0.0],&quarter).map(|flight|flight.shown()).collect::<Vec<_>>(),vec![
   ([100.0,215.0,3.0],75.0,[1.0,1.0,0.0,1.0]),([100.0,200.0,1.0],50.0,[1.0,1.0,0.0,0.0])]);
  layer.world=true;
  assert_eq!(spray(&layer,1.0,7,|_|[100.0,200.0,0.0],&quarter).next().unwrap().shown().0,[115.0,200.0,3.0]);
  // Where they start and stray differs from one to the next and from life to life, within what the layer allows.
  (layer.radius,layer.spread,layer.count)=([50.0,0.0,0.0],[0.0,0.0,0.5],64);
  let places:Vec<_>=spray(&layer,1.0,7,|_|[0.0;3],&quarter).chain(spray(&layer,3.0,7,|_|[0.0;3],&quarter)).map(|particle|particle.shown().0).collect();
  assert!(places.iter().all(|place|place[1].abs()<=50.0));
  assert!(places.iter().map(|place|place[1].round() as i32).collect::<HashSet<_>>().len()>40);
  assert_ne!(places[..64],places[64..]);
  // One that turns slower and slower until it stands has turned three quarters as far half through its life.
  let turning=Layer{spin:[[2.0,0.0],[0.0,0.0]],spread:[0.0;3],count:1,..layer.clone()};
  let rolls=[0.5,1.0].map(|seconds|spray(&turning,seconds,7,|_|[0.0;3],&quarter).next().unwrap().roll);
  assert!((rolls[0]-0.875).abs()<1e-4&&(rolls[1]-1.5).abs()<1e-4,"{rolls:?}");
  let random=Layer{turned:true,count:64,..turning};
  assert!(spray(&random,1.0,7,|_|[0.0;3],&quarter).map(|flight|(flight.roll*10.0) as i32).collect::<HashSet<_>>().len()>20);
  // A layer that ends sends its two out a second apart from its delay on, and none of them a second time.
  (layer.once,layer.delay,layer.count)=(true,0.5,2);
  // What another particle leaves behind starts where that was, and stays there while it flies on.
  let mut left=layer.clone();
  (left.direction,left.spread,left.gravity,left.center,left.radius)=([0.0;3],[0.0;3],[0.0;3],[0.0;3],[0.0;3]);
  assert!(spray(&left,1.0,7,|ago|[1000.0-ago*100.0,0.0,0.0],&quarter).all(|flight|(flight.shown().0[0]-(1000.0-flight.age*100.0)).abs()<0.01));
  let shown=|seconds:f32|spray(&layer,seconds,7,|_|[0.0;3],&quarter).count();
  assert_eq!([0.4,1.0,2.0,2.6,3.4,3.6].map(shown),[0,1,2,1,1,0]);
 }
 #[test] fn a_jet_of_water_rises_on_its_way_and_comes_down_where_it_is_aimed(){
  let layer=Layer{texture:String::new(),additive:false,haze:false,count:1,lifetime:2.0,once:false,delay:0.0,rate:1.0,radius:[0.0,2.0,2.0],center:[0.0;3],direction:[1.0,0.0,0.0],spread:[0.0;3],
   gravity:[0.0,0.0,-100.0],world:false,speed:vec![150.0,150.0],size:vec![10.0],colour:[vec![1.0],vec![1.0],vec![1.0],vec![1.0]],spin:[[0.0;2];2],turned:false,trail:None};
  let (from,to)=([0.0,0.0,50.0],[0.0,300.0,10.0]);
  let (jet,turn)=aimed(&layer,from,to);
  let at=|seconds:f32|spray(&jet,seconds,7,|_|from,&turn).next().unwrap().shown().0;
  let (half,end)=(at(1.0),at(1.999));
  // Half way it is a tenth of the way above the straight line, which is at 30 there.
  assert!((half[1]-150.0).abs()<3.0&&(half[2]-60.3).abs()<3.0,"{half:?}");
  assert!((end[0]-to[0]).abs()<3.0&&(end[1]-to[1]).abs()<3.0&&(end[2]-to[2]).abs()<3.0,"{end:?}");
  // What stands close is reached without an arc worth the name, and no water starts behind the nozzle.
  let (near,turn)=aimed(&Layer{radius:[100.0,0.0,0.0],..layer.clone()},from,[40.0,0.0,50.0]);
  assert!((0..20).all(|i|{let place=spray(&near,i as f32*0.1,7,|_|from,&turn).next().unwrap().shown().0;place[0]>=-0.1&&place[0]<=60.0&&(place[2]-50.0).abs()<5.0}));
 }
 #[test] fn a_person_cuts_across_where_the_lanes_go_around(){
  let (from,to)=([0.0,0.0],[100.0,0.0]);
  // Along the lane, then the last steps to a goal off the road.
  assert_eq!(on_foot(vec![[50.0,10.0],[90.0,0.0]],from,to),vec![[50.0,10.0],[90.0,0.0],to]);
  // Around the block: 100 up, 100 across, 100 down for 100 straight.
  assert_eq!(on_foot(vec![[0.0,400.0],[100.0,400.0],to],from,to),vec![to]);
  assert_eq!(on_foot(Vec::new(),from,to),vec![to]);
 }
 #[test] fn supports_go_out_and_in_again(){
  let frame=|lasts:f32|Frame{name:String::new(),lasts,moved:Vec::new()};
  let of=|seconds:f32|Supports{model:ModelId::default(),still:Vec::new(),frames:vec![frame(seconds),frame(0.0)],at:0.0};
  let mut quick=of(1.0);
  assert!(!quick.go(0.0,0.5)&&quick.go(1.0,0.75)&&quick.at==0.75&&quick.go(1.0,0.75)&&quick.at==1.0&&!quick.go(1.0,0.75));
  assert!(quick.go(0.0,0.75)&&quick.at==0.25);
  // Eight seconds of a mod are over when the ladder rises, and one that is half out waits there.
  let mut slow=of(8.0);
  for _ in 0..4{slow.go(1.0,scripts::BRACING/4.0);}
  assert_eq!(slow.at,8.0);
  assert!(slow.go(0.5,1.0)&&slow.go(0.5,1.0));
  assert_eq!((slow.go(0.5,1.0),slow.at),(false,4.0));
 }
 #[test] fn a_rotor_runs_up_turns_and_runs_down(){
  let turn=|seconds:f32|[seconds,0.0].map(|lasts|Frame{name:String::new(),lasts,moved:Vec::new()}).into();
  let mut rotor=Rotor{model:ModelId::default(),still:Vec::new(),frames:[turn(6.0),turn(1.0),turn(2.0)],does:None,at:0.0};
  assert!(!rotor.go(0.0,0.5));
  assert_eq!((rotor.go(0.5,0.1),rotor.does,rotor.at),(true,Some(0),3.0));
  for _ in 0..4{rotor.go(1.0,0.5);}
  assert_eq!((rotor.does,rotor.at),(Some(1),0.5));
  // On the ground again it runs down once and stands.
  assert_eq!((rotor.go(0.0,0.5),rotor.does,rotor.at),(true,Some(2),0.0));
  assert!(rotor.go(0.0,1.5)&&rotor.go(0.0,1.0)&&rotor.does.is_none()&&!rotor.go(0.0,1.0));
 }
 #[test] fn a_laid_bridge_carries_vehicles_and_stops_boats(){
  let rim=|x:f32,y:f32|[x,y,-60.0];
  let river=Liquid{name:"river".into(),id:0,points:vec![rim(-300.0,-1000.0),rim(300.0,-1000.0),rim(300.0,1000.0),rim(-300.0,1000.0)],half_width:None,material:String::new()};
  let side=33;
  // A trench across the whole map between two banks.
  let heights=(0..side*side).map(|i|if (12..=20).contains(&(i%side)){32512-1600}else{32512}).collect();
  let place=BridgePoint{id:9,half:[340.0,82.0,100.0],position:[0.0;3],rotation:[1.0,0.0,0.0,0.0,1.0,0.0,0.0,0.0,1.0]};
  let map=Map{version:0x123,width:side,height:side,heights,floor_texture:String::new(),outline:Vec::new(),declared_objects:None,objects:Vec::new(),areas:Vec::new(),triggers:Vec::new(),
   liquids:vec![river],paths:Vec::new(),spawn_points:Vec::new(),bridge_points:vec![place],landings:Vec::new(),gates:Vec::new(),hour:None,stops:Vec::new(),halts:Vec::new(),fires:Vec::new(),view:None,cameras:Vec::new(),talk:Default::default(),sky:Default::default(),ambience:Vec::new(),light:String::new(),scoring:None,warnings:Vec::new()};
  let mut grid=Grid::new(map.half_extent());
  let water=waterways(&map,&grid);
  block_slopes(&mut grid,&map);
  block_water(&mut grid,&map);
  grid.water=Some(water.into());
  let (from,to,up,down)=([-700.0,0.0],[700.0,0.0],[0.0,-600.0],[0.0,600.0]);
  let crosses=|grid:&Grid|(grid.path(from,to).is_some(),grid.under(true).path(up,down).is_some());
  assert_eq!(crosses(&grid),(false,true));
  open_bridge(&mut grid,&map,&map.bridge_points[0]);
  assert_eq!(crosses(&grid),(true,false));
  assert_eq!(surface_z(&map,&grid,0.0,0.0),PONTOON_TOP-60.0);
  // One that lies askew carries whoever keeps to the way over it, too.
  let (s,c)=31.0f32.to_radians().sin_cos();
  let askew=BridgePoint{rotation:[c,-s,0.0,s,c,0.0,0.0,0.0,1.0],..map.bridge_points[0].clone()};
  let mut grid=Grid::new(map.half_extent());
  open_bridge(&mut grid,&map,&askew);
  for along in -150..=150{for aside in -32..=32{
   let (x,y)=(along as f32*2.0,aside as f32);
   assert_eq!(surface_z(&map,&grid,c*x-s*y,s*x+c*y),PONTOON_TOP-60.0,"{x} {y}");
  }}
 }
 #[test] fn a_flooded_area_is_for_boats_alone(){
  let mut grid=Grid::new([1000.0,1000.0]);
  let mut water=Grid::new([1000.0,1000.0]);
  water.block([50.0,50.0]);
  grid.water=Some(Arc::new(water));
  let mut area=Area{name:"house".into(),id:1,min:[0.0;3],max:[200.0,200.0,10.0],terrain:"Deep Water".into(),points:vec![[0.0,0.0,0.0],[200.0,0.0,0.0],[200.0,200.0,0.0],[0.0,200.0,0.0]]};
  reshape(&mut grid,&area,&assets::Grounds::default());
  assert!(!grid.is_free([50.0,50.0])&&grid.under(true).is_free([50.0,50.0]));
  area.terrain="Freely accessible".into();
  reshape(&mut grid,&area,&assets::Grounds::default());
  assert!(grid.is_free([50.0,50.0]));
  // A bridge that leads over the area stays open, one that lies in it does not.
  area.terrain="Barricade".into();
  (grid.raise([50.0,50.0],100.0),grid.raise([150.0,50.0],5.0));
  reshape(&mut grid,&area,&assets::Grounds::default());
  assert!(grid.is_free([50.0,50.0])&&!grid.is_free([150.0,50.0]));
 }
 #[test] fn terrain_covers_the_grid_with_upward_normals(){
  let map=Map{version:0x123,width:3,height:2,heights:vec![32512,32512,32512+1024,32512,32512,32512+1024],
   floor_texture:String::new(),outline:Vec::new(),declared_objects:None,objects:Vec::new(),areas:Vec::new(),triggers:Vec::new(),liquids:Vec::new(),paths:Vec::new(),spawn_points:Vec::new(),bridge_points:Vec::new(),landings:Vec::new(),gates:Vec::new(),hour:None,stops:Vec::new(),halts:Vec::new(),fires:Vec::new(),view:None,cameras:Vec::new(),talk:Default::default(),sky:Default::default(),ambience:Vec::new(),light:String::new(),scoring:None,warnings:Vec::new()};
  let (vertices,indices)=terrain_mesh(&map);
  assert_eq!((vertices.len(),indices.len()),(6,12));
  assert_eq!(vertices[0].pos,[-64.0,32.0,0.0]);
  assert_eq!(vertices[0].normal,[0.0,0.0,1.0]);
  // The right edge rises by one cell height over one cell, so its normal leans back towards -x.
  assert!(vertices[2].normal[0]< -0.5&&vertices[2].normal[2]>0.5);
  assert!(indices.iter().all(|&i|i<6));
 }
 #[test] fn rays_find_the_ground_inside_the_map_only(){
  let map=Map{version:0x123,width:3,height:3,heights:vec![32512;9],
   floor_texture:String::new(),outline:Vec::new(),declared_objects:None,objects:Vec::new(),areas:Vec::new(),triggers:Vec::new(),liquids:Vec::new(),paths:Vec::new(),spawn_points:Vec::new(),bridge_points:Vec::new(),landings:Vec::new(),gates:Vec::new(),hour:None,stops:Vec::new(),halts:Vec::new(),fires:Vec::new(),view:None,cameras:Vec::new(),talk:Default::default(),sky:Default::default(),ambience:Vec::new(),light:String::new(),scoring:None,warnings:Vec::new()};
  let ground=|x:f32,y:f32|map.ground_z(x,y);
  let hit=ground_hit(map.half_extent(),ground,[0.0,0.0,100.0],[0.3,0.4,-1.0]).unwrap();
  assert!((hit[0]-30.0).abs()<0.1&&(hit[1]-40.0).abs()<0.1&&hit[2].abs()<0.1);
  assert!(ground_hit(map.half_extent(),ground,[0.0,0.0,100.0],[2.0,0.0,-1.0]).is_none());
  assert!(ground_hit(map.half_extent(),ground,[0.0,0.0,100.0],[0.0,0.0,1.0]).is_none());
 }
 #[test] fn a_bridge_deck_carries_vehicles_over_low_ground(){
  let map=Map{version:0x123,width:9,height:9,heights:vec![32512;81],
   floor_texture:String::new(),outline:Vec::new(),declared_objects:None,objects:Vec::new(),areas:Vec::new(),triggers:Vec::new(),liquids:Vec::new(),paths:Vec::new(),spawn_points:Vec::new(),bridge_points:Vec::new(),landings:Vec::new(),gates:Vec::new(),hour:None,stops:Vec::new(),halts:Vec::new(),fires:Vec::new(),view:None,cameras:Vec::new(),talk:Default::default(),sky:Default::default(),ambience:Vec::new(),light:String::new(),scoring:None,warnings:Vec::new()};
  let mut grid=Grid::new(map.half_extent());
  let corner=|x:f32,y:f32|ModelVertex{pos:[x,y,50.0],normal:[0.0,0.0,1.0],uv:[0.0,0.0]};
  let deck=[corner(-100.0,-40.0),corner(100.0,-40.0),corner(100.0,40.0),corner(-100.0,40.0)];
  upward(&deck,&[0,1,2,0,2,3],model_matrix([0.0,100.0,10.0],&[1.0,0.0,0.0,0.0,1.0,0.0,0.0,0.0,1.0]),|p,z|grid.raise(p,z));
  assert_eq!(surface_z(&map,&grid,0.0,100.0),60.0);
  assert_eq!(surface_z(&map,&grid,90.0,130.0),60.0);
  assert_eq!(surface_z(&map,&grid,0.0,-100.0),0.0);
  // The same face 50 above the ground stops vehicles, but not when only tree trunks count or when it hangs higher.
  let mut walls=Grid::new(map.half_extent());
  let ground=|x:f32,y:f32|map.ground_z(x,y);
  let place=|z:f32|model_matrix([0.0,-100.0,z],&[1.0,0.0,0.0,0.0,1.0,0.0,0.0,0.0,1.0]);
  assert!(footprint(&deck,&[0,1,2,0,2,3],place(10.0),(OBSTACLE_BAND.0,TRUNK_TOP),nav::CELL,None,ground).is_empty());
  assert!(footprint(&deck,&[0,1,2,0,2,3],place(200.0),OBSTACLE_BAND,nav::CELL,None,ground).is_empty());
  for p in footprint(&deck,&[0,1,2,0,2,3],place(0.0),OBSTACLE_BAND,nav::CELL,None,ground){walls.block(p);}
  assert!(!walls.is_free([0.0,-100.0])&&!walls.is_free([90.0,-70.0])&&walls.is_free([0.0,-200.0]));
  // Under the deck nothing blocks the road on top of it.
  assert!(footprint(&deck,&[0,1,2,0,2,3],model_matrix([0.0,100.0,-20.0],&[1.0,0.0,0.0,0.0,1.0,0.0,0.0,0.0,1.0]),OBSTACLE_BAND,nav::CELL,None,
   |x,y|surface_z(&map,&grid,x,y)).is_empty());
  assert!(opens("mod:prototypes/objects/_auenburg/schranke_a.e4p")&&!opens("mod:prototypes/houses/gate house/wall.e4p"));
  assert!(is_deck("mod:prototypes/objects/bridges/bridge02c.e4p")&&!is_deck("mod:prototypes/objects/bridges/railwaybridge02.e4p"));
  // The drop at the edge of the deck is too steep to drive over, its middle is not.
  block_slopes(&mut grid,&map);
  assert!(grid.is_free([0.0,100.0])&&!grid.is_free([0.0,150.0]));
 }
 fn truck(at:[f32;2])->Vehicle{
  let unit=Unit::new([at[0],at[1],0.0],[1.0,0.0,0.0,0.0,1.0,0.0,0.0,0.0,1.0],0.0,([-150.0,-50.0,0.0],[150.0,50.0,120.0]));
  Vehicle{unit,model:ModelId::default(),wheels:Vec::new(),parts:Vec::new(),beacons:Vec::new(),lights:Vec::new(),panes:Vec::new(),thing:None,own:true,lit:false,name:String::new(),services:0,home:at,job:None,wait:0.0,sent:false,line:None,blue:false,switched:Default::default(),boat:false,class:1,aloft:false,ladder:None,cannon:0.0,slid:0.0,act:String::new(),count:0,supports:Vec::new(),rotors:Vec::new(),acting:None}
 }
 #[test] fn a_load_slides_by_its_places_on_the_truck(){
  let turn=[1.0,0.0,0.0,0.0,1.0,0.0,0.0,0.0,1.0];
  let places=[([40.0,0.0,46.0],turn),([-100.0,0.0,42.0],turn),([-220.0,0.0,10.0],turn)];
  let at=|slid:f32|sliding(&places,slid).unwrap().0;
  assert_eq!([at(0.0),at(0.25),at(0.5),at(0.75),at(1.0)],[[40.0,0.0,46.0],[-30.0,0.0,44.0],[-100.0,0.0,42.0],[-160.0,0.0,26.0],[-220.0,0.0,10.0]]);
  assert!(sliding(&[],0.5).is_none());
 }
 #[test] fn a_vehicle_goes_backwards_only_where_there_is_room(){
  let backs=|grid:&Grid,mut vehicles:Vec<Vehicle>,walkers:&[[f32;3]]|{
   vehicles[0].unit=Unit::new([0.0;3],[1.0,0.0,0.0,0.0,1.0,0.0,0.0,0.0,1.0],0.0,vehicles[0].unit.bounds).wheeled();
   vehicles[0].unit.send(vec![[-1500.0,0.0]]);
   let mut slowest=0.0f32;
   // A third of a second, before it has turned far enough to have room behind it.
   for _ in 0..20 {give_way(grid,&mut vehicles,&[],walkers,&[],1.0/60.0);vehicles[0].unit.step(1.0/60.0,|_,_|0.0);slowest=slowest.min(vehicles[0].unit.speed);}
   slowest< -50.0
  };
  let mut grid=Grid::new([4000.0,4000.0]);
  // Somebody else right in front of it is no hindrance.
  assert!(backs(&grid,vec![truck([0.0,0.0]),truck([320.0,0.0])],&[]));
  assert!(!backs(&grid,vec![truck([0.0,0.0]),truck([-320.0,0.0])],&[]));
  assert!(!backs(&grid,vec![truck([0.0,0.0])],&[[-180.0,20.0,0.0]]));
  for y in -10..=10{grid.block([-200.0,y as f32*nav::CELL]);}
  assert!(!backs(&grid,vec![truck([0.0,0.0])],&[]));
 }
 #[test] fn only_one_at_a_time_is_on_a_laid_bridge(){
  let mut grid=Grid::new([4000.0,4000.0]);
  // Water from one edge of the map to the other, with a bridge as wide as those of the game over it.
  for p in grid.centres().filter(|p|p[0].abs()<340.0&&p[1].abs()>100.0).collect::<Vec<_>>(){grid.block(p);}
  let place=BridgePoint{id:9,half:[340.0,82.0,100.0],position:[0.0;3],rotation:[1.0,0.0,0.0,0.0,1.0,0.0,0.0,0.0,1.0]};
  let bridge=deck(&place);
  let mut vehicles=vec![truck([-1500.0,0.0]),truck([1400.0,0.0]),truck([-2200.0,0.0])];
  // On a bridge far above this one somebody drives to and fro.
  let mut above=truck([-300.0,0.0]).unit;
  above.position[2]=1300.0;
  above.send(vec![[300.0,0.0]]);
  for (vehicle,to) in vehicles.iter_mut().zip([[1800.0,300.0],[-1800.0,-300.0],[1800.0,-300.0]]){vehicle.unit.send(grid.path(vehicle.unit.place(),to).unwrap());}
  let mut most=0;
  for _ in 0..90*60 {
   let waits=queue(&[(bridge,0.0)],&vehicles.iter().map(|v|&v.unit).chain([&above]).collect::<Vec<_>>());
   give_way(&grid,&mut vehicles,&[],&[],&[],1.0/60.0);
   for (v,wait) in vehicles.iter_mut().zip(waits){v.unit.hold|=wait;v.unit.step(1.0/60.0,|_,_|0.0);}
   most=most.max(vehicles.iter().filter(|v|overlap(&v.body(),&bridge)).count());
  }
  assert_eq!((most,vehicles.iter().map(|v|v.unit.moving()).collect::<Vec<_>>()),(1,vec![false;3]));
 }
 /// Lets two vehicles drive for some seconds and tells whether they ever touched.
 fn drive(grid:&Grid,vehicles:&mut [Vehicle],seconds:f32)->bool{
  let mut touched=false;
  for _ in 0..(seconds*60.0) as usize {
   give_way(grid,vehicles,&[],&[],&[],1.0/60.0);
   for v in vehicles.iter_mut(){v.unit.step(1.0/60.0,|_,_|0.0);}
   touched|=overlap(&vehicles[0].unit.body(0.0),&vehicles[1].unit.body(0.0));
  }
  touched
 }
 #[test] fn a_lane_runs_from_its_spawn_point_down_the_path(){
  let path=e4m::Path{name:"Lane".into(),id:7,points:vec![[0.0,0.0,0.0],[1000.0,0.0,0.0],[1000.0,900.0,0.0]],course:e4m::Course::Backward,beside:Vec::new(),speed:6.0};
  let spawn=|position:[f32;3],vehicles:bool|e4m::SpawnPoint{name:String::new(),id:1,vehicles,interval:14.0,path:"lane".into(),position,prototypes:vec!["a".into()],chances:Vec::new(),taxi:None};
  let mut map=Map{version:0x123,width:3,height:3,heights:vec![32512;9],floor_texture:String::new(),outline:Vec::new(),declared_objects:None,objects:Vec::new(),areas:Vec::new(),triggers:Vec::new(),
   liquids:Vec::new(),paths:vec![path],spawn_points:vec![spawn([1100.0,950.0,0.0],true),spawn([1000.0,400.0,0.0],true),spawn([0.0,0.0,0.0],false)],bridge_points:Vec::new(),landings:Vec::new(),gates:Vec::new(),hour:None,stops:Vec::new(),halts:Vec::new(),fires:Vec::new(),view:None,cameras:Vec::new(),talk:Default::default(),sky:Default::default(),ambience:Vec::new(),light:String::new(),scoring:None,warnings:Vec::new()};
  let lanes=spawn_lanes(&map);
  // The path is driven from its last point; a car that appears past a point does not turn back to it. Persons have lanes of their own.
  assert_eq!(lanes.len(),2);
  assert_eq!((lanes[0].start,lanes[0].route.clone(),lanes[0].speed,lanes[0].path),([1100.0,950.0],vec![[1000.0,900.0],[1000.0,0.0],[0.0,0.0]],240.0,7));
  assert_eq!(lanes[1].route,vec![[1000.0,0.0],[0.0,0.0]]);
  // Over water traffic floats at its level.
  map.liquids=vec![Liquid{name:String::new(),id:0,points:[[-50.0,-50.0],[50.0,-50.0],[50.0,50.0],[-50.0,50.0]].map(|p|[p[0],p[1],30.0]).to_vec(),half_width:None,material:String::new()}];
  let grid=Grid::new(map.half_extent());
  assert_eq!((float_z(&map,&grid,0.0,0.0),float_z(&map,&grid,60.0,0.0)),(30.0,0.0));
  // A bridge crosses the way at 200. Who comes from below goes on below, unless the path leads up there.
  let mut grid=grid;
  grid.raise([60.0,0.0],200.0);
  let mut lane=spawn_lanes(&map).remove(1);
  assert_eq!((lane.drives_at(&map,&grid,[60.0,0.0],0.0),lane.drives_at(&map,&grid,[60.0,0.0],190.0)),(0.0,200.0));
  lane.heights=vec![200.0;3];
  assert_eq!(lane.drives_at(&map,&grid,[60.0,0.0],0.0),200.0);
 }
 #[test] fn scripts_hear_of_a_car_while_it_drives_and_can_take_it_away(){
  let lanes=[Lane{name:"CivilCar2".into(),number:0,path:1,start:[0.0;2],route:Vec::new(),line:Vec::new(),heights:Vec::new(),afloat:false,speed:240.0,interval:1.0,due:0.0,prototypes:Vec::new(),chances:Vec::new(),pick:0}];
  let mut cars:Vec<Car>=[[0.0,0.0],[900.0,0.0]].into_iter().map(|at|{
   let mut vehicle=truck(at);
   vehicle.unit.send(vec![[at[0]+5000.0,at[1]]]);
   Car{vehicle,lane:0,prototype:"golf.e4p".into(),rounds:Rounds::default(),thing:None}
  }).collect();
  let mut stage=Stage::default();
  assert!(report_traffic(&mut stage,&lanes,&mut cars).is_empty());
  let (first,second)=(cars[0].thing.unwrap(),cars[1].thing.unwrap());
  assert_eq!(stage.thing(second).map(|thing|(thing.name.as_str(),thing.kind,thing.position)),Some(("CivilCar2",scripts::VEHICLE,[900.0,0.0,0.0])));
  // The first drives on and reaches its end, a script takes the second away.
  cars[0].vehicle.unit.position[0]=300.0;
  assert!(report_traffic(&mut stage,&lanes,&mut cars).is_empty());
  assert_eq!(stage.thing(first).unwrap().position[0],300.0);
  cars[0].vehicle.unit.send(Vec::new());
  stage.drive_out(second);
  assert_eq!(report_traffic(&mut stage,&lanes,&mut cars),[1]);
  assert_eq!((stage.thing(first).is_none(),cars[0].thing,cars[1].thing),(true,None,None));
 }
 #[test] fn a_car_makes_way_for_blue_lights(){
  let grid=Grid::new([16384.0;2]);
  let mut unit=truck([1000.0,0.0]).unit;
  unit.send(vec![[3000.0,0.0]]);
  let need=2.0*unit.side()+ASIDE.1;
  assert_eq!(unit.ahead(ALARM.0),[[1000.0,0.0],[2600.0,0.0]]);
  // From behind it goes to the right, for who comes along on its right to the left.
  let half=unit.side();
  let aside=|unit:&Unit,way:[[f32;2];2]|make_way(&grid,unit,&way,half);
  assert_eq!(aside(&unit,[[0.0,0.0],[1600.0,0.0]]),Some(need.min(ASIDE.0)));
  assert_eq!(aside(&unit,[[2000.0,-60.0],[400.0,-60.0]]),Some((60.0-need).max(-ASIDE.0)));
  assert_eq!(aside(&unit,[[0.0,ALARM.1+1.0],[1600.0,ALARM.1+1.0]]),None);
  assert_eq!(aside(&unit,[[500.0,0.0],[-900.0,0.0]]),None);
  // It waits in front of a way that crosses its own, but not on it.
  assert_eq!(aside(&unit,[[1230.0,-800.0],[1230.0,800.0]]),Some(0.0));
  assert_eq!(aside(&unit,[[1000.0,-800.0],[1000.0,800.0]]),None);
  // What stands beside it leaves it less room, however far over it is already.
  let mut narrow=grid.clone();
  narrow.block([1000.0,-70.0]);
  let less=room(&narrow,&unit,70.0);
  assert!(less<70.0);
  (unit.shifted,unit.position[1])=(less,-less);
  assert_eq!(room(&narrow,&unit,70.0),less);
 }
 #[test] fn a_vehicle_waits_for_somebody_who_crosses(){
  let grid=Grid::new([16384.0;2]);
  // Along the road, the vehicle's height or far above it, and how long somebody walks there.
  let nearest=|height:f32,seconds:f32|{
   let mut vehicles=vec![truck([0.0,0.0])];
   vehicles[0].unit.send(vec![[3000.0,0.0]]);
   let mut gap=f32::MAX;
   for step in 0..(seconds*60.0) as usize {
    // At 70 units a second from the kerb on one side, on the road as the vehicle comes, and on to the other.
    let walker=[1000.0,step as f32/60.0*70.0-200.0,height];
    give_way(&grid,&mut vehicles,&[],&[walker],&[],1.0/60.0);
    let unit=&mut vehicles[0].unit;
    unit.step(1.0/60.0,|_,_|0.0);
    if walker[1].abs()<unit.side()&&unit.position[0]<1000.0{gap=gap.min(1000.0-unit.position[0]-unit.bounds.1[0]);}
    else if walker[1].abs()<unit.side(){gap=gap.min(0.0);}
   }
   (gap,vehicles[0].unit.moving())
  };
  let (gap,moving)=nearest(0.0,20.0);
  assert!(gap>0.0&&!moving,"{gap}");
  assert!(nearest(300.0,20.0).0<=0.0);
 }
 #[test] fn a_jam_is_driven_round(){
  let grid=Grid::new([16384.0;2]);
  let mut vehicles=vec![truck([0.0,0.0])];
  vehicles[0].unit.send(vec![[3000.0,0.0]]);
  let jam=[truck([1000.0,0.0]).unit,truck([1400.0,0.0]).unit];
  let mut touched=false;
  for _ in 0..1200 {
   give_way(&grid,&mut vehicles,&[&jam[0],&jam[1]],&[],&[],1.0/60.0);
   vehicles[0].unit.step(1.0/60.0,|_,_|0.0);
   touched|=jam.iter().any(|car|overlap(&car.body(0.0),&vehicles[0].unit.body(0.0)));
  }
  assert!(!touched&&!vehicles[0].unit.moving());
 }
 #[test] fn a_car_waits_at_a_red_light_but_not_on_the_line(){
  let mut car=truck([0.0,0.0]).unit;
  car.send(vec![[3000.0,0.0]]);
  let line:Quad=[[1000.0,-100.0],[1100.0,-100.0],[1100.0,100.0],[1000.0,100.0]];
  let mut drive=|closed:&[Quad],seconds:u32|{
   for _ in 0..seconds*60{car.hold=stopped(&car,closed);car.step(1.0/60.0,|_,_|0.0);}
   (car.position[0]+150.0,car.speed)
  };
  let (nose,speed)=drive(&[line],20);
  assert!((900.0..1000.0).contains(&nose)&&speed<1.0,"{nose} {speed}");
  let (nose,_)=drive(&[],2);
  assert!(nose>1000.0,"{nose}");
  assert_eq!(drive(&[line],20).1,0.0);
  assert!(drive(&[line],0).0>3000.0);
 }
 #[test] fn cars_queue_and_give_way_where_paths_cross(){
  let lane=|path:u32|Lane{name:String::new(),number:0,path,start:[0.0;2],route:Vec::new(),line:Vec::new(),heights:Vec::new(),afloat:false,speed:240.0,interval:1.0,due:0.0,prototypes:Vec::new(),chances:Vec::new(),pick:0};
  let lanes=[lane(1),lane(2)];
  let car=|at:[f32;2],heading:f32,lane:usize|{
   let mut vehicle=truck(at);
   vehicle.unit.heading=heading;
   vehicle.unit.send(vec![[at[0]+heading.cos()*5000.0,at[1]+heading.sin()*5000.0]]);
   Car{vehicle,lane,prototype:String::new(),rounds:Rounds::default(),thing:None}
  };
  // Two on one path, the second close behind the first; a third that has reached its end is off the road.
  let mut cars=vec![car([400.0,0.0],0.0,0),car([70.0,0.0],0.0,0),car([250.0,0.0],0.0,0)];
  cars[2].vehicle.unit.send(Vec::new());
  assert_eq!(held_up(&cars,&lanes,&[]),[(false,false),(true,false),(false,false)]);
  // One of the player's vehicles ahead of the first holds it too.
  assert_eq!(held_up(&cars,&lanes,&[(truck([730.0,0.0]).unit.body(0.0),0.0)])[0],(true,false));
  // Two on crossing paths, each with its nose before the other: the earlier one goes.
  let cars=[car([-170.0,0.0],0.0,0),car([0.0,-190.0],std::f32::consts::FRAC_PI_2,1)];
  assert_eq!(held_up(&cars,&lanes,&[]),[(false,false),(false,true)]);
  // What hangs above the road holds nobody up.
  let mut above=[car([-170.0,0.0],0.0,0),car([0.0,-190.0],std::f32::consts::FRAC_PI_2,1)];
  above[0].vehicle.unit.bounds.0[2]+=250.0;
  assert_eq!(held_up(&above,&lanes,&[]),[(false,false);2]);
  // Who goes the same way on a path of its own is queued behind for as long as it stands.
  assert_eq!(held_up(&[car([400.0,20.0],0.0,1),car([70.0,0.0],0.0,0)],&lanes,&[]),[(false,false),(true,false)]);
 }
 #[test] fn vehicles_go_round_each_other_and_park_apart(){
  let grid=Grid::new([2048.0,2048.0]);
  // One stands right on the straight way of the other.
  let mut vehicles=vec![truck([-1000.0,0.0]),truck([0.0,0.0])];
  let incidents=[game::Incident{position:[1000.0,0.0],..Default::default()}];
  order(&grid,&incidents,&mut vehicles,0,[1000.0,0.0]);
  assert!(!drive(&grid,&mut vehicles,30.0));
  assert!(!vehicles[0].unit.moving()&&vehicles[0].unit.place()[0]>950.0);
  // Sent to the same incident the second one stops next to the first. It is at the incident although it
  // stands outside the ring; sent on to open ground it no longer is.
  order(&grid,&incidents,&mut vehicles,1,[1000.0,0.0]);
  assert!(!drive(&grid,&mut vehicles,30.0));
  let (a,b)=(vehicles[0].unit.place(),vehicles[1].unit.place());
  assert!(!vehicles[1].unit.moving()&&(game::WORK_RADIUS..500.0).contains(&(a[0]-b[0]).hypot(a[1]-b[1])));
  assert_eq!(vehicles[1].post(),[1000.0,0.0]);
  order(&grid,&incidents,&mut vehicles,1,[0.0,-1000.0]);
  assert_eq!(vehicles[1].post(),b);
  // Head on, both get past each other.
  let mut vehicles=vec![truck([-1500.0,0.0]),truck([1500.0,0.0])];
  vehicles[1].unit.heading=std::f32::consts::PI;
  order(&grid,&[],&mut vehicles,0,[1500.0,400.0]);
  order(&grid,&[],&mut vehicles,1,[-1500.0,400.0]);
  assert!(!drive(&grid,&mut vehicles,40.0));
  assert!(vehicles.iter().all(|v|!v.unit.moving()));
 }
 #[test] fn a_vehicle_follows_what_a_script_set_unless_it_makes_no_sense(){
  let mut vehicle=truck([0.0,0.0]);
  vehicle.parts.push(Part{name:"adi".into(),model:ModelId::default(),position:[0.0;3],rotation:[0.0;9],shown:true,door:None});
  let mut thing=Thing::new(1,"1_RTW_1","rtw.e4p",scripts::VEHICLE,[300.0,-200.0,0.0]);
  thing.rotation=[0.0,-1.0,0.0, 1.0,0.0,0.0, 0.0,0.0,1.0];
  thing.children.insert("adi".into(),false);
  vehicle.follow(&thing,true,|_,_|0.0);
  assert_eq!((vehicle.unit.place(),vehicle.home,vehicle.parts[0].shown),([300.0,-200.0],[300.0,-200.0],false));
  assert!((vehicle.unit.heading-std::f32::consts::FRAC_PI_2).abs()<1e-6);
  let mut stage=scripts::Stage::default();
  stage.add(Thing::new(2,"1_RTW_2","rtw.e4p",scripts::VEHICLE,[0.0;3]));
  let mut ask=|name:&str,args:&[em4_script::interp::Value]|em4_script::interp::Host::call(&mut stage,Some(&em4_script::interp::Value::Native("Thing".into(),2)),name,args).unwrap().float();
  let usual=ask("GetSpeed",&[]);
  for (name,args) in [("SetSpeed",&[em4_script::interp::Value::Float(5.0)][..]),("RemoveFromRouter",&[])]{ask(name,args);}
  assert_eq!((usual,ask("GetSpeed",&[])),(11.25,5.0));
  let mut slow=truck([0.0,0.0]);
  slow.follow(stage.thing(2).unwrap(),false,|_,_|0.0);
  assert_eq!((slow.unit.top_speed,slow.aloft,vehicle.aloft),(200.0,true,false));
  thing.rotation=[f64::NAN;9];
  thing.position=[900.0,900.0,0.0];
  vehicle.follow(&thing,true,|_,_|0.0);
  assert_eq!(vehicle.unit.place(),[300.0,-200.0]);
 }
 #[test] fn a_sample_fades_with_its_distance_from_the_camera(){
  assert_eq!([0.0,4000.0,20000.0].map(loudness),[1.0,0.375,0.0]);
  assert_eq!([0.0,600.0,5000.0].map(nearby),[1.0,0.5,0.0]);
 }
 #[test] fn a_vehicle_with_no_way_round_waits_and_then_drives_through(){
  // A lane between two walls, too narrow to pass the vehicle that stands in it.
  let mut grid=Grid::new([2048.0,2048.0]);
  for i in 0..256 {for y in [-160.0,160.0]{grid.block([i as f32*16.0-2048.0,y]);}}
  let mut vehicles=vec![truck([-1000.0,0.0]),truck([0.0,0.0])];
  order(&grid,&[],&mut vehicles,0,[1000.0,0.0]);
  assert!(!drive(&grid,&mut vehicles,5.0));
  assert!(vehicles[0].unit.speed==0.0&&vehicles[0].unit.moving());
  assert!(drive(&grid,&mut vehicles,30.0));
  assert!(!vehicles[0].unit.moving()&&vehicles[0].unit.place()[0]>950.0);
 }
 #[test] fn road_blocks_are_driven_round(){
  let grid=Grid::new([2000.0,2000.0]);
  let strip:Vec<[f32;2]>=(0..16).map(|i|[0.0,i as f32*32.0-250.0]).collect();
  let way=|grid:&Grid|grid.path([-800.0,0.0],[800.0,0.0]).unwrap();
  assert_eq!((way(&skirting(&grid,&[])).len(),way(&skirting(&grid,&strip)).len()>1),(1,true));
 }
 #[test] fn a_vehicle_stops_before_its_nose_is_in_a_wall(){
  let mut grid=Grid::new([2048.0,2048.0]);
  for i in 0..64 {grid.block([500.0,i as f32*16.0-512.0]);}
  let from=[-1000.0,0.0];
  // The wall fills the cell from x = 480; the nose of a 150 long front end has to stay out of it.
  let mut route=vec![[450.0,0.0]];
  stop_short(&grid,&mut route,from,150.0);
  assert!(route[0][1]==0.0&&route[0][0]+150.0<=480.0&&route[0][0]+150.0>440.0);
  // With nothing ahead the goal stays where it is.
  let mut route=vec![[0.0,0.0],[0.0,300.0]];
  stop_short(&grid,&mut route,from,150.0);
  assert_eq!(route,vec![[0.0,0.0],[0.0,300.0]]);
 }
 #[test] fn water_is_blocked_where_the_ground_lies_under_it(){
  // A basin 16 units deep in the middle of a 17 x 17 map, with a deck across its middle row.
  let low=|i:usize|(4..13).contains(&(i%17))&&(4..13).contains(&(i/17));
  let lake=Liquid{name:"lake".into(),id:1,points:[[-400.0,-400.0],[400.0,-400.0],[400.0,400.0],[-400.0,400.0]].map(|p|[p[0],p[1],-4.0]).to_vec(),half_width:None,material:"Liquid2".into()};
  let mut map=Map{version:0x123,width:17,height:17,heights:(0..289).map(|i|if low(i){32512-256}else{32512}).collect(),
   floor_texture:String::new(),outline:Vec::new(),declared_objects:None,objects:Vec::new(),areas:Vec::new(),triggers:Vec::new(),liquids:vec![lake],paths:Vec::new(),spawn_points:Vec::new(),bridge_points:Vec::new(),landings:Vec::new(),gates:Vec::new(),hour:None,stops:Vec::new(),halts:Vec::new(),fires:Vec::new(),view:None,cameras:Vec::new(),talk:Default::default(),sky:Default::default(),ambience:Vec::new(),light:String::new(),scoring:None,warnings:Vec::new()};
  let mut grid=Grid::new(map.half_extent());
  let mut x=-300.0;
  while x<=300.0{grid.raise([x,0.0],0.0);x+=16.0;}
  let mut walls=grid.clone();
  walls.block([100.0,100.0]);
  let water=waterways(&map,&walls);
  assert!(water.is_free([-100.0,-100.0])&&!water.is_free([350.0,350.0])&&!water.is_free([100.0,100.0]));
  assert_eq!(surface_z(&map,&water,-100.0,-100.0),-4.0);
  // Somebody in the water stays at its surface, somebody on a platform over it stays up there, and nobody floats in the air.
  grid.water=Some(water.into());
  grid.floor([-100.0,-100.0],200.0);
  assert_eq!([5.0,205.0,120.0].map(|z|[footing(&map,&grid,-100.0,-100.0,z),standing(&map,&grid,-100.0,-100.0,z)]),[[5.0;2],[200.0,205.0],[-16.0;2]]);
  block_water(&mut grid,&map);
  // The basin is under water, its rim inside the outline is dry, and so is the deck.
  assert!(!grid.is_free([100.0,100.0])&&!grid.is_free([-150.0,-150.0])&&grid.is_free([350.0,350.0])&&grid.is_free([450.0,450.0]));
  assert!(grid.is_free([0.0,0.0])&&grid.is_free([150.0,0.0]));
  // A flood takes the road from the vehicles and gives it to the boats, but not the wall in it. Where a wall kept them
  // apart from the start, nothing changes.
  let lake=std::mem::take(&mut map.liquids);
  let mut grid=walls.clone();
  let mut covers=Covers::default();
  (covers.things,covers.bare)=(walls.clone(),walls.emptied());
  rise(&mut grid,&map,&mut covers);
  assert!(grid.is_free([-150.0,-150.0])&&!grid.under(true).is_free([-150.0,-150.0]));
  map.liquids=lake;
  rise(&mut grid,&map,&mut covers);
  assert!(!grid.is_free([-150.0,-150.0])&&grid.is_free([450.0,450.0]));
  assert!(grid.under(true).is_free([-150.0,-150.0])&&!grid.under(true).is_free([100.0,100.0]));
  // A river covers what lies within its reach of its course.
  map.liquids=vec![Liquid{name:"river".into(),id:2,points:vec![[-100.0,-500.0,-4.0],[-100.0,500.0,-4.0]],half_width:Some(60.0),material:"River2".into()}];
  let mut grid=Grid::new(map.half_extent());
  block_water(&mut grid,&map);
  assert!(!grid.is_free([-100.0,100.0])&&!grid.is_free([-150.0,-150.0])&&grid.is_free([100.0,100.0]));
 }
 #[test] fn a_click_means_the_nearest_object_within_reach(){
  let objects=[(1,[0.0,0.0,0.0],true),(2,[60.0,0.0,0.0],true),(3,[500.0,0.0,0.0],true),(4,[50.0,10.0,0.0],false)];
  assert_eq!(object_at(objects.into_iter(),[50.0,10.0,0.0],|_|false),Some(2));
  assert_eq!(object_at(objects.into_iter(),[300.0,0.0,0.0],|_|true),None);
  // What a command asks for goes before what lies nearer.
  assert_eq!(object_at(objects.into_iter(),[50.0,10.0,0.0],|id|id==1),Some(1));
  assert_eq!(object_at(objects.into_iter(),[50.0,10.0,0.0],|id|id==4),Some(4));
 }
 #[test] fn an_outline_is_cut_into_triangles_that_fill_it(){
  // An L, once in each direction round.
  let mut outline:Vec<[f32;3]>=[[0.0,0.0],[4.0,0.0],[4.0,1.0],[1.0,1.0],[1.0,3.0],[0.0,3.0]].map(|p|[p[0],p[1],7.0]).to_vec();
  for _ in 0..2 {
   let indices=ears(&outline);
   let area:f32=indices.chunks_exact(3).map(|t|{
    let [a,b,c]=[t[0],t[1],t[2]].map(|i|outline[i as usize]);
    ((b[0]-a[0])*(c[1]-a[1])-(b[1]-a[1])*(c[0]-a[0])).abs()/2.0
   }).sum();
   assert_eq!((indices.len(),area),(12,6.0));
   outline.reverse();
  }
  let lake=Liquid{name:String::new(),id:0,points:outline,half_width:None,material:String::new()};
  assert_eq!(water_mesh(&lake).0.len(),6);
  let river=Liquid{name:String::new(),id:0,points:vec![[0.0,0.0,7.0],[0.0,10.0,7.0],[0.0,30.0,7.0]],half_width:Some(2.0),material:String::new()};
  let (vertices,indices)=water_mesh(&river);
  assert_eq!((vertices.len(),indices.len(),vertices[0].pos,vertices[5].pos),(6,12,[-2.0,0.0,7.0],[2.0,30.0,7.0]));
 }
 #[test] fn a_band_runs_from_one_point_to_the_other(){
  let m=band([0.0,0.0,5.0],[0.0,100.0,25.0],4.0);
  assert_eq!(transform_point(m,[-1.0,-1.0,0.0]),[4.0,0.0,5.0,1.0]);
  assert_eq!(transform_point(m,[1.0,1.0,0.0]),[-4.0,100.0,25.0,1.0]);
 }
 #[test] fn a_vehicle_has_a_short_name_and_an_effect_as_many_layers_as_wanted(){
  assert_eq!(["Tanklöschfahrzeug (TLF)","Streifenwagen"].map(short),["TLF","Streifenwagen"]);
  let layer=|additive,haze|Layer{additive,haze,..em4_formats::emitter::Layer::default()};
  let (fire,smoke,air)=(layer(true,false),layer(false,false),layer(true,true));
  assert_eq!([0,1,2].map(|much|[&fire,&smoke,&air].map(|layer|seen(layer,much))),[[true,false,false],[true,true,false],[true,true,true]]);
 }
 #[test] fn a_light_is_on_always_at_night_or_when_told(){
  let mut thing=Thing::new(5,"lamp","mod:Prototypes/Objects/lamp.e4p",scripts::OBJECT,[0.0;3]);
  let light=|kind,by_day|Blinker{thing:5,kind,by_day,model:ModelId::default(),slot:0,glow:None,flash:[0.0;2]};
  let on=|thing:&Thing|[light(lamps::PLAIN,true),light(lamps::PLAIN,false),light(lamps::SPECIAL,true),light(signals::RED,true)].map(|light|[light.on(thing,0.0),light.on(thing,1.0)]);
  assert_eq!(on(&thing),[[true,true],[false,true],[false,false],[false,false]]);
  (thing.lights.special,thing.signal)=(true,signals::RED);
  assert_eq!(on(&thing),[[true,true],[false,true],[true,true],[true,true]]);
 }
 #[test] fn a_corona_faces_the_camera_and_stands_before_its_light(){
  // The camera looks along +y from 100 away, so the quad stands 10 nearer and spans x and z.
  let m=billboard([0.0,0.0,50.0],[0.0,-100.0,50.0],[1.0,0.0,0.0],[0.0,0.0,1.0],10.0);
  assert_eq!(transform_point(m,[1.0,1.0,0.0]),[10.0,-10.0,60.0,1.0]);
  assert_eq!(transform_point(m,[-1.0,-1.0,0.0]),[-10.0,-10.0,40.0,1.0]);
 }
 /// A folder with one car that wears two pictures.
 fn garage(name:&str)->PathBuf{
  let root=std::env::temp_dir().join(format!("openem4-{name}-{}",std::process::id())).join("Data");
  fs::create_dir_all(&root).unwrap();
  let surface=|picture:&str|format!("SRF, body, 0, 0, 0, {picture}, 517, 0, 0, 0, , 0, 0\n");
  fs::write(root.join("car.v3o"),format!("[VNUM=1.43]\n{}{}D,0,0,0,0,256,0,0,0\nD,100,0,0,0,256,0,1024,0\nD,0,100,0,0,256,0,0,1024\nP,3,1,2,3,0,0,0,0,1\n",surface("new.png"),surface("old.png"))).unwrap();
  for name in ["new.png","old.png"]{image::save_buffer(root.join(name),&[9;4],1,1,image::ColorType::Rgba8).unwrap();}
  let word=|text:&str|(text.len() as u32).to_le_bytes().into_iter().chain(text.encode_utf16().flat_map(u16::to_le_bytes)).collect::<Vec<u8>>();
  fs::write(root.join("car.e4p"),[word("ModelName"),4u32.to_le_bytes().to_vec(),word("mod:car.v3o")].concat()).unwrap();
  root
 }
 #[test] fn what_is_read_ahead_comes_with_its_pictures(){
  let root=garage("ahead");
  let mut ahead=Ahead::new(&root,["mod:none.e4p","mod:car.e4p","mod:Car.e4p"].into_iter());
  let mut pictures=HashMap::new();
  assert_eq!(ahead.take("mod:car.e4p",&mut pictures).unwrap().unwrap().0.surfaces.len(),2);
  let mut names:Vec<_>=pictures.iter().map(|(path,picture)|(path.rsplit(['/','\\']).next().unwrap(),picture.is_ok())).collect();
  names.sort();
  assert_eq!(names,[("new.png",true),("old.png",true)]);
  assert!(ahead.take("mod:none.e4p",&mut pictures).unwrap().is_err());
  // Nobody reads what was not on the map; the caller does it.
  assert!(ahead.take("mod:other.e4p",&mut pictures).is_none());
  fs::remove_dir_all(root.parent().unwrap()).unwrap();
 }
 #[test] fn the_workshop_reads_a_prototype_once_and_decodes_only_unknown_pictures(){
  let root=garage("workshop");
  let old=assets::load_static(&root,"mod:car.e4p").unwrap().surfaces[1].texture.clone();
  let mut workshop=Workshop::new(root.clone());
  let wait=|workshop:&mut Workshop,prototype:&str|{
   let since=Instant::now();
   while !workshop.ready(prototype,||HashSet::from([old.clone()])){assert!(since.elapsed()<Duration::from_secs(10));thread::sleep(Duration::from_millis(1));}
   workshop.ready.remove(prototype).unwrap()
  };
  assert!(!workshop.ready("mod:car.e4p",||HashSet::from([old.clone()])));
  let car=wait(&mut workshop,"mod:car.e4p");
  assert_eq!(car.parts.unwrap().0.vertices.len(),3);
  assert_eq!(car.pictures.iter().map(|(path,picture)|(path.ends_with("new.png"),picture.clone().unwrap())).collect::<Vec<_>>(),[(true,assets::Picture::Pixels(1,1,vec![9;4]))]);
  // What was handed out is ordered anew, its pictures are known by then. A broken one is ready as well.
  assert!(wait(&mut workshop,"mod:car.e4p").pictures.is_empty());
  assert!(wait(&mut workshop,"mod:none.e4p").parts.is_err());
  fs::remove_dir_all(root.parent().unwrap()).unwrap();
 }
 #[test] fn the_wind_starts_over_and_every_part_has_its_own_time(){
  let frames=|vertex,lasts|vec![(lasts,0.0),(lasts,4.0),(0.001,0.0)].into_iter().map(|(lasts,by)|Frame{name:"wind".into(),lasts,moved:vec![(vertex,[by,0.0,0.0],[0.0;3])]}).collect::<Vec<_>>();
  let still=vec![Vertex{position:[0.0;3],normal:[0.0;3],uv:[0.0;2]};2];
  let mut sway=Sway{still,parts:vec![(Arc::new(frames(0,1.0)),0.0),(Arc::new(frames(1,2.0)),0.0)]};
  assert_eq!(sway.reach(),4.0);
  assert_eq!(sway.ahead(0.25).vertices().iter().map(|vertex|vertex.position[0]).collect::<Vec<_>>(),[2.0,2.0]);
  let mut after=|dt|{sway.pass(dt);sway.vertices().iter().map(|vertex|vertex.position[0]).collect::<Vec<_>>()};
  assert_eq!(after(1.0),[4.0,2.0]);
  assert_eq!(after(1.5),[2.0,3.0]);
 }
 #[test] fn an_animation_played_once_stays_at_its_end_and_others_go_round(){
  assert_eq!([0.0,0.5,0.99,1.0,2.6].map(|cycles|due(cycles,10,true)),[0,5,9,9,9]);
  assert_eq!([0.0,0.5,0.99,1.0,2.6].map(|cycles|due(cycles,10,false)),[0,5,9,0,5]);
 }
 #[test] fn one_who_treats_kneels_down_first_and_gets_up_again(){
  let kneels=scripts::TREATING;
  assert_eq!(between("",kneels,true,true),[None,Some("kneeldown")]);
  assert_eq!(between(kneels,"",true,true),[Some("standup"),None]);
  // One called off while he still goes down has nothing to get up from, and one who shoots kneels as he did to aim.
  assert_eq!(between(kneels,"",true,false),[None,None]);
  assert_eq!(between("targetrifle","shootrifle",true,true),[None,None]);
  // Who was on his feet falls; who was carried there or lay there when the map began does not.
  assert_eq!([true,false].map(|up|between("",scripts::LYING,up,true)),[[Some(assets::FALLS),None],[None,None]]);
 }
 #[test] fn a_case_hangs_from_a_lowered_hand_and_a_gun_points_along_it(){
  // An arm that hangs down has the fingers, the x of the hand, down and its z ahead.
  let lowered=[[0.0,0.0,-1.0,0.0],[0.0,1.0,0.0,0.0],[1.0,0.0,0.0,0.0],[5.0,-20.0,40.0,1.0]];
  let at=|model:&str,p:[f32;3]|{let q=transform_point(mul(lowered,grip(model)),p);[q[0],q[1],q[2]]};
  assert_eq!(at("mod:Models/Objects/Equipment/emcase.v3o",[3.0,0.0,-10.0]),[8.0,-20.0,30.0]);
  assert_eq!(at("Equipment\\Gun.V3O",[10.0,0.0,0.0]),[5.0,-20.0,30.0]);
 }
 #[test] fn triangles_are_grouped_by_surface(){
  let v=|x:f32|Vertex{position:[x,0.0,0.0],normal:[0.0,0.0,1.0],uv:[0.0,0.0]};
  let s=|n:&str|Surface{name:n.into(),texture:format!("{n}.dds"),shine:Shine::None,see_through:true};
  let mesh=Mesh{version:"1.43".into(),sways:Vec::new(),vertices:vec![v(0.0),v(1.0),v(2.0),v(3.0)],surfaces:vec![s("a"),s("b")],warnings:Vec::new(),
   triangles:vec![Triangle{indices:[0,1,2],surface_index:1},Triangle{indices:[1,2,3],surface_index:0},Triangle{indices:[0,2,3],surface_index:1}]};
  let (vertices,indices,runs)=model_buffers(&mesh);
  assert_eq!(vertices.len(),4);
  assert_eq!(indices,vec![1,2,3,0,1,2,0,2,3]);
  assert_eq!(runs,vec![(0..3,0),(3..9,1)]);
 }
}
