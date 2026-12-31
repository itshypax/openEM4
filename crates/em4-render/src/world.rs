//! World renderer: heightmap terrain with a tiled BC1 floor texture, plus instanced textured models.
//! Takes plain vertex and pixel data so it does not depend on the legacy file formats.
use std::{ops::Range,sync::Arc};
use wgpu::util::DeviceExt;
use winit::window::Window;
use crate::camera::{in_view,Mat4};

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
pub struct FloorTiles<'a> {pub side:usize,pub cells:&'a [u32],pub tile_size:u32,pub bc1:&'a [u8]}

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
 pub beam:bool}
impl Spot {
 /// The numbers that turn a place into one on the picture, 0 to 1 along and across, then its height and kind.
 fn numbers(&self)->Option<[[f32;4];3]>{
  let ([x,y,z],[a,b],[c,d])=(self.origin,self.along,self.across);
  let area=a*d-b*c;
  let ([r,g,blue],kind)=(self.colour,if self.beam{2.0}else{1.0});
  area.is_normal().then(||[[d/area,-c/area,(c*y-d*x)/area,z+CLEARANCE],[-b/area,a/area,(b*x-a*y)/area,0.0],[r,g,blue,kind]])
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
 light:[[f32;4];STEPS],spots:[[[f32;4];3];SPOTS]}
/// How a texture's surfaces are drawn: opaque, opaque with the sky on them, as water, blended with the sky on them, blended over what is behind them, brightening that by its own colour, or added to it as light, always or at night.
#[derive(Clone,Copy,PartialEq)]
enum Surface {Solid,Shiny,Water,Glass,Blended,Pane,Glow,Lamp}
struct Texture {view:wgpu::TextureView,bind:wgpu::BindGroup,surface:Surface}
struct Model {vertices:Span,indices:Span,batches:Vec<Batch>,instances:Span,
 /// Where each instance stands, and 0 for one that is not drawn.
 places:Vec<[f32;4]>}
/// What a particle does to what is behind it.
#[derive(Clone,Copy,PartialEq,Eq)]
pub enum Air {Covers,Adds,Bends}
struct Cloud {texture:TextureId,air:Air,particles:wgpu::Buffer,room:u32,count:u32}
struct Terrain {vertices:wgpu::Buffer,indices:wgpu::Buffer,index_count:u32,bind:wgpu::BindGroup}

/// A piece of a buffer that many models share. wgpu makes each buffer as large as the next power of two.
struct Span {buffer:Arc<wgpu::Buffer>,range:std::ops::Range<u64>}
impl Span {fn slice(&self)->wgpu::BufferSlice<'_>{self.buffer.slice(self.range.clone())}}
/// How large the buffers are that models share. wgpu takes memory for smaller ones in advance, up to twice as much as it needs.
const SHARED:u64=33<<20;

const DEPTH:wgpu::TextureFormat=wgpu::TextureFormat::Depth32Float;

/// What moved since the last picture, sent to the graphics card in one piece: each `Queue::write_buffer` makes a buffer of
/// its own, and with hundreds of them a picture the memory of the process grew by megabytes a second.
#[derive(Default)]
struct Uploads {bytes:Vec<u8>,targets:Vec<(Target,u64,std::ops::Range<usize>)>,buffer:Option<wgpu::Buffer>}
enum Target {Vertices(usize),Instances(usize),Particles(usize)}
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
 solid:wgpu::RenderPipeline,shiny:wgpu::RenderPipeline,water:wgpu::RenderPipeline,glass:[wgpu::RenderPipeline;2],blended:[wgpu::RenderPipeline;2],pane:wgpu::RenderPipeline,glow:wgpu::RenderPipeline,lamp:wgpu::RenderPipeline,terrain_pipeline:wgpu::RenderPipeline,
 smoke:wgpu::RenderPipeline,fire:wgpu::RenderPipeline,haze:wgpu::RenderPipeline,fall:wgpu::RenderPipeline,
 pub weather:Weather,
 /// The colours of the light, from a side that is turned away from the sun to one that faces it.
 pub light:[[f32;4];STEPS],
 /// How much the lamps are on, from 0 to 1.
 pub night:f32,
 /// For how many seconds the water has run.
 pub flow:f32,
 /// The lights that move about, those that count most first.
 pub spots:Vec<Spot>,
 textures:Vec<Texture>,models:Vec<Model>,clouds:Vec<Cloud>,terrain:Option<Terrain>,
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
fn camera_group(gpu:&crate::Gpu,layout:&wgpu::BindGroupLayout,camera:&wgpu::Buffer,lamps:&wgpu::TextureView,beam:&wgpu::TextureView)->wgpu::BindGroup{
 let sampler=gpu.device.create_sampler(&wgpu::SamplerDescriptor{mag_filter:wgpu::FilterMode::Linear,min_filter:wgpu::FilterMode::Linear,..Default::default()});
 gpu.device.create_bind_group(&wgpu::BindGroupDescriptor{label:Some("camera"),layout,entries:&[wgpu::BindGroupEntry{binding:0,resource:camera.as_entire_binding()},
  wgpu::BindGroupEntry{binding:1,resource:wgpu::BindingResource::TextureView(lamps)},
  wgpu::BindGroupEntry{binding:2,resource:wgpu::BindingResource::Sampler(&sampler)},
  wgpu::BindGroupEntry{binding:3,resource:wgpu::BindingResource::TextureView(beam)}]})
}
fn depth_view(device:&wgpu::Device,config:&wgpu::SurfaceConfiguration)->wgpu::TextureView{
 device.create_texture(&wgpu::TextureDescriptor{label:Some("depth"),
  size:wgpu::Extent3d{width:config.width,height:config.height,depth_or_array_layers:1},
  mip_level_count:1,sample_count:1,dimension:wgpu::TextureDimension::D2,format:DEPTH,
  usage:wgpu::TextureUsages::RENDER_ATTACHMENT,view_formats:&[]}).create_view(&Default::default())
}
fn behind(device:&wgpu::Device,config:&wgpu::SurfaceConfiguration)->Option<wgpu::Texture>{
 config.usage.contains(wgpu::TextureUsages::COPY_SRC).then(||device.create_texture(&wgpu::TextureDescriptor{label:Some("behind"),
  size:wgpu::Extent3d{width:config.width,height:config.height,depth_or_array_layers:1},
  mip_level_count:1,sample_count:1,dimension:wgpu::TextureDimension::D2,format:config.format,
  usage:wgpu::TextureUsages::TEXTURE_BINDING|wgpu::TextureUsages::COPY_DST,view_formats:&[]}))
}
fn texture_entry(binding:u32,dimension:wgpu::TextureViewDimension)->wgpu::BindGroupLayoutEntry{
 wgpu::BindGroupLayoutEntry{binding,visibility:wgpu::ShaderStages::FRAGMENT,count:None,
  ty:wgpu::BindingType::Texture{sample_type:wgpu::TextureSampleType::Float{filterable:true},view_dimension:dimension,multisampled:false}}
}
fn sampler_entry(binding:u32)->wgpu::BindGroupLayoutEntry{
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

impl WorldRenderer {
 pub async fn new(window:Arc<Window>)->Result<Self,String>{
  let gpu=crate::Gpu::new(window,wgpu::Features::TEXTURE_COMPRESSION_BC).await?;
  let device=&gpu.device;
  let shader=device.create_shader_module(wgpu::ShaderModuleDescriptor{label:Some("world shader"),
   source:wgpu::ShaderSource::Wgsl(include_str!("world.wgsl").into())});
  let camera_layout=device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor{label:Some("camera"),
   entries:&[wgpu::BindGroupLayoutEntry{binding:0,visibility:wgpu::ShaderStages::VERTEX_FRAGMENT,count:None,
    ty:wgpu::BindingType::Buffer{ty:wgpu::BufferBindingType::Uniform,has_dynamic_offset:false,min_binding_size:None}},texture_entry(1,wgpu::TextureViewDimension::D2),sampler_entry(2),texture_entry(3,wgpu::TextureViewDimension::D2)]});
  let texture_layout=device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor{label:Some("model texture"),
   entries:&[texture_entry(0,wgpu::TextureViewDimension::D2),sampler_entry(1)]});
  let shiny_layout=device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor{label:Some("shiny texture"),
   entries:&[texture_entry(0,wgpu::TextureViewDimension::D2),sampler_entry(1),texture_entry(4,wgpu::TextureViewDimension::D2)]});
  let floor_layout=device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor{label:Some("floor texture"),
   entries:&[texture_entry(2,wgpu::TextureViewDimension::D2Array),sampler_entry(3),wgpu::BindGroupLayoutEntry{binding:5,visibility:wgpu::ShaderStages::FRAGMENT,ty:wgpu::BindingType::Buffer{ty:wgpu::BufferBindingType::Uniform,has_dynamic_offset:false,min_binding_size:None},count:None}]});
  let camera_buffer=device.create_buffer(&wgpu::BufferDescriptor{label:Some("camera"),size:std::mem::size_of::<CameraUniform>() as u64,
   usage:wgpu::BufferUsages::UNIFORM|wgpu::BufferUsages::COPY_DST,mapped_at_creation:false});
  let (lamps,beam)=(light_view(&gpu,1,1,&[0;4]),light_view(&gpu,1,1,&[0;4]));
  let camera_bind=camera_group(&gpu,&camera_layout,&camera_buffer,&lamps,&beam);
  let sampler=device.create_sampler(&wgpu::SamplerDescriptor{address_mode_u:wgpu::AddressMode::Repeat,address_mode_v:wgpu::AddressMode::Repeat,
   mag_filter:wgpu::FilterMode::Linear,min_filter:wgpu::FilterMode::Linear,mipmap_filter:wgpu::FilterMode::Linear,
   anisotropy_clamp:8,..Default::default()});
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
  let format=gpu.config.format;
  // Light is added to what is behind it; `weighted` light is dimmed by its own alpha first. The alpha of the
  // picture is not theirs to change: it says how the window covers what is behind it.
  let keep=wgpu::BlendComponent{src_factor:wgpu::BlendFactor::Zero,dst_factor:wgpu::BlendFactor::One,operation:wgpu::BlendOperation::Add};
  let light=|weighted:bool|wgpu::BlendState{alpha:keep,color:wgpu::BlendComponent{
   src_factor:if weighted{wgpu::BlendFactor::SrcAlpha}else{wgpu::BlendFactor::One},dst_factor:wgpu::BlendFactor::One,operation:wgpu::BlendOperation::Add}};
  let pipeline=|label:&str,group:&wgpu::BindGroupLayout,vs:&str,fs:&str,buffers:&[wgpu::VertexBufferLayout],blend:wgpu::BlendState,depth_write:bool|{
   let layout=device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor{label:Some(label),
    bind_group_layouts:&[&camera_layout,group],push_constant_ranges:&[]});
   device.create_render_pipeline(&wgpu::RenderPipelineDescriptor{label:Some(label),layout:Some(&layout),
    vertex:wgpu::VertexState{module:&shader,entry_point:vs,buffers,compilation_options:Default::default()},
    fragment:Some(wgpu::FragmentState{module:&shader,entry_point:fs,compilation_options:Default::default(),
     targets:&[Some(wgpu::ColorTargetState{format,write_mask:wgpu::ColorWrites::ALL,
      blend:Some(blend)})]}),
    // Legacy models have no consistent winding, so nothing is culled.
    primitive:wgpu::PrimitiveState{cull_mode:None,..Default::default()},
    depth_stencil:Some(wgpu::DepthStencilState{format:DEPTH,depth_write_enabled:depth_write,depth_compare:wgpu::CompareFunction::Less,
     stencil:Default::default(),bias:Default::default()}),
    multisample:Default::default(),multiview:None})
  };
  let solid=pipeline("solid models",&texture_layout,"vs_model","fs_solid",&model_buffers,wgpu::BlendState::REPLACE,true);
  let shiny=pipeline("shiny models",&shiny_layout,"vs_shiny","fs_shiny",&model_buffers,wgpu::BlendState::REPLACE,true);
  let water=pipeline("water",&shiny_layout,"vs_model","fs_water",&model_buffers,wgpu::BlendState::ALPHA_BLENDING,true);
  let glass=[("fs_glass_firm",true),("fs_glass",false)].map(|(fs,firm)|pipeline("glass models",&shiny_layout,"vs_shiny",fs,&model_buffers,wgpu::BlendState::ALPHA_BLENDING,firm));
  let blended=[("fs_blended_firm",true),("fs_blended",false)].map(|(fs,firm)|pipeline("blended models",&texture_layout,"vs_model",fs,&model_buffers,wgpu::BlendState::ALPHA_BLENDING,firm));
  // Light hides nothing, and neither does a particle, so they leave the depth alone.
  let glow=pipeline("glowing models",&texture_layout,"vs_model","fs_glow",&model_buffers,light(false),false);
  let pane=pipeline("ceiling lights",&texture_layout,"vs_model","fs_glow",&model_buffers,wgpu::BlendState{alpha:keep,color:wgpu::BlendComponent{
   src_factor:wgpu::BlendFactor::Dst,dst_factor:wgpu::BlendFactor::One,operation:wgpu::BlendOperation::Add}},false);
  let lamp=pipeline("lit windows",&texture_layout,"vs_model","fs_lamp",&model_buffers,light(false),false);
  let terrain_pipeline=pipeline("terrain",&floor_layout,"vs_terrain","fs_terrain",&terrain_buffers,wgpu::BlendState::REPLACE,true);
  let smoke=pipeline("covering particles",&texture_layout,"vs_particle","fs_particle",&particle_buffers,wgpu::BlendState::ALPHA_BLENDING,false);
  let fire=pipeline("glowing particles",&texture_layout,"vs_particle","fs_flame",&particle_buffers,light(true),false);
  let haze=pipeline("hot air",&shiny_layout,"vs_particle","fs_haze",&particle_buffers,wgpu::BlendState{alpha:keep,..wgpu::BlendState::ALPHA_BLENDING},false);
  let fall=pipeline("rain and snow",&texture_layout,"vs_fall","fs_fall",&[],wgpu::BlendState::ALPHA_BLENDING,false);
  let (depth,behind)=(depth_view(device,&gpu.config),behind(device,&gpu.config));
  Ok(Self{gpu,depth,behind,camera_buffer,camera_layout,camera_bind,lamps,beam,terrain_params:[1.0;4],texture_layout,shiny_layout,floor_layout,sampler,
   solid,shiny,water,glass,blended,pane,glow,lamp,night:0.0,flow:0.0,spots:Vec::new(),waiting:0,shelf:Default::default(),shared:None,terrain_pipeline,smoke,fire,haze,fall,weather:Weather::default(),light:std::array::from_fn(|step|[0.5+0.5*(step as f32/(STEPS-1) as f32*2.0-1.0).max(0.0);4]),textures:Vec::new(),models:Vec::new(),clouds:Vec::new(),terrain:None,uploads:Uploads::default()})
 }
 pub fn aspect(&self)->f32{self.gpu.config.width as f32/self.gpu.config.height.max(1) as f32}
 pub fn size(&self)->(u32,u32){(self.gpu.config.width,self.gpu.config.height)}
 pub fn resize(&mut self,width:u32,height:u32){
  if width==0||height==0{return;}
  self.gpu.resize(width,height);
  self.depth=depth_view(&self.gpu.device,&self.gpu.config);
  self.behind=behind(&self.gpu.device,&self.gpu.config);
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
  // shortcut: no mip chain, so the ground shimmers when zoomed far out. Build BC1 mips when that matters.
  let texture=device.create_texture(&wgpu::TextureDescriptor{label:Some("floor tiles"),
   size:wgpu::Extent3d{width:floor.tile_size,height:floor.tile_size,depth_or_array_layers:layers},
   mip_level_count:1,sample_count:1,dimension:wgpu::TextureDimension::D2,format:wgpu::TextureFormat::Bc1RgbaUnormSrgb,
   usage:wgpu::TextureUsages::TEXTURE_BINDING|wgpu::TextureUsages::COPY_DST,view_formats:&[]});
  for layer in 0..layers {
   queue.write_texture(wgpu::ImageCopyTexture{texture:&texture,mip_level:0,origin:wgpu::Origin3d{x:0,y:0,z:layer},aspect:wgpu::TextureAspect::All},
    &floor.bc1[layer as usize*tile_bytes..(layer as usize+1)*tile_bytes],
    wgpu::ImageDataLayout{offset:0,bytes_per_row:Some(blocks*8),rows_per_image:Some(blocks)},
    wgpu::Extent3d{width:floor.tile_size,height:floor.tile_size,depth_or_array_layers:1});
  }
  let view=texture.create_view(&wgpu::TextureViewDescriptor{dimension:Some(wgpu::TextureViewDimension::D2Array),..Default::default()});
  let clamp=device.create_sampler(&wgpu::SamplerDescriptor{mag_filter:wgpu::FilterMode::Linear,min_filter:wgpu::FilterMode::Linear,..Default::default()});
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
  self.camera_bind=camera_group(&self.gpu,&self.camera_layout,&self.camera_buffer,&self.lamps,&self.beam);
 }
 /// The picture of the beam of headlights, RGBA.
 pub fn set_beam(&mut self,width:u32,height:u32,pixels:&[u8]){
  self.beam=light_view(&self.gpu,width,height,pixels);
  self.camera_bind=camera_group(&self.gpu,&self.camera_layout,&self.camera_buffer,&self.lamps,&self.beam);
 }

 /// One mesh drawn once per instance transform.
 pub fn add_model(&mut self,vertices:&[ModelVertex],indices:&[u32],batches:Vec<Batch>,instances:&[Mat4])->ModelId{
  let [vertices,indices,placed]=self.share([bytemuck::cast_slice(vertices),bytemuck::cast_slice(indices),bytemuck::cast_slice(instances)]);
  self.models.push(Model{vertices,indices,batches,instances:placed,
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
  let particles=self.gpu.device.create_buffer(&wgpu::BufferDescriptor{label:Some("particles"),size:u64::from(room.max(1))*std::mem::size_of::<Particle>() as u64,
   usage:wgpu::BufferUsages::VERTEX|wgpu::BufferUsages::COPY_DST,mapped_at_creation:false});
  self.clouds.push(Cloud{texture,air,particles,room,count:0});
  CloudId(self.clouds.len()-1)
 }
 /// The particles a cloud shows from now on; those it has no room for are left out.
 pub fn set_cloud(&mut self,cloud:CloudId,particles:&[Particle]){
  let c=&mut self.clouds[cloud.0];
  let shown=&particles[..particles.len().min(c.room as usize)];
  c.count=shown.len() as u32;
  if !shown.is_empty(){self.uploads.add(Target::Particles(cloud.0),0,bytemuck::cast_slice(shown));}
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
    let (to,from)=match target{Target::Vertices(i)=>{let span=&self.models[i].vertices;(&*span.buffer,span.range.start)},Target::Instances(i)=>{let span=&self.models[i].instances;(&*span.buffer,span.range.start)},Target::Particles(i)=>(&self.clouds[i].particles,0)};
    encoder.copy_buffer_to_buffer(&buffer,range.start as u64,to,from+offset,range.len() as u64);
   }
   up.bytes.clear();
   up.buffer=Some(buffer);
  }
  encoder.finish()
 }

 pub fn device(&self)->&wgpu::Device{&self.gpu.device}
 pub fn format(&self)->wgpu::TextureFormat{self.gpu.config.format}

 /// Draws the world, then lets `overlay` add its own passes on top of the same frame, such as a user interface.
 pub fn render(&mut self,view_proj:Mat4,eye:[f32;3],ahead:[f32;3],overlay:impl FnOnce(&wgpu::Device,&wgpu::Queue,&mut wgpu::CommandEncoder,&wgpu::TextureView))->Result<(),wgpu::SurfaceError>{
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
  self.gpu.queue.write_buffer(&self.camera_buffer,0,bytemuck::bytes_of(&CameraUniform{view_proj,terrain:self.terrain_params,
   fog:with(color,w.fog/SIGHT),eye:with(eye,FALL),middle:with(std::array::from_fn(|i|eye[i]+ahead[i]*FALL*0.5),drops as f32),
   rain:with(w.rain_at,self.night),snow:with(w.snow_at,LOWEST),lean:with(w.lean,w.flash),water:[self.flow,0.0,0.0,0.0],light:self.light,spots}));
  // Where nothing is, the fog is thick.
  let lit=self.light[STEPS-1];
  let sky=[0.32,0.45,0.62].iter().zip(lit).map(|(part,lit)|part*lit.min(1.0)*(1.0+w.flash)).collect::<Vec<f32>>();
  let clear:[f64;3]=std::array::from_fn(|i|f64::from(sky[i]+(color[i]-sky[i])*(1.0-(-w.fog*8.0).exp())));
  let mut encoder=self.gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor{label:Some("world frame")});
  {
   let mut pass=encoder.begin_render_pass(&wgpu::RenderPassDescriptor{label:Some("world pass"),
    color_attachments:&[Some(wgpu::RenderPassColorAttachment{view:&view,resolve_target:None,ops:wgpu::Operations{
     load:wgpu::LoadOp::Clear(wgpu::Color{r:clear[0],g:clear[1],b:clear[2],a:1.0}),store:wgpu::StoreOp::Store}})],
    depth_stencil_attachment:Some(wgpu::RenderPassDepthStencilAttachment{view:&self.depth,
     depth_ops:Some(wgpu::Operations{load:wgpu::LoadOp::Clear(1.0),store:wgpu::StoreOp::Store}),stencil_ops:None}),
    timestamp_writes:None,occlusion_query_set:None});
   pass.set_bind_group(0,&self.camera_bind,&[]);
   if let Some(t)=&self.terrain {
    pass.set_pipeline(&self.terrain_pipeline);
    pass.set_bind_group(1,&t.bind,&[]);
    pass.set_vertex_buffer(0,t.vertices.slice(..));
    pass.set_index_buffer(t.indices.slice(..),wgpu::IndexFormat::Uint32);
    pass.draw_indexed(0..t.index_count,0,0..1);
   }
   // Blended surfaces and light go last so they see everything solid behind them.
   for (pipeline,wanted) in [(&self.solid,Surface::Solid),(&self.shiny,Surface::Shiny),(&self.water,Surface::Water),(&self.glass[0],Surface::Glass),(&self.blended[0],Surface::Blended),(&self.glass[1],Surface::Glass),(&self.blended[1],Surface::Blended),(&self.pane,Surface::Pane),(&self.glow,Surface::Glow),(&self.lamp,Surface::Lamp)] {
    if wanted==Surface::Lamp&&self.night<=0.0{continue;}
    pass.set_pipeline(pipeline);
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
   // shortcut: the clouds are drawn one after the other, so smoke of one kind covers that of another; sort them together once that shows.
   for (pipeline,air) in [(&self.smoke,Air::Covers),(&self.fire,Air::Adds)] {
    pass.set_pipeline(pipeline);
    for c in self.clouds.iter().filter(|c|c.air==air&&c.count>0) {
     pass.set_bind_group(1,&self.textures[c.texture.0].bind,&[]);
     pass.set_vertex_buffer(0,c.particles.slice(..));
     pass.draw(0..6,0..c.count);
    }
   }
   if let Some(texture)=self.textures.first().filter(|_|drops+flakes>0) {
    pass.set_pipeline(&self.fall);
    pass.set_bind_group(1,&texture.bind,&[]);
    pass.draw(0..6,0..drops+flakes);
   }
  }
  let hot:Vec<&Cloud>=self.clouds.iter().filter(|c|c.air==Air::Bends&&c.count>0).collect();
  if let Some(behind)=self.behind.as_ref().filter(|_|!hot.is_empty()) {
   encoder.copy_texture_to_texture(frame.texture.as_image_copy(),behind.as_image_copy(),behind.size());
   let picture=behind.create_view(&Default::default());
   let binds:Vec<_>=hot.iter().map(|c|self.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor{label:Some("hot air"),layout:&self.shiny_layout,entries:&[
    wgpu::BindGroupEntry{binding:0,resource:wgpu::BindingResource::TextureView(&self.textures[c.texture.0].view)},
    wgpu::BindGroupEntry{binding:1,resource:wgpu::BindingResource::Sampler(&self.sampler)},
    wgpu::BindGroupEntry{binding:4,resource:wgpu::BindingResource::TextureView(&picture)}]})).collect();
   let mut pass=encoder.begin_render_pass(&wgpu::RenderPassDescriptor{label:Some("hot air pass"),
    color_attachments:&[Some(wgpu::RenderPassColorAttachment{view:&view,resolve_target:None,ops:wgpu::Operations{load:wgpu::LoadOp::Load,store:wgpu::StoreOp::Store}})],
    depth_stencil_attachment:Some(wgpu::RenderPassDepthStencilAttachment{view:&self.depth,
     depth_ops:Some(wgpu::Operations{load:wgpu::LoadOp::Load,store:wgpu::StoreOp::Store}),stencil_ops:None}),
    timestamp_writes:None,occlusion_query_set:None});
   pass.set_pipeline(&self.haze);
   pass.set_bind_group(0,&self.camera_bind,&[]);
   for (c,bind) in hot.iter().zip(&binds) {
    pass.set_bind_group(1,bind,&[]);
    pass.set_vertex_buffer(0,c.particles.slice(..));
    pass.draw(0..6,0..c.count);
   }
  }
  overlay(&self.gpu.device,&self.gpu.queue,&mut encoder,&view);
  self.gpu.queue.submit([copies,encoder.finish()]);
  frame.present();
  Ok(())
 }
}
#[cfg(test)]
mod tests {
 use super::*;
 #[test] fn the_shader_is_valid(){
  let module=wgpu::naga::front::wgsl::parse_str(include_str!("world.wgsl")).unwrap_or_else(|e|panic!("{}",e.emit_to_string(include_str!("world.wgsl"))));
  wgpu::naga::valid::Validator::new(wgpu::naga::valid::ValidationFlags::all(),wgpu::naga::valid::Capabilities::empty()).validate(&module).unwrap();
 }
 #[test] fn a_spot_knows_where_on_its_picture_a_place_is(){
  let spot=Spot{origin:[10.0,20.0,5.0],along:[-4.0,0.0],across:[1.0,2.0],colour:[1.0;3],beam:true};
  let [u,v,colour]=spot.numbers().unwrap();
  let at=|x:f32,y:f32|[u,v].map(|row|row[0]*x+row[1]*y+row[2]);
  assert_eq!([at(10.0,20.0),at(6.0,20.0),at(11.0,22.0)],[[0.0,0.0],[1.0,0.0],[0.0,1.0]]);
  assert_eq!((u[3],colour[3]),(5.0+CLEARANCE,2.0));
  assert!(Spot{across:[-8.0,0.0],..spot}.numbers().is_none());
 }
 #[test] fn half_image_averages_and_handles_odd_sizes(){
  let (w,h,p)=half_image(2,2,&[0,0,0,255, 100,0,0,255, 0,200,0,255, 100,200,0,255]);
  assert_eq!((w,h,p),(1,1,vec![50,100,0,255]));
  let (w,h,p)=half_image(3,1,&[10,10,10,10, 30,30,30,30, 90,90,90,90]);
  assert_eq!((w,h,p.len()),(1,1,4));
  assert_eq!(half_image(1,2,&[10,10,10,10, 30,30,30,30]),(1,1,vec![20;4]));
 }
}
