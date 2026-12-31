struct Spot { along: vec4<f32>, across: vec4<f32>, color: vec4<f32> };
struct Camera {
 view_proj: mat4x4<f32>, terrain: vec4<f32>, fog: vec4<f32>,
 eye: vec4<f32>, middle: vec4<f32>, rain: vec4<f32>, snow: vec4<f32>, lean: vec4<f32>, water: vec4<f32>,
 light: array<vec4<f32>, 17>,
 spots: array<Spot, 32>,
 shadow: mat4x4<f32>, sun: vec4<f32>, texel: vec4<f32>,
};
@group(0) @binding(0) var<uniform> camera: Camera;
@group(0) @binding(1) var lamp_texture: texture_2d<f32>;
@group(0) @binding(2) var lamp_sampler: sampler;
@group(0) @binding(3) var beam_texture: texture_2d<f32>;
@group(0) @binding(4) var shadow_texture: texture_depth_2d;
@group(0) @binding(5) var shadow_sampler: sampler_comparison;
@group(1) @binding(0) var color_texture: texture_2d<f32>;
@group(1) @binding(1) var color_sampler: sampler;
@group(1) @binding(2) var floor_texture: texture_2d_array<f32>;
@group(1) @binding(3) var floor_sampler: sampler;
@group(1) @binding(5) var<uniform> floor_cells: array<vec4<u32>, 256>;
@group(1) @binding(4) var sky_texture: texture_2d<f32>;

// How much of the sun gets here, from 0 to 1.
fn sunny(world: vec3<f32>, n: vec3<f32>) -> f32 {
 // A step off the surface keeps it from throwing a shadow on itself.
 let at = camera.shadow * vec4<f32>(world + n * camera.texel.x * 2.0, 1.0);
 let uv = vec2<f32>(at.x, -at.y) * 0.5 + 0.5;
 let rim = max(abs(at.x), abs(at.y));
 if (rim >= 1.0 || at.z >= 1.0) { return 1.0; }
 let step = 1.0 / vec2<f32>(textureDimensions(shadow_texture));
 var sum = 0.0;
 for (var y = -1; y <= 1; y++) { for (var x = -1; x <= 1; x++) {
  sum += textureSampleCompareLevel(shadow_texture, shadow_sampler, uv + vec2<f32>(f32(x), f32(y)) * step * 1.3, at.z);
 } }
 return mix(sum / 9.0, 1.0, smoothstep(0.9, 1.0, rim));
}
// The colours of the light run from the side that is turned away from the sun to the one that faces it.
fn shade(normal: vec3<f32>, world: vec3<f32>) -> vec3<f32> {
 let n = normalize(normal + vec3<f32>(0.00001));
 // A low sun throws long shadows but leaves the ground as bright as the picture of the light has it.
 let facing = dot(n, normalize(vec3<f32>(normalize(camera.sun.xy) * 0.57, 0.82)));
 var side = facing * 0.5 + 0.5;
 // What another thing keeps the sun from looks like what is turned away from it.
 if (camera.sun.w > 0.0 && facing > 0.0) { side = mix(side, 0.2 + 0.15 * side, smoothstep(0.0, 0.25, facing) * camera.sun.w * (1.0 - sunny(world, n) * smoothstep(0.0, 0.15, dot(n, normalize(camera.sun.xyz))))); }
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
// How much of what is seen here the fog leaves. The fourth number of a position on the screen is one over its distance.
fn left(position: vec4<f32>) -> f32 { return exp(-camera.fog.w / position.w); }
fn fogged(position: vec4<f32>, color: vec3<f32>) -> vec3<f32> { return mix(camera.fog.rgb, color, left(position)); }

struct ModelIn {
 @location(0) pos: vec3<f32>, @location(1) normal: vec3<f32>, @location(2) uv: vec2<f32>,
 @location(3) m0: vec4<f32>, @location(4) m1: vec4<f32>, @location(5) m2: vec4<f32>, @location(6) m3: vec4<f32>,
};
struct ModelOut { @builtin(position) position: vec4<f32>, @location(0) normal: vec3<f32>, @location(1) uv: vec2<f32>, @location(4) world: vec3<f32> };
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
 return vec4<f32>(fogged(v.position, texel.rgb * (shade(v.normal, v.world) + lamps(v.world))), 1.0);
}
// The same with more samples a pixel: how much of it a leaf or a fence covers says how many of them it gets.
@fragment fn fs_leaves(v: ModelOut) -> @location(0) vec4<f32> {
 let texel = textureSample(color_texture, color_sampler, v.uv);
 let covered = clamp((texel.a - 0.5) / max(fwidth(texel.a), 0.001) + 0.5, 0.0, 1.0);
 if (covered < 0.05) { discard; }
 return vec4<f32>(fogged(v.position, texel.rgb * (shade(v.normal, v.world) + lamps(v.world))), covered);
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
 return vec4<f32>(fogged(v.position, texel.rgb * (shade(v.normal, v.world) + lamps(v.world))), texel.a);
}
struct ShinyOut { @builtin(position) position: vec4<f32>, @location(0) normal: vec3<f32>, @location(1) uv: vec2<f32>, @location(2) seen: vec3<f32>, @location(3) facing: vec3<f32>, @location(4) world: vec3<f32> };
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
 let shown = pow(color * (shade(v.normal, v.world) + lamps(v.world)), vec3<f32>(1.0 / 2.2)) + pow(sky, vec3<f32>(1.0 / 2.2)) * amount;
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
 let lit = texel.rgb * (shade(vec3<f32>(0.0, 0.0, 1.0), v.world) + lamps(v.world));
 // Added as the screen shows it, as in `mirrored`.
 let shown = pow(lit, vec3<f32>(1.0 / 2.2)) + pow(sky, vec3<f32>(1.0 / 2.2)) * shine;
 return vec4<f32>(fogged(v.position, pow(shown, vec3<f32>(2.2))), texel.a);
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
@fragment fn fs_particle(v: ParticleOut) -> @location(0) vec4<f32> {
 let color = textureSample(color_texture, color_sampler, v.uv) * v.tint;
 return vec4<f32>(fogged(v.position, color.rgb * day()), color.a);
}
@fragment fn fs_flame(v: ParticleOut) -> @location(0) vec4<f32> {
 return textureSample(color_texture, color_sampler, v.uv) * v.tint * left(v.position);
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
 let texel = textureSampleGrad(floor_texture, floor_sampler, t - tile, i32(floor_cells[cell / 4u][cell % 4u]), dpdx(t), dpdy(t));
 return vec4<f32>(fogged(v.position, texel.rgb * (shade(v.normal, v.world) + lamps(v.world))), 1.0);
}
