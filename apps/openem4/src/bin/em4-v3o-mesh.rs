//! Print geometry counts for supported original V3O models.
use std::{env,fs};
fn main()->Result<(),Box<dyn std::error::Error>>{
 let file=env::args_os().nth(1).ok_or("Usage: em4-v3o-mesh <model.v3o>")?;
 let mesh=em4_formats::v3o_mesh::parse(&fs::read(file)?)?;
 println!("V3O {} | vertices: {} | triangles: {} | surfaces: {}",mesh.version,mesh.vertices.len(),mesh.triangles.len(),mesh.surfaces.len());
 let (mut low,mut high)=([f32::MAX;3],[f32::MIN;3]);
 for v in &mesh.vertices {for i in 0..3 {low[i]=low[i].min(v.position[i]);high[i]=high[i].max(v.position[i]);}}
 if !mesh.vertices.is_empty() {println!("bounds: {low:?} .. {high:?}");}
 for w in &mesh.warnings {eprintln!("warning: {w}");}
 for surface in mesh.surfaces {println!("surface: {} | {}",surface.name,surface.texture);}
 Ok(())
}
