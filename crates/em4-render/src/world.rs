//! World renderer: heightmap terrain with a tiled BC1 floor texture, plus instanced textured models.
//! Takes plain vertex and pixel data so it does not depend on the legacy file formats.
use std::{ops::Range,sync::Arc};
use wgpu::util::DeviceExt;
use winit::window::Window;
use crate::camera::{in_view,sunlight,transform_point,Mat4,SHADOWS};

/// Where the sun stands in the look of the game, whatever the hour.
pub const SUN:[f32;3]=[0.35,-0.45,0.82];

#[repr(C)]
#[derive(Clone,Copy,bytemuck::Pod,bytemuck::Zeroable)]
pub struct ModelVertex {pub pos:[f32;3],pub normal:[f32;3],pub uv:[f32;2]}
#[repr(C)]
#[derive(Clone,Copy,bytemuck::Pod,bytemuck::Zeroable)]
pub struct TerrainVertex {pub pos:[f32;3],pub normal:[f32;3]}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct TextureId(usize);
#[derive(Clone,Copy,Debug,Default,PartialEq,Eq)]
pub struct ModelId(usize);
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct CloudId(usize);
/// One particle of a cloud: where its square stands, and the colour and clearness its picture is tinted with.
#[repr(C)]
#[derive(Clone,Copy,bytemuck::Pod,bytemuck::Zeroable)]
pub struct Particle {pub transform:Mat4,pub tint:[f32;4]}
/// A run of indices drawn with one texture.
#[derive(Clone)]
pub struct Batch {pub indices:Range<u32>,pub texture:TextureId}
/// How many cells of floor the shader has room for. They come in fours.
const FLOOR_CELLS:usize=1024;
/// Floor texture as the map stores it: square BC1 tiles, and which of them lies on each cell of a grid over the map, `side` by `side`.
pub struct FloorTiles<'a> {pub side:usize,pub cells:&'a [u32],pub tile_size:u32,pub bc1:&'a [u8],
 /// The same tiles at half the size, a quarter and so on.
 pub smaller:&'a [Vec<u8>]}

/// How many colours of the light the shader blends between.
pub const STEPS:usize=17;
/// How far below 0 the ground of a map can reach, and above it. Lamps hang between.
pub const LOWEST:f32=2048.0;
/// How many lights that move about are shown at a time.
pub const SPOTS:usize=32;
/// How far above its outline a light still falls. Half of those of AUBPlus lie on the ground itself, where any slope would cut them.
const CLEARANCE:f32=40.0;

/// The light something that moves throws on what is below it: the corner 0, 0 of its picture, and from there the two edges.
#[derive(Clone,Copy)]
pub struct Spot {pub origin:[f32;3],pub along:[f32;2],pub across:[f32;2],pub colour:[f32;3],
 /// Whether it is the beam of headlights; else it is a circle.
 pub beam:bool,
 /// Where the lamp itself sits, if that is known.
 pub lamp:Option<[f32;3]>}
impl Spot {
 /// The numbers that turn a place into one on the picture, 0 to 1 along and across, then its height and kind.
 fn numbers(&self)->Option<[[f32;4];3]>{
  let ([x,y,z],[a,b],[c,d])=(self.origin,self.along,self.across);
  let area=a*d-b*c;
  let ([r,g,blue],kind)=(self.colour,if self.beam{2.0}else{1.0});
  area.is_normal().then(||[[d/area,-c/area,(c*y-d*x)/area,z+CLEARANCE],[-b/area,a/area,(b*x-a*y)/area,0.0],[r,g,blue,kind]])
 }
 /// The lamp that throws this light. A circle hangs over its middle, a beam starts at the edge where its picture ends.
 fn lamp(&self,night:f32)->Option<[[f32;4];4]>{
  let [along,across,colour]=self.numbers()?;
  let ([x,y,z],[a,b],[c,d])=(self.origin,self.along,self.across);
  // A beacon on a roof is seen all around, much farther than its circle on the ground.
  let night=if self.beam{night}else{night*1.6};
  let colour=[colour[0]*night,colour[1]*night,colour[2]*night,colour[3]];
  let reach=a.hypot(b).max(c.hypot(d));
  let row=|row:[f32;4],spare:f32|[row[0],row[1],row[2],spare];
  Some(if self.beam{[[x+a+c/2.0,y+b+d/2.0,z,reach*1.1],colour,row(along,110.0),across]}
  else{
   let [x,y,z]=self.lamp.unwrap_or([x+(a+c)/2.0,y+(b+d)/2.0,z+(reach*0.25).clamp(HANGS.0,HANGS.1)]);
   [[x,y,z+10.0,reach*SLANT],colour,row(along,150.0),across]})
 }
}
/// A lamp for the newer look: where it hangs, how far it shines, its colour, and how near to it nothing stands in its light but what holds it.
/// One that `hangs` shines down more than to its sides.
#[derive(Clone,Copy,Debug,PartialEq)]
pub struct Source {pub hangs:bool,pub at:[f32;3],pub reach:f32,pub colour:[f32;3],pub spare:f32}
/// How many lamps the newer look shows at a time, into how many squares a side it sorts them, and how many of them light one.
const LAMPS:usize=128;
const CELLS:usize=32;
const CELL_LAMPS:usize=8;
/// By how much a lamp that hangs reaches farther than the circle it throws on the ground, and how high one is at least that lies on its circle.
const SLANT:f32=1.35;
const HANGS:(f32,f32)=(20.0,90.0);
/// Everything the newer look knows of its lamps: the view from above, how many lamps there are, how wet it is and whether
/// that look is on, then for each square the numbers of its lamps, a byte each, and the lamps.
#[repr(C)]
#[derive(Clone,Copy,bytemuck::Pod,bytemuck::Zeroable)]
struct Night {above:Mat4,count:[f32;4],cells:[[u8;CELL_LAMPS];CELLS*CELLS],lamps:[[[f32;4];4];LAMPS]}
impl Night {
 /// The first of the lamps go before the others where there is no room for all.
 fn new(above:Mat4,wet:f32,lamps:impl Iterator<Item=[[f32;4];4]>)->Self{
  let mut night=Night{above,count:[0.0,wet,1.0,0.0],cells:[[255;CELL_LAMPS];CELLS*CELLS],lamps:[[[0.0;4];4];LAMPS]};
  let mut count=0;
  for lamp in lamps {
   let [x,y,z,reach]=lamp[0];
   let [px,py,..]=transform_point(above,[x,y,z]);
   let far=reach*above[0][0].abs().max(above[1][1].abs());
   let range=|p:f32|{let at=|v:f32|((v*0.5+0.5)*CELLS as f32).floor();(at(p-far).max(0.0) as usize)..((at(p+far)+1.0).clamp(0.0,CELLS as f32) as usize)};
   if range(px).is_empty()||range(py).is_empty(){continue;}
   if count==LAMPS{break;}
   for row in range(py){for column in range(px){if let Some(room)=night.cells[row*CELLS+column].iter_mut().find(|room|**room==255){*room=count as u8;}}}
   night.lamps[count]=lamp;
   count+=1;
  }
  night.count[0]=count as f32;
  night
 }
}
/// Rain and snow fill a cube with this side in front of the camera, and repeat beyond it.
pub const FALL:f32=2400.0;
/// How many drops and flakes are in that cube when they fall at their heaviest.
const DROPS:f32=9000.0;
const FLAKES:f32=9000.0;
/// How far the camera sees in the thickest fog before two thirds of what is there are gone.
const SIGHT:f32=3500.0;
/// What the sky does to the picture. Strengths go from 0 to 1.
#[derive(Clone,Copy,Default)]
pub struct Weather {
 pub fog:f32,pub fog_color:[u8;3],pub rain:f32,pub snow:f32,
 /// How far the rain and the snow have come, within the cube.
 pub rain_at:[f32;3],pub snow_at:[f32;3],
 /// Which way the rain falls, as long as it falls down by 1.
 pub lean:[f32;3],
 /// How bright lightning is right now.
 pub flash:f32,
}

#[repr(C)]
#[derive(Clone,Copy,bytemuck::Pod,bytemuck::Zeroable)]
struct CameraUniform {view_proj:Mat4,terrain:[f32;4],
 /// The colour of the fog and how much of it lies in one unit.
 fog:[f32;4],
 /// The eye and the side of the cube, the middle of the cube and how many drops, how far they are and how much the
 /// lamps are on, how far the flakes are and `LOWEST`, and the way the rain falls and the flash.
 eye:[f32;4],middle:[f32;4],rain:[f32;4],snow:[f32;4],lean:[f32;4],
 /// For how long the water has run.
 water:[f32;4],
 light:[[f32;4];STEPS],spots:[[[f32;4];3];SPOTS],
 /// From the world to the picture of the shadows; the way to the sun and how hard shadows are; how wide a pixel of that picture is, and with 1 or 0 whether the sky
 /// shows in what shines and whether shadows fall on things and on the ground.
 shadow:Mat4,sun:[f32;4],texel:[f32;4],
 /// Half the width and height of the picture one unit away, and the two numbers that turn its depth into how far away something is.
 lens:[f32;4]}
/// How a texture's surfaces are drawn: opaque, opaque with the sky on them, as water, blended with the sky on them, blended over what is behind them, brightening that by its own colour, or added to it as light, always or at night.
#[derive(Clone,Copy,PartialEq)]
enum Surface {Solid,Shiny,Water,Glass,Blended,Pane,Glow,Lamp}
impl Source {
 fn lamp(&self,night:f32)->[[f32;4];4]{
  let ([x,y,z],[r,g,b])=(self.at,self.colour.map(|part|part*night));
  [[x,y,z,self.reach],[r,g,b,1.0],[0.0,0.0,0.0,self.spare],[0.0,0.0,0.0,if self.hangs{1.0}else{0.0}]]
 }
}
struct Texture {view:wgpu::TextureView,bind:wgpu::BindGroup,surface:Surface}
struct Model {
 /// How far its vertices are from its place at most.
 reach:f32,
 /// Whether lamps shine through it, see `WorldRenderer::airy`.
 airy:bool,
 vertices:Span,indices:Span,batches:Vec<Batch>,instances:Span,
 /// Where each instance stands, and 0 for one that is not drawn.
 places:Vec<[f32;4]>}
/// What a particle does to what is behind it.
#[derive(Clone,Copy,PartialEq,Eq)]
pub enum Air {Covers,Adds,Bends}
struct Cloud {texture:TextureId,air:Air,particles:Vec<Particle>,room:u32}
/// How thick the slices of the air are, in units, that are drawn from the farthest to the nearest.
const SLICE:f32=60.0;
/// By how much flames count as nearer, or a fire would vanish in the smoke it makes itself. Smoke farther in front still covers them.
const AHEAD:f32=240.0;
/// The order in which particles are drawn: from far to near, but in one slice those with the same picture together. Then come those
/// that bend what is behind them. Gives the particles and which of them belong to which cloud.
fn sorted(clouds:&[Cloud],eye:[f32;3],ahead:[f32;3])->(Vec<Particle>,Vec<(usize,Range<u32>)>){
 let away=|p:&Particle|(0..3).map(|i|(p.transform[3][i]-eye[i])*ahead[i]).sum::<f32>();
 let mut order:Vec<(bool,i32,usize,f32,&Particle)>=clouds.iter().enumerate().flat_map(|(n,cloud)|cloud.particles.iter().map(move |p|{let away=away(p)-if cloud.air==Air::Adds{AHEAD}else{0.0};(cloud.air==Air::Bends,if cloud.air==Air::Bends{0}else{-(away/SLICE) as i32},n,-away,p)})).collect();
 order.sort_by(|a,b|(a.0,a.1,a.2).cmp(&(b.0,b.1,b.2)).then(a.3.total_cmp(&b.3)));
 let mut runs:Vec<(usize,Range<u32>)>=Vec::new();
 for (at,&(_,_,cloud,..)) in order.iter().enumerate() {
  match runs.last_mut(){Some((last,range)) if *last==cloud=>range.end+=1,_=>runs.push((cloud,at as u32..at as u32+1))}
 }
 (order.into_iter().map(|one|*one.4).collect(),runs)
}
struct Pipelines {solid:wgpu::RenderPipeline,shiny:wgpu::RenderPipeline,water:wgpu::RenderPipeline,glass:[wgpu::RenderPipeline;2],blended:[wgpu::RenderPipeline;2],pane:wgpu::RenderPipeline,glow:wgpu::RenderPipeline,lamp:wgpu::RenderPipeline,terrain:wgpu::RenderPipeline,
 smoke:wgpu::RenderPipeline,fire:wgpu::RenderPipeline,haze:wgpu::RenderPipeline,fall:wgpu::RenderPipeline}
/// The picture with more than one sample a pixel, and what draws the shadows: of whole surfaces, of those with holes, plain and shiny, and of the ground.
struct Modern {picture:wgpu::TextureView,shade:Shade,shaders:[wgpu::RenderPipeline;2],halo:[wgpu::RenderPipeline;4],bind:wgpu::BindGroup,above:wgpu::BindGroup,above_buffer:wgpu::Buffer,high:(wgpu::RenderPipeline,wgpu::BindGroup),whole:wgpu::RenderPipeline,cut:wgpu::RenderPipeline,shiny:wgpu::RenderPipeline,ground:wgpu::RenderPipeline}
/// How open to the sky each place in the picture is, and the picture without its water, which mirrors it.
/// `halo` is the picture and then its bright parts, each half as large as the one before.
struct Shade {halo:Vec<(wgpu::TextureView,wgpu::BindGroup)>,open:wgpu::TextureView,picture:wgpu::TextureView,depth:wgpu::BindGroup,both:wgpu::BindGroup,scene:wgpu::BindGroup}
/// How many times the bright parts of the picture are halved for their glow.
const HALOS:u32=5;
const HALO:wgpu::TextureFormat=wgpu::TextureFormat::Rgba16Float;
const PLAIN:wgpu::BindGroupLayoutDescriptor<'static>=wgpu::BindGroupLayoutDescriptor{label:Some("model texture"),entries:&[texture_entry(0,wgpu::TextureViewDimension::D2),sampler_entry(1)]};
const OPEN:wgpu::TextureFormat=wgpu::TextureFormat::Rg16Float;
/// How many samples a pixel has in the newer look. Every card can do four.
const SAMPLES:u32=4;
struct Terrain {vertices:wgpu::Buffer,indices:wgpu::Buffer,index_count:u32,bind:wgpu::BindGroup}

/// A piece of a buffer that many models share. wgpu makes each buffer as large as the next power of two.
struct Span {buffer:Arc<wgpu::Buffer>,range:std::ops::Range<u64>}
impl Span {fn slice(&self)->wgpu::BufferSlice<'_>{self.buffer.slice(self.range.clone())}}
/// How large the buffers are that models share. wgpu takes memory for smaller ones in advance, up to twice as much as it needs.
const SHARED:u64=33<<20;

const DEPTH:wgpu::TextureFormat=wgpu::TextureFormat::Depth32Float;
/// How many pixels a side the picture has that tells how high everything is.
const ABOVE:u32=2048;
/// How many of these pixels a side make one of the picture that tells how high the highest there is. The shader has it as `SQUARE`.
const SQUARE:u32=16;
const HIGH:wgpu::TextureFormat=wgpu::TextureFormat::R32Float;
const SHADOW:wgpu::TextureFormat=wgpu::TextureFormat::Depth16Unorm;

/// What moved since the last picture, sent to the graphics card in one piece: each `Queue::write_buffer` makes a buffer of
/// its own, and with hundreds of them a picture the memory of the process grew by megabytes a second.
#[derive(Default)]
struct Uploads {bytes:Vec<u8>,targets:Vec<(Target,u64,std::ops::Range<usize>)>,buffer:Option<wgpu::Buffer>}
enum Target {Vertices(usize),Instances(usize),Particles}
impl Uploads {
 fn add(&mut self,target:Target,offset:u64,bytes:&[u8]){
  let from=self.bytes.len();
  self.bytes.extend_from_slice(bytes);
  self.targets.push((target,offset,from..self.bytes.len()));
 }
}

/// How many bytes of textures may wait to be sent off.
const WAITING:usize=32<<20;
pub struct WorldRenderer {
 // It goes first, as memory cannot be given back to a card that is closed.
 shelf:crate::memory::Shelf,
 gpu:crate::Gpu,depth:wgpu::TextureView,
 /// A copy of the picture for what bends it, if the window can be copied from.
 behind:Option<wgpu::Texture>,
 camera_buffer:wgpu::Buffer,camera_layout:wgpu::BindGroupLayout,camera_bind:wgpu::BindGroup,lamps:wgpu::TextureView,beam:wgpu::TextureView,terrain_params:[f32;4],
 texture_layout:wgpu::BindGroupLayout,shiny_layout:wgpu::BindGroupLayout,floor_layout:wgpu::BindGroupLayout,sampler:wgpu::Sampler,
 pipes:Pipelines,
 /// What the newer look needs, or nothing while the picture is that of the game.
 modern:Option<Modern>,shadow:wgpu::TextureView,
 /// How high everything is that lamps can stand behind, and what the shader knows of the lamps.
 above:wgpu::TextureView,high:wgpu::TextureView,night_buffer:wgpu::Buffer,
 /// The lamps of the map and the flames, for the newer look.
 pub sources:Vec<Source>,pub flames:Vec<Source>,
 /// Whether the models that are added now let the light of lamps through: what holds a lamp and the crowns of trees, which
 /// seen from above would be as solid as a house.
 pub airy:bool,
 /// Where the sun stands, as a direction towards it, and how hard its shadows are, from 0 to 1. Only the newer look asks.
 pub sun:([f32;3],f32),
 /// How high the ground is where the camera looks.
 pub ground:f32,
 pub weather:Weather,
 /// The colours of the light, from a side that is turned away from the sun to one that faces it.
 pub light:[[f32;4];STEPS],
 /// How much the lamps are on, from 0 to 1.
 pub night:f32,
 /// For how many seconds the water has run.
 pub flow:f32,
 /// How bright the picture is under the windows, of 1 and between a half and one and a half.
 pub brightness:f32,
 /// Whether the next picture is wanted as a small one as well, and the last of those, without what the window puts over the map.
 pub glimpses:bool,pub glimpse:Option<Vec<u8>>,
 /// Whether paint and glass mirror the sky, and whether the shadows of the newer look fall on things and on the ground.
 pub shine:bool,
 pub shaded:[bool;2],
 evener:Option<wgpu::RenderPipeline>,
 /// The lights that move about, those that count most first.
 pub spots:Vec<Spot>,
 textures:Vec<Texture>,models:Vec<Model>,clouds:Vec<Cloud>,
 /// All particles in the order they are drawn, and which cloud each run of them is from.
 air:Option<wgpu::Buffer>,runs:Vec<(usize,Range<u32>)>,
 terrain:Option<Terrain>,
 /// Bytes of textures that were handed over and not sent off yet.
 waiting:usize,
 /// The buffer that takes the next models, how full it is, and what of that has yet to be sent.
 shared:Option<(Arc<wgpu::Buffer>,u64,Vec<u8>)>,
 uploads:Uploads,
}

fn light_view(gpu:&crate::Gpu,width:u32,height:u32,pixels:&[u8])->wgpu::TextureView{
 gpu.device.create_texture_with_data(&gpu.queue,&wgpu::TextureDescriptor{label:Some("light"),size:wgpu::Extent3d{width,height,depth_or_array_layers:1},
  mip_level_count:1,sample_count:1,dimension:wgpu::TextureDimension::D2,format:wgpu::TextureFormat::Rgba8UnormSrgb,usage:wgpu::TextureUsages::TEXTURE_BINDING,view_formats:&[]},
  wgpu::util::TextureDataOrder::LayerMajor,pixels).create_view(&Default::default())
}
fn camera_group(gpu:&crate::Gpu,layout:&wgpu::BindGroupLayout,[camera,night]:[&wgpu::Buffer;2],lamps:&wgpu::TextureView,beam:&wgpu::TextureView,[shadow,above,high]:[&wgpu::TextureView;3])->wgpu::BindGroup{
 let compare=gpu.device.create_sampler(&wgpu::SamplerDescriptor{mag_filter:wgpu::FilterMode::Linear,min_filter:wgpu::FilterMode::Linear,compare:Some(wgpu::CompareFunction::LessEqual),..Default::default()});
 let sampler=gpu.device.create_sampler(&wgpu::SamplerDescriptor{mag_filter:wgpu::FilterMode::Linear,min_filter:wgpu::FilterMode::Linear,..Default::default()});
 gpu.device.create_bind_group(&wgpu::BindGroupDescriptor{label:Some("camera"),layout,entries:&[wgpu::BindGroupEntry{binding:0,resource:camera.as_entire_binding()},
  wgpu::BindGroupEntry{binding:1,resource:wgpu::BindingResource::TextureView(lamps)},
  wgpu::BindGroupEntry{binding:2,resource:wgpu::BindingResource::Sampler(&sampler)},
  wgpu::BindGroupEntry{binding:3,resource:wgpu::BindingResource::TextureView(beam)},
  wgpu::BindGroupEntry{binding:4,resource:wgpu::BindingResource::TextureView(shadow)},
  wgpu::BindGroupEntry{binding:5,resource:wgpu::BindingResource::Sampler(&compare)},
  wgpu::BindGroupEntry{binding:6,resource:night.as_entire_binding()},
  wgpu::BindGroupEntry{binding:7,resource:wgpu::BindingResource::TextureView(above)},
  wgpu::BindGroupEntry{binding:8,resource:wgpu::BindingResource::TextureView(high)}]})
}
/// What finds the highest in each square of the view from above.
fn highest(device:&wgpu::Device,above:&wgpu::TextureView)->(wgpu::RenderPipeline,wgpu::BindGroup){
 let shader=device.create_shader_module(wgpu::ShaderModuleDescriptor{label:Some("high shader"),source:wgpu::ShaderSource::Wgsl(include_str!("world.wgsl").into())});
 let group=device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor{label:Some("high"),entries:&[wgpu::BindGroupLayoutEntry{binding:7,visibility:wgpu::ShaderStages::FRAGMENT,count:None,
  ty:wgpu::BindingType::Texture{sample_type:wgpu::TextureSampleType::Depth,view_dimension:wgpu::TextureViewDimension::D2,multisampled:false}}]});
 let layout=device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor{label:Some("high"),bind_group_layouts:&[&group],push_constant_ranges:&[]});
 let pipeline=device.create_render_pipeline(&wgpu::RenderPipelineDescriptor{label:Some("high"),layout:Some(&layout),
  vertex:wgpu::VertexState{module:&shader,entry_point:"vs_screen",buffers:&[],compilation_options:Default::default()},
  fragment:Some(wgpu::FragmentState{module:&shader,entry_point:"fs_high",compilation_options:Default::default(),targets:&[Some(HIGH.into())]}),
  primitive:Default::default(),depth_stencil:None,multisample:Default::default(),multiview:None});
 let bind=device.create_bind_group(&wgpu::BindGroupDescriptor{label:Some("high"),layout:&group,entries:&[wgpu::BindGroupEntry{binding:7,resource:wgpu::BindingResource::TextureView(above)}]});
 (pipeline,bind)
}
fn shadow_view(device:&wgpu::Device,side:u32,format:wgpu::TextureFormat)->wgpu::TextureView{
 device.create_texture(&wgpu::TextureDescriptor{label:Some("shadows"),size:wgpu::Extent3d{width:side,height:side,depth_or_array_layers:1},mip_level_count:1,sample_count:1,
  dimension:wgpu::TextureDimension::D2,format,usage:wgpu::TextureUsages::RENDER_ATTACHMENT|wgpu::TextureUsages::TEXTURE_BINDING,view_formats:&[]}).create_view(&Default::default())
}
fn screen_view(device:&wgpu::Device,config:&wgpu::SurfaceConfiguration,format:wgpu::TextureFormat,samples:u32)->wgpu::TextureView{
 device.create_texture(&wgpu::TextureDescriptor{label:Some("screen"),
  size:wgpu::Extent3d{width:config.width,height:config.height,depth_or_array_layers:1},
  mip_level_count:1,sample_count:samples,dimension:wgpu::TextureDimension::D2,format,
  usage:wgpu::TextureUsages::RENDER_ATTACHMENT|if format==DEPTH&&samples>1{wgpu::TextureUsages::TEXTURE_BINDING}else{wgpu::TextureUsages::empty()},view_formats:&[]}).create_view(&Default::default())
}
fn behind(device:&wgpu::Device,config:&wgpu::SurfaceConfiguration,modern:bool)->Option<wgpu::Texture>{
 (modern||config.usage.contains(wgpu::TextureUsages::COPY_SRC)).then(||device.create_texture(&wgpu::TextureDescriptor{label:Some("behind"),
  size:wgpu::Extent3d{width:config.width,height:config.height,depth_or_array_layers:1},
  mip_level_count:1,sample_count:1,dimension:wgpu::TextureDimension::D2,format:config.format,
  usage:wgpu::TextureUsages::TEXTURE_BINDING|wgpu::TextureUsages::COPY_DST|if modern{wgpu::TextureUsages::RENDER_ATTACHMENT}else{wgpu::TextureUsages::empty()},view_formats:&[]}))
}
const fn texture_entry(binding:u32,dimension:wgpu::TextureViewDimension)->wgpu::BindGroupLayoutEntry{
 wgpu::BindGroupLayoutEntry{binding,visibility:wgpu::ShaderStages::FRAGMENT,count:None,
  ty:wgpu::BindingType::Texture{sample_type:wgpu::TextureSampleType::Float{filterable:true},view_dimension:dimension,multisampled:false}}
}
const fn sampler_entry(binding:u32)->wgpu::BindGroupLayoutEntry{
 wgpu::BindGroupLayoutEntry{binding,visibility:wgpu::ShaderStages::FRAGMENT,count:None,
  ty:wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)}
}
/// Halves an RGBA image with a 2x2 box filter.
/// Whether a picture has soft alpha, for which its surfaces are drawn blended.
pub fn blended(pixels:&[u8])->bool{pixels.chunks_exact(4).any(|p|(24..=231).contains(&p[3]))}
/// A picture at half its size.
pub fn half_image(w:u32,h:u32,pixels:&[u8])->(u32,u32,Vec<u8>){
 let (nw,nh)=((w/2).max(1),(h/2).max(1));
 let mut out=Vec::with_capacity((nw*nh*4) as usize);
 let row=|y:u32|&pixels[(y.min(h-1)*w*4) as usize..][..(w*4) as usize];
 for y in 0..nh {
  let (upper,lower)=(row(y*2),row(y*2+1));
  // A picture one pixel wide has no second one to mix in.
  let next=if w>1{4}else{0};
  for x in (0..nw as usize).map(|x|x*8) {
   let (a,b,c,d)=(&upper[x..x+4],&upper[x+next..x+next+4],&lower[x..x+4],&lower[x+next..x+next+4]);
   out.extend_from_slice(&[0,1,2,3].map(|i|((a[i] as u32+b[i] as u32+c[i] as u32+d[i] as u32+2)/4) as u8));
  }
 }
 (nw,nh,out)
}

/// What `lens` in the shader holds, taken from the matrix: how far away something is comes out as `w/(depth-z)`.
fn lens(m:Mat4)->[f32;4]{
 let row=|r:usize|[m[0][r],m[1][r],m[2][r]];
 let dot=|a:[f32;3],b:[f32;3]|a[0]*b[0]+a[1]*b[1]+a[2]*b[2];
 let far=dot(row(2),row(3));
 [1.0/dot(row(0),row(0)).sqrt(),1.0/dot(row(1),row(1)).sqrt(),far,m[3][2]-far*m[3][3]]
}
fn world_pass<'a>(encoder:&'a mut wgpu::CommandEncoder,view:&'a wgpu::TextureView,resolve_target:Option<&'a wgpu::TextureView>,depth:&'a wgpu::TextureView,clear:Option<wgpu::Color>,store:wgpu::StoreOp)->wgpu::RenderPass<'a>{
 encoder.begin_render_pass(&wgpu::RenderPassDescriptor{label:Some("world pass"),
  color_attachments:&[Some(wgpu::RenderPassColorAttachment{view,resolve_target,ops:wgpu::Operations{load:clear.map_or(wgpu::LoadOp::Load,wgpu::LoadOp::Clear),store}})],
  depth_stencil_attachment:Some(wgpu::RenderPassDepthStencilAttachment{view:depth,
   depth_ops:Some(wgpu::Operations{load:if clear.is_some(){wgpu::LoadOp::Clear(1.0)}else{wgpu::LoadOp::Load},store:wgpu::StoreOp::Store}),stencil_ops:None}),
  timestamp_writes:None,occlusion_query_set:None})
}
/// The camera alone, for the pass that draws the shadows and cannot read them.
fn sun_layout(device:&wgpu::Device)->wgpu::BindGroupLayout{
 device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor{label:Some("sun"),entries:&[wgpu::BindGroupLayoutEntry{binding:0,visibility:wgpu::ShaderStages::VERTEX_FRAGMENT,count:None,
  ty:wgpu::BindingType::Buffer{ty:wgpu::BufferBindingType::Uniform,has_dynamic_offset:false,min_binding_size:None}}]})
}
fn depth_entry()->wgpu::BindGroupLayoutEntry{
 wgpu::BindGroupLayoutEntry{binding:6,visibility:wgpu::ShaderStages::FRAGMENT,count:None,
  ty:wgpu::BindingType::Texture{sample_type:wgpu::TextureSampleType::Depth,view_dimension:wgpu::TextureViewDimension::D2,multisampled:true}}
}
/// What the passes read that darken corners: the depth, that and how open each place is, and for water the picture without it.
fn shade_layouts(device:&wgpu::Device)->[wgpu::BindGroupLayout;3]{
 let flat=wgpu::TextureViewDimension::D2;
 [&[depth_entry()][..],&[depth_entry(),texture_entry(7,flat)],&[texture_entry(0,flat),texture_entry(1,flat),sampler_entry(2)]]
  .map(|entries|device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor{label:Some("shade"),entries}))
}
impl Shade {
 /// Everything here is as large as the window.
 fn new(device:&wgpu::Device,config:&wgpu::SurfaceConfiguration,depth:&wgpu::TextureView,scene:&wgpu::Texture)->Self{
  let open=device.create_texture(&wgpu::TextureDescriptor{label:Some("open"),size:wgpu::Extent3d{width:config.width.div_ceil(2),height:config.height.div_ceil(2),depth_or_array_layers:1},
   mip_level_count:1,sample_count:1,dimension:wgpu::TextureDimension::D2,format:OPEN,usage:wgpu::TextureUsages::RENDER_ATTACHMENT|wgpu::TextureUsages::TEXTURE_BINDING,view_formats:&[]}).create_view(&Default::default());
  let sampler=device.create_sampler(&wgpu::SamplerDescriptor{mag_filter:wgpu::FilterMode::Linear,min_filter:wgpu::FilterMode::Linear,..Default::default()});
  let [deep,both,water]=shade_layouts(device);
  let bind=|layout:&wgpu::BindGroupLayout,entries:&[wgpu::BindGroupEntry]|device.create_bind_group(&wgpu::BindGroupDescriptor{label:Some("shade"),layout,entries});
  let (picture,scene_view)=(scene.create_view(&Default::default()),scene.create_view(&Default::default()));
  let (depth,open_entry)=(wgpu::BindGroupEntry{binding:6,resource:wgpu::BindingResource::TextureView(depth)},|binding|wgpu::BindGroupEntry{binding,resource:wgpu::BindingResource::TextureView(&open)});
  let (depth,both,scene)=(bind(&deep,&[depth.clone()]),bind(&both,&[depth,open_entry(7)]),bind(&water,&[wgpu::BindGroupEntry{binding:0,resource:wgpu::BindingResource::TextureView(&picture)},open_entry(1),
   wgpu::BindGroupEntry{binding:2,resource:wgpu::BindingResource::Sampler(&sampler)}]));
  let plain=device.create_bind_group_layout(&PLAIN);
  let view=|n:u32|device.create_texture(&wgpu::TextureDescriptor{label:Some("halo"),size:wgpu::Extent3d{width:(config.width>>n).max(1),height:(config.height>>n).max(1),depth_or_array_layers:1},
   mip_level_count:1,sample_count:1,dimension:wgpu::TextureDimension::D2,format:HALO,usage:wgpu::TextureUsages::RENDER_ATTACHMENT|wgpu::TextureUsages::TEXTURE_BINDING,view_formats:&[]}).create_view(&Default::default());
  let halo=std::iter::once(scene_view).chain((1..=HALOS).map(view)).map(|view|{
   let bind=bind(&plain,&[wgpu::BindGroupEntry{binding:0,resource:wgpu::BindingResource::TextureView(&view)},wgpu::BindGroupEntry{binding:1,resource:wgpu::BindingResource::Sampler(&sampler)}]);
   (view,bind)
  }).collect();
  Self{halo,depth,both,scene,open,picture}
 }
}
/// What makes the picture brighter or darker by a factor, of which the constant for the blending is all but a half.
fn evener(device:&wgpu::Device,format:wgpu::TextureFormat)->wgpu::RenderPipeline{
 let shader=device.create_shader_module(wgpu::ShaderModuleDescriptor{label:Some("brightness shader"),source:wgpu::ShaderSource::Wgsl(include_str!("world.wgsl").into())});
 let layout=device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor{label:Some("brightness"),bind_group_layouts:&[],push_constant_ranges:&[]});
 let blend=wgpu::BlendComponent{src_factor:wgpu::BlendFactor::Dst,dst_factor:wgpu::BlendFactor::Constant,operation:wgpu::BlendOperation::Add};
 device.create_render_pipeline(&wgpu::RenderPipelineDescriptor{label:Some("brightness"),layout:Some(&layout),
  vertex:wgpu::VertexState{module:&shader,entry_point:"vs_screen",buffers:&[],compilation_options:Default::default()},
  fragment:Some(wgpu::FragmentState{module:&shader,entry_point:"fs_even",compilation_options:Default::default(),
   targets:&[Some(wgpu::ColorTargetState{format,blend:Some(wgpu::BlendState{color:blend,alpha:blend}),write_mask:wgpu::ColorWrites::COLOR})]}),
  primitive:Default::default(),depth_stencil:None,multisample:Default::default(),multiview:None})
}
/// What makes the glow: the bright parts of the picture, those half as large, those of twice the size on top, and all of it over the picture.
fn halo(device:&wgpu::Device,format:wgpu::TextureFormat,camera:&wgpu::BindGroupLayout)->[wgpu::RenderPipeline;4]{
 let shader=device.create_shader_module(wgpu::ShaderModuleDescriptor{label:Some("halo shader"),source:wgpu::ShaderSource::Wgsl(include_str!("world.wgsl").into())});
 let plain=device.create_bind_group_layout(&PLAIN);
 let layout=device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor{label:Some("halo"),bind_group_layouts:&[camera,&plain],push_constant_ranges:&[]});
 let one=wgpu::BlendComponent{src_factor:wgpu::BlendFactor::One,dst_factor:wgpu::BlendFactor::One,operation:wgpu::BlendOperation::Add};
 [("fs_bright",HALO,false),("fs_down",HALO,false),("fs_up",HALO,true),("fs_halo",format,true)].map(|(fs,format,adds)|
  device.create_render_pipeline(&wgpu::RenderPipelineDescriptor{label:Some(fs),layout:Some(&layout),
   vertex:wgpu::VertexState{module:&shader,entry_point:"vs_screen",buffers:&[],compilation_options:Default::default()},
   fragment:Some(wgpu::FragmentState{module:&shader,entry_point:fs,compilation_options:Default::default(),
    targets:&[Some(wgpu::ColorTargetState{format,blend:adds.then_some(wgpu::BlendState{color:one,alpha:one}),write_mask:wgpu::ColorWrites::COLOR})]}),
   primitive:Default::default(),depth_stencil:None,multisample:Default::default(),multiview:None}))
}
/// What measures how open each place is, and what darkens the picture by it.
fn shaders(device:&wgpu::Device,format:wgpu::TextureFormat,camera:&wgpu::BindGroupLayout)->[wgpu::RenderPipeline;2]{
 let shader=device.create_shader_module(wgpu::ShaderModuleDescriptor{label:Some("shade shader"),source:wgpu::ShaderSource::Wgsl(include_str!("world.wgsl").into())});
 let [deep,both,_]=shade_layouts(device);
 let dims=wgpu::BlendState{color:wgpu::BlendComponent{src_factor:wgpu::BlendFactor::Dst,dst_factor:wgpu::BlendFactor::Zero,operation:wgpu::BlendOperation::Add},alpha:wgpu::BlendComponent::OVER};
 [(&deep,"fs_open",OPEN,None,1),(&both,"fs_shut",format,Some(dims),SAMPLES)].map(|(group,fs,format,blend,count)|{
  let layout=device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor{label:Some(fs),bind_group_layouts:&[camera,group],push_constant_ranges:&[]});
  device.create_render_pipeline(&wgpu::RenderPipelineDescriptor{label:Some(fs),layout:Some(&layout),
   vertex:wgpu::VertexState{module:&shader,entry_point:"vs_screen",buffers:&[],compilation_options:Default::default()},
   fragment:Some(wgpu::FragmentState{module:&shader,entry_point:fs,compilation_options:Default::default(),
    targets:&[Some(wgpu::ColorTargetState{format,blend,write_mask:wgpu::ColorWrites::COLOR})]}),
   primitive:Default::default(),depth_stencil:None,multisample:wgpu::MultisampleState{count,..Default::default()},multiview:None})
 })
}
/// All pipelines for so many samples a pixel, and with more than one also those of the shadows.
fn pipelines(device:&wgpu::Device,format:wgpu::TextureFormat,[camera,plain,shine,floor]:[&wgpu::BindGroupLayout;4],samples:u32)->(Pipelines,Option<[wgpu::RenderPipeline;4]>){
 let shader=device.create_shader_module(wgpu::ShaderModuleDescriptor{label:Some("world shader"),
  source:wgpu::ShaderSource::Wgsl(include_str!("world.wgsl").into())});
 const MODEL:[wgpu::VertexAttribute;3]=wgpu::vertex_attr_array![0=>Float32x3,1=>Float32x3,2=>Float32x2];
 const INSTANCE:[wgpu::VertexAttribute;4]=wgpu::vertex_attr_array![3=>Float32x4,4=>Float32x4,5=>Float32x4,6=>Float32x4];
 const TERRAIN:[wgpu::VertexAttribute;2]=wgpu::vertex_attr_array![0=>Float32x3,1=>Float32x3];
 const PARTICLE:[wgpu::VertexAttribute;5]=wgpu::vertex_attr_array![0=>Float32x4,1=>Float32x4,2=>Float32x4,3=>Float32x4,4=>Float32x4];
 let particle_buffers=[wgpu::VertexBufferLayout{array_stride:std::mem::size_of::<Particle>() as u64,step_mode:wgpu::VertexStepMode::Instance,attributes:&PARTICLE}];
 let model_buffers=[
  wgpu::VertexBufferLayout{array_stride:std::mem::size_of::<ModelVertex>() as u64,step_mode:wgpu::VertexStepMode::Vertex,attributes:&MODEL},
  wgpu::VertexBufferLayout{array_stride:64,step_mode:wgpu::VertexStepMode::Instance,attributes:&INSTANCE}];
 let terrain_buffers=[wgpu::VertexBufferLayout{array_stride:std::mem::size_of::<TerrainVertex>() as u64,
  step_mode:wgpu::VertexStepMode::Vertex,attributes:&TERRAIN}];
  // Light is added to what is behind it; `weighted` light is dimmed by its own alpha first. The alpha of the
 // picture is not theirs to change: it says how the window covers what is behind it.
 let keep=wgpu::BlendComponent{src_factor:wgpu::BlendFactor::Zero,dst_factor:wgpu::BlendFactor::One,operation:wgpu::BlendOperation::Add};
 let light=|weighted:bool|wgpu::BlendState{alpha:keep,color:wgpu::BlendComponent{
  src_factor:if weighted{wgpu::BlendFactor::SrcAlpha}else{wgpu::BlendFactor::One},dst_factor:wgpu::BlendFactor::One,operation:wgpu::BlendOperation::Add}};
 let [_,_,scene]=shade_layouts(device);
 let pipeline=|label:&str,group:&wgpu::BindGroupLayout,vs:&str,fs:&str,buffers:&[wgpu::VertexBufferLayout],blend:wgpu::BlendState,depth_write:bool|{
  let layout=device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor{label:Some(label),
   bind_group_layouts:&[camera,group,&scene][..if fs=="fs_river"||fs.ends_with("_soft"){3}else{2}],push_constant_ranges:&[]});
  device.create_render_pipeline(&wgpu::RenderPipelineDescriptor{label:Some(label),layout:Some(&layout),
   vertex:wgpu::VertexState{module:&shader,entry_point:vs,buffers,compilation_options:Default::default()},
   fragment:Some(wgpu::FragmentState{module:&shader,entry_point:fs,compilation_options:Default::default(),
    targets:&[Some(wgpu::ColorTargetState{format,write_mask:if fs=="fs_leaves"{wgpu::ColorWrites::COLOR}else{wgpu::ColorWrites::ALL},
     blend:Some(blend)})]}),
   // Legacy models have no consistent winding, so nothing is culled.
   primitive:wgpu::PrimitiveState{cull_mode:None,..Default::default()},
   depth_stencil:Some(wgpu::DepthStencilState{format:DEPTH,depth_write_enabled:depth_write,depth_compare:wgpu::CompareFunction::Less,
    stencil:Default::default(),bias:Default::default()}),
   multisample:wgpu::MultisampleState{count:samples,alpha_to_coverage_enabled:fs=="fs_leaves",..Default::default()},multiview:None})
 };
 let solid=pipeline("solid models",plain,"vs_model",if samples>1{"fs_leaves"}else{"fs_solid"},&model_buffers,wgpu::BlendState::REPLACE,true);
 let shiny=pipeline("shiny models",shine,"vs_shiny","fs_shiny",&model_buffers,wgpu::BlendState::REPLACE,true);
 let water=pipeline("water",shine,"vs_model",if samples>1{"fs_river"}else{"fs_water"},&model_buffers,wgpu::BlendState::ALPHA_BLENDING,true);
 let glass=[("fs_glass_firm",true),("fs_glass",false)].map(|(fs,firm)|pipeline("glass models",shine,"vs_shiny",fs,&model_buffers,wgpu::BlendState::ALPHA_BLENDING,firm));
 let blended=[("fs_blended_firm",true),("fs_blended",false)].map(|(fs,firm)|pipeline("blended models",plain,"vs_model",fs,&model_buffers,wgpu::BlendState::ALPHA_BLENDING,firm));
 // Light hides nothing, and neither does a particle, so they leave the depth alone.
 let glow=pipeline("glowing models",plain,"vs_model","fs_glow",&model_buffers,light(false),false);
 let pane=pipeline("ceiling lights",plain,"vs_model","fs_glow",&model_buffers,wgpu::BlendState{alpha:keep,color:wgpu::BlendComponent{
  src_factor:wgpu::BlendFactor::Dst,dst_factor:wgpu::BlendFactor::One,operation:wgpu::BlendOperation::Add}},false);
 let lamp=pipeline("lit windows",plain,"vs_model","fs_lamp",&model_buffers,light(false),false);
 let terrain=pipeline("terrain",floor,"vs_terrain","fs_terrain",&terrain_buffers,wgpu::BlendState::REPLACE,true);
 let smoke=pipeline("covering particles",plain,"vs_particle",if samples>1{"fs_particle_soft"}else{"fs_particle"},&particle_buffers,wgpu::BlendState::ALPHA_BLENDING,false);
 let fire=pipeline("glowing particles",plain,"vs_particle",if samples>1{"fs_flame_soft"}else{"fs_flame"},&particle_buffers,light(true),false);
 let haze=pipeline("hot air",shine,"vs_particle","fs_haze",&particle_buffers,wgpu::BlendState{alpha:keep,..wgpu::BlendState::ALPHA_BLENDING},false);
 let fall=pipeline("rain and snow",plain,"vs_fall","fs_fall",&[],wgpu::BlendState::ALPHA_BLENDING,false);
 // Shadows take no colour, and only what has holes needs its picture.
 let dark=|label:&str,groups:&[&wgpu::BindGroupLayout],vs:&str,buffers:&[wgpu::VertexBufferLayout],holes:bool|{
  let layout=device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor{label:Some(label),bind_group_layouts:groups,push_constant_ranges:&[]});
  device.create_render_pipeline(&wgpu::RenderPipelineDescriptor{label:Some(label),layout:Some(&layout),
   vertex:wgpu::VertexState{module:&shader,entry_point:vs,buffers,compilation_options:Default::default()},
   fragment:holes.then(||wgpu::FragmentState{module:&shader,entry_point:"fs_dark",compilation_options:Default::default(),targets:&[]}),
   primitive:wgpu::PrimitiveState{cull_mode:None,..Default::default()},
   depth_stencil:Some(wgpu::DepthStencilState{format:SHADOW,depth_write_enabled:true,depth_compare:wgpu::CompareFunction::Less,stencil:Default::default(),
    bias:wgpu::DepthBiasState{constant:2,slope_scale:2.0,clamp:0.0}}),
   multisample:Default::default(),multiview:None})
 };
 let shadows=(samples>1).then(||{
  let sun=sun_layout(device);
  [dark("shadows",&[&sun],"vs_dark",&model_buffers,false),dark("shadows with holes",&[&sun,plain],"vs_dark",&model_buffers,true),
   dark("shadows of glass",&[&sun,shine],"vs_dark",&model_buffers,true),dark("shadows of the ground",&[&sun],"vs_dark_ground",&terrain_buffers,false)]
 });
 (Pipelines{solid,shiny,water,glass,blended,pane,glow,lamp,terrain,smoke,fire,haze,fall},shadows)
}

impl WorldRenderer {
 pub async fn new(window:Arc<Window>)->Result<Self,String>{
  let gpu=crate::Gpu::new(window,wgpu::Features::TEXTURE_COMPRESSION_BC).await?;
  let device=&gpu.device;
  let camera_layout=device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor{label:Some("camera"),
   entries:&[wgpu::BindGroupLayoutEntry{binding:0,visibility:wgpu::ShaderStages::VERTEX_FRAGMENT,count:None,
    ty:wgpu::BindingType::Buffer{ty:wgpu::BufferBindingType::Uniform,has_dynamic_offset:false,min_binding_size:None}},texture_entry(1,wgpu::TextureViewDimension::D2),sampler_entry(2),texture_entry(3,wgpu::TextureViewDimension::D2),
    wgpu::BindGroupLayoutEntry{binding:4,visibility:wgpu::ShaderStages::FRAGMENT,count:None,ty:wgpu::BindingType::Texture{sample_type:wgpu::TextureSampleType::Depth,view_dimension:wgpu::TextureViewDimension::D2,multisampled:false}},
    wgpu::BindGroupLayoutEntry{binding:5,visibility:wgpu::ShaderStages::FRAGMENT,count:None,ty:wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison)},
    wgpu::BindGroupLayoutEntry{binding:6,visibility:wgpu::ShaderStages::FRAGMENT,count:None,ty:wgpu::BindingType::Buffer{ty:wgpu::BufferBindingType::Uniform,has_dynamic_offset:false,min_binding_size:None}},
    wgpu::BindGroupLayoutEntry{binding:7,visibility:wgpu::ShaderStages::FRAGMENT,count:None,ty:wgpu::BindingType::Texture{sample_type:wgpu::TextureSampleType::Depth,view_dimension:wgpu::TextureViewDimension::D2,multisampled:false}},
    wgpu::BindGroupLayoutEntry{binding:8,visibility:wgpu::ShaderStages::FRAGMENT,count:None,ty:wgpu::BindingType::Texture{sample_type:wgpu::TextureSampleType::Float{filterable:false},view_dimension:wgpu::TextureViewDimension::D2,multisampled:false}}]});
  let texture_layout=device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor{label:Some("model texture"),
   entries:&[texture_entry(0,wgpu::TextureViewDimension::D2),sampler_entry(1)]});
  let shiny_layout=device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor{label:Some("shiny texture"),
   entries:&[texture_entry(0,wgpu::TextureViewDimension::D2),sampler_entry(1),texture_entry(4,wgpu::TextureViewDimension::D2)]});
  let floor_layout=device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor{label:Some("floor texture"),
   entries:&[texture_entry(2,wgpu::TextureViewDimension::D2Array),sampler_entry(3),wgpu::BindGroupLayoutEntry{binding:5,visibility:wgpu::ShaderStages::FRAGMENT,ty:wgpu::BindingType::Buffer{ty:wgpu::BufferBindingType::Uniform,has_dynamic_offset:false,min_binding_size:None},count:None}]});
  let camera_buffer=device.create_buffer(&wgpu::BufferDescriptor{label:Some("camera"),size:std::mem::size_of::<CameraUniform>() as u64,
   usage:wgpu::BufferUsages::UNIFORM|wgpu::BufferUsages::COPY_DST,mapped_at_creation:false});
  let night_buffer=device.create_buffer(&wgpu::BufferDescriptor{label:Some("lamps"),size:std::mem::size_of::<Night>() as u64,
   usage:wgpu::BufferUsages::UNIFORM|wgpu::BufferUsages::COPY_DST,mapped_at_creation:false});
  let (lamps,beam)=(light_view(&gpu,1,1,&[0;4]),light_view(&gpu,1,1,&[0;4]));
  let (shadow,above,high)=(shadow_view(device,1,SHADOW),shadow_view(device,1,SHADOW),shadow_view(device,1,HIGH));
  let camera_bind=camera_group(&gpu,&camera_layout,[&camera_buffer,&night_buffer],&lamps,&beam,[&shadow,&above,&high]);
  let sampler=device.create_sampler(&wgpu::SamplerDescriptor{address_mode_u:wgpu::AddressMode::Repeat,address_mode_v:wgpu::AddressMode::Repeat,
   mag_filter:wgpu::FilterMode::Linear,min_filter:wgpu::FilterMode::Linear,mipmap_filter:wgpu::FilterMode::Linear,
   anisotropy_clamp:16,..Default::default()});
  let (depth,behind)=(screen_view(device,&gpu.config,DEPTH,1),behind(device,&gpu.config,false));
  let pipes=pipelines(device,gpu.config.format,[&camera_layout,&texture_layout,&shiny_layout,&floor_layout],1).0;
  Ok(Self{pipes,modern:None,shadow,above,high,night_buffer,sources:Vec::new(),flames:Vec::new(),airy:false,sun:(SUN,0.0),ground:0.0,gpu,depth,behind,camera_buffer,camera_layout,camera_bind,lamps,beam,terrain_params:[1.0;4],texture_layout,shiny_layout,floor_layout,sampler,
   night:0.0,flow:0.0,brightness:1.0,glimpses:false,glimpse:None,shine:true,shaded:[true;2],evener:None,spots:Vec::new(),waiting:0,shelf:Default::default(),shared:None,weather:Weather::default(),light:std::array::from_fn(|step|[0.5+0.5*(step as f32/(STEPS-1) as f32*2.0-1.0).max(0.0);4]),textures:Vec::new(),models:Vec::new(),clouds:Vec::new(),air:None,runs:Vec::new(),terrain:None,uploads:Uploads::default()})
 }
 pub fn aspect(&self)->f32{self.gpu.config.width as f32/self.gpu.config.height.max(1) as f32}
 pub fn size(&self)->(u32,u32){(self.gpu.config.width,self.gpu.config.height)}
 pub fn resize(&mut self,width:u32,height:u32){
  if width==0||height==0{return;}
  self.gpu.resize(width,height);
  self.screens();
 }
 fn screens(&mut self){
  let (device,config)=(&self.gpu.device,&self.gpu.config);
  self.depth=screen_view(device,config,DEPTH,if self.modern.is_some(){SAMPLES}else{1});
  self.behind=behind(device,config,self.modern.is_some());
  if let (Some(modern),Some(scene))=(&mut self.modern,&self.behind){
   modern.picture=screen_view(device,config,config.format,SAMPLES);
   modern.shade=Shade::new(device,config,&self.depth,scene);
  }
 }
 /// Shows the world with shadows and smooth edges, or as the game does. What only one of the two needs is made anew.
 pub fn set_modern(&mut self,on:bool){
  if on==self.modern.is_some(){return;}
  let (device,config)=(&self.gpu.device,&self.gpu.config);
  let (pipes,shadows)=pipelines(device,config.format,[&self.camera_layout,&self.texture_layout,&self.shiny_layout,&self.floor_layout],if on{SAMPLES}else{1});
  self.pipes=pipes;
  self.shadow=shadow_view(device,if on{SHADOWS}else{1},SHADOW);
  self.above=shadow_view(device,if on{ABOVE}else{1},SHADOW);
  self.high=shadow_view(device,if on{ABOVE/SQUARE}else{1},HIGH);
  self.depth=screen_view(device,config,DEPTH,if on{SAMPLES}else{1});
  self.behind=behind(device,config,on);
  let above_buffer=device.create_buffer(&wgpu::BufferDescriptor{label:Some("above"),size:self.camera_buffer.size(),usage:self.camera_buffer.usage(),mapped_at_creation:false});
  let view=|buffer:&wgpu::Buffer|device.create_bind_group(&wgpu::BindGroupDescriptor{label:Some("sun"),layout:&sun_layout(device),entries:&[wgpu::BindGroupEntry{binding:0,resource:buffer.as_entire_binding()}]});
  self.modern=shadows.zip(self.behind.as_ref()).map(|([whole,cut,shiny,ground],scene)|Modern{picture:screen_view(device,config,config.format,SAMPLES),whole,cut,shiny,ground,
   shade:Shade::new(device,config,&self.depth,scene),shaders:shaders(device,config.format,&self.camera_layout),halo:halo(device,config.format,&self.camera_layout),
   bind:view(&self.camera_buffer),above:view(&above_buffer),above_buffer,high:highest(device,&self.above)});
  self.camera_bind=camera_group(&self.gpu,&self.camera_layout,[&self.camera_buffer,&self.night_buffer],&self.lamps,&self.beam,[&self.shadow,&self.above,&self.high]);
 }

 /// `half_extent` is the distance from the map centre to its edge along x and y.
 /// Puts other vertices in place of those from `first` on.
 pub fn reshape_terrain(&mut self,first:usize,vertices:&[TerrainVertex]){
  if let Some(terrain)=&self.terrain{self.gpu.queue.write_buffer(&terrain.vertices,(first*size_of::<TerrainVertex>()) as u64,bytemuck::cast_slice(vertices));}
 }
 pub fn set_terrain(&mut self,vertices:&[TerrainVertex],indices:&[u32],half_extent:[f32;2],floor:FloorTiles)->Result<(),String>{
  let (device,queue)=(&self.gpu.device,&self.gpu.queue);
  if !device.features().contains(wgpu::Features::TEXTURE_COMPRESSION_BC){return Err("GPU lacks BC texture compression, needed for the floor texture".into());}
  let blocks=floor.tile_size/4;
  let tile_bytes=(blocks*blocks*8) as usize;
  let layers=(floor.bc1.len()/tile_bytes.max(1)) as u32;
  if layers==0||floor.tile_size%4!=0||floor.bc1.len()!=tile_bytes*layers as usize||floor.side==0||floor.cells.len()!=floor.side*floor.side||floor.cells.len()>FLOOR_CELLS||floor.cells.iter().any(|&tile|tile>=layers){return Err("floor texture size does not match its tile grid".into());}
  if layers>device.limits().max_texture_array_layers{return Err(format!("the floor texture has {layers} tiles, more than this graphics card takes"));}
  let texture=device.create_texture(&wgpu::TextureDescriptor{label:Some("floor tiles"),
   size:wgpu::Extent3d{width:floor.tile_size,height:floor.tile_size,depth_or_array_layers:layers},
   mip_level_count:1+floor.smaller.len() as u32,sample_count:1,dimension:wgpu::TextureDimension::D2,format:wgpu::TextureFormat::Bc1RgbaUnormSrgb,
   usage:wgpu::TextureUsages::TEXTURE_BINDING|wgpu::TextureUsages::COPY_DST,view_formats:&[]});
  for (level,tiles) in std::iter::once(floor.bc1).chain(floor.smaller.iter().map(Vec::as_slice)).enumerate() {
   let (side,blocks)=(floor.tile_size>>level,blocks>>level);
   if tiles.len()!=(blocks*blocks*8*layers) as usize||blocks==0{return Err("the smaller tiles of the floor do not match its grid".into());}
   queue.write_texture(wgpu::ImageCopyTexture{texture:&texture,mip_level:level as u32,origin:wgpu::Origin3d::ZERO,aspect:wgpu::TextureAspect::All},tiles,
    wgpu::ImageDataLayout{offset:0,bytes_per_row:Some(blocks*8),rows_per_image:Some(blocks)},wgpu::Extent3d{width:side,height:side,depth_or_array_layers:layers});
  }
  let view=texture.create_view(&wgpu::TextureViewDescriptor{dimension:Some(wgpu::TextureViewDimension::D2Array),..Default::default()});
  let clamp=device.create_sampler(&wgpu::SamplerDescriptor{mag_filter:wgpu::FilterMode::Linear,min_filter:wgpu::FilterMode::Linear,mipmap_filter:wgpu::FilterMode::Linear,anisotropy_clamp:16,..Default::default()});
  let mut room=[0u32;FLOOR_CELLS];
  room[..floor.cells.len()].copy_from_slice(floor.cells);
  let cells=device.create_buffer_init(&wgpu::util::BufferInitDescriptor{label:Some("floor cells"),contents:bytemuck::cast_slice(&room),usage:wgpu::BufferUsages::UNIFORM});
  let bind=device.create_bind_group(&wgpu::BindGroupDescriptor{label:Some("floor"),layout:&self.floor_layout,entries:&[
   wgpu::BindGroupEntry{binding:2,resource:wgpu::BindingResource::TextureView(&view)},
   wgpu::BindGroupEntry{binding:3,resource:wgpu::BindingResource::Sampler(&clamp)},
   wgpu::BindGroupEntry{binding:5,resource:cells.as_entire_binding()}]});
  self.terrain_params=[half_extent[0],half_extent[1],floor.side as f32,floor.side as f32];
  self.terrain=Some(Terrain{
   vertices:device.create_buffer_init(&wgpu::util::BufferInitDescriptor{label:Some("terrain vertices"),contents:bytemuck::cast_slice(vertices),usage:wgpu::BufferUsages::VERTEX|wgpu::BufferUsages::COPY_DST}),
   indices:device.create_buffer_init(&wgpu::util::BufferInitDescriptor{label:Some("terrain indices"),contents:bytemuck::cast_slice(indices),usage:wgpu::BufferUsages::INDEX}),
   index_count:indices.len() as u32,bind});
  Ok(())
 }

 /// Uploads an RGBA8 sRGB image with a full mip chain. Textures with soft alpha are drawn blended.
 pub fn add_texture(&mut self,width:u32,height:u32,pixels:&[u8])->Result<TextureId,String>{
  if width==0||height==0||pixels.len()!=(width as usize)*(height as usize)*4{return Err("invalid RGBA texture dimensions".into());}
  let (device,queue)=(&self.gpu.device,&self.gpu.queue);
  let limit=device.limits().max_texture_dimension_2d;
  if width>limit||height>limit{return Err(format!("texture {width}x{height} exceeds the GPU limit {limit}"));}
  let mips=32-width.max(height).leading_zeros();
  let texture=device.create_texture(&wgpu::TextureDescriptor{label:Some("model texture"),
   size:wgpu::Extent3d{width,height,depth_or_array_layers:1},mip_level_count:mips,sample_count:1,
   dimension:wgpu::TextureDimension::D2,format:wgpu::TextureFormat::Rgba8UnormSrgb,
   usage:wgpu::TextureUsages::TEXTURE_BINDING|wgpu::TextureUsages::COPY_DST,view_formats:&[]});
  let (mut w,mut h,mut level)=(width,height,pixels.to_vec());
  for mip in 0..mips {
   queue.write_texture(wgpu::ImageCopyTexture{texture:&texture,mip_level:mip,origin:wgpu::Origin3d::ZERO,aspect:wgpu::TextureAspect::All},
    &level,wgpu::ImageDataLayout{offset:0,bytes_per_row:Some(w*4),rows_per_image:Some(h)},
    wgpu::Extent3d{width:w,height:h,depth_or_array_layers:1});
   (w,h,level)=half_image(w,h,&level);
  }
  Ok(self.keep(texture,blended(pixels),pixels.len()))
 }
 /// Uploads a picture made of blocks, BC1, BC2 or BC3 as `kind` says, with all of its sizes.
 pub fn add_block_texture(&mut self,width:u32,height:u32,kind:u8,levels:&[Vec<u8>],blended:bool)->Result<TextureId,String>{
  let (device,queue)=(&self.gpu.device,&self.gpu.queue);
  let limit=device.limits().max_texture_dimension_2d;
  if width>limit||height>limit{return Err(format!("texture {width}x{height} exceeds the GPU limit {limit}"));}
  let (format,size)=match kind {1=>(wgpu::TextureFormat::Bc1RgbaUnormSrgb,8),2=>(wgpu::TextureFormat::Bc2RgbaUnormSrgb,16),_=>(wgpu::TextureFormat::Bc3RgbaUnormSrgb,16)};
  let desc=wgpu::TextureDescriptor{label:Some("model texture"),
   size:wgpu::Extent3d{width,height,depth_or_array_layers:1},mip_level_count:levels.len() as u32,sample_count:1,
   dimension:wgpu::TextureDimension::D2,format,usage:wgpu::TextureUsages::TEXTURE_BINDING|wgpu::TextureUsages::COPY_DST,view_formats:&[]};
  let texture=self.shelf.texture(device,&desc).unwrap_or_else(||device.create_texture(&desc));
  for (mip,level) in levels.iter().enumerate() {
   let [across,down]=[width,height].map(|side|(side>>mip).max(1).div_ceil(4));
   queue.write_texture(wgpu::ImageCopyTexture{texture:&texture,mip_level:mip as u32,origin:wgpu::Origin3d::ZERO,aspect:wgpu::TextureAspect::All},
    level,wgpu::ImageDataLayout{offset:0,bytes_per_row:Some(across*size),rows_per_image:Some(down)},
    wgpu::Extent3d{width:across*4,height:down*4,depth_or_array_layers:1});
  }
  Ok(self.keep(texture,blended,levels.iter().map(Vec::len).sum()))
 }
 /// Takes in a texture for which `bytes` were handed over.
 fn keep(&mut self,texture:wgpu::Texture,blended:bool,bytes:usize)->TextureId{
  self.wait(bytes);
  let device=&self.gpu.device;
  let view=texture.create_view(&Default::default());
  let bind=device.create_bind_group(&wgpu::BindGroupDescriptor{label:Some("model texture"),layout:&self.texture_layout,entries:&[
   wgpu::BindGroupEntry{binding:0,resource:wgpu::BindingResource::TextureView(&view)},
   wgpu::BindGroupEntry{binding:1,resource:wgpu::BindingResource::Sampler(&self.sampler)}]});
  self.textures.push(Texture{view,bind,surface:if blended{Surface::Blended}else{Surface::Solid}});
  TextureId(self.textures.len()-1)
 }
 /// Puts another picture in place of a texture that does not shine, on everything that wears it.
 pub fn replace_texture(&mut self,id:TextureId,width:u32,height:u32,pixels:&[u8])->Result<(),String>{
  self.add_texture(width,height,pixels)?;
  self.textures.swap_remove(id.0);
  Ok(())
 }
 /// Has the alpha of a texture say how much of `sky`, the picture of a mirror ball, shows on its surfaces.
 /// With `glass` the sky shows everywhere and the alpha says how much one sees of the surface.
 pub fn make_shiny(&mut self,id:TextureId,sky:TextureId,glass:bool){
  let bind=self.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor{label:Some("shiny texture"),layout:&self.shiny_layout,entries:&[
   wgpu::BindGroupEntry{binding:0,resource:wgpu::BindingResource::TextureView(&self.textures[id.0].view)},
   wgpu::BindGroupEntry{binding:1,resource:wgpu::BindingResource::Sampler(&self.sampler)},
   wgpu::BindGroupEntry{binding:4,resource:wgpu::BindingResource::TextureView(&self.textures[sky.0].view)}]});
  let texture=&mut self.textures[id.0];
  (texture.bind,texture.surface)=(bind,if glass{Surface::Glass}else{Surface::Shiny});
 }
 /// Uploads the picture of a water, whose alpha says how much it covers its ground. The normals of its surfaces do not
 /// say where they face, which is up, but how far the picture moves in a second.
 pub fn add_water_texture(&mut self,width:u32,height:u32,pixels:&[u8],sky:TextureId)->Result<TextureId,String>{
  let id=self.add_texture(width,height,pixels)?;
  self.make_shiny(id,sky,false);
  self.textures[id.0].surface=Surface::Water;
  Ok(id)
 }
 /// Uploads a texture whose surfaces add their colour, weighted by alpha, to what is behind them. Coronas are drawn so.
 pub fn add_glow_texture(&mut self,width:u32,height:u32,pixels:&[u8])->Result<TextureId,String>{
  let id=self.add_texture(width,height,pixels)?;
  self.textures[id.0].surface=Surface::Glow;
  Ok(id)
 }

 /// A plain colour, 0xRRGGBB, whose surfaces brighten what is behind them by that share of itself.
 pub fn add_pane_texture(&mut self,colour:u32)->Result<TextureId,String>{
  let id=self.add_lamp_texture(colour,true)?;
  self.textures[id.0].surface=Surface::Pane;
  Ok(id)
 }
 /// A plain colour, 0xRRGGBB, whose surfaces add it to what is behind them, some of them at night only.
 pub fn add_lamp_texture(&mut self,colour:u32,always:bool)->Result<TextureId,String>{
  let id=self.add_texture(1,1,&[(colour>>16) as u8,(colour>>8) as u8,colour as u8,255])?;
  self.textures[id.0].surface=if always{Surface::Glow}else{Surface::Lamp};
  Ok(id)
 }
 /// What the lamps light, seen from above with north at the top: the colour, and as the alpha how high the lamp hangs, from -`LOWEST` to `LOWEST`.
 pub fn set_lamps(&mut self,side:u32,pixels:&[u8]){
  self.lamps=light_view(&self.gpu,side,side,pixels);
  self.camera_bind=camera_group(&self.gpu,&self.camera_layout,[&self.camera_buffer,&self.night_buffer],&self.lamps,&self.beam,[&self.shadow,&self.above,&self.high]);
 }
 /// The picture of the beam of headlights, RGBA.
 pub fn set_beam(&mut self,width:u32,height:u32,pixels:&[u8]){
  self.beam=light_view(&self.gpu,width,height,pixels);
  self.camera_bind=camera_group(&self.gpu,&self.camera_layout,[&self.camera_buffer,&self.night_buffer],&self.lamps,&self.beam,[&self.shadow,&self.above,&self.high]);
 }

 /// One mesh drawn once per instance transform.
 pub fn add_model(&mut self,vertices:&[ModelVertex],indices:&[u32],batches:Vec<Batch>,instances:&[Mat4])->ModelId{
  let reach=vertices.iter().map(|v|v.pos.iter().map(|p|p*p).sum::<f32>()).fold(0.0,f32::max).sqrt();
  let [vertices,indices,placed]=self.share([bytemuck::cast_slice(vertices),bytemuck::cast_slice(indices),bytemuck::cast_slice(instances)]);
  self.models.push(Model{reach,airy:self.airy,vertices,indices,batches,instances:placed,
   places:instances.iter().map(|place|place[3]).collect()});
  ModelId(self.models.len()-1)
 }
 /// Puts these one behind the other into the buffer models share.
 fn share(&mut self,parts:[&[u8];3])->[Span;3]{
  let size=parts.iter().map(|part|part.len() as u64).sum::<u64>();
  if self.shared.as_ref().is_some_and(|(_,used,_)|used+size>SHARED){self.send_shared();self.shared=None;}
  let device=&self.gpu.device;
  let (buffer,used,unsent)=self.shared.get_or_insert_with(||(Arc::new(device.create_buffer(&wgpu::BufferDescriptor{label:Some("models"),size:size.max(SHARED),
   usage:wgpu::BufferUsages::VERTEX|wgpu::BufferUsages::INDEX|wgpu::BufferUsages::COPY_DST,mapped_at_creation:false})),0,Vec::new()));
  parts.map(|part|{
   unsent.extend(part);
   let from=std::mem::replace(used,*used+part.len() as u64);
   Span{buffer:buffer.clone(),range:from..*used}
  })
 }
 /// Sends the models that were added. In one piece, as each one makes a buffer of its own on the graphics card.
 fn send_shared(&mut self){
  let Some((buffer,used,unsent))=&mut self.shared else{return};
  if unsent.is_empty(){return;}
  self.gpu.queue.write_buffer(buffer,*used-unsent.len() as u64,unsent);
  let sent=std::mem::take(unsent).len();
  self.wait(sent);
 }
 /// Sends off what was handed over once it is much: wgpu keeps a copy of it until something is submitted, which a map only
 /// does once it is loaded.
 fn wait(&mut self,bytes:usize){
  self.waiting+=bytes;
  if self.waiting>=WAITING{self.waiting=0;self.gpu.queue.submit([]);self.gpu.device.poll(wgpu::Maintain::Wait);}
 }
 /// Bends a model, all its instances at once. It takes the vertices the model was added with, elsewhere.
 pub fn set_vertices(&mut self,model:ModelId,vertices:&[ModelVertex]){
  let bytes=bytemuck::cast_slice(vertices);
  let room=&self.models[model.0].vertices.range;
  if bytes.len() as u64==room.end-room.start{self.uploads.add(Target::Vertices(model.0),0,bytes);}
 }
 /// Moves one instance of a model; how many there are is fixed when it is added.
 pub fn set_instance(&mut self,model:ModelId,index:u32,transform:Mat4){
  let m=&mut self.models[model.0];
  let Some(place)=m.places.get_mut(index as usize) else{return};
  *place=transform[3];
  self.uploads.add(Target::Instances(model.0),index as u64*64,bytemuck::bytes_of(&transform));
 }
 /// Whether an instance of a model may be seen, if none reaches farther than `reach` from its place.
 pub fn in_view(&self,model:ModelId,reach:f32,view_proj:Mat4)->bool{
  self.models[model.0].places.iter().any(|&[x,y,z,drawn]|drawn!=0.0&&in_view(view_proj,[x,y,z],reach))
 }

 /// Room for particles that share one picture.
 pub fn add_cloud(&mut self,texture:TextureId,air:Air,room:u32)->CloudId{
  self.clouds.push(Cloud{texture,air,particles:Vec::new(),room});
  CloudId(self.clouds.len()-1)
 }
 /// The particles a cloud shows from now on; those it has no room for are left out.
 pub fn set_cloud(&mut self,cloud:CloudId,particles:&[Particle]){
  let c=&mut self.clouds[cloud.0];
  c.particles.clear();
  c.particles.extend(&particles[..particles.len().min(c.room as usize)]);
 }
 fn sort_air(&mut self,eye:[f32;3],ahead:[f32;3]){
  let (particles,runs)=sorted(&self.clouds,eye,ahead);
  self.runs=runs;
  if particles.is_empty(){return;}
  let bytes:&[u8]=bytemuck::cast_slice(&particles);
  if self.air.as_ref().is_none_or(|buffer|buffer.size()<bytes.len() as u64) {
   self.air=Some(self.gpu.device.create_buffer(&wgpu::BufferDescriptor{label:Some("particles"),size:(bytes.len() as u64).next_power_of_two(),
    usage:wgpu::BufferUsages::VERTEX|wgpu::BufferUsages::COPY_DST,mapped_at_creation:false}));
  }
  self.uploads.add(Target::Particles,0,bytes);
 }
 /// The commands that bring everything to where it belongs since the last picture.
 fn copies(&mut self)->wgpu::CommandBuffer{
  self.send_shared();
  let (device,up)=(&self.gpu.device,&mut self.uploads);
  let mut encoder=device.create_command_encoder(&wgpu::CommandEncoderDescriptor{label:Some("uploads")});
  let size=up.bytes.len() as u64;
  if size>0 {
   let buffer=match up.buffer.take().filter(|buffer|buffer.size()>=size) {
    Some(buffer)=>buffer,
    None=>device.create_buffer(&wgpu::BufferDescriptor{label:Some("uploads"),size:size.next_power_of_two(),usage:wgpu::BufferUsages::COPY_SRC|wgpu::BufferUsages::COPY_DST,mapped_at_creation:false}),
   };
   self.gpu.queue.write_buffer(&buffer,0,&up.bytes);
   for (target,offset,range) in up.targets.drain(..) {
    let Some((to,from))=(match target{Target::Vertices(i)=>{let span=&self.models[i].vertices;Some((&*span.buffer,span.range.start))},Target::Instances(i)=>{let span=&self.models[i].instances;Some((&*span.buffer,span.range.start))},Target::Particles=>self.air.as_ref().map(|air|(air,0))}) else{continue};
    encoder.copy_buffer_to_buffer(&buffer,range.start as u64,to,from+offset,range.len() as u64);
   }
   up.bytes.clear();
   up.buffer=Some(buffer);
  }
  encoder.finish()
 }

 pub fn device(&self)->&wgpu::Device{&self.gpu.device}
 pub fn format(&self)->wgpu::TextureFormat{self.gpu.config.format}

 /// Draws what stands between the sun and the ground the camera sees, as far as it is from the sun, or the same from right above for the lamps.
 fn cast(&self,encoder:&mut wgpu::CommandEncoder,modern:&Modern,shadow:Mat4,above:bool){
  let mut pass=encoder.begin_render_pass(&wgpu::RenderPassDescriptor{label:Some("shadow pass"),color_attachments:&[],
   depth_stencil_attachment:Some(wgpu::RenderPassDepthStencilAttachment{view:if above{&self.above}else{&self.shadow},
    depth_ops:Some(wgpu::Operations{load:wgpu::LoadOp::Clear(1.0),store:wgpu::StoreOp::Store}),stencil_ops:None}),
   timestamp_writes:None,occlusion_query_set:None});
  pass.set_bind_group(0,if above{&modern.above}else{&modern.bind},&[]);
  if let Some(t)=&self.terrain {
   pass.set_pipeline(&modern.ground);
   pass.set_vertex_buffer(0,t.vertices.slice(..));
   pass.set_index_buffer(t.indices.slice(..),wgpu::IndexFormat::Uint32);
   pass.draw_indexed(0..t.index_count,0,0..1);
  }
  let near:Vec<&Model>=self.models.iter().filter(|m|!(above&&m.airy)&&m.places.iter().any(|&[x,y,z,drawn]|drawn!=0.0&&in_view(shadow,[x,y,z],m.reach))).collect();
  for (pipeline,kinds) in [(&modern.whole,&[Surface::Shiny][..]),(&modern.cut,&[Surface::Solid,Surface::Blended]),(&modern.shiny,&[Surface::Glass])] {
   pass.set_pipeline(pipeline);
   for m in &near {
    let mut batches=m.batches.iter().map(|b|(b,&self.textures[b.texture.0])).filter(|(_,texture)|kinds.contains(&texture.surface)).peekable();
    if batches.peek().is_none(){continue;}
    pass.set_vertex_buffer(0,m.vertices.slice());
    pass.set_vertex_buffer(1,m.instances.slice());
    pass.set_index_buffer(m.indices.slice(),wgpu::IndexFormat::Uint32);
    for (b,texture) in batches {
     if kinds!=[Surface::Shiny]{pass.set_bind_group(1,&texture.bind,&[]);}
     pass.draw_indexed(b.indices.clone(),0,0..m.places.len() as u32);
    }
   }
  }
 }
 /// Tells the shader of the lamps around what the camera looks at, and gives the view from above in which they are, if there are any.
 fn shine(&self,view_proj:Mat4,eye:[f32;3],camera:&CameraUniform)->Option<Mat4>{
  let modern=self.modern.as_ref();
  let above=sunlight(view_proj,eye,self.ground,[0.0,0.0,1.0]).0;
  let night=self.night;
  let mut fixed:Vec<&Source>=if modern.is_some()&&night>0.0{self.sources.iter().collect()}else{Vec::new()};
  let off=|source:&Source|{let [x,y,..]=transform_point(above,source.at);x*x+y*y};
  fixed.sort_by(|a,b|off(a).total_cmp(&off(b)));
  // By day a fire hardly shows on what is around it.
  let moving=self.spots.iter().filter(|_|night>0.0).filter_map(|spot|spot.lamp(night));
  let mut lamps=Night::new(above,self.weather.rain,moving.chain(self.flames.iter().map(|flame|flame.lamp(0.25+0.75*night))).chain(fixed.into_iter().map(|source|source.lamp(night))).filter(|_|modern.is_some()));
  lamps.count[2]=if modern.is_some(){1.0}else{0.0};
  self.gpu.queue.write_buffer(&self.night_buffer,0,bytemuck::bytes_of(&lamps));
  let modern=modern.filter(|_|lamps.count[0]>0.0)?;
  self.gpu.queue.write_buffer(&modern.above_buffer,0,bytemuck::bytes_of(&CameraUniform{shadow:above,..*camera}));
  Some(above)
 }
 /// Draws all surfaces of these kinds, one kind after the other.
 fn surfaces<'a>(&'a self,pass:&mut wgpu::RenderPass<'a>,kinds:&[(&'a wgpu::RenderPipeline,Surface)]){
  for &(pipeline,wanted) in kinds {
   if wanted==Surface::Lamp&&self.night<=0.0{continue;}
   pass.set_pipeline(pipeline);
   if let Some(modern)=self.modern.as_ref().filter(|_|wanted==Surface::Water){pass.set_bind_group(2,&modern.shade.scene,&[]);}
   for m in &self.models {
    // Most of what is hidden is a model of its own, which need not be drawn at all.
    if m.places.iter().all(|place|place[3]==0.0)||!m.batches.iter().any(|b|self.textures[b.texture.0].surface==wanted){continue;}
    pass.set_vertex_buffer(0,m.vertices.slice());
    pass.set_vertex_buffer(1,m.instances.slice());
    pass.set_index_buffer(m.indices.slice(),wgpu::IndexFormat::Uint32);
    for b in &m.batches {
     let texture=&self.textures[b.texture.0];
     if texture.surface!=wanted{continue;}
     pass.set_bind_group(1,&texture.bind,&[]);
     pass.draw_indexed(b.indices.clone(),0,0..m.places.len() as u32);
    }
   }
  }
 }
 /// Draws the world, then lets `overlay` add its own passes on top of the same frame, such as a user interface.
 pub fn render(&mut self,view_proj:Mat4,eye:[f32;3],ahead:[f32;3],overlay:impl FnOnce(&wgpu::Device,&wgpu::Queue,&mut wgpu::CommandEncoder,&wgpu::TextureView))->Result<(),wgpu::SurfaceError>{
  self.sort_air(eye,ahead);
  let copies=self.copies();
  let frame=match self.gpu.surface.get_current_texture() {
   Ok(frame)=>frame,
   Err(error)=>{self.gpu.queue.submit([copies]);return Err(error);},
  };
  let view=frame.texture.create_view(&Default::default());
  let w=self.weather;
  let with=|[x,y,z]:[f32;3],last:f32|[x,y,z,last];
  let color=w.fog_color.map(|part|(f32::from(part)/255.0).powf(2.2));
  let (drops,flakes)=((w.rain*DROPS) as u32,(w.snow*FLAKES) as u32);
  let mut spots=[[[0.0;4];3];SPOTS];
  for (room,spot) in spots.iter_mut().zip(self.spots.iter().filter_map(Spot::numbers)){*room=spot;}
  let (sun,hard)=if self.modern.is_some(){self.sun}else{(SUN,0.0)};
  let hard=if self.shaded==[false;2]{0.0}else{hard};
  let flag=|on:bool|f32::from(u8::from(on));
  let (shadow,texel)=sunlight(view_proj,eye,self.ground,sun);
  let camera=CameraUniform{shadow,sun:with(sun,hard),texel:[texel,flag(self.shine),flag(self.shaded[0]),flag(self.shaded[1])],view_proj,terrain:self.terrain_params,
   fog:with(color,w.fog/SIGHT),eye:with(eye,FALL),middle:with(std::array::from_fn(|i|eye[i]+ahead[i]*FALL*0.5),drops as f32),
   rain:with(w.rain_at,self.night),snow:with(w.snow_at,LOWEST),lean:with(w.lean,w.flash),water:[self.flow,0.0,0.0,0.0],light:self.light,spots,lens:lens(view_proj)};
  self.gpu.queue.write_buffer(&self.camera_buffer,0,bytemuck::bytes_of(&camera));
  let shone=self.shine(view_proj,eye,&camera);
  // Where nothing is, the fog is thick.
  let lit=self.light[STEPS-1];
  let sky=[0.32,0.45,0.62].iter().zip(lit).map(|(part,lit)|part*lit.min(1.0)*(1.0+w.flash)).collect::<Vec<f32>>();
  let clear:[f64;3]=std::array::from_fn(|i|f64::from(sky[i]+(color[i]-sky[i])*(1.0-(-w.fog*8.0).exp())));
  let mut encoder=self.gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor{label:Some("world frame")});
  if let Some(modern)=self.modern.as_ref().filter(|_|hard>0.0){self.cast(&mut encoder,modern,shadow,false);}
  if let (Some(modern),Some(above))=(&self.modern,shone) {
   self.cast(&mut encoder,modern,above,true);
   let mut pass=encoder.begin_render_pass(&wgpu::RenderPassDescriptor{label:Some("high pass"),color_attachments:&[Some(wgpu::RenderPassColorAttachment{view:&self.high,resolve_target:None,
    ops:wgpu::Operations{load:wgpu::LoadOp::Clear(wgpu::Color::WHITE),store:wgpu::StoreOp::Store}})],depth_stencil_attachment:None,timestamp_writes:None,occlusion_query_set:None});
   pass.set_pipeline(&modern.high.0);
   pass.set_bind_group(0,&modern.high.1,&[]);
   pass.draw(0..3,0..1);
  }
  let (hot,air):(Vec<_>,Vec<_>)=self.runs.iter().map(|(cloud,range)|(&self.clouds[*cloud],range.clone())).partition(|(cloud,_)|cloud.air==Air::Bends);
  // With more samples a pixel the picture is drawn elsewhere, and each pass ends with bringing it to the window.
  let (picture,window)=self.modern.as_ref().map_or((&view,None),|modern|(&modern.picture,Some(&view)));
  let bends=!hot.is_empty()&&self.gpu.config.usage.contains(wgpu::TextureUsages::COPY_SRC);
  let store=if window.is_none()||bends{wgpu::StoreOp::Store}else{wgpu::StoreOp::Discard};
  let whole=[(&self.pipes.solid,Surface::Solid),(&self.pipes.shiny,Surface::Shiny)];
  // Blended surfaces and light go last so they see everything solid behind them.
  let rest=[(&self.pipes.water,Surface::Water),(&self.pipes.glass[0],Surface::Glass),(&self.pipes.blended[0],Surface::Blended),(&self.pipes.glass[1],Surface::Glass),(&self.pipes.blended[1],Surface::Blended),
   (&self.pipes.pane,Surface::Pane),(&self.pipes.glow,Surface::Glow),(&self.pipes.lamp,Surface::Lamp)];
  {
   let clear=wgpu::Color{r:clear[0],g:clear[1],b:clear[2],a:1.0};
   let mut pass=world_pass(&mut encoder,picture,None,&self.depth,Some(clear),wgpu::StoreOp::Store);
   pass.set_bind_group(0,&self.camera_bind,&[]);
   if let Some(t)=&self.terrain {
    pass.set_pipeline(&self.pipes.terrain);
    pass.set_bind_group(1,&t.bind,&[]);
    pass.set_vertex_buffer(0,t.vertices.slice(..));
    pass.set_index_buffer(t.indices.slice(..),wgpu::IndexFormat::Uint32);
    pass.draw_indexed(0..t.index_count,0,0..1);
   }
   self.surfaces(&mut pass,&whole);
   if let Some(modern)=&self.modern {
    drop(pass);
    // What is solid is there: it darkens its own corners before smoke and glass come over it, and is what water mirrors.
    let steps=[(&modern.shade.open,None,&modern.shade.depth),(picture,Some(&modern.shade.picture),&modern.shade.both)];
    for (pipeline,(view,resolve_target,bind)) in modern.shaders.iter().zip(steps) {
     let load=if resolve_target.is_some(){wgpu::LoadOp::Load}else{wgpu::LoadOp::Clear(wgpu::Color::WHITE)};
     let mut pass=encoder.begin_render_pass(&wgpu::RenderPassDescriptor{label:Some("shade pass"),
      color_attachments:&[Some(wgpu::RenderPassColorAttachment{view,resolve_target,ops:wgpu::Operations{load,store:wgpu::StoreOp::Store}})],
      depth_stencil_attachment:None,timestamp_writes:None,occlusion_query_set:None});
     pass.set_pipeline(pipeline);
     pass.set_bind_group(0,&self.camera_bind,&[]);
     pass.set_bind_group(1,bind,&[]);
     pass.draw(0..3,0..1);
    }
    pass=world_pass(&mut encoder,picture,window,&self.depth,None,store);
    pass.set_bind_group(0,&self.camera_bind,&[]);
   }
   self.surfaces(&mut pass,&rest);
   if let Some(buffer)=self.air.as_ref().filter(|_|!air.is_empty()) {
    pass.set_vertex_buffer(0,buffer.slice(..));
    for (c,range) in air {
     pass.set_pipeline(if c.air==Air::Covers{&self.pipes.smoke}else{&self.pipes.fire});
     if let Some(modern)=&self.modern{pass.set_bind_group(2,&modern.shade.scene,&[]);}
     pass.set_bind_group(1,&self.textures[c.texture.0].bind,&[]);
     pass.draw(0..6,range);
    }
   }
   if let Some(texture)=self.textures.first().filter(|_|drops+flakes>0) {
    pass.set_pipeline(&self.pipes.fall);
    pass.set_bind_group(1,&texture.bind,&[]);
    pass.draw(0..6,0..drops+flakes);
   }
  }
  if let Some(behind)=self.behind.as_ref().filter(|_|bends) {
   encoder.copy_texture_to_texture(frame.texture.as_image_copy(),behind.as_image_copy(),behind.size());
   let copy=behind.create_view(&Default::default());
   let binds:Vec<_>=hot.iter().map(|(c,_)|self.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor{label:Some("hot air"),layout:&self.shiny_layout,entries:&[
    wgpu::BindGroupEntry{binding:0,resource:wgpu::BindingResource::TextureView(&self.textures[c.texture.0].view)},
    wgpu::BindGroupEntry{binding:1,resource:wgpu::BindingResource::Sampler(&self.sampler)},
    wgpu::BindGroupEntry{binding:4,resource:wgpu::BindingResource::TextureView(&copy)}]})).collect();
   let mut pass=encoder.begin_render_pass(&wgpu::RenderPassDescriptor{label:Some("hot air pass"),
    color_attachments:&[Some(wgpu::RenderPassColorAttachment{view:picture,resolve_target:window,ops:wgpu::Operations{load:wgpu::LoadOp::Load,store:wgpu::StoreOp::Store}})],
    depth_stencil_attachment:Some(wgpu::RenderPassDepthStencilAttachment{view:&self.depth,
     depth_ops:Some(wgpu::Operations{load:wgpu::LoadOp::Load,store:wgpu::StoreOp::Store}),stencil_ops:None}),
    timestamp_writes:None,occlusion_query_set:None});
   pass.set_pipeline(&self.pipes.haze);
   pass.set_bind_group(0,&self.camera_bind,&[]);
   if let Some(buffer)=&self.air{pass.set_vertex_buffer(0,buffer.slice(..));}
   for ((_,range),bind) in hot.iter().zip(&binds) {
    pass.set_bind_group(1,bind,&[]);
    pass.draw(0..6,range.clone());
   }
  }
  // By day a white wall is as bright as a lamp and must not glow.
  if let (Some(modern),Some(behind))=(self.modern.as_ref().filter(|_|self.night>0.0&&self.gpu.config.usage.contains(wgpu::TextureUsages::COPY_SRC)),&self.behind) {
   encoder.copy_texture_to_texture(frame.texture.as_image_copy(),behind.as_image_copy(),behind.size());
   let (halo,[bright,down,up,over])=(&modern.shade.halo,&modern.halo);
   let last=halo.len()-1;
   let shrinks=(1..=last).map(|n|(if n==1{bright}else{down},n-1,&halo[n].0,wgpu::LoadOp::Clear(wgpu::Color::BLACK)));
   let grows=(1..=last).rev().map(|n|if n==1{(over,n,&view,wgpu::LoadOp::Load)}else{(up,n,&halo[n-1].0,wgpu::LoadOp::Load)});
   for (pipeline,from,view,load) in shrinks.chain(grows) {
    let mut pass=encoder.begin_render_pass(&wgpu::RenderPassDescriptor{label:Some("halo pass"),
     color_attachments:&[Some(wgpu::RenderPassColorAttachment{view,resolve_target:None,ops:wgpu::Operations{load,store:wgpu::StoreOp::Store}})],
     depth_stencil_attachment:None,timestamp_writes:None,occlusion_query_set:None});
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0,&self.camera_bind,&[]);
    pass.set_bind_group(1,&halo[from].1,&[]);
    pass.draw(0..3,0..1);
   }
  }
  if (self.brightness-1.0).abs()>0.001 {
   let pipeline=self.evener.get_or_insert_with(||evener(&self.gpu.device,self.gpu.config.format));
   let mut pass=encoder.begin_render_pass(&wgpu::RenderPassDescriptor{label:Some("brightness pass"),
    color_attachments:&[Some(wgpu::RenderPassColorAttachment{view:&view,resolve_target:None,ops:wgpu::Operations{load:wgpu::LoadOp::Load,store:wgpu::StoreOp::Store}})],
    depth_stencil_attachment:None,timestamp_writes:None,occlusion_query_set:None});
   let rest=f64::from(self.brightness)-0.5;
   pass.set_pipeline(pipeline);
   pass.set_blend_constant(wgpu::Color{r:rest,g:rest,b:rest,a:rest});
   pass.draw(0..3,0..1);
  }
  let wants=std::mem::take(&mut self.glimpses)&&self.gpu.config.usage.contains(wgpu::TextureUsages::COPY_SRC);
  let size=frame.texture.size();
  let pitch=(size.width*4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
  let taken=wants.then(||self.gpu.device.create_buffer(&wgpu::BufferDescriptor{label:Some("glimpse"),size:u64::from(pitch)*u64::from(size.height),usage:wgpu::BufferUsages::COPY_DST|wgpu::BufferUsages::MAP_READ,mapped_at_creation:false}));
  if let Some(taken)=&taken {
   let layout=wgpu::ImageDataLayout{offset:0,bytes_per_row:Some(pitch),rows_per_image:None};
   encoder.copy_texture_to_buffer(frame.texture.as_image_copy(),wgpu::ImageCopyBuffer{buffer:taken,layout},size);
  }
  overlay(&self.gpu.device,&self.gpu.queue,&mut encoder,&view);
  self.gpu.queue.submit([copies,encoder.finish()]);
  frame.present();
  if let Some(taken)=taken {
   taken.slice(..).map_async(wgpu::MapMode::Read,|_|{});
   if self.gpu.device.poll(wgpu::Maintain::Wait).is_queue_empty() {
    let blue=matches!(self.gpu.config.format,wgpu::TextureFormat::Bgra8Unorm|wgpu::TextureFormat::Bgra8UnormSrgb);
    self.glimpse=Some(small(&taken.slice(..).get_mapped_range(),pitch as usize,[size.width as usize,size.height as usize],blue));
   }
  }
  Ok(())
 }
}
/// How wide and high a small picture of the map is.
pub const GLIMPSE:[usize;2]=[128,96];
/// The middle of a picture as a small one of `GLIMPSE`, three bytes for each dot. `blue` tells that blue comes first in the large one.
fn small(pixels:&[u8],pitch:usize,[wide,high]:[usize;2],blue:bool)->Vec<u8>{
 const LOOKS:usize=4;
 let part=(wide as f32/GLIMPSE[0] as f32).min(high as f32/GLIMPSE[1] as f32);
 let corner=[(wide as f32-GLIMPSE[0] as f32*part)/2.0,(high as f32-GLIMPSE[1] as f32*part)/2.0];
 let mut out=Vec::with_capacity(GLIMPSE[0]*GLIMPSE[1]*3);
 for y in 0..GLIMPSE[1] {for x in 0..GLIMPSE[0] {
  let mut sum=[0usize;3];
  for look in 0..LOOKS*LOOKS {
   let at=|from:f32,n:usize,step:usize,end:usize|((from+(n as f32+(step as f32+0.5)/LOOKS as f32)*part) as usize).min(end-1);
   let first=at(corner[1],y,look/LOOKS,high)*pitch+at(corner[0],x,look%LOOKS,wide)*4;
   for (sum,part) in sum.iter_mut().zip(&pixels[first..first+3]){*sum+=usize::from(*part);}
  }
  if blue{sum.reverse();}
  out.extend(sum.map(|sum|(sum/(LOOKS*LOOKS)) as u8));
 }}
 out
}
#[cfg(test)]
mod tests {
 use super::*;
 #[test] fn a_small_picture_shows_the_middle(){
  // Twice as wide as high: red on the left half, blue on the right, with room at the end of each row.
  let (wide,high,pitch)=(384,192,384*4+64);
  let mut pixels=vec![0u8;pitch*high];
  for y in 0..high{for x in 0..wide{pixels[y*pitch+x*4+if x<wide/2{2}else{0}]=200;}}
  let small=small(&pixels,pitch,[wide,high],true);
  assert_eq!((small.len(),&small[..3],&small[small.len()-3..]),(128*96*3,&[200,0,0][..],&[0,0,200][..]));
  assert_eq!((&small[63*3..63*3+3],&small[64*3..64*3+3]),(&[200,0,0][..],&[0,0,200][..]));
 }
 #[test] fn the_shader_is_valid(){
  let module=wgpu::naga::front::wgsl::parse_str(include_str!("world.wgsl")).unwrap_or_else(|e|panic!("{}",e.emit_to_string(include_str!("world.wgsl"))));
  wgpu::naga::valid::Validator::new(wgpu::naga::valid::ValidationFlags::all(),wgpu::naga::valid::Capabilities::empty()).validate(&module).unwrap();
 }
 #[test] fn the_lens_tells_how_far_away_something_is(){
  let m=crate::camera::mul(crate::camera::perspective(0.8,1.6,10.0,9000.0),crate::camera::look_at([300.0,-200.0,900.0],[0.0,50.0,0.0],[0.0,0.0,1.0]));
  let [x,y,z,w]=lens(m);
  let p=crate::camera::transform_point(m,[40.0,90.0,20.0]);
  assert!((w/(p[2]/p[3]-z)-p[3]).abs()<p[3]*0.01);
  assert!((y-0.4f32.tan()).abs()<1e-3&&(x-1.6*0.4f32.tan()).abs()<1e-3);
 }
 #[test] fn each_square_knows_the_lamps_that_reach_it(){
  let above=[[0.001,0.0,0.0,0.0],[0.0,0.001,0.0,0.0],[0.0,0.0,-0.0001,0.0],[0.0,0.0,0.5,1.0]];
  let source=|x:f32,reach:f32|Source{hangs:false,at:[x,0.0,100.0],reach,colour:[1.0;3],spare:0.0}.lamp(1.0);
  let night=Night::new(above,0.0,[source(5000.0,300.0),source(-900.0,90.0),source(500.0,100.0)].into_iter());
  assert_eq!(night.count[0],2.0);
  let lamps=|x:f32|night.cells[CELLS/2*CELLS+((x*0.001*0.5+0.5)*CELLS as f32) as usize];
  assert_eq!([lamps(-900.0)[0],lamps(0.0)[0],lamps(500.0)[0],lamps(500.0)[1]],[0,255,1,255]);
  // The lamp of a beam is at the car, that of a circle over its middle.
  let spot=Spot{origin:[880.0,-200.0,36.0],along:[-800.0,0.0],across:[0.0,400.0],colour:[1.0;3],beam:true,lamp:None};
  assert_eq!(spot.lamp(1.0).unwrap()[0][..3],[80.0,0.0,36.0]);
  assert_eq!(Spot{beam:false,..spot}.lamp(1.0).unwrap()[0][..3],[480.0,0.0,136.0]);
 }
 #[test] fn a_spot_knows_where_on_its_picture_a_place_is(){
  let spot=Spot{origin:[10.0,20.0,5.0],along:[-4.0,0.0],across:[1.0,2.0],colour:[1.0;3],beam:true,lamp:None};
  let [u,v,colour]=spot.numbers().unwrap();
  let at=|x:f32,y:f32|[u,v].map(|row|row[0]*x+row[1]*y+row[2]);
  assert_eq!([at(10.0,20.0),at(6.0,20.0),at(11.0,22.0)],[[0.0,0.0],[1.0,0.0],[0.0,1.0]]);
  assert_eq!((u[3],colour[3]),(5.0+CLEARANCE,2.0));
  assert!(Spot{across:[-8.0,0.0],..spot}.numbers().is_none());
 }
 #[test] fn particles_come_from_far_to_near_and_hot_air_last(){
  let at=|x:f32|{let mut transform=[[0.0;4];4];transform[3]=[x,0.0,0.0,1.0];Particle{transform,tint:[0.0;4]}};
  let cloud=|air:Air,places:&[f32]|Cloud{texture:TextureId(0),air,particles:places.iter().map(|&x|at(x)).collect(),room:9};
  let clouds=[cloud(Air::Bends,&[900.0]),cloud(Air::Covers,&[100.0,500.0,510.0]),cloud(Air::Adds,&[300.0+AHEAD,505.0+AHEAD,310.0])];
  let (particles,runs)=sorted(&clouds,[0.0;3],[1.0,0.0,0.0]);
  assert_eq!(particles.iter().map(|p|p.transform[3][0]).collect::<Vec<_>>(),[510.0,500.0,505.0+AHEAD,300.0+AHEAD,100.0,310.0,900.0]);
  assert_eq!(runs,[(1,0..2),(2,2..4),(1,4..5),(2,5..6),(0,6..7)]);
 }
 #[test] fn half_image_averages_and_handles_odd_sizes(){
  let (w,h,p)=half_image(2,2,&[0,0,0,255, 100,0,0,255, 0,200,0,255, 100,200,0,255]);
  assert_eq!((w,h,p),(1,1,vec![50,100,0,255]));
  let (w,h,p)=half_image(3,1,&[10,10,10,10, 30,30,30,30, 90,90,90,90]);
  assert_eq!((w,h,p.len()),(1,1,4));
  assert_eq!(half_image(1,2,&[10,10,10,10, 30,30,30,30]),(1,1,vec![20;4]));
 }
}
