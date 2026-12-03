//! Print an .e4m map summary as JSON: header, object count, prototypes by use.
use std::{collections::BTreeMap,env,fs};
fn main()->Result<(),Box<dyn std::error::Error>>{
 let file=env::args_os().nth(1).ok_or("Usage: em4-e4m-inspect <map.e4m> [--objects]")?;
 let map=em4_formats::e4m::parse(&fs::read(file)?)?;
 if env::args().any(|a|a=="--objects"){println!("{}",serde_json::to_string_pretty(&map)?);return Ok(());}
 let mut uses:BTreeMap<&str,usize>=BTreeMap::new();
 for o in &map.objects{*uses.entry(&o.prototype).or_default()+=1;}
 let mut top:Vec<_>=uses.iter().collect();top.sort_by(|a,b|b.1.cmp(a.1));
 println!("{}",serde_json::to_string_pretty(&serde_json::json!({
  "version":format!("{:#x}",map.version),"grid":[map.width,map.height],
  "floor_texture":map.floor_texture,"declared_objects":map.declared_objects,
  "objects":map.objects.len(),"distinct_prototypes":uses.len(),
  "kinds":map.objects.iter().fold(BTreeMap::<u32,usize>::new(),|mut kinds,o|{*kinds.entry(o.kind).or_default()+=1;kinds}),
  "named":map.objects.iter().filter(|o|!o.name.eq_ignore_ascii_case("unnamed")&&!o.name.is_empty()).count(),
  "virtual_objects":map.areas.len(),
  "paths":map.paths.len(),"spawn_points":map.spawn_points.iter().map(|s|format!("{} at {:.0}, {:.0} every {} s on {:?}, {} prototypes{}",s.name,s.position[0],s.position[1],s.interval,s.path,s.prototypes.len(),if s.vehicles{", vehicles"}else{""})).collect::<Vec<_>>(),
  "liquids":map.liquids.iter().map(|l|format!("{} {} {} points, level {}, {}",l.name,l.material,l.points.len(),l.points.first().map_or(0.0,|p|p[2]),l.half_width.map_or("outline".to_string(),|w|format!("river, {w} to each side")))).collect::<Vec<_>>(),
  "most_used":top.iter().take(10).map(|(k,v)|(k.to_string(),**v)).collect::<Vec<_>>(),
  "warnings":map.warnings,
 }))?);
 Ok(())
}
