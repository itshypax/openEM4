//! Particle effects as the emitter files of the game describe them: fire, smoke, water.

/// One kind of particle of an effect. Curves run over the life of a particle, evenly spaced.
#[derive(Debug,Clone,Default,PartialEq)]
pub struct Layer {
 /// The picture of a particle, by its place in the data of the game.
 pub texture:String,
 /// Whether a particle adds its light to what is behind it; otherwise it covers it.
 pub additive:bool,
 /// Whether it bends what is behind it, as hot air does, in place of showing its picture.
 pub haze:bool,
 /// How many particles are in the air at once, and how many seconds each lives.
 pub count:usize,
 pub lifetime:f32,
 /// Whether the layer is over once it has sent out `count` particles, as that of an explosion is; otherwise it goes on.
 pub once:bool,
 /// How long after the start of the effect its first particle comes, and how many come each second.
 pub delay:f32,
 pub rate:f32,
 /// Particles start within `radius` to each side of `center`.
 pub radius:[f32;3],
 pub center:[f32;3],
 /// Where they fly, how far each strays from that, and what pulls on them all the while.
 pub direction:[f32;3],
 pub spread:[f32;3],
 pub gravity:[f32;3],
 /// Whether `direction` is one of the world; otherwise it turns with the object.
 pub world:bool,
 /// Units per second, width in units, and red, green, blue and alpha from 0 to 1.
 pub speed:Vec<f32>,
 pub size:Vec<f32>,
 pub colour:[Vec<f32>;4],
 /// How fast a particle turns at the start and at the end of its life and how far each strays from that, and whether
 /// it starts turned at random.
 pub spin:[[f32;2];2],
 pub turned:bool,
 /// The emitter whose effect each particle leaves behind on its way.
 pub trail:Option<String>,
}

fn attribute<'a>(layer:&'a str,tag:&str,name:&str)->Option<&'a str>{
 // Kept from the space after the tag on, so that every attribute has one before it and `x` is not found in `vx`.
 let element=layer[layer.find(&format!("<{tag} "))?+tag.len()+1..].split('>').next()?;
 element.split_once(&format!(" {name}=\""))?.1.split('"').next()
}
fn number(layer:&str,tag:&str,name:&str)->f32{attribute(layer,tag,name).and_then(|value|value.trim().parse().ok()).unwrap_or(0.0)}
fn triple(layer:&str,tag:&str,names:[&str;3])->[f32;3]{names.map(|name|number(layer,tag,name))}
/// A curve, or the line from `start` to `end` in files from before there were curves.
fn curve(layer:&str,tag:&str,unit:f32,ends:[f32;2])->Vec<f32>{
 let scale=number(layer,tag,"scale")/unit;
 let values:Vec<f32>=(0..number(layer,tag,"numValues") as usize).map(|i|number(layer,tag,&format!("v{i}"))*scale).collect();
 if values.is_empty(){ends.to_vec()}else{values}
}

/// The layers of an effect that are switched on.
pub fn layers(xml:&str)->Vec<Layer>{
 xml.split("<layer>").skip(1).filter(|layer|number(layer,"Enabled","Enabled")!=0.0).map(|layer|{
  let lifetime=number(layer,"lifetime","time").max(0.01);
  // The files do not say what `Type` means. Every explosion, splash and firework has 0 and every fire, smoke and fountain 1.
  let once=attribute(layer,"Type","Type").is_some_and(|kind|kind.trim()=="0");
  let (rate,most)=(number(layer,"birthrate","value"),(number(layer,"maxparticles","count") as usize).max(1));
  Layer{
   texture:attribute(layer,"TexName","TexName").unwrap_or_default().to_string(),
   additive:number(layer,"blending","mode")==0.0,
   haze:number(layer,"haze","enabled")!=0.0,
   count:if once{most}else{((rate*lifetime).ceil() as usize).clamp(1,most)},
   lifetime,once,delay:number(layer,"delay","time"),rate,
   radius:triple(layer,"radius",["x","y","z"]),center:triple(layer,"center",["x","y","z"]),
   direction:triple(layer,"direction",["x","y","z"]),spread:triple(layer,"direction",["vx","vy","vz"]),gravity:triple(layer,"gravity",["x","y","z"]),
   world:number(layer,"direction","worldspace")!=0.0,
   speed:curve(layer,"newspeed",1.0,[number(layer,"speed","start"),number(layer,"speed","end")]),
   size:curve(layer,"newsize",1.0,[number(layer,"size","start"),number(layer,"size","end")]),
   colour:[("colorRed","r"),("colorGreen","g"),("colorBlue","b"),("colorAlpha","a")].map(|(tag,name)|
    curve(layer,tag,255.0,[number(layer,"startcolor",name)/255.0,number(layer,"endcolor",name)/255.0])),
   spin:[["startspeed","startvar"],["endspeed","endvar"]].map(|names|names.map(|name|number(layer,"rotation",name))),
   turned:number(layer,"rotation","randomStart")!=0.0,
   trail:attribute(layer,"emitter","name").filter(|name|!name.is_empty()).map(str::to_string),
  }
 }).collect()
}
/// How long an effect shows from its start. One with a layer that goes on has no end.
pub fn duration(layers:&[Layer])->Option<f32>{
 layers.iter().try_fold(0.0f32,|longest,layer|layer.once.then(||longest.max(layer.delay+layer.count as f32/layer.rate.max(1e-3)+layer.lifetime)))
}
/// What a curve adds up to from birth to `phase` of a particle's life: the way flown, as a share of that at a speed of 1 all life long.
pub fn gained(curve:&[f32],phase:f32)->f32{
 let parts=(curve.len().max(2)-1) as f32;
 let at=phase.clamp(0.0,1.0)*parts;
 let whole:f32=(0..at as usize).map(|i|(sample(curve,i as f32/parts)+sample(curve,(i+1) as f32/parts))/2.0).sum();
 (whole+at.fract()*(sample(curve,at.floor()/parts)+sample(curve,phase))/2.0)/parts
}
/// A curve at `phase` of a particle's life, from 0 to 1.
pub fn sample(curve:&[f32],phase:f32)->f32{
 let at=phase.clamp(0.0,1.0)*(curve.len().max(1)-1) as f32;
 let (from,to)=(curve.get(at as usize).copied().unwrap_or(0.0),curve.get(at as usize+1).copied());
 to.map_or(from,|to|from+(to-from)*at.fract())
}

#[cfg(test)]
mod tests {
 use super::*;
 #[test] fn a_curve_adds_up_over_its_life(){
  assert_eq!([0.0,0.25,0.5,1.0].map(|phase|gained(&[800.0,0.0,0.0],phase)),[0.0,150.0,200.0,200.0]);
  assert_eq!((gained(&[4.0],0.5),gained(&[2.0,4.0],1.0)),(2.0,3.0));
 }
 #[test] fn layers_come_with_their_curves_and_old_files_with_a_line_from_start_to_end(){
  let found=layers(r#"<effect version="0.1"><layer>
   <birthrate value="12.000000" /><radius x="100.000000" y="30.000000" z="0.000000" />
   <speed start="100.000000" end="100.000000" variation="0.000000" />
   <direction worldspace="0" x="0.000000" y="0.000000" z="1.000000" vx="0.100000" vy="0.150000" vz="0.140000" />
   <gravity x="0.000000" y="0.000000" z="100.000000" /><size start="100.000000" startvariation="1.000000" end="100.000000" endvariation="1.000000" />
   <lifetime time="1.200000" variation="0.200000" /><startcolor r="255" g="255" b="255" a="255" /><endcolor r="0" g="0" b="0" a="0" />
   <maxparticles count="16" /><blending mode="0" /><TexName TexName="mod:Emitters/flame_003.dds" /><Enabled Enabled="1" />
   <center x="0.000000" y="0.000000" z="-20.000000" />
   <colorRed numValues="2" scale="255.000000" v0="1.000000" v1="0.500000" /><colorGreen numValues="2" scale="255.000000" v0="1.000000" v1="1.000000" />
   <colorBlue numValues="2" scale="255.000000" v0="0.000000" v1="1.000000" /><colorAlpha numValues="3" scale="255.000000" v0="0.000000" v1="0.400000" v2="0.000000" />
   <newsize numValues="2" scale="180.000000" v0="1.000000" v1="0.500000" /><newspeed numValues="2" scale="50.000000" v0="0.800000" v1="1.000000" />
   <rotation startspeed="0.500000" startvar="0.250000" endspeed="-0.500000" endvar="0.000000" randomStart="1" />
   <haze enabled="0" /></layer>
   <layer><birthrate value="2.000000" /><speed start="50.000000" end="40.000000" variation="5.000000" /><direction worldspace="1" x="0.000000" y="0.000000" z="1.000000" vx="0.220000" vy="0.220640" vz="0.075940" />
   <size start="300.000000" startvariation="100.000000" end="600.000000" endvariation="100.000000" /><lifetime time="10.400000" variation="2.506200" />
   <startcolor r="51" g="51" b="51" a="255" /><endcolor r="255" g="255" b="255" a="0" /><maxparticles count="18" /><blending mode="1" />
   <TexName TexName="mod:Emitters/raucheffekt.dds" /><Enabled Enabled="1" /></layer>
   <layer><Enabled Enabled="0" /></layer><layer><Enabled Enabled="1" /><haze enabled="1" /></layer></effect>"#);
  assert_eq!(found.iter().map(|layer|layer.haze).collect::<Vec<_>>(),[false,false,true]);
  assert_eq!(found[0],Layer{texture:"mod:Emitters/flame_003.dds".into(),additive:true,haze:false,count:15,lifetime:1.2,once:false,delay:0.0,rate:12.0,radius:[100.0,30.0,0.0],center:[0.0,0.0,-20.0],
   direction:[0.0,0.0,1.0],spread:[0.1,0.15,0.14],gravity:[0.0,0.0,100.0],world:false,speed:vec![40.0,50.0],size:vec![180.0,90.0],
   colour:[vec![1.0,0.5],vec![1.0,1.0],vec![0.0,1.0],vec![0.0,0.4,0.0]],spin:[[0.5,0.25],[-0.5,0.0]],turned:true,trail:None});
  let smoke=&found[1];
  assert_eq!(layers("<layer><Enabled Enabled=\"1\" /><emitter name=\"tail\" /></layer>")[0].trail.as_deref(),Some("tail"));
  assert_eq!((smoke.additive,smoke.world,smoke.count,&smoke.speed,&smoke.size,&smoke.colour[0],&smoke.colour[3]),(false,true,18,&vec![50.0,40.0],&vec![300.0,600.0],&vec![0.2,1.0],&vec![1.0,0.0]));
 }
 #[test] fn an_effect_whose_layers_are_all_of_type_0_ends(){
  let layer=|kind:u8|format!(r#"<layer><birthrate value="100.000000" /><lifetime time="0.500000" variation="0.000000" /><maxparticles count="20" />
   <delay time="0.250000" /><Type Type="{kind}" /><Enabled Enabled="1" /></layer>"#);
  let burst=layers(&layer(0));
  assert_eq!((burst[0].once,burst[0].count,burst[0].delay,burst[0].rate),(true,20,0.25,100.0));
  // A quarter of a second until the first, a fifth for all twenty, and half a second for the last to live.
  assert!((duration(&burst).unwrap()-0.95).abs()<1e-6);
  let both=layers(&(layer(0)+&layer(1)));
  assert_eq!((both[1].once,both[1].count,duration(&both)),(false,20,None));
 }
 #[test] fn a_curve_is_read_between_its_values(){
  assert_eq!((sample(&[0.0,0.4,0.0],0.25),sample(&[0.0,0.4,0.0],0.5),sample(&[2.0,4.0],1.0),sample(&[3.0],0.7),sample(&[],0.5)),(0.2,0.4,4.0,3.0,0.0));
 }
}
