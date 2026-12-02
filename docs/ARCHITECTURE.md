# Architecture

The openEM4 Cargo workspace separates application lifecycle, native GPU rendering, core entity types and read-only game installation access.

- `em4-core`: identifiers and basic transforms.
- `em4-vfs`: directory mounting, path resolution, mod priority and inventory scanning.
- `em4-formats`: read-only parsers for V3O, E4P, E4M, EFT and DDS.
- `em4-render`: wgpu-based GPU shell, diagnostic grid and the world renderer (terrain plus instanced models).
- `openem4`: command-line application and event loop. For maps: `world` (loading and the frame loop), `nav` (obstacle grid and A*), `units` (driving), `game` (incidents and radio status) and `hud` (the egui windows, drawn in a second pass over the world).

Future modules: legacy file formats, asset cache, simulation, scripting API, multiplayer, editor and launcher.

The v0.1 diagnostic renderer is still what starts without arguments; `openem4 --map` uses the world renderer. Original gameplay and mod compatibility are longer-term goals.
