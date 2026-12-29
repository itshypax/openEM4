struct Camera { view_proj: mat4x4<f32>, terrain: vec4<f32> };
@group(0) @binding(0) var<uniform> camera: Camera;
@group(1) @binding(0) var color_texture: texture_2d<f32>;
@group(1) @binding(1) var color_sampler: sampler;
@group(1) @binding(2) var floor_texture: texture_2d_array<f32>;
@group(1) @binding(3) var floor_sampler: sampler;
@group(1) @binding(4) var sky_texture: texture_2d<f32>;

fn shade(normal: vec3<f32>) -> f32 {
 let n = normalize(normal + vec3<f32>(0.00001));
 let sun = max(dot(n, normalize(vec3<f32>(0.35, -0.45, 0.82))), 0.0);
 return clamp(0.5 + 0.12 * n.z + 0.42 * sun, 0.0, 1.0);
}

struct ModelIn {
 @location(0) pos: vec3<f32>, @location(1) normal: vec3<f32>, @location(2) uv: vec2<f32>,
 @location(3) m0: vec4<f32>, @location(4) m1: vec4<f32>, @location(5) m2: vec4<f32>, @location(6) m3: vec4<f32>,
};
struct ModelOut { @builtin(position) position: vec4<f32>, @location(0) normal: vec3<f32>, @location(1) uv: vec2<f32> };
fn placed(v: ModelIn) -> ModelOut {
 let model = mat4x4<f32>(v.m0, v.m1, v.m2, v.m3);
 var out: ModelOut;
 out.position = camera.view_proj * model * vec4<f32>(v.pos, 1.0);
 out.normal = (model * vec4<f32>(v.normal, 0.0)).xyz;
 out.uv = v.uv;
 return out;
}
@vertex fn vs_model(v: ModelIn) -> ModelOut { return placed(v); }
@fragment fn fs_solid(v: ModelOut) -> @location(0) vec4<f32> {
 let texel = textureSample(color_texture, color_sampler, v.uv);
 if (texel.a < 0.5) { discard; }
 return vec4<f32>(texel.rgb * shade(v.normal), 1.0);
}
@fragment fn fs_blended(v: ModelOut) -> @location(0) vec4<f32> {
 let texel = textureSample(color_texture, color_sampler, v.uv);
 if (texel.a < 0.05) { discard; }
 return vec4<f32>(texel.rgb * shade(v.normal), texel.a);
}
struct ShinyOut { @builtin(position) position: vec4<f32>, @location(0) normal: vec3<f32>, @location(1) uv: vec2<f32>, @location(2) seen: vec3<f32>, @location(3) facing: vec3<f32> };
@vertex fn vs_shiny(v: ModelIn) -> ShinyOut {
 let model = placed(v);
 // The first two rows of the camera matrix are the right and up of the screen, stretched by the lens; w is the depth.
 let m = transpose(camera.view_proj);
 let lens = vec2<f32>(length(m[0].xyz), length(m[1].xyz));
 var out: ShinyOut;
 out.position = model.position;
 out.normal = model.normal;
 out.uv = model.uv;
 out.seen = vec3<f32>(model.position.xy / lens, -model.position.w);
 out.facing = vec3<f32>(dot(m[0].xyz, model.normal) / lens.x, dot(m[1].xyz, model.normal) / lens.y, -dot(m[3].xyz, model.normal));
 return out;
}
// The sky is the picture of a mirror ball. Its sun is in the lower half, so up is down in it.
// It is painted to be added to colours as the screen shows them; added as light its clouds would not show.
fn mirrored(v: ShinyOut, color: vec3<f32>, amount: f32) -> vec3<f32> {
 let r = reflect(normalize(v.seen), normalize(v.facing + vec3<f32>(0.00001)));
 let ball = r.xy / (2.0 * length(r + vec3<f32>(0.0, 0.0, 1.0)) + 0.00001) + 0.5;
 let sky = textureSample(sky_texture, color_sampler, ball).rgb;
 let shown = pow(color * shade(v.normal), vec3<f32>(1.0 / 2.2)) + pow(sky, vec3<f32>(1.0 / 2.2)) * amount;
 return pow(shown, vec3<f32>(2.2));
}
@fragment fn fs_shiny(v: ShinyOut) -> @location(0) vec4<f32> {
 let texel = textureSample(color_texture, color_sampler, v.uv);
 return vec4<f32>(mirrored(v, texel.rgb, texel.a), 1.0);
}
@fragment fn fs_glass(v: ShinyOut) -> @location(0) vec4<f32> {
 let texel = textureSample(color_texture, color_sampler, v.uv);
 let color = mirrored(v, texel.rgb, 1.0);
 if (texel.a < 0.05) { discard; }
 return vec4<f32>(color, texel.a);
}
// Coronas add their light to what is behind them.
@fragment fn fs_glow(v: ModelOut) -> @location(0) vec4<f32> {
 let texel = textureSample(color_texture, color_sampler, v.uv);
 return vec4<f32>(texel.rgb * texel.a, 1.0);
}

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
 return textureSample(color_texture, color_sampler, v.uv) * v.tint;
}

struct TerrainOut { @builtin(position) position: vec4<f32>, @location(0) normal: vec3<f32>, @location(1) world: vec2<f32> };
@vertex fn vs_terrain(@location(0) pos: vec3<f32>, @location(1) normal: vec3<f32>) -> TerrainOut {
 var out: TerrainOut;
 out.position = camera.view_proj * vec4<f32>(pos, 1.0);
 out.normal = normal;
 out.world = pos.xy;
 return out;
}
@fragment fn fs_terrain(v: TerrainOut) -> @location(0) vec4<f32> {
 // camera.terrain = half extent x, half extent y, tiles x, tiles y. Texture rows run towards -y.
 let uv = vec2<f32>(v.world.x + camera.terrain.x, camera.terrain.y - v.world.y) / (2.0 * camera.terrain.xy);
 let t = clamp(uv, vec2<f32>(0.0), vec2<f32>(0.99999)) * camera.terrain.zw;
 let tile = floor(t);
 let texel = textureSample(floor_texture, floor_sampler, t - tile, i32(tile.y * camera.terrain.z + tile.x));
 return vec4<f32>(texel.rgb * shade(v.normal), 1.0);
}
