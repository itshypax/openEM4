//! Opens a map as a world: terrain, floor texture and every placed object, with a game-style camera.
//! Vehicles on the map can be selected and sent to a point on the ground.
use std::{collections::{HashMap,HashSet},error::Error,fs,ops::Range,path::Path,sync::Arc,time::Instant};
use em4_formats::{e4m::{self,Map},eft,v3o_mesh::Mesh};
use em4_render::{camera::{model_matrix,Mat4,OrbitCamera},world::{Batch,FloorTiles,ModelId,ModelVertex,TerrainVertex,TextureId,WorldRenderer}};
use winit::{
 event::{ElementState,Event,MouseButton,MouseScrollDelta,WindowEvent},
 event_loop::{ControlFlow,EventLoop},
 keyboard::{KeyCode,PhysicalKey},
 window::WindowBuilder,
};
use crate::{assets,units::Unit};

#[derive(Default)]
pub struct Options {
 /// Start view: x, y, distance, yaw and pitch in degrees.
 pub camera:Option<[f32;5]>,
}

pub fn terrain_mesh(map:&Map)->(Vec<TerrainVertex>,Vec<u32>){
 let (w,h)=(map.width,map.height);
 let z=|ix:usize,iy:usize|map.vertex(ix,iy)[2];
 let mut vertices=Vec::with_capacity(w*h);
 for iy in 0..h{for ix in 0..w{
  // Central differences; rows run towards -y, so the previous row is the +y neighbour.
  let dx=(z((ix+1).min(w-1),iy)-z(ix.saturating_sub(1),iy))/((ix+1).min(w-1)-ix.saturating_sub(1)) as f32/e4m::CELL;
  let dy=(z(ix,iy.saturating_sub(1))-z(ix,(iy+1).min(h-1)))/((iy+1).min(h-1)-iy.saturating_sub(1)) as f32/e4m::CELL;
  let len=(dx*dx+dy*dy+1.0).sqrt();
  vertices.push(TerrainVertex{pos:map.vertex(ix,iy),normal:[-dx/len,-dy/len,1.0/len]});
 }}
 let mut indices=Vec::with_capacity((w-1)*(h-1)*6);
 for iy in 0..h-1{for ix in 0..w-1{
  let a=(iy*w+ix) as u32;let (b,c,d)=(a+1,a+w as u32,a+w as u32+1);
  indices.extend([a,c,b,b,c,d]);
 }}
 (vertices,indices)
}

/// Vertex and index data with the triangles grouped into one index run per surface.
pub fn model_buffers(mesh:&Mesh)->(Vec<ModelVertex>,Vec<u32>,Vec<(Range<u32>,usize)>){
 let vertices=mesh.vertices.iter().map(|v|ModelVertex{pos:v.position,normal:v.normal,uv:v.uv}).collect();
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

/// Where a ray meets the terrain, if it does so inside the map.
fn ground_hit(map:&Map,origin:[f32;3],direction:[f32;3])->Option<[f32;3]>{
 let at=|t:f32|[origin[0]+direction[0]*t,origin[1]+direction[1]*t,origin[2]+direction[2]*t];
 let above=|t:f32|{let p=at(t);p[2]-map.ground_z(p[0],p[1])};
 let half=map.half_extent();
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

/// A unit and the model instance that shows it.
struct Vehicle {unit:Unit,model:ModelId,instance:u32,name:String}

/// A green circle, drawn on the ground around the selected vehicle.
fn ring_pixels()->Vec<u8>{
 (0..64*64).flat_map(|i|{
  let d=((i%64) as f32-31.5).hypot((i/64) as f32-31.5)/32.0;
  [90,255,120,if (0.8..0.98).contains(&d){255}else{0}]
 }).collect()
}
fn marker_matrix(unit:Option<&Unit>)->Mat4{
 // Without a selection the ring waits far below the map.
 let (p,r)=unit.map_or(([0.0,0.0,-1e6],1.0),|u|(u.position,u.radius()*1.15));
 [[r,0.0,0.0,0.0],[0.0,r,0.0,0.0],[0.0,0.0,1.0,0.0],[p[0],p[1],p[2]+6.0,1.0]]
}

#[derive(Default)]
struct LoadReport {vehicles:Vec<Vehicle>,objects:usize,models:usize,textures:usize,missing_textures:usize,persons_skipped:usize,failed:Vec<(String,usize,String)>,warnings:std::collections::BTreeSet<String>}

fn load_objects(renderer:&mut WorldRenderer,root:&Path,map:&Map)->Result<LoadReport,String>{
 let mut report=LoadReport::default();
 let mut instances:HashMap<String,(String,Vec<usize>)>=HashMap::new();
 let mut order=Vec::new();
 for (index,object) in map.objects.iter().enumerate() {
  let key=object.prototype.to_ascii_lowercase();
  // shortcut: persons need skeletal animation to look like anything, so they are left out.
  if key.contains("/persons/"){report.persons_skipped+=1;continue;}
  instances.entry(key.clone()).or_insert_with(||{order.push(key);(object.prototype.clone(),Vec::new())})
   .1.push(index);
 }
 let fallback=renderer.add_texture(2,2,&[220,220,220,255,120,120,120,255,120,120,120,255,220,220,220,255])?;
 let mut textures:HashMap<String,TextureId>=HashMap::new();
 for key in &order {
  let (prototype,placed)=&instances[key];
  let transforms:Vec<Mat4>=placed.iter().map(|&i|model_matrix(map.objects[i].position,&map.objects[i].rotation)).collect();
  let mesh=match assets::load_static(root,prototype){
   Ok(mesh)=>mesh,
   Err(e)=>{report.failed.push((prototype.clone(),transforms.len(),e));continue;}
  };
  report.warnings.extend(mesh.warnings.iter().cloned());
  let (vertices,indices,runs)=model_buffers(&mesh);
  if indices.is_empty(){continue;}
  let mut batches=Vec::with_capacity(runs.len());
  for (range,surface) in runs {
   let path=&mesh.surfaces[surface].texture;
   let texture=match textures.get(path){
    Some(&id)=>id,
    None=>{
     let loaded=if path.is_empty(){None}else{
      assets::decode_image(Path::new(path)).and_then(|(w,h,pixels)|renderer.add_texture(w,h,&pixels))
       .map_err(|e|report.warnings.insert(format!("texture unreadable: {path}: {e}"))).ok()};
     if loaded.is_some(){report.textures+=1;}else{report.missing_textures+=1;}
     let id=loaded.unwrap_or(fallback);
     textures.insert(path.clone(),id);id
    }
   };
   batches.push(Batch{indices:range,texture});
  }
  let model=renderer.add_model(&vertices,&indices,batches,&transforms);
  if key.contains("/vehicles/") {
   let bounds=vertices.iter().fold(([f32::MAX;3],[f32::MIN;3]),|(low,high),v|
    (std::array::from_fn(|i|low[i].min(v.pos[i])),std::array::from_fn(|i|high[i].max(v.pos[i]))));
   let name=Path::new(prototype).file_stem().map(|s|s.to_string_lossy().into_owned()).unwrap_or_default();
   for (instance,&i) in placed.iter().enumerate() {
    let o=&map.objects[i];
    let unit=Unit::new(o.position,o.rotation,map.ground_z(o.position[0],o.position[1]),bounds);
    report.vehicles.push(Vehicle{unit,model,instance:instance as u32,name:name.clone()});
   }
  }
  report.models+=1;report.objects+=transforms.len();
 }
 Ok(report)
}

pub fn run(map_path:&Path,options:Options)->Result<(),Box<dyn Error>>{
 let started=Instant::now();
 let root=assets::data_root(map_path)?;
 let map=e4m::parse(&fs::read(map_path)?)?;
 for warning in &map.warnings{eprintln!("warning: {warning}");}
 let floor_path=assets::resolve_game_ref(&root,&map.floor_texture)
  .or_else(||Some(map_path.with_extension("eft")).filter(|p|p.is_file()))
  .ok_or_else(||format!("floor texture not found: {}",map.floor_texture))?;
 let floor=eft::parse(&fs::read(&floor_path)?)?;
 println!("Map {}: {}x{} grid, {} objects",map_path.display(),map.width,map.height,map.objects.len());

 let event_loop=EventLoop::new()?;
 let name=map_path.file_stem().map(|s|s.to_string_lossy().into_owned()).unwrap_or_default();
 let window=Arc::new(WindowBuilder::new().with_title(format!("openEM4 - {name}"))
  .with_inner_size(winit::dpi::LogicalSize::new(1600.0,900.0)).build(&event_loop)?);
 let mut renderer=pollster::block_on(WorldRenderer::new(window.clone()))?;
 let (vertices,indices)=terrain_mesh(&map);
 renderer.set_terrain(&vertices,&indices,map.half_extent(),
  FloorTiles{tiles_x:floor.tiles_x,tiles_y:floor.tiles_y,tile_size:eft::TILE_SIZE,bc1:&floor.tiles})?;
 let report=load_objects(&mut renderer,&root,&map)?;
 println!("Loaded {} objects as {} models, {} textures ({} missing), {} persons skipped, in {:.1} s",
  report.objects,report.models,report.textures,report.missing_textures,report.persons_skipped,started.elapsed().as_secs_f32());
 if !report.failed.is_empty(){
  eprintln!("{} prototypes ({} objects) could not be loaded:",report.failed.len(),report.failed.iter().map(|f|f.1).sum::<usize>());
  for (prototype,count,error) in report.failed.iter().take(12){eprintln!("  {count}x {prototype}: {error}");}
 }
 for warning in &report.warnings{eprintln!("warning: {warning}");}
 let mut vehicles=report.vehicles;
 println!("{} vehicles can be selected",vehicles.len());
 let ring=renderer.add_texture(64,64,&ring_pixels())?;
 let corner=|x:f32,y:f32|ModelVertex{pos:[x,y,0.0],normal:[0.0,0.0,1.0],uv:[(x+1.0)/2.0,(y+1.0)/2.0]};
 let marker=renderer.add_model(&[corner(-1.0,-1.0),corner(1.0,-1.0),corner(1.0,1.0),corner(-1.0,1.0)],&[0,1,2,0,2,3],
  vec![Batch{indices:0..6,texture:ring}],&[marker_matrix(None)]);
 let mut selected:Option<usize>=None;
 let mut right_press:Option<(f64,f64)>=None;

 let c=options.camera.unwrap_or([0.0,0.0,2500.0,-90.0,50.0]);
 let mut camera=OrbitCamera{target:[c[0],c[1],map.ground_z(c[0],c[1])],distance:c[2],yaw:c[3].to_radians(),pitch:c[4].to_radians()};
 let half=map.half_extent();
 let mut held:HashSet<KeyCode>=HashSet::new();
 let (mut rotating,mut cursor)=(false,(0.0f64,0.0f64));
 let (mut last_frame,mut fps_since,mut frames)=(Instant::now(),Instant::now(),0u32);
 event_loop.set_control_flow(ControlFlow::Poll);
 event_loop.run(move |event,target|match event {
  Event::WindowEvent{window_id,event} if window_id==window.id()=>match event {
   WindowEvent::CloseRequested=>target.exit(),
   WindowEvent::Resized(size)=>renderer.resize(size.width,size.height),
   WindowEvent::KeyboardInput{event,is_synthetic,..}=>if let PhysicalKey::Code(code)=event.physical_key {
    // Keys already down when the window gains focus belong to another program.
    if event.state==ElementState::Pressed{if !is_synthetic{held.insert(code);}}else{held.remove(&code);}
   },
   WindowEvent::Focused(false)=>{held.clear();rotating=false;},
   WindowEvent::MouseWheel{delta,..}=>{
    let steps=match delta{MouseScrollDelta::LineDelta(_,y)=>y,MouseScrollDelta::PixelDelta(p)=>p.y as f32/40.0};
    camera.distance=(camera.distance*0.88f32.powf(steps)).clamp(150.0,30_000.0);
   },
   WindowEvent::MouseInput{state,button,..}=>{
    let pressed=state==ElementState::Pressed;
    let (w,h)=renderer.size();
    let (origin,direction)=camera.ray([(cursor.0/w as f64*2.0-1.0) as f32,(1.0-cursor.1/h as f64*2.0) as f32],renderer.aspect());
    match button {
     MouseButton::Left if pressed=>{
      selected=vehicles.iter().enumerate().filter_map(|(i,v)|v.unit.hit(origin,direction).map(|t|(t,i)))
       .min_by(|a,b|a.0.total_cmp(&b.0)).map(|(_,i)|i);
      renderer.set_instance(marker,0,marker_matrix(selected.map(|i|&vehicles[i].unit)));
     },
     MouseButton::Right=>{
      // A right click is an order to the selected vehicle; dragging with the button held turns the camera.
      if pressed{right_press=Some(cursor);}
      else if let (Some(start),Some(i))=(right_press.take(),selected) {
       if (cursor.0-start.0).hypot(cursor.1-start.1)<5.0 {
        if let Some(p)=ground_hit(&map,origin,direction){vehicles[i].unit.target=Some([p[0],p[1]]);}
       }
      }
      rotating=pressed;
     },
     MouseButton::Middle=>rotating=pressed,
     _=>{},
    }
   },
   WindowEvent::CursorMoved{position,..}=>{
    if rotating {
     camera.yaw-=(position.x-cursor.0) as f32*0.005;
     camera.pitch=(camera.pitch+(position.y-cursor.1) as f32*0.005).clamp(0.2,1.5);
    }
    cursor=(position.x,position.y);
   },
   WindowEvent::RedrawRequested=>{
    let dt=last_frame.elapsed().as_secs_f32().min(0.1);last_frame=Instant::now();
    let down=|keys:&[KeyCode]|keys.iter().any(|k|held.contains(k)) as i32 as f32;
    let ahead=down(&[KeyCode::KeyW,KeyCode::ArrowUp])-down(&[KeyCode::KeyS,KeyCode::ArrowDown]);
    let side=down(&[KeyCode::KeyD,KeyCode::ArrowRight])-down(&[KeyCode::KeyA,KeyCode::ArrowLeft]);
    camera.yaw+=(down(&[KeyCode::KeyE])-down(&[KeyCode::KeyQ]))*1.5*dt;
    let (forward,right)=camera.ground_axes();
    let speed=camera.distance*1.2*dt;
    let x=(camera.target[0]+(forward[0]*ahead+right[0]*side)*speed).clamp(-half[0],half[0]);
    let y=(camera.target[1]+(forward[1]*ahead+right[1]*side)*speed).clamp(-half[1],half[1]);
    camera.target=[x,y,map.ground_z(x,y)];
    for (i,v) in vehicles.iter_mut().enumerate() {
     if v.unit.step(dt,|x,y|map.ground_z(x,y)) {
      renderer.set_instance(v.model,v.instance,model_matrix(v.unit.position,&v.unit.rotation()));
      if selected==Some(i){renderer.set_instance(marker,0,marker_matrix(Some(&v.unit)));}
     }
    }
    match renderer.render(camera.view_proj(renderer.aspect())){
     Ok(())=>{},
     Err(wgpu::SurfaceError::Lost|wgpu::SurfaceError::Outdated)=>{let s=window.inner_size();renderer.resize(s.width,s.height);},
     Err(wgpu::SurfaceError::OutOfMemory)=>target.exit(),
     Err(wgpu::SurfaceError::Timeout)=>log::warn!("GPU surface timeout"),
    }
    frames+=1;
    if fps_since.elapsed().as_secs_f32()>=1.0 {
     let unit=selected.map(|i|format!(" | {}",vehicles[i].name)).unwrap_or_default();
     window.set_title(&format!("openEM4 - {name} | {:.0} fps{unit}",frames as f32/fps_since.elapsed().as_secs_f32()));
     frames=0;fps_since=Instant::now();
    }
   },
   _=>{},
  },
  Event::AboutToWait=>window.request_redraw(),
  _=>{},
 })?;
 Ok(())
}

#[cfg(test)]
mod tests {
 use super::*;
 use em4_formats::v3o_mesh::{Surface,Triangle,Vertex};
 #[test] fn terrain_covers_the_grid_with_upward_normals(){
  let map=Map{version:0x123,width:3,height:2,heights:vec![32512,32512,32512+1024,32512,32512,32512+1024],
   floor_texture:String::new(),declared_objects:None,objects:Vec::new(),warnings:Vec::new()};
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
   floor_texture:String::new(),declared_objects:None,objects:Vec::new(),warnings:Vec::new()};
  let hit=ground_hit(&map,[0.0,0.0,100.0],[0.3,0.4,-1.0]).unwrap();
  assert!((hit[0]-30.0).abs()<0.1&&(hit[1]-40.0).abs()<0.1&&hit[2].abs()<0.1);
  assert!(ground_hit(&map,[0.0,0.0,100.0],[2.0,0.0,-1.0]).is_none());
  assert!(ground_hit(&map,[0.0,0.0,100.0],[0.0,0.0,1.0]).is_none());
 }
 #[test] fn triangles_are_grouped_by_surface(){
  let v=|x:f32|Vertex{position:[x,0.0,0.0],normal:[0.0,0.0,1.0],uv:[0.0,0.0]};
  let s=|n:&str|Surface{name:n.into(),texture:format!("{n}.dds")};
  let mesh=Mesh{version:"1.43".into(),vertices:vec![v(0.0),v(1.0),v(2.0),v(3.0)],surfaces:vec![s("a"),s("b")],warnings:Vec::new(),
   triangles:vec![Triangle{indices:[0,1,2],surface_index:1},Triangle{indices:[1,2,3],surface_index:0},Triangle{indices:[0,2,3],surface_index:1}]};
  let (vertices,indices,runs)=model_buffers(&mesh);
  assert_eq!(vertices.len(),4);
  assert_eq!(indices,vec![1,2,3,0,1,2,0,2,3]);
  assert_eq!(runs,vec![(0..3,0),(3..9,1)]);
 }
}
