# Roadmap

- **v0.1:** Rust foundation, renderer diagnostic, filesystem and installation scanner.
- **v0.2:** Verified V3O model parsing, textures, E4P prototypes, model inspection.
- **v0.3:** E4M maps, terrain, scenery and world rendering. `openem4 --map` shows terrain, floor texture, static objects and water; persons the map places stand in their default pose; rain, fog, snow, lightning and the light of the day come from the map, and at night its street lamps and windows are lit.
- **v0.4:** Selectable units, vehicle controls, pathfinding and traffic. Vehicles can be called, selected and sent to a point, and find their way around buildings and over bridges; incidents turn up, need certain services and are worked off by the vehicles sent to them. Vehicles give way to each other, go round those that stand and park apart. Wheels roll and steer, blue lights flash on the way to an incident. Cars, buses and ships follow the paths of the map from its spawn points, and so do persons on foot. Persons cannot be selected or sent anywhere yet.
- **v0.5:** Legacy scripting interpreter and EM4 API emulation. The scripts of the game and of mods are read into a tree and an interpreter runs them. They get a first part of the game: the objects of the map, their commands and action lists, new vehicles. A mod's mission script sets up its map and spawns its fleet, and the window shows both.
- **v0.6:** Fire, medical, police and technical rescue simulation.
- **v0.7:** Mod compatibility tests and game behaviour parity.
- **v0.8:** Cooperative multiplayer and headless dedicated server. Others can join a running game and command its vehicles, and a server runs without showing anything. It still needs a graphics card.
- **v0.9:** Modern editor and optional enhanced rendering: shadows, anti-aliasing and newer shaders. The player can switch between the look of the original game and the newer one while playing; the newer one has shadows, smooth edges, a sun that moves and lamps, blue lights and fires that light what is around them so far. It counts as up to 10 % on top of the 100 % that are the original game. The editor changes nearly all of a map already; new ones can be begun and given goals.
- **v1.0:** Playable release gated by tested compatibility.
- **After that, as an experiment:** a HUD of our own that mods can change by the same means as the one of the game. It stands beside the original HUD and does not replace it. Whether it stays is decided once it has been tried.
- **Also after that**, seen in what OpenEmergency and Emergency 4 Revive say they can do, and to be written anew without their code:
  - joining with a code, so that nobody has to open a port at the router
  - an installer, and updates from within the program
  - a limit for the frame rate, and frame times written to a file
  - incidents of the free play that the player sets off himself
  - a crew that goes on to the next fire by itself

Version milestones are goals and not fixed release commitments.

## Texture quality pipeline (agreed)

- **Now:** CPU-generated mipmaps and trilinear texture filtering in the V3O viewer; improve distant texture stability without modifying source DDS.
- **Next rendering pass:** classify opaque, cutout and blended materials from verified E4P/V3O evidence; render opaque before transparent, handle depth writes and sorting; inspect blue wheel material against the source DDS.
- **Implemented automatic viewer enhancement (v3):** conservative texture policy enabled by default; skips likely data maps, alpha-heavy sprites and large textures; chooses 2× or 4× Lanczos3 with 25% RGB sharpening and uses a versioned external content-addressed cache. `--texture-upscale=off` disables enhancement; `--texture-upscale=4` forces the previous experiment. No original asset modifications.
- **Constraints:** original assets stay untouched, no copyrighted enhanced textures redistributed, cache size and VRAM budgets enforced, asynchronous background generation does not block game simulation, reproducible fallbacks when a texture cannot be enhanced.

## Rendering upscalers — preferences

- **Preferred/current rendering:** native display resolution, with no frame upscaling or temporal reconstruction enabled by default.
- **Future options:** AMD FSR, NVIDIA DLSS and Intel XeSS as optional native renderer integrations after motion vectors, depth, history/jitter and compatible platform backends exist. No cloud AI API or per-frame paid API dependency.
- **Keep separate:** original-asset DDS texture processing is independent of finished-frame resolution upscaling.

## Automatic enhancement manager — staged work

- **Current:** two bounded background enhancement workers in the standalone V3O/E4P viewer with material replacement during event-loop rendering; content-addressed external cache, basic filename/alpha/dimension heuristics, deterministic fallbacks. This is a first manager milestone, not full-game asynchronous streaming.
- **Next:** prioritize currently visible textures and retain work across mod loads; tune upload time/VRAM budgets and error handling for full-map workloads.
- **Later:** GPU/VRAM residency budgets, cache eviction policy, cancellation on mod changes, asset-specific classification (liveries, glass, terrain, normal maps), telemetry-free optional quality settings, cache invalidation and multi-mod stress tests.
- **Always:** source game and mod assets remain read-only; native display rendering remains preferred; no paid cloud AI dependency.

## Worker preview status

The viewer begins with original-resolution materials, queues at most 16 pending enhancement jobs and processes them using two background workers. Each event-loop iteration uploads at most one completed enhanced texture and switches the affected GPU material bind group. Queue overflow intentionally retains the original texture instead of delaying launch. This is a prototype—not full background streaming for map-scale loads. Future: deduplicated job scheduling, visibility priority, cache eviction, worker cancellation and VRAM residency tracking.
