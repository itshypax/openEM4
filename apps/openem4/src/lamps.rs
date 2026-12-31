//! What lights up at night: the windows of the houses, and what the lamps of a map throw on what is below them.
use em4_formats::e4p_lights::Light;
pub use em4_formats::e4p_lights::BEACON;
use crate::signals::{GREEN,YELLOW};
use em4_render::{camera::{transform_point,Mat4},world::{Source,Spot,LOWEST}};

/// What a light is for. The colours and places of the lights of 1400 vehicles tell; 5 to 7 are the colours of a traffic light.
pub const PLAIN:u32=0;
pub const BRAKE:u32=1;
pub const DRIVING:u32=3;
pub const SPECIAL:u32=4;
pub const LEFT:u32=8;
pub const RIGHT:u32=9;
/// Where the corners of an outline are in the picture of the light. The beams of headlights start at the car this way.
const CORNERS:[[f32;2];4]=[[1.0,0.0],[0.0,0.0],[0.0,1.0],[1.0,1.0]];
/// When a light of a prototype shows: always, at night, or at night in some of the houses.
// shortcut: what the numbers mean is told by which lights have them; compare with the game at night.
pub const ALWAYS:u32=0;
const SOMETIMES:u32=2;

/// How much the lamps are on so many seconds after midnight. AUBPlus has its vehicles switch theirs on from 20 to 6 o'clock.
pub fn night(seconds:f64)->f32{
 let from_noon=(seconds/3600.0).rem_euclid(24.0)-13.0;
 (from_noon.abs()-6.5).clamp(0.0,1.0) as f32
}

/// What shines of a prototype itself: the outline, the colour, and whether by day too. Of the lights that are not on
/// in every house each of the 4 `kinds` of house shows another half. Those in `dark` are out.
pub fn windows<'a>(lights:&'a [Light],kind:usize,dark:&'a [u32])->impl Iterator<Item=(&'a [[f32;3]],u32,bool)>{
 lights.iter().enumerate().filter(move |(n,light)|light.light_type==PLAIN&&!dark.contains(&light.id)&&(light.visibility!=SOMETIMES||(n+kind)%4<2))
  .flat_map(|(_,light)|light.windows.iter().map(|(outline,colour)|(outline.as_slice(),*colour,light.visibility==ALWAYS)))
}

/// The surfaces of a traffic light that shine when it shows `signal`.
// shortcut: AUBPlus and the lights for pedestrians give white, which brightens the picture below; that is drawn as a plain colour until lit surfaces keep their texture.
pub fn signal(lights:&[Light],signal:u32)->impl Iterator<Item=(&[[f32;3]],u32,bool)>{
 let plain=match signal{GREEN=>0xff00ff00,YELLOW=>0xffffff00,_=>0xffff0000};
 lights.iter().filter(move |light|light.light_type==signal)
  .flat_map(move |light|light.windows.iter().map(move |(outline,colour)|{
   let [blue,green,red,_]=colour.to_le_bytes();
   (outline.as_slice(),if red==green&&green==blue{plain}else{*colour},true)
  }))
}

/// What a light of a thing that stands at `place` throws down right now.
pub fn spot(light:&Light,place:Mat4)->Option<Spot>{
 let quad=<[[f32;3];4]>::try_from(light.points.as_slice()).ok().filter(|_|light.radiates)?.map(|p|{let [x,y,z,_]=transform_point(place,p);[x,y,z]});
 let [right,origin,below,_]=quad;
 Some(Spot{origin,along:[right[0]-origin[0],right[1]-origin[1]],across:[below[0]-origin[0],below[1]-origin[1]],
  colour:std::array::from_fn(|i|((light.color>>(16-8*i)&255) as f32/255.0).powf(2.2)),beam:light.lightmap.eq_ignore_ascii_case(BEAM),
  lamp:light.corona.then(||{let [x,y,z,_]=transform_point(place,light.position);[x,y,z]})})
}
/// Up to which half width a circle only brightens the lamp it belongs to.
const HEAD:f32=130.0;
/// The lamps themselves for the newer look, from the circles they throw. A street lamp has a small one right at its head,
/// which says where that is, and a large one halfway down for what is around it. Where there is none at a head the lamp
/// hangs at least a third as high over what it stands on as it shines wide, as many circles lie on the ground.
pub fn sources<'a>(lights:impl Iterator<Item=&'a Light>,place:Mat4)->Vec<Source>{
 let (heads,mut large):(Vec<Source>,Vec<Source>)=lights.filter(|light|light.radiates&&light.light_type==PLAIN).filter_map(|light|{
  let quad=<[[f32;3];4]>::try_from(light.points.as_slice()).ok()?.map(|p|{let [x,y,z,_]=transform_point(place,p);[x,y,z]});
  let long=|a:[f32;3],b:[f32;3]|(a[0]-b[0]).hypot(a[1]-b[1]);
  let wide=long(quad[0],quad[1]).max(long(quad[1],quad[2]))/2.0;
  let middle=|i:usize|quad.iter().map(|p|p[i]).sum::<f32>()/4.0;
  (wide>1.0).then(||Source{hangs:true,at:[0,1,2].map(middle),reach:wide,colour:std::array::from_fn(|i|((light.color>>(16-8*i)&255) as f32/255.0).powf(2.2)),spare:80.0})
 }).partition(|source|source.reach<=HEAD);
 if large.is_empty(){large=heads;}
 else if !heads.is_empty(){for lamp in &mut large{lamp.at=std::array::from_fn(|i|heads.iter().map(|head|head.at[i]).sum::<f32>()/heads.len() as f32);}}
 for lamp in &mut large {
  lamp.at[2]=lamp.at[2].max(place[3][2]+(lamp.reach*0.35).clamp(30.0,220.0));
  lamp.reach=lamp.reach.hypot(lamp.at[2]-place[3][2])*1.15;
 }
 large
}
/// How far apart flames are that each light what is around them, and how many do.
const FLAMES:(f64,usize)=(150.0,24);
/// What the fire throws on what is around it: of flames beside each other one does it for all, those nearest to `middle` first.
pub fn fires(mut flames:Vec<[f64;3]>,middle:[f32;3],seconds:f32)->Vec<Source>{
 let off=|a:&[f64;3],b:[f64;3]|(a[0]-b[0]).hypot(a[1]-b[1]);
 flames.sort_by(|a,b|off(a,middle.map(f64::from)).total_cmp(&off(b,middle.map(f64::from))));
 let mut chosen:Vec<[f64;3]>=Vec::new();
 for flame in flames{if chosen.len()<FLAMES.1&&chosen.iter().all(|other|off(other,flame)>FLAMES.0){chosen.push(flame);}}
 chosen.into_iter().map(|[x,y,z]|{
  let own=(x*0.37+y*0.71) as f32;
  let flicker=1.0+0.12*(seconds*11.0+own).sin()+0.08*(seconds*17.3+own*2.0).sin();
  Source{hangs:false,at:[x as f32,y as f32,z as f32+70.0],reach:560.0*flicker.sqrt(),colour:[1.0,0.36,0.09].map(|part:f32|part*flicker),spare:80.0}
 }).collect()
}
/// The picture of a pair of headlights.
pub const BEAM:&str="headlight.tga";

/// The light of all lamps as seen from above: its colour, and as the alpha how high its lamp hangs, as nothing above that is lit.
pub struct Lamps {half:[f32;2],pub pixels:Vec<u8>}
impl Lamps {
 /// How many pixels the picture has on a side. On a map of 820 metres one is 40 centimetres.
 pub const SIDE:usize=2048;
 pub fn new(half:[f32;2])->Self{Lamps{half,pixels:vec![0;Self::SIDE*Self::SIDE*4]}}
 /// Adds what a light of a thing that stands at `place` throws down, `picture` being its shape as RGBA.
 pub fn shine(&mut self,light:&Light,place:Mat4,(width,height,picture):(u32,u32,&[u8])){
  let side=Self::SIDE as f32;
  let Ok([a,b,c,d])=<[[f32;3];4]>::try_from(light.points.as_slice()) else{return};
  if !light.radiates||light.light_type!=PLAIN||width==0||height==0{return;}
  let corners=[a,b,c,d].map(|p|transform_point(place,p));
  let top=corners.iter().fold(f32::MIN,|top,p|top.max(p[2]));
  let height_of=((top+LOWEST)/(2.0*LOWEST)*255.0).clamp(1.0,255.0).ceil() as u8;
  let at=corners.map(|p|[(p[0]+self.half[0])/(2.0*self.half[0])*side,(self.half[1]-p[1])/(2.0*self.half[1])*side]);
  for corners in [[0,1,2],[0,2,3]] {
   let [p,q,r]=corners.map(|i:usize|at[i]);
   let area=(q[0]-p[0])*(r[1]-p[1])-(q[1]-p[1])*(r[0]-p[0]);
   if !area.is_normal(){continue;}
   let range=|axis:usize|{
    let (low,high)=(p[axis].min(q[axis]).min(r[axis]),p[axis].max(q[axis]).max(r[axis]));
    low.clamp(0.0,side) as usize..high.ceil().clamp(0.0,side) as usize
   };
   for y in range(1) {
    for x in range(0) {
     let s=[x as f32+0.5,y as f32+0.5];
     let v=((s[0]-p[0])*(r[1]-p[1])-(s[1]-p[1])*(r[0]-p[0]))/area;
     let w=((q[0]-p[0])*(s[1]-p[1])-(q[1]-p[1])*(s[0]-p[0]))/area;
     // A pixel on the line between the two halves belongs to the first.
     if v<0.0||w<0.0||v+w>1.0||corners[1]==2&&w==0.0{continue;}
     let spot:[f32;2]=std::array::from_fn(|i|CORNERS[corners[0]][i]*(1.0-v-w)+CORNERS[corners[1]][i]*v+CORNERS[corners[2]][i]*w);
     let texel=sample(width as usize,height as usize,picture,spot);
     if texel==[0.0;3]{continue;}
     let pixel=&mut self.pixels[(y*Self::SIDE+x)*4..][..4];
     for i in 0..3 {
      let part=(light.color>>(16-8*i)&255) as f32/255.0;
      pixel[i]=pixel[i].saturating_add((texel[i]*part).round() as u8);
     }
     pixel[3]=pixel[3].max(height_of);
    }
   }
  }
 }
}
/// The colour of a picture between its pixels. They have few, a lamp would throw squares.
fn sample(width:usize,height:usize,picture:&[u8],[u,v]:[f32;2])->[f32;3]{
 let place=|at:f32,size:usize|{let at=(at*size as f32-0.5).clamp(0.0,(size-1) as f32);(at as usize,(at as usize+1).min(size-1),at.fract())};
 let ((left,right,across),(upper,lower,down))=(place(u,width),place(v,height));
 std::array::from_fn(|i|{
  let at=|x:usize,y:usize|f32::from(picture[(y*width+x)*4+i]);
  let row=|y:usize|at(left,y)*(1.0-across)+at(right,y)*across;
  row(upper)*(1.0-down)+row(lower)*down
 })
}

#[cfg(test)]
mod tests {
 use super::*;
 fn light(visibility:u32)->Light{
  Light{points:vec![[-100.0,-100.0,200.0],[100.0,-100.0,200.0],[100.0,100.0,200.0],[-100.0,100.0,200.0]],windows:vec![(vec![[0.0;3];4],0xff010203)],
   radiates:true,visibility,color:0xff804000,light_type:PLAIN,..Default::default()}
 }
 #[test]
 fn lamps_are_on_at_night(){
  assert_eq!([0.0,5.0,7.0,12.0,19.0,21.0,23.0].map(|hour|night(hour*3600.0)),[1.0,1.0,0.0,0.0,0.0,1.0,1.0]);
  assert_eq!(night(20.0*3600.0),0.5);
 }
 #[test]
 fn a_lamp_lights_what_is_below_it(){
  let mut lamps=Lamps::new([1024.0,1024.0]);
  let place=[[1.0,0.0,0.0,0.0],[0.0,1.0,0.0,0.0],[0.0,0.0,1.0,0.0],[512.0,256.0,0.0,1.0]];
  lamps.shine(&light(1),place,(1,1,&[255;4]));
  let at=|x:f32,y:f32|&lamps.pixels[((1024.0-y) as usize*Lamps::SIDE+(x+1024.0) as usize)*4..][..4];
  assert_eq!(at(512.0,256.0)[..3],[128,64,0]);
  assert_eq!(at(700.0,256.0),[0;4]);
  // The lamp hangs 200 above the ground, and one step of the alpha is 16.
  let height=f32::from(at(512.0,256.0)[3])/255.0*2.0*LOWEST-LOWEST;
  assert!((200.0..=217.0).contains(&height),"{height}");
  // Where the two halves of the outline meet it is no brighter.
  assert!(lamps.pixels.chunks_exact(4).all(|p|p[0]==0||p[0]==128));
 }
 #[test]
 fn a_lamp_hangs_over_its_circle_and_flames_side_by_side_are_one(){
  let place=[[1.0,0.0,0.0,0.0],[0.0,1.0,0.0,0.0],[0.0,0.0,1.0,0.0],[512.0,256.0,10.0,1.0]];
  let lamp=sources([light(1)].iter(),place)[0];
  assert_eq!((lamp.at,lamp.colour[2]),([512.0,256.0,210.0],0.0));
  let mut flat=light(1);
  for p in &mut flat.points{p[2]=0.0;}
  assert_eq!(sources([flat].iter(),place)[0].at[2],45.0);
  // The small circle at the head says where the lamp is that throws the large one.
  let mut large=light(1);
  for p in &mut large.points{*p=[p[0]*4.0+300.0,p[1]*4.0,100.0];}
  let lamps=sources([large,light(1)].iter(),place);
  assert_eq!((lamps.len(),lamps[0].at),(1,[512.0,256.0,210.0]));
  let fires=fires(vec![[900.0,0.0,0.0],[0.0,0.0,0.0],[50.0,0.0,0.0]],[0.0;3],0.0);
  assert_eq!(fires.iter().map(|fire|fire.at[0]).collect::<Vec<_>>(),[0.0,900.0]);
 }
 #[test]
 fn a_beam_starts_at_the_car(){
  // As the outline of a real one: the first corner is near the car, the second ahead of it.
  let light=Light{points:vec![[80.0,-200.0,36.0],[880.0,-200.0,36.0],[880.0,200.0,36.0],[80.0,200.0,36.0]],lightmap:"Headlight.tga".into(),radiates:true,color:0xffffffff,..Default::default()};
  let place=[[1.0,0.0,0.0,0.0],[0.0,1.0,0.0,0.0],[0.0,0.0,1.0,0.0],[1000.0,0.0,0.0,1.0]];
  let spot=spot(&light,place).unwrap();
  assert_eq!((spot.origin,spot.along,spot.across,spot.beam),([1880.0,-200.0,36.0],[-800.0,0.0],[0.0,400.0],true));
 }
 #[test]
 fn some_windows_are_dark(){
  let lights=[light(1),light(SOMETIMES),light(SOMETIMES),light(ALWAYS),light(SOMETIMES)];
  let lit=|kind|windows(&lights,kind,&[]).map(|(_,_,always)|always).collect::<Vec<_>>();
  assert_eq!((lit(0).len(),lit(1).len(),lit(2).len(),lit(3).len()),(4,3,3,4));
  assert_eq!(lit(0).iter().filter(|always|**always).count(),1);
  // A map that names a light has it out and leaves the others as they are.
  let named:Vec<Light>=lights.into_iter().zip(1..).map(|(light,id)|Light{id,..light}).collect();
  assert_eq!([&[][..],&[1],&[1,4],&[1,2,3,4,5]].map(|dark|windows(&named,0,dark).count()),[4,3,2,0]);
 }
}
