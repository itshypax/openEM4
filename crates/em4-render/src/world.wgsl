struct Spot { along: vec4<f32>, across: vec4<f32>, color: vec4<f32> };
struct Camera {
 view_proj: mat4x4<f32>, terrain: vec4<f32>, fog: vec4<f32>,
 eye: vec4<f32>, middle: vec4<f32>, rain: vec4<f32>, snow: vec4<f32>, lean: vec4<f32>, water: vec4<f32>,
 light: array<vec4<f32>, 17>,
 spots: array<Spot, 32>,
 shadow: mat4x4<f32>, sun: vec4<f32>, texel: vec4<f32>, lens: vec4<f32>,
};
@group(0) @binding(0) var<uniform> camera: Camera;
@group(0) @binding(1) var lamp_texture: texture_2d<f32>;
@group(0) @binding(2) var lamp_sampler: sampler;
@group(0) @binding(3) var beam_texture: texture_2d<f32>;
@group(0) @binding(4) var shadow_texture: texture_depth_2d;
@group(0) @binding(5) var shadow_sampler: sampler_comparison;
// The newer look only: the lamps near what the camera looks at, which of them reach each square of a grid seen from above, and how high everything there is.
struct Lamp { at: vec4<f32>, color: vec4<f32>, along: vec4<f32>, across: vec4<f32> };
struct Night { above: mat4x4<f32>, count: vec4<f32>, cells: array<vec4<u32>, 512>, lamps: array<Lamp, 128> };
@group(0) @binding(6) var<uniform> night: Night;
@group(0) @binding(7) var above_texture: texture_depth_2d;
@group(0) @binding(8) var high_texture: texture_2d<f32>;
@group(1) @binding(0) var color_texture: texture_2d<f32>;
@group(1) @binding(1) var color_sampler: sampler;
@group(1) @binding(2) var floor_texture: texture_2d_array<f32>;
@group(1) @binding(3) var floor_sampler: sampler;
@group(1) @binding(5) var<uniform> floor_cells: array<vec4<u32>, 256>;
@group(1) @binding(4) var sky_texture: texture_2d<f32>;
// The newer look only: how deep the picture is, then half as wide how open to the sky each place is and how far away, and the picture without its water.
@group(1) @binding(6) var depth_texture: texture_depth_multisampled_2d;
@group(1) @binding(7) var open_texture: texture_2d<f32>;
@group(2) @binding(0) var scene_texture: texture_2d<f32>;
@group(2) @binding(1) var scene_open: texture_2d<f32>;
@group(2) @binding(2) var scene_sampler: sampler;

// The places of so many samples, spread evenly over a circle.
fn disc(i: i32, count: f32) -> vec2<f32> {
 let turn = f32(i) * 2.39996;
 return vec2<f32>(cos(turn), sin(turn)) * sqrt((f32(i) + 0.5) / count);
}
// How much of the sun gets here, from 0 to 1.
fn sunny(world: vec3<f32>, n: vec3<f32>) -> f32 {
 // A step off the surface keeps it from throwing a shadow on itself.
 let at = camera.shadow * vec4<f32>(world + n * camera.texel.x * 2.0, 1.0);
 let uv = vec2<f32>(at.x, -at.y) * 0.5 + 0.5;
 let rim = max(abs(at.x), abs(at.y));
 if (rim >= 1.0 || at.z >= 1.0) { return 1.0; }
 let size = vec2<f32>(textureDimensions(shadow_texture));
 // How far off what throws the shadow is on average: the edge is sharp at the foot of a pole and soft at the end of its shadow.
 var off = vec2<f32>(0.0, 0.0001);
 for (var i = 0; i < 12; i++) {
  let deep = textureLoad(shadow_texture, vec2<i32>(clamp(uv * size + disc(i, 12.0) * 7.0, vec2<f32>(0.0), size - 1.0)), 0);
  if (deep < at.z) { off += vec2<f32>(at.z - deep, 1.0); }
 }
 let depth = length(vec3<f32>(camera.shadow[0].z, camera.shadow[1].z, camera.shadow[2].z));
 let soft = clamp(off.x / off.y / depth * 0.022 / camera.texel.x, 1.4, 7.0) / size;
 var sum = 0.0;
 for (var i = 0; i < 20; i++) { sum += textureSampleCompareLevel(shadow_texture, shadow_sampler, uv + disc(i, 20.0) * soft, at.z); }
 return mix(sum / 20.0, 1.0, smoothstep(0.9, 1.0, rim));
}
// Whether the ground is drawn now and not what stands on it.
var<private> ground: bool = false;
// The colours of the light run from the side that is turned away from the sun to the one that faces it.
fn shade(normal: vec3<f32>, world: vec3<f32>) -> vec3<f32> {
 let n = normalize(normal + vec3<f32>(0.00001));
 // A low sun throws long shadows but leaves the ground as bright as the picture of the light has it.
 let facing = dot(n, normalize(vec3<f32>(normalize(camera.sun.xy) * 0.57, 0.82)));
 var side = facing * 0.5 + 0.5;
 // What another thing keeps the sun from looks like what is turned away from it.
 let hard = camera.sun.w * select(camera.texel.z, camera.texel.w, ground);
 if (hard > 0.0 && facing > 0.0) { side = mix(side, 0.2 + 0.15 * side, smoothstep(0.0, 0.25, facing) * hard * (1.0 - sunny(world, n) * smoothstep(0.0, 0.15, dot(n, normalize(camera.sun.xyz))))); }
 let turned = side * 15.999;
 let step = u32(max(turned, 0.0));
 return mix(camera.light[step].rgb, camera.light[step + 1u].rgb, fract(turned)) * (1.0 + camera.lean.w);
}
// What shows light without a side of its own, such as the sky in a window, smoke and rain, darkens with the day.
fn day() -> vec3<f32> { return min(camera.light[16].rgb, vec3<f32>(1.0)); }
// What the lamps of the map throw here. Their picture is the map from above, its alpha how high they hang: what is above them stays dark.
fn lamps(world: vec3<f32>) -> vec3<f32> {
 if (camera.rain.w <= 0.0) { return vec3<f32>(0.0); }
 let uv = vec2<f32>(world.x + camera.terrain.x, camera.terrain.y - world.y) / (2.0 * camera.terrain.xy);
 let lamp = textureSampleLevel(lamp_texture, lamp_sampler, uv, 0.0);
 let below = step(world.z, (lamp.a * 2.0 - 1.0) * camera.snow.w);
 var light = lamp.rgb * below;
 // In the newer look what is near gets its light from the lamps themselves.
 if (night.count.z > 0.0) {
  let place = night.above * vec4<f32>(world, 1.0);
  return light * camera.rain.w * 4.0 * smoothstep(0.9, 1.0, max(abs(place.x), abs(place.y)));
 }
 let place = vec3<f32>(world.xy, 1.0);
 for (var i = 0; i < 32; i++) {
  let spot = camera.spots[i];
  if (spot.color.a == 0.0) { break; }
  let at = vec2<f32>(dot(spot.along.xyz, place), dot(spot.across.xyz, place));
  if (any(at < vec2<f32>(0.0)) || any(at > vec2<f32>(1.0)) || world.z > spot.along.w) { continue; }
  let away = (at - 0.5) * 2.0;
  let circle = vec3<f32>(pow(max(1.0 - dot(away, away), 0.0), 2.0));
  light += spot.color.rgb * select(circle, textureSampleLevel(beam_texture, lamp_sampler, at, 0.0).rgb, spot.color.a > 1.5);
 }
 return light * camera.rain.w * 4.0;
}
// The highest of what stands in each square of the view from above and close around it. Where a ray passes over that, nothing can be in its way.
const SQUARE: i32 = 16;
@fragment fn fs_high(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
 let size = vec2<i32>(textureDimensions(above_texture));
 let corner = vec2<i32>(position.xy) * SQUARE;
 var least = 1.0;
 for (var y = -14; y < SQUARE + 14; y += 1) { for (var x = -14; x < SQUARE + 14; x += 1) {
  least = min(least, textureLoad(above_texture, clamp(corner + vec2<i32>(x, y), vec2<i32>(0), size - 1), 0));
 } }
 return vec4<f32>(least);
}
// Where on a lamp the rays end, across the way there and up, as parts of how large it is. What gets here of each makes the edge of a shadow
// the softer the farther it is from what throws it.
const ENDS: array<vec2<f32>, 4> = array<vec2<f32>, 4>(vec2<f32>(-0.75, 0.25), vec2<f32>(-0.25, -0.75), vec2<f32>(0.25, 0.75), vec2<f32>(0.75, -0.25));
const BULB: f32 = 12.0;
// How much of a lamp gets here past what stands between, from 0 to 1. The way there is held against how high everything is, seen from above.
fn reaches(world: vec3<f32>, n: vec3<f32>, lamp: vec3<f32>, spare: f32) -> f32 {
 if (select(camera.texel.z, camera.texel.w, ground) == 0.0) { return 1.0; }
 let size = f32(textureDimensions(above_texture).x);
 // How many units a pixel seen from above is wide.
 let texel = 2.0 / (night.above[0].x * size);
 // A wall starts well in front of itself: seen from above it is as wide as a pixel, and its ledges are walls to what is under them.
 let start = world + n * mix(24.0 + 1.5 * texel, 5.0, abs(n.z)) + vec3<f32>(0.0, 0.0, 2.0);
 let far = distance(start, lamp);
 // What holds the lamp stands in its own light.
 let most = 1.0 - spare / max(far, 1.0);
 if (most <= 0.0) { return 1.0; }
 let way = lamp - start;
 let side = normalize(vec3<f32>(-way.y, way.x, 0.001));
 // As parts of the view from above, with how deep it is. What is no more than four units higher than the ray does not count.
 let begin = (night.above * vec4<f32>(start + vec3<f32>(0.0, 0.0, 4.0), 1.0)).xyz * vec3<f32>(0.5, -0.5, 1.0) + vec3<f32>(0.5, 0.5, 0.0);
 let turn = mat3x3<f32>(night.above[0].xyz, night.above[1].xyz, night.above[2].xyz);
 let to = turn * way * most * vec3<f32>(0.5, -0.5, 1.0);
 let across = turn * side * BULB * most * vec3<f32>(0.5, -0.5, 1.0);
 let up = turn * vec3<f32>(0.0, 0.0, BULB * most);
 let squares = clamp(ceil(length(to.xy) * size / f32(SQUARE)), 1.0, 40.0);
 let inside = clamp(ceil(length(to.xy) * size / squares), 2.0, 16.0);
 let last = vec2<i32>(textureDimensions(high_texture)) - 1;
 var ends = ENDS;
 var open = vec4<f32>(1.0);
 for (var s = 0.0; s < squares; s += 1.0) {
  let middle = begin + to * (s + 0.5) / squares;
  let highest = textureLoad(high_texture, clamp(vec2<i32>(middle.xy * size) / SQUARE, vec2<i32>(0), last), 0).r;
  if (highest > middle.z + 0.5 * abs(to.z) / squares + abs(up.z)) { continue; }
  for (var i = 0.0; i < inside; i += 1.0) {
   for (var r = 0; r < 4; r++) {
    if (open[r] <= 0.0) { continue; }
    let t = (s + (i + 0.125 + 0.25 * f32(r)) / inside) / squares;
    let at = begin + (to + across * ends[r].x + up * ends[r].y) * t;
    open[r] = min(open[r], textureSampleCompareLevel(above_texture, shadow_sampler, at.xy, at.z));
   }
  }
  if (all(open <= vec4<f32>(0.0))) { return 0.0; }
 }
 return dot(open, vec4<f32>(0.25));
}
// What the lamps near here give to a surface, and what of that it throws straight to the eye while it is wet.
struct Glare { light: vec3<f32>, gleam: vec3<f32> };
fn near_lamps(normal: vec3<f32>, world: vec3<f32>) -> Glare {
 var sum = Glare(vec3<f32>(0.0), vec3<f32>(0.0));
 if (night.count.x == 0.0) { return sum; }
 let place = night.above * vec4<f32>(world, 1.0);
 let rim = max(abs(place.x), abs(place.y));
 if (rim >= 1.0) { return sum; }
 let eye = normalize(camera.eye.xyz - world);
 // Some things are drawn with their back to the camera, such as patches of dirt on a road.
 let front = normalize(normal + vec3<f32>(0.00001));
 let n = select(front, -front, dot(front, eye) < 0.0);
 let square = vec2<u32>((place.xy * 0.5 + 0.5) * 32.0);
 let cell = square.y * 32u + square.x;
 let four = night.cells[cell >> 1u];
 let some = select(four.xy, four.zw, (cell & 1u) == 1u);
 // Puddles shine, what lies between them hardly does.
 let puddle = 0.5 + 0.5 * sin(world.x * 0.031 + 2.0 * sin(world.y * 0.023)) * sin(world.y * 0.027 + 2.0 * sin(world.x * 0.019));
 let wet = night.count.y * smoothstep(0.7, 0.95, n.z) * mix(0.15, 1.0, smoothstep(0.35, 0.75, puddle));
 for (var i = 0u; i < 8u; i++) {
  let index = (some[i >> 2u] >> ((i & 3u) * 8u)) & 255u;
  if (index == 255u) { break; }
  let lamp = night.lamps[index];
  let to = lamp.at.xyz - world;
  let far = length(to);
  let way = to / max(far, 0.001);
  var light = lamp.color.rgb;
  if (lamp.color.a > 1.5) {
   // Headlights: their picture lies on the road and climbs what stands on it.
   let at = vec2<f32>(dot(lamp.along.xyz, vec3<f32>(world.xy, 1.0)), dot(lamp.across.xyz, vec3<f32>(world.xy, 1.0)));
   if (any(at <= vec2<f32>(0.0)) || any(at >= vec2<f32>(1.0))) { continue; }
   let high = 1.0 - smoothstep(20.0, 60.0 + far * 0.25, world.z - lamp.at.z);
   light *= textureSampleLevel(beam_texture, lamp_sampler, at, 0.0).rgb * high * (max(dot(n, way), 0.0) + 0.7 * max(n.z, 0.0));
  } else {
   let edge = max(1.0 - far * far / (lamp.at.w * lamp.at.w), 0.0);
   // The glass around a bulb shines whichever way it faces.
   // A street lamp has a shade: it is brightest right below and gives less to the walls beside it.
   if (lamp.across.w > 0.0) { let down = max(way.z, 0.0); light *= 0.3 + 1.7 * down * down * down; }
   light *= edge * edge * mix(1.0, max((dot(n, way) + 0.15) / 1.15, 0.0), smoothstep(25.0, 60.0, far));
  }
  if (max(light.r, max(light.g, light.b)) < 0.002) { continue; }
  light *= reaches(world, n, lamp.at.xyz, lamp.along.w);
  sum.light += light;
  if (wet > 0.0) { sum.gleam += light * wet * pow(max(dot(n, normalize(eye + way)), 0.0), 90.0) * 0.8; }
 }
 let fade = 6.0 * (1.0 - smoothstep(0.9, 1.0, rim));
 return Glare(sum.light * fade, sum.gleam * fade);
}
fn lit(color: vec3<f32>, n: vec3<f32>, world: vec3<f32>) -> vec3<f32> {
 let near = near_lamps(n, world);
 let plain = color * (shade(n, world) + lamps(world));
 let sum = plain + color * near.light + near.gleam * (0.3 + 3.0 * color);
 // What a lamp makes brighter than the screen can show runs softly into its brightest and pales there. It would be a flat patch of one colour.
 let most = max(sum.r, max(sum.g, sum.b));
 let knee = max(0.5, max(plain.r, max(plain.g, plain.b)));
 if (most <= knee || knee >= 1.0) { return sum; }
 let room = 1.0 - knee;
 let soft = 1.0 - room * exp((knee - most) / room);
 return mix(sum * soft / most, vec3<f32>(soft), 0.35 * smoothstep(1.0, 4.0, most));
}
// How much of what is seen here the fog leaves. The fourth number of a position on the screen is one over its distance.
fn left(position: vec4<f32>) -> f32 { return exp(-camera.fog.w / position.w); }
fn fogged(position: vec4<f32>, color: vec3<f32>) -> vec3<f32> { return mix(camera.fog.rgb, color, left(position)); }

struct ModelIn {
 @location(0) pos: vec3<f32>, @location(1) normal: vec3<f32>, @location(2) uv: vec2<f32>,
 @location(3) m0: vec4<f32>, @location(4) m1: vec4<f32>, @location(5) m2: vec4<f32>, @location(6) m3: vec4<f32>,
};
// Where a triangle covers only a corner of a pixel, the middle of that lies beyond its rim: what the light needs is taken from inside.
struct ModelOut { @builtin(position) position: vec4<f32>, @location(0) @interpolate(perspective, centroid) normal: vec3<f32>, @location(1) uv: vec2<f32>, @location(4) @interpolate(perspective, centroid) world: vec3<f32> };
fn placed(v: ModelIn) -> ModelOut {
 let model = mat4x4<f32>(v.m0, v.m1, v.m2, v.m3);
 var out: ModelOut;
 let world = model * vec4<f32>(v.pos, 1.0);
 out.position = camera.view_proj * world;
 out.world = world.xyz;
 out.normal = (model * vec4<f32>(v.normal, 0.0)).xyz;
 out.uv = v.uv;
 return out;
}
@vertex fn vs_model(v: ModelIn) -> ModelOut { return placed(v); }
@fragment fn fs_solid(v: ModelOut) -> @location(0) vec4<f32> {
 let texel = textureSample(color_texture, color_sampler, v.uv);
 if (texel.a < 0.5) { discard; }
 return vec4<f32>(fogged(v.position, lit(texel.rgb, v.normal, v.world)), 1.0);
}
// The same with more samples a pixel: how much of it a leaf or a fence covers says how many of them it gets.
@fragment fn fs_leaves(v: ModelOut) -> @location(0) vec4<f32> {
 let texel = textureSample(color_texture, color_sampler, v.uv);
 let covered = clamp((texel.a - 0.5) / max(fwidth(texel.a), 0.001) + 0.5, 0.0, 1.0);
 if (covered < 0.05) { discard; }
 return vec4<f32>(fogged(v.position, lit(texel.rgb, v.normal, v.world)), covered);
}
struct DarkOut { @builtin(position) position: vec4<f32>, @location(0) uv: vec2<f32> };
@vertex fn vs_dark(v: ModelIn) -> DarkOut { return DarkOut(camera.shadow * mat4x4<f32>(v.m0, v.m1, v.m2, v.m3) * vec4<f32>(v.pos, 1.0), v.uv); }
@vertex fn vs_dark_ground(@location(0) pos: vec3<f32>) -> @builtin(position) vec4<f32> { return camera.shadow * vec4<f32>(pos, 1.0); }
@fragment fn fs_dark(v: DarkOut) { if (textureSample(color_texture, color_sampler, v.uv).a < 0.5) { discard; } }
// Blended surfaces are drawn twice: first where they cover what is behind them, then where one looks through them.
// Only the first hides what is drawn later, or a fire would vanish behind a pane.
const FIRM: f32 = 0.9;
@fragment fn fs_blended_firm(v: ModelOut) -> @location(0) vec4<f32> { return blended(v, FIRM, 2.0); }
@fragment fn fs_blended(v: ModelOut) -> @location(0) vec4<f32> { return blended(v, 0.05, FIRM); }
fn blended(v: ModelOut, least: f32, most: f32) -> vec4<f32> {
 let texel = textureSample(color_texture, color_sampler, v.uv);
 if (texel.a < least || texel.a >= most) { discard; }
 return vec4<f32>(fogged(v.position, lit(texel.rgb, v.normal, v.world)), texel.a);
}
struct ShinyOut { @builtin(position) position: vec4<f32>, @location(0) @interpolate(perspective, centroid) normal: vec3<f32>, @location(1) uv: vec2<f32>, @location(2) seen: vec3<f32>, @location(3) facing: vec3<f32>, @location(4) @interpolate(perspective, centroid) world: vec3<f32> };
@vertex fn vs_shiny(v: ModelIn) -> ShinyOut {
 let model = placed(v);
 // The first two rows of the camera matrix are the right and up of the screen, stretched by the lens; w is the depth.
 let m = transpose(camera.view_proj);
 let lens = vec2<f32>(length(m[0].xyz), length(m[1].xyz));
 var out: ShinyOut;
 out.position = model.position;
 out.normal = model.normal;
 out.uv = model.uv;
 out.world = model.world;
 out.seen = vec3<f32>(model.position.xy / lens, -model.position.w);
 out.facing = vec3<f32>(dot(m[0].xyz, model.normal) / lens.x, dot(m[1].xyz, model.normal) / lens.y, -dot(m[3].xyz, model.normal));
 return out;
}
// The sky is the picture of a mirror ball. Its sun is in the lower half, so up is down in it.
// It is painted to be added to colours as the screen shows them; added as light its clouds would not show.
fn mirrored(v: ShinyOut, color: vec3<f32>, amount: f32) -> vec3<f32> {
 let r = reflect(normalize(v.seen), normalize(v.facing + vec3<f32>(0.00001)));
 let ball = r.xy / (2.0 * length(r + vec3<f32>(0.0, 0.0, 1.0)) + 0.00001) + 0.5;
 let sky = textureSample(sky_texture, color_sampler, ball).rgb * day();
 let shown = pow(lit(color, v.normal, v.world), vec3<f32>(1.0 / 2.2)) + pow(sky, vec3<f32>(1.0 / 2.2)) * amount * camera.texel.y;
 return pow(shown, vec3<f32>(2.2));
}
@fragment fn fs_shiny(v: ShinyOut) -> @location(0) vec4<f32> {
 let texel = textureSample(color_texture, color_sampler, v.uv);
 return vec4<f32>(fogged(v.position, mirrored(v, texel.rgb, texel.a)), 1.0);
}
@fragment fn fs_glass_firm(v: ShinyOut) -> @location(0) vec4<f32> { return glass(v, FIRM, 2.0); }
@fragment fn fs_glass(v: ShinyOut) -> @location(0) vec4<f32> { return glass(v, 0.05, FIRM); }
fn glass(v: ShinyOut, least: f32, most: f32) -> vec4<f32> {
 let texel = textureSample(color_texture, color_sampler, v.uv);
 let color = mirrored(v, texel.rgb, 1.0);
 if (texel.a < least || texel.a >= most) { discard; }
 return vec4<f32>(fogged(v.position, color), texel.a);
}
// Four waves that run in different ways tilt the water. Far away they are smaller than a pixel and would only flicker.
fn ripples(at: vec2<f32>, away: f32) -> vec3<f32> {
 let t = camera.water.x;
 let bent = at + 9.0 * sin(at.yx * 0.013 + t * 0.3);
 let slope = vec2<f32>(0.8, 0.6) * cos(dot(bent, vec2<f32>(0.8, 0.6)) * 0.041 + t * 1.1)
  + vec2<f32>(-0.5, 0.87) * cos(dot(bent, vec2<f32>(-0.5, 0.87)) * 0.067 + t * 1.5)
  + vec2<f32>(0.97, -0.26) * cos(dot(bent, vec2<f32>(0.97, -0.26)) * 0.113 + t * 2.1)
  + vec2<f32>(0.2, 0.98) * cos(dot(bent, vec2<f32>(0.2, 0.98)) * 0.171 - t * 2.6);
 return normalize(vec3<f32>(slope * 0.09 / (1.0 + away / 4000.0), 1.0));
}
@fragment fn fs_water(v: ModelOut) -> @location(0) vec4<f32> {
 let texel = textureSample(color_texture, color_sampler, v.uv - v.normal.xy * camera.water.x);
 let away = distance(camera.eye.xyz, v.world);
 let n = ripples(v.world.xy, away);
 let seen = (v.world - camera.eye.xyz) / away;
 let r = reflect(seen, n);
 // The zenith is in the middle of the mirror ball and the horizon near its rim.
 let sky = textureSample(sky_texture, color_sampler, r.xy / (2.0 * length(r + vec3<f32>(0.0, 0.0, 1.0))) + 0.5).rgb * day();
 // The flatter one looks at water, the more of the sky it shows and the less of its ground.
 let shine = 0.5 + 0.5 * pow(1.0 - clamp(-dot(seen, n), 0.0, 1.0), 3.0);
 let bed = lit(texel.rgb, vec3<f32>(0.0, 0.0, 1.0), v.world);
 // Added as the screen shows it, as in `mirrored`.
 let shown = pow(bed, vec3<f32>(1.0 / 2.2)) + pow(sky, vec3<f32>(1.0 / 2.2)) * shine;
 return vec4<f32>(fogged(v.position, pow(shown, vec3<f32>(2.2))), texel.a);
}
// One triangle over the whole screen.
@vertex fn vs_screen(@builtin(vertex_index) corner: u32) -> @builtin(position) vec4<f32> {
 return vec4<f32>(f32(corner & 1u) * 4.0 - 1.0, f32(corner >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}
// How bright the player wants the picture: what is there counts half, and the blending adds the rest.
@fragment fn fs_even() -> @location(0) vec4<f32> { return vec4<f32>(0.5); }
// The glow around what is bright: its light is made half as large again and again, and on the way back each size is added to the next.
fn blurred(at: vec2<f32>, by: f32) -> vec3<f32> {
 let pixel = 1.0 / vec2<f32>(textureDimensions(color_texture));
 let uv = at * pixel;
 let d = pixel * by;
 // The rim of the picture must not bring in the other side.
 let least = pixel * 0.5;
 let most = 1.0 - least;
 var sum = textureSampleLevel(color_texture, color_sampler, clamp(uv, least, most), 0.0).rgb * 4.0;
 sum += textureSampleLevel(color_texture, color_sampler, clamp(uv + d, least, most), 0.0).rgb;
 sum += textureSampleLevel(color_texture, color_sampler, clamp(uv - d, least, most), 0.0).rgb;
 sum += textureSampleLevel(color_texture, color_sampler, clamp(uv + vec2<f32>(d.x, -d.y), least, most), 0.0).rgb;
 sum += textureSampleLevel(color_texture, color_sampler, clamp(uv + vec2<f32>(-d.x, d.y), least, most), 0.0).rgb;
 return sum / 8.0;
}
@fragment fn fs_bright(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
 let color = blurred(position.xy * 2.0, 1.0);
 return vec4<f32>(color * smoothstep(0.45, 0.95, max(color.r, max(color.g, color.b))), 1.0);
}
@fragment fn fs_down(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> { return vec4<f32>(blurred(position.xy * 2.0, 1.0), 1.0); }
@fragment fn fs_up(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> { return vec4<f32>(blurred(position.xy * 0.5, 0.75), 1.0); }
@fragment fn fs_halo(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> { return vec4<f32>(blurred(position.xy * 0.5, 0.75) * 0.22 * camera.rain.w, 1.0); }
fn depth_at(pixel: vec2<i32>) -> f32 { return camera.lens.w / (textureLoad(depth_texture, pixel, 0) - camera.lens.z); }
// Where what a pixel shows is, as the camera sees it: right, up and away.
fn seen_at(pixel: vec2<i32>) -> vec3<f32> {
 let size = vec2<i32>(textureDimensions(depth_texture));
 let inside = clamp(pixel, vec2<i32>(0), size - 1);
 let away = depth_at(inside);
 let screen = (vec2<f32>(inside) + 0.5) / vec2<f32>(size) * 2.0 - 1.0;
 return vec3<f32>(screen.x * camera.lens.x * away, -screen.y * camera.lens.y * away, away);
}
fn scattered(at: vec2<f32>) -> f32 { return fract(52.9829189 * fract(dot(floor(at), vec2<f32>(0.06711056, 0.00583715)))); }
// Corners, gaps and what lies under a car get less light from the sky. What stands up to two metres away counts.
const REACH: f32 = 80.0;
@fragment fn fs_open(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
 let pixel = vec2<i32>(position.xy) * 2;
 let at = seen_at(pixel);
 let high = f32(textureDimensions(depth_texture).y);
 let wide = min(REACH * high / (2.0 * camera.lens.y * at.z), high * 0.15);
 if (wide < 3.0) { return vec4<f32>(1.0, at.z, 0.0, 0.0); }
 // Of the two neighbours the nearer one is on the same surface.
 let right = seen_at(pixel + vec2<i32>(1, 0)) - at; let left = at - seen_at(pixel - vec2<i32>(1, 0));
 let down = seen_at(pixel + vec2<i32>(0, 1)) - at; let up = at - seen_at(pixel - vec2<i32>(0, 1));
 var n = normalize(cross(select(left, right, abs(right.z) < abs(left.z)), select(up, down, abs(down.z) < abs(up.z))));
 if (dot(n, at) > 0.0) { n = -n; }
 let turn = scattered(position.xy) * 6.2832;
 var hidden = 0.0;
 for (var i = 0; i < 14; i++) {
  let part = (f32(i) + 0.5) / 14.0;
  let angle = turn + part * 31.4159;
  let to = seen_at(pixel + vec2<i32>(vec2<f32>(cos(angle), sin(angle)) * part * wide)) - at;
  let near = max(1.0 - dot(to, to) / (REACH * REACH), 0.0);
  hidden += near * near * max(dot(to, n) - 1.0 - at.z * 0.0015, 0.0) / (dot(to, to) + 20.0);
 }
 return vec4<f32>(clamp(1.0 - hidden * REACH / 14.0 * 1.1, 0.0, 1.0), at.z, 0.0, 0.0);
}
@fragment fn fs_shut(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
 let away = depth_at(vec2<i32>(position.xy));
 let size = vec2<i32>(textureDimensions(open_texture));
 let middle = vec2<i32>(position.xy * 0.5);
 var sum = vec2<f32>(0.0001);
 for (var y = -2; y < 2; y++) { for (var x = -2; x < 2; x++) {
  let there = textureLoad(open_texture, clamp(middle + vec2<i32>(x, y), vec2<i32>(0), size - 1), 0);
  sum += vec2<f32>(there.r, 1.0) * max(1.0 - abs(there.g - away) / (away * 0.01 + 8.0), 0.0);
 } }
 // Fog lies in front of the darkness.
 return vec4<f32>(vec3<f32>(mix(1.0, mix(0.3, 1.0, sum.x / sum.y), exp(-camera.fog.w * away))), 1.0);
}
// Noise with its slope, for water whose waves never line up.
fn swell(at: vec2<f32>) -> vec2<f32> {
 let cell = vec2<i32>(floor(at)); let f = fract(at);
 let u = f * f * (3.0 - 2.0 * f); let du = 6.0 * f * (1.0 - f);
 let row = vec2<u32>(cell + vec2<i32>(40000)); let next = row + 1u;
 let a = random(row.x + row.y * 81920u); let b = random(next.x + row.y * 81920u);
 let c = random(row.x + next.y * 81920u); let d = random(next.x + next.y * 81920u);
 let both = a - b - c + d;
 return du * vec2<f32>(b - a + both * u.y, c - a + both * u.x);
}
fn waves(at: vec2<f32>, away: f32, sizes: i32) -> vec3<f32> {
 let t = camera.water.x;
 var slope = vec2<f32>(0.0);
 var place = at; var long = 150.0; var turn = mat2x2<f32>(1.0, 0.0, 0.0, 1.0);
 let turned = mat2x2<f32>(0.6, 0.8, -0.8, 0.6);
 for (var i = 0; i < sizes; i++) {
  // Waves smaller than a pixel would only flicker.
  slope += swell(place / long + vec2<f32>(0.35, 0.2) * t * (1.0 + f32(i) * 0.5)) * turn * clamp(long * 500.0 / away - 0.5, 0.0, 1.0);
  place = turned * place; turn = turned * turn; long *= 0.52;
 }
 return normalize(vec3<f32>(slope * 0.05, 1.0));
}
// What the water mirrors of the picture, and how surely it was found there: a ray goes on until something is in front of it.
fn mirrored_scene(place: vec3<f32>, way: vec3<f32>) -> vec4<f32> {
 let size = vec2<f32>(textureDimensions(scene_open));
 var before = 0.0; var t = 6.0;
 for (var i = 0; i < 44; i++) {
  let p = camera.view_proj * vec4<f32>(place + way * t, 1.0);
  let uv = vec2<f32>(p.x, -p.y) / p.w * 0.5 + 0.5;
  if (p.w <= 1.0 || any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0))) { break; }
  let behind = p.w - textureLoad(scene_open, vec2<i32>(uv * size), 0).g;
  if (behind > 0.0 && behind < (t - before) + 40.0) {
   var low = before; var high = t;
   for (var k = 0; k < 5; k++) {
    let middle = (low + high) * 0.5;
    let q = camera.view_proj * vec4<f32>(place + way * middle, 1.0);
    if (q.w > textureLoad(scene_open, vec2<i32>((vec2<f32>(q.x, -q.y) / q.w * 0.5 + 0.5) * size), 0).g) { high = middle; } else { low = middle; }
   }
   let q = camera.view_proj * vec4<f32>(place + way * high, 1.0);
   let hit = vec2<f32>(q.x, -q.y) / q.w * 0.5 + 0.5;
   let rim = min(min(hit.x, 1.0 - hit.x), min(hit.y, 1.0 - hit.y));
   return vec4<f32>(textureSampleLevel(scene_texture, scene_sampler, hit, 0.0).rgb, smoothstep(0.0, 0.08, rim));
  }
  before = t; t = t * 1.11 + 6.0;
 }
 return vec4<f32>(0.0);
}
@fragment fn fs_river(v: ModelOut) -> @location(0) vec4<f32> {
 let texel = textureSample(color_texture, color_sampler, v.uv - v.normal.xy * camera.water.x);
 let away = distance(camera.eye.xyz, v.world);
 let n = waves(v.world.xy, away, 5);
 let seen = (v.world - camera.eye.xyz) / away;
 var r = reflect(seen, n);
 r.z = abs(r.z) + 0.02; r = normalize(r);
 // The small waves would have each pixel mirror another thing. Only the long ones bend what is mirrored, the others blur it, the more the farther it is from the water.
 let calm = waves(v.world.xy, away, 2);
 var found = vec4<f32>(0.0);
 for (var i = 0; i < 4; i++) {
  var one = reflect(seen, normalize(calm + vec3<f32>(disc(i, 4.0) * 0.012, 0.0)));
  one.z = abs(one.z) + 0.02;
  let part = mirrored_scene(v.world, normalize(one));
  found += vec4<f32>(part.rgb * part.a, part.a) * 0.25;
 }
 // The picture of the sky is made to be added to a colour, so it needs the blue behind it, and in fog the sky is as thick as what else is mirrored.
 let clouds = textureSampleLevel(sky_texture, color_sampler, r.xy / (2.0 * length(r + vec3<f32>(0.0, 0.0, 1.0))) + 0.5, 2.0).rgb;
 let sky = mix(camera.fog.rgb, (clouds + vec3<f32>(0.2, 0.3, 0.42)) * day(), exp(-camera.fog.w * 8000.0));
 // Real water would mirror less from so high above, but then little of it were left to see.
 let shine = 0.25 + 0.75 * pow(1.0 - clamp(-dot(seen, n), 0.0, 1.0), 3.0);
 let bed = lit(texel.rgb, n, v.world);
 let sun = camera.sun.w * sunny(v.world, vec3<f32>(0.0, 0.0, 1.0)) * pow(max(dot(r, normalize(camera.sun.xyz)), 0.0), 400.0) * 2.0;
 let water = mix(bed, sky * (1.0 - found.a) + found.rgb, shine) + camera.light[16].rgb * sun;
 // Where it gets shallow the ground shows through. What stands in front of it is no ground.
 let deep = textureLoad(scene_open, vec2<i32>(v.position.xy * 0.5), 0).g - 1.0 / v.position.w;
 return vec4<f32>(fogged(v.position, water), texel.a * select(1.0, clamp(deep / 25.0, 0.0, 1.0), deep > 0.0));
}
// Coronas add their light to what is behind them.
fn glowing(v: ModelOut) -> vec4<f32> {
 let texel = textureSample(color_texture, color_sampler, v.uv);
 return vec4<f32>(texel.rgb * texel.a * left(v.position), 1.0);
}
@fragment fn fs_glow(v: ModelOut) -> @location(0) vec4<f32> { return glowing(v); }
// Windows and signs that are lit at night only.
@fragment fn fs_lamp(v: ModelOut) -> @location(0) vec4<f32> { return glowing(v) * camera.rain.w; }

// How far hot air shifts what is behind it, in widths of a particle. The files give no number for it, so it is a guess.
const BEND: f32 = 0.025;
struct ParticleIn {
 @builtin(vertex_index) corner: u32,
 @location(0) m0: vec4<f32>, @location(1) m1: vec4<f32>, @location(2) m2: vec4<f32>, @location(3) m3: vec4<f32>, @location(4) tint: vec4<f32>,
};
struct ParticleOut { @builtin(position) position: vec4<f32>, @location(0) uv: vec2<f32>, @location(1) tint: vec4<f32> };
// A particle is a square without a mesh: two triangles whose corners come from the number of the vertex.
@vertex fn vs_particle(v: ParticleIn) -> ParticleOut {
 var corners = array<vec2<f32>, 6>(vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 0.0), vec2<f32>(1.0, 1.0), vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 1.0), vec2<f32>(0.0, 1.0));
 let corner = corners[v.corner];
 var out: ParticleOut;
 out.position = camera.view_proj * mat4x4<f32>(v.m0, v.m1, v.m2, v.m3) * vec4<f32>(corner * 2.0 - 1.0, 0.0, 1.0);
 out.uv = vec2<f32>(corner.x, 1.0 - corner.y);
 out.tint = v.tint;
 return out;
}
fn smoke(v: ParticleOut) -> vec4<f32> {
 let color = textureSample(color_texture, color_sampler, v.uv) * v.tint;
 return vec4<f32>(fogged(v.position, color.rgb * day()), color.a);
}
fn flame(v: ParticleOut) -> vec4<f32> { return textureSample(color_texture, color_sampler, v.uv) * v.tint * left(v.position); }
@fragment fn fs_particle(v: ParticleOut) -> @location(0) vec4<f32> { return smoke(v); }
@fragment fn fs_flame(v: ParticleOut) -> @location(0) vec4<f32> { return flame(v); }

// Smoke and fire of the newer look: a square that cuts through a wall or the ground fades before it gets there.
const SOFT: f32 = 50.0;
fn clear_of(position: vec4<f32>) -> f32 {
 return clamp((textureLoad(scene_open, vec2<i32>(position.xy * 0.5), 0).g - 1.0 / position.w) / SOFT, 0.0, 1.0);
}
@fragment fn fs_particle_soft(v: ParticleOut) -> @location(0) vec4<f32> {
 return smoke(v) * vec4<f32>(1.0, 1.0, 1.0, clear_of(v.position));
}
@fragment fn fs_flame_soft(v: ParticleOut) -> @location(0) vec4<f32> {
 return flame(v) * vec4<f32>(1.0, 1.0, 1.0, clear_of(v.position));
}

// Hot air. Its picture has no colour, only an alpha that says how dense the air is, and light is bent where that changes.
@group(1) @binding(4) var behind_texture: texture_2d<f32>;
@fragment fn fs_haze(v: ParticleOut) -> @location(0) vec4<f32> {
 let dense = textureSampleLevel(color_texture, color_sampler, v.uv, 1.0).a;
 let step = 0.04;
 let slope = vec2<f32>(textureSampleLevel(color_texture, color_sampler, v.uv + vec2<f32>(step, 0.0), 2.0).a - textureSampleLevel(color_texture, color_sampler, v.uv - vec2<f32>(step, 0.0), 2.0).a,
  textureSampleLevel(color_texture, color_sampler, v.uv + vec2<f32>(0.0, step), 2.0).a - textureSampleLevel(color_texture, color_sampler, v.uv - vec2<f32>(0.0, step), 2.0).a);
 // How many pixels wide the particle is, so that it bends the same from near and far.
 let wide = 1.0 / max(length(dpdx(v.uv)), 0.0001);
 let size = vec2<f32>(textureDimensions(behind_texture));
 let place = clamp(v.position.xy + slope * v.tint.a * wide * BEND, vec2<f32>(0.5), size - 0.5) / size;
 return vec4<f32>(textureSampleLevel(behind_texture, lamp_sampler, place, 0.0).rgb, min(dense * v.tint.a * 4.0, 1.0));
}

struct FallOut { @builtin(position) position: vec4<f32>, @location(0) across: vec2<f32>, @location(1) @interpolate(flat) flake: f32, @location(2) @interpolate(flat) seen: f32 };
fn random(n: u32) -> f32 {
 let a = (n ^ 61u) ^ (n >> 16u);
 let b = a * 9u;
 let c = (b ^ (b >> 4u)) * 0x27d4eb2du;
 return f32((c ^ (c >> 15u)) & 0xffffffu) / 16777216.0;
}
// Drops are streaks along their way, flakes small squares. Each has its place in a cube that repeats, so it stays where it is while the camera moves on.
@vertex fn vs_fall(@builtin(vertex_index) corner: u32, @builtin(instance_index) number: u32) -> FallOut {
 var corners = array<vec2<f32>, 6>(vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, 1.0));
 let across = corners[corner];
 let flake = f32(number) >= camera.middle.w;
 let start = vec3<f32>(random(number * 3u), random(number * 3u + 1u), random(number * 3u + 2u));
 let side = camera.eye.w;
 let gone = select(camera.rain.xyz, camera.snow.xyz, flake);
 let at = camera.middle.xyz + (fract(start + (gone - camera.middle.xyz) / side) - 0.5) * side;
 let towards = normalize(camera.eye.xyz - at);
 var along = normalize(camera.lean.xyz);
 var size = vec2<f32>(0.9, 32.0);
 if (flake) { along = vec3<f32>(0.0, 0.0, 1.0); size = vec2<f32>(2.0 + 2.0 * start.x); }
 let right = normalize(cross(along, towards));
 var out: FallOut;
 let up = select(along, cross(towards, right), flake);
 out.position = camera.view_proj * vec4<f32>(at + right * across.x * size.x + up * across.y * size.y, 1.0);
 out.across = across;
 out.flake = select(0.0, 1.0, flake);
 // What falls right in front of the eye would cover the picture.
 out.seen = smoothstep(250.0, 1100.0, distance(camera.eye.xyz, at));
 return out;
}
@fragment fn fs_fall(v: FallOut) -> @location(0) vec4<f32> {
 let drop = vec4<f32>(0.6, 0.66, 0.72, 0.35 * (1.0 - v.across.y * v.across.y));
 let flake = vec4<f32>(0.95, 0.96, 1.0, clamp(1.6 * (1.0 - length(v.across)), 0.0, 1.0) * 0.9);
 let color = mix(drop, flake, v.flake);
 return vec4<f32>(fogged(v.position, color.rgb * day()), color.a * v.seen);
}

struct TerrainOut { @builtin(position) position: vec4<f32>, @location(0) normal: vec3<f32>, @location(1) world: vec3<f32> };
@vertex fn vs_terrain(@location(0) pos: vec3<f32>, @location(1) normal: vec3<f32>) -> TerrainOut {
 var out: TerrainOut;
 out.position = camera.view_proj * vec4<f32>(pos, 1.0);
 out.normal = normal;
 out.world = pos;
 return out;
}
@fragment fn fs_terrain(v: TerrainOut) -> @location(0) vec4<f32> {
 // camera.terrain = half extent x, half extent y, cells x, cells y. Texture rows run towards -y.
 let uv = vec2<f32>(v.world.x + camera.terrain.x, camera.terrain.y - v.world.y) / (2.0 * camera.terrain.xy);
 let t = clamp(uv, vec2<f32>(0.0), vec2<f32>(0.99999)) * camera.terrain.zw;
 let tile = floor(t);
 let cell = u32(tile.y * camera.terrain.z + tile.x);
 // The place on the tile jumps from one tile to the next; how fast it changes must not, or a seam would show.
 ground = true;
 let texel = textureSampleGrad(floor_texture, floor_sampler, t - tile, i32(floor_cells[cell / 4u][cell % 4u]), dpdx(t), dpdy(t));
 return vec4<f32>(fogged(v.position, lit(texel.rgb, v.normal, v.world)), 1.0);
}
