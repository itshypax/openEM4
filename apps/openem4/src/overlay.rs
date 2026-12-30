//! The egui windows on top of a frame, for the map and the menu.
use winit::{event::WindowEvent,window::Window};

pub struct Overlay{pub context:egui::Context,input:egui_winit::State,painter:egui_wgpu::Renderer}
/// Windows laid out for one frame, and whether the player clicked something in them.
pub struct Drawn{pub clicked:bool,shapes:Vec<egui::ClippedPrimitive>,textures:egui::TexturesDelta,scale:f32}
impl Overlay {
 pub fn new(window:&Window,device:&wgpu::Device,format:wgpu::TextureFormat)->Self{
  let context=egui::Context::default();
  // The default text is small next to a whole city; the system's display scaling still applies on top.
  context.set_zoom_factor(1.2);
  crate::skin::dress(&context);
  let input=egui_winit::State::new(context.clone(),egui::ViewportId::ROOT,window,Some(window.scale_factor() as f32),None);
  Overlay{context,input,painter:egui_wgpu::Renderer::new(device,format,None,1)}
 }
 /// Whether a window used the event, so that it must not reach what is below.
 pub fn takes(&mut self,window:&Window,event:&WindowEvent)->bool{self.input.on_window_event(window,event).consumed}
 pub fn lay_out(&mut self,window:&Window,draw:impl FnMut(&egui::Context))->Drawn{
  let output=self.context.run(self.input.take_egui_input(window),draw);
  let clicked=output.platform_output.events.iter().any(|event|matches!(event,egui::output::OutputEvent::Clicked(_)));
  self.input.handle_platform_output(window,output.platform_output);
  Drawn{clicked,shapes:self.context.tessellate(output.shapes,output.pixels_per_point),textures:output.textures_delta,scale:output.pixels_per_point}
 }
 pub fn paint(&mut self,drawn:&Drawn,(width,height):(u32,u32),device:&wgpu::Device,queue:&wgpu::Queue,encoder:&mut wgpu::CommandEncoder,frame:&wgpu::TextureView){
  let screen=egui_wgpu::ScreenDescriptor{size_in_pixels:[width,height],pixels_per_point:drawn.scale};
  for (id,delta) in &drawn.textures.set{self.painter.update_texture(device,queue,*id,delta);}
  self.painter.update_buffers(device,queue,encoder,&drawn.shapes,&screen);
  {
   let mut pass=encoder.begin_render_pass(&wgpu::RenderPassDescriptor{label:Some("interface"),
    color_attachments:&[Some(wgpu::RenderPassColorAttachment{view:frame,resolve_target:None,
     ops:wgpu::Operations{load:wgpu::LoadOp::Load,store:wgpu::StoreOp::Store}})],
    depth_stencil_attachment:None,timestamp_writes:None,occlusion_query_set:None});
   self.painter.render(&mut pass,&drawn.shapes,&screen);
  }
  for id in &drawn.textures.free{self.painter.free_texture(id);}
 }
}
