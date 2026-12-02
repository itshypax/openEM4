//! Opens a map as a world: terrain, floor texture and every placed object, with a game-style camera.
use std::{collections::{HashMap,HashSet},error::Error,fs,ops::Range,path::Path,sync::Arc,time::Instant};
use em4_formats::{e4m::{self,Map},eft,v3o_mesh::Mesh};
use em4_render::{camera::{model_matrix,Mat4,OrbitCamera},world::{Batch,FloorTiles,ModelVertex,TerrainVertex,TextureId,WorldRenderer}};
use winit::{
 event::{ElementState,Event,MouseButton,MouseScrollDelta,WindowEvent},
 event_loop::{ControlFlow,EventLoop},
 keyboard::{KeyCode,PhysicalKey},
 window::WindowBuilder,
};
use crate::assets;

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

#[derive(Default)]
struct LoadReport {objects:usize,models:usize,textures:usize,missing_textures:usize,persons_skipped:usize,failed:Vec<(String,usize,String)>,warnings:std::collections::BTreeSet<String>}

fn load_objects(renderer:&mut WorldRenderer,root:&Path,map:&Map)->Result<LoadReport,String>{
 let mut report=LoadReport::default();
 let mut instances:HashMap<String,(String,Vec<Mat4>)>=HashMap::new();
 let mut order=Vec::new();
 for object in &map.objects {
  let key=object.prototype.to_ascii_lowercase();
  // shortcut: persons need skeletal animation to look like anything, so they are left out.
  if key.contains("/persons/"){report.persons_skipped+=1;continue;}
  instances.entry(key.clone()).or_insert_with(||{order.push(key);(object.prototype.clone(),Vec::new())})
   .1.push(model_matrix(object.position,&object.rotation));
 }
 let fallback=renderer.add_texture(2,2,&[220,220,220,255,120,120,120,255,120,120,120,255,220,220,220,255])?;
 let mut textures:HashMap<String,TextureId>=HashMap::new();
 for key in &order {
  let (prototype,transforms)=&instances[key];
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
  renderer.add_model(&vertices,&indices,batches,transforms);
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
   WindowEvent::MouseInput{state,button:MouseButton::Right|MouseButton::Middle,..}=>rotating=state==ElementState::Pressed,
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
    match renderer.render(camera.view_proj(renderer.aspect())){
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
