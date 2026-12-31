//! Places for textures on the graphics card, one right behind the other. wgpu gives each a place of a power of two, so
//! that a picture with all its sizes, a third more than the picture, takes half as much again as it needs.
use std::sync::Arc;
use ash::vk;
use wgpu::hal::api::Vulkan;

/// How much is taken from the card at once.
const BLOCK:u64=32<<20;
struct Block{device:ash::Device,memory:vk::DeviceMemory}
impl Drop for Block{fn drop(&mut self){
 // SAFETY: every image in the block holds it, so the last of them is gone.
 unsafe{self.device.free_memory(self.memory,None)}
}}
/// An image and the block it lies in. wgpu drops it once the card no longer reads the image.
struct Image{image:vk::Image,block:Arc<Block>}
impl Drop for Image{fn drop(&mut self){
 // SAFETY: wgpu leaves it to this guard to destroy the image, see `texture_from_raw`.
 unsafe{self.block.device.destroy_image(self.image,None)}
}}
/// The block that is being filled, how far, and of which kind of memory it is.
#[derive(Default)]
pub(crate) struct Shelf{block:Option<(Arc<Block>,u64,u32)>}
impl Shelf {
 /// A packed texture to be copied into and read. None where the card is not driven through Vulkan or has no room, and
 /// wgpu has to find a place itself.
 // shortcut: a place is not used again before its whole block is empty; keep a list of gaps once textures go during a game.
 pub(crate) fn texture(&mut self,device:&wgpu::Device,desc:&wgpu::TextureDescriptor)->Option<wgpu::Texture>{
  let format=match desc.format {
   wgpu::TextureFormat::Bc1RgbaUnormSrgb=>vk::Format::BC1_RGBA_SRGB_BLOCK,
   wgpu::TextureFormat::Bc2RgbaUnormSrgb=>vk::Format::BC2_SRGB_BLOCK,
   wgpu::TextureFormat::Bc3RgbaUnormSrgb=>vk::Format::BC3_SRGB_BLOCK,
   _=>return None,
  };
  let info=vk::ImageCreateInfo{image_type:vk::ImageType::TYPE_2D,format,extent:vk::Extent3D{width:desc.size.width,height:desc.size.height,depth:1},
   mip_levels:desc.mip_level_count,array_layers:1,samples:vk::SampleCountFlags::TYPE_1,tiling:vk::ImageTiling::OPTIMAL,
   usage:vk::ImageUsageFlags::SAMPLED|vk::ImageUsageFlags::TRANSFER_DST,..Default::default()};
  // SAFETY: the image is made as `desc` says on the device of wgpu, is bound once to memory that nothing else uses,
  // and lives until its guard is dropped.
  let raw=unsafe{device.as_hal::<Vulkan,_,_>(|hal|{
   let hal=hal?;
   let raw=hal.raw_device();
   let image=raw.create_image(&info,None).ok()?;
   let needs=raw.get_image_memory_requirements(image);
   let place=self.place(raw,hal.shared_instance().raw_instance(),hal.raw_physical_device(),&needs).and_then(|(block,at)|raw.bind_image_memory(image,block.memory,at).ok().map(|_|block));
   let Some(block)=place else{raw.destroy_image(image,None);return None};
   let hal_desc=wgpu::hal::TextureDescriptor{label:desc.label,size:desc.size,mip_level_count:desc.mip_level_count,sample_count:1,dimension:desc.dimension,format:desc.format,
    usage:wgpu::hal::TextureUses::RESOURCE|wgpu::hal::TextureUses::COPY_DST,memory_flags:wgpu::hal::MemoryFlags::empty(),view_formats:Vec::new()};
   Some(wgpu::hal::vulkan::Device::texture_from_raw(image,&hal_desc,Some(Box::new(Image{image,block}))))
  })}??;
  // SAFETY: as above; every level is written before anything is drawn with it.
  Some(unsafe{device.create_texture_from_hal::<Vulkan>(raw,desc)})
 }
 fn place(&mut self,raw:&ash::Device,instance:&ash::Instance,card:vk::PhysicalDevice,needs:&vk::MemoryRequirements)->Option<(Arc<Block>,u64)>{
  if let Some((block,used,kind))=&mut self.block {
   let at=used.next_multiple_of(needs.alignment);
   if at+needs.size<=BLOCK&&needs.memory_type_bits>>*kind&1==1{*used=at+needs.size;return Some((block.clone(),at));}
  }
  // SAFETY: the card belongs to the instance, and the size is not 0.
  let (kinds,types)=unsafe{let all=instance.get_physical_device_memory_properties(card);(all.memory_type_count,all.memory_types)};
  let kind=(0..kinds).find(|&kind|needs.memory_type_bits>>kind&1==1&&types[kind as usize].property_flags.contains(vk::MemoryPropertyFlags::DEVICE_LOCAL))?;
  let info=vk::MemoryAllocateInfo{allocation_size:needs.size.max(BLOCK),memory_type_index:kind,..Default::default()};
  let block=Arc::new(Block{device:raw.clone(),memory:unsafe{raw.allocate_memory(&info,None)}.ok()?});
  // One that is larger than a block has its own, and the one that is being filled goes on.
  if needs.size<BLOCK{self.block=Some((block.clone(),needs.size,kind));}
  Some((block,0))
 }
}
