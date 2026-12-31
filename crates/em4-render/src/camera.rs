//! Camera and transform math for the z-up world the game data uses.
//! Matrices are column-major (`m[column][row]`), as wgpu expects.
pub type Mat4=[[f32;4];4];

fn sub(a:[f32;3],b:[f32;3])->[f32;3]{[a[0]-b[0],a[1]-b[1],a[2]-b[2]]}
fn dot(a:[f32;3],b:[f32;3])->f32{a[0]*b[0]+a[1]*b[1]+a[2]*b[2]}
fn cross(a:[f32;3],b:[f32;3])->[f32;3]{[a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0]]}
fn normalize(a:[f32;3])->[f32;3]{let m=dot(a,a).sqrt().max(1e-9);[a[0]/m,a[1]/m,a[2]/m]}

pub fn mul(a:Mat4,b:Mat4)->Mat4{
 let mut out=[[0.0;4];4];
 for c in 0..4{for r in 0..4{out[c][r]=(0..4).map(|k|a[k][r]*b[c][k]).sum();}}
 out
}
pub fn transform_point(m:Mat4,p:[f32;3])->[f32;4]{
 let mut out=[0.0;4];
 for (r,v) in out.iter_mut().enumerate(){*v=m[0][r]*p[0]+m[1][r]*p[1]+m[2][r]*p[2]+m[3][r];}
 out
}
/// Whether a ball may be seen in a view: false only for one that lies wholly beyond an edge of the picture or behind the camera.
pub fn in_view(view_proj:Mat4,centre:[f32;3],radius:f32)->bool{
 let row=|r:usize|[0,1,2,3].map(|c|view_proj[c][r]);
 let (x,y,w)=(row(0),row(1),row(3));
 let sum=|side:[f32;4],sign:f32|[0,1,2,3].map(|i|w[i]+side[i]*sign);
 [sum(x,1.0),sum(x,-1.0),sum(y,1.0),sum(y,-1.0),w].iter()
  .all(|p|p[0]*centre[0]+p[1]*centre[1]+p[2]*centre[2]+p[3]>=-radius*(p[0]*p[0]+p[1]*p[1]+p[2]*p[2]).sqrt())
}
/// Right-handed projection with depth 0..1.
pub fn perspective(fov_y:f32,aspect:f32,near:f32,far:f32)->Mat4{
 let f=1.0/(fov_y/2.0).tan();
 [[f/aspect.max(0.01),0.0,0.0,0.0],[0.0,f,0.0,0.0],[0.0,0.0,far/(near-far),-1.0],[0.0,0.0,near*far/(near-far),0.0]]
}
pub fn look_at(eye:[f32;3],target:[f32;3],up:[f32;3])->Mat4{
 let f=normalize(sub(target,eye));
 let s=normalize(cross(f,up));
 let u=cross(s,f);
 [[s[0],u[0],-f[0],0.0],[s[1],u[1],-f[1],0.0],[s[2],u[2],-f[2],0.0],[-dot(s,eye),-dot(u,eye),dot(f,eye),1.0]]
}
/// `rotation` is row-major 3x3 as stored in map and prototype files.
pub fn model_matrix(position:[f32;3],rotation:&[f32;9])->Mat4{
 let r=rotation;
 [[r[0],r[3],r[6],0.0],[r[1],r[4],r[7],0.0],[r[2],r[5],r[8],0.0],[position[0],position[1],position[2],1.0]]
}

/// How many pixels the picture of the shadows has along a side.
pub const SHADOWS:u32=4096;
/// How far from the camera shadows still fall.
const DARK:f32=12_000.0;
/// How far below the ground at the target and above it things that shadows fall on can be, and how far towards the sun those that throw them.
const DEEP:f32=400.0;
const TALL:f32=1200.0;
const THROW:f32=5000.0;
/// The view of the sun on what the camera sees, and how wide one of its pixels is. `sun` is the way towards it.
pub fn sunlight(view_proj:Mat4,eye:[f32;3],ground:f32,sun:[f32;3])->(Mat4,f32){
 let row=|r:usize|[view_proj[0][r],view_proj[1][r],view_proj[2][r]];
 let (x,y,w)=(row(0),row(1),row(3));
 let sun=normalize(sun);
 let right=normalize(cross([0.0,1.0,0.0],sun));
 let up=cross(sun,right);
 let (mut low,mut high)=([f32::MAX;3],[f32::MIN;3]);
 for [a,b] in [[-1.0,-1.0],[1.0,-1.0],[1.0,1.0],[-1.0,1.0]] {
  // The ray through a corner lies in the two planes that show as that column and that row of the picture.
  let mut ray=normalize(cross(std::array::from_fn(|i|x[i]-w[i]*a),std::array::from_fn(|i|y[i]-w[i]*b)));
  if dot(ray,w)<0.0{ray=ray.map(|v|-v);}
  let [from,to]=[ground-DEEP,ground+TALL].map(|height|(height-eye[2])/if ray[2].abs()<1e-5{1e-5}else{ray[2]});
  let (from,to)=(from.min(to).max(0.0),from.max(to).min(DARK));
  if from>to{continue;}
  for t in [from,to] {
   let at:[f32;3]=std::array::from_fn(|i|eye[i]+ray[i]*t);
   for (i,axis) in [right,up,sun].into_iter().enumerate(){let v=dot(at,axis);low[i]=low[i].min(v);high[i]=high[i].max(v);}
  }
 }
 if low[0]>high[0]{(low,high)=([-1.0;3],[1.0;3]);}
 // The side grows in steps and the middle moves by whole pixels, or the edges of the shadows would crawl with every move.
 let side=1.15f32.powf(((high[0]-low[0]).max(high[1]-low[1]).max(100.0)*1.01).log(1.15).ceil());
 let texel=side/SHADOWS as f32;
 let middle=[0,1].map(|i|((low[i]+high[i])/2.0/texel).round()*texel);
 let (near,far)=(high[2]+THROW,low[2]-DEEP);
 let (s,d)=(2.0/side,1.0/(near-far));
 ([[right[0]*s,up[0]*s,-sun[0]*d,0.0],[right[1]*s,up[1]*s,-sun[1]*d,0.0],[right[2]*s,up[2]*s,-sun[2]*d,0.0],[-middle[0]*s,-middle[1]*s,near*d,1.0]],texel)
}

const FOV_Y:f32=0.698; // 40 degrees

/// Looks at a ground point from a distance, like the camera of the original game.
#[derive(Debug,Clone,Copy)]
pub struct OrbitCamera {pub target:[f32;3],pub yaw:f32,pub pitch:f32,pub distance:f32}
impl OrbitCamera {
 pub fn eye(&self)->[f32;3]{
  let (cp,sp)=(self.pitch.cos(),self.pitch.sin());
  [self.target[0]+self.distance*cp*self.yaw.cos(),self.target[1]+self.distance*cp*self.yaw.sin(),self.target[2]+self.distance*sp]
 }
 pub fn view_proj(&self,aspect:f32)->Mat4{
  let far=(self.distance*8.0).max(60_000.0);
  mul(perspective(FOV_Y,aspect,(self.distance*0.05).max(4.0),far),look_at(self.eye(),self.target,[0.0,0.0,1.0]))
 }
 /// World-space ray through a point of the view; `ndc` runs from -1 to 1 with +y up.
 pub fn ray(&self,ndc:[f32;2],aspect:f32)->([f32;3],[f32;3]){
  let eye=self.eye();
  let f=normalize(sub(self.target,eye));
  let (s,u)=self.screen_axes();
  let t=(FOV_Y/2.0).tan();
  let (x,y)=(ndc[0]*t*aspect,ndc[1]*t);
  (eye,normalize([f[0]+s[0]*x+u[0]*y,f[1]+s[1]*x+u[1]*y,f[2]+s[2]*x+u[2]*y]))
 }
 /// Unit vectors in the world that point to the right and up on the screen.
 pub fn screen_axes(&self)->([f32;3],[f32;3]){
  let f=self.ahead();
  let s=normalize(cross(f,[0.0,0.0,1.0]));
  (s,cross(s,f))
 }
 /// Which way the camera looks.
 pub fn ahead(&self)->[f32;3]{normalize(sub(self.target,self.eye()))}
 /// Unit vectors on the ground pointing away from the camera and to its right.
 pub fn ground_axes(&self)->([f32;2],[f32;2]){
  let forward=[-self.yaw.cos(),-self.yaw.sin()];
  (forward,[-forward[1],forward[0]].map(|v|-v))
 }
}
#[cfg(test)]
mod tests {
 use super::*;
 #[test] fn a_ball_is_out_of_view_only_when_all_of_it_is(){
  // The camera looks along -x from 500 away; 40 degrees show 182 to either side of the target.
  let view=OrbitCamera{target:[0.0;3],yaw:0.0,pitch:0.0,distance:500.0}.view_proj(1.0);
  let seen=|centre,radius|in_view(view,centre,radius);
  assert!(seen([0.0;3],1.0)&&seen([0.0,170.0,0.0],1.0)&&seen([0.0,0.0,-170.0],1.0));
  assert!(!seen([0.0,250.0,0.0],20.0)&&!seen([0.0,0.0,250.0],20.0)&&seen([0.0,250.0,0.0],100.0));
  assert!(!seen([900.0,0.0,0.0],20.0));
 }
 #[test] fn the_sun_sees_what_the_camera_sees(){
  for (pitch,distance) in [(0.9,800.0),(0.3,3000.0),(1.5,9000.0),(0.05,500.0)] {
   let cam=OrbitCamera{target:[1000.0,-500.0,40.0],yaw:0.7,pitch,distance};
   let (sun,texel)=sunlight(cam.view_proj(1.6),cam.eye(),40.0,[0.35,-0.45,0.82]);
   let at=transform_point(sun,cam.target);
   assert!(at[0].abs()<=1.0&&at[1].abs()<=1.0&&(0.0..1.0).contains(&at[2])&&at[3]==1.0,"{at:?}");
   // What is higher is nearer to the sun.
   assert!(transform_point(sun,[1000.0,-500.0,400.0])[2]<at[2]);
   assert!(texel>0.1&&texel<8.0,"{texel}");
  }
 }
 #[test] fn target_lands_in_screen_centre(){
  let cam=OrbitCamera{target:[100.0,-50.0,7.0],yaw:0.7,pitch:0.9,distance:800.0};
  let p=transform_point(cam.view_proj(16.0/9.0),cam.target);
  assert!((p[0]/p[3]).abs()<1e-4&&(p[1]/p[3]).abs()<1e-4);
  assert!(p[2]/p[3]>0.0&&p[2]/p[3]<1.0);
 }
 #[test] fn higher_ground_is_higher_on_screen_and_right_is_right(){
  let cam=OrbitCamera{target:[0.0;3],yaw:-std::f32::consts::FRAC_PI_2,pitch:0.8,distance:500.0};
  let vp=cam.view_proj(1.0);
  let up=transform_point(vp,[0.0,0.0,50.0]);
  assert!(up[1]/up[3]>0.0);
  let (forward,right)=cam.ground_axes();
  let ahead=transform_point(vp,[forward[0]*50.0,forward[1]*50.0,0.0]);
  let side=transform_point(vp,[right[0]*50.0,right[1]*50.0,0.0]);
  assert!(ahead[1]/ahead[3]>0.0&&side[0]/side[3]>0.0);
 }
 #[test] fn ray_passes_through_the_point_it_was_aimed_at(){
  let cam=OrbitCamera{target:[100.0,-50.0,7.0],yaw:0.7,pitch:0.9,distance:800.0};
  let point=[260.0,40.0,-30.0];
  let p=transform_point(cam.view_proj(1.6),point);
  let (origin,direction)=cam.ray([p[0]/p[3],p[1]/p[3]],1.6);
  let to_point=normalize(sub(point,origin));
  assert!(dot(direction,to_point)>0.99999);
 }
 // The shader for what shines takes the axes of the screen from the matrix.
 #[test] fn the_rows_of_the_matrix_are_the_axes_of_the_screen(){
  let cam=OrbitCamera{target:[100.0,-50.0,7.0],yaw:0.7,pitch:0.9,distance:800.0};
  let vp=cam.view_proj(1.6);
  let row=|r:usize|[vp[0][r],vp[1][r],vp[2][r]];
  let (right,up)=cam.screen_axes();
  let ahead=normalize(sub(cam.target,cam.eye()));
  assert!(dot(normalize(row(0)),right)>0.9999&&dot(normalize(row(1)),up)>0.9999);
  assert!((dot(row(3),ahead)-1.0).abs()<1e-4);
 }
 #[test] fn model_matrix_applies_rows_then_offset(){
  let m=model_matrix([10.0,20.0,30.0],&[0.0,-1.0,0.0,1.0,0.0,0.0,0.0,0.0,1.0]);
  assert_eq!(transform_point(m,[1.0,0.0,0.0]),[10.0,21.0,30.0,1.0]);
 }
}
