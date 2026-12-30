# Architecture

The openEM4 Cargo workspace separates application lifecycle, native GPU rendering, core entity types and read-only game installation access.

- `em4-core`: identifiers and basic transforms.
- `em4-vfs`: directory mounting, path resolution, mod priority and inventory scanning.
- `em4-formats`: read-only parsers for V3O, E4P, E4M, EFT and DDS.
- `em4-render`: wgpu-based GPU shell, the empty picture behind the menu and the world renderer (terrain plus instanced models).
- `openem4`: command-line application and event loop. For maps: `world` (loading and the frame loop), `nav` (obstacle grid and A*), `units` (driving), `game` (incidents and radio status) `hud` (the egui windows, drawn by `overlay` in a second pass over the world) and `skin` (the dialog files of the game and how their windows look). `menu` is what opens without a map.

Future modules: legacy file formats, asset cache, simulation, scripting API, multiplayer, editor and launcher.

Menu and map are separate processes: the menu starts `openem4 --map` and closes. Original gameplay and mod compatibility are longer-term goals.
