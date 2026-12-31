# Legacy asset support

## Current commands
- `cargo run -p openem4 --bin em4-inspect -- path/to/file.v3o`: non-mutating file inspection.
- `cargo run -p openem4 --bin em4-texture -- path/to/texture.dds preview.png`: decode DXT1 / DXT3 / DXT5 DDS first mip into an RGBA PNG file.

### DDS
The CPU preview decoder implements BC1 / BC2 / BC3 with bounds checking, edge cropping and explicit unsupported-format errors. Uncompressed 24 and 32 bit DDS with whole-byte channels is read too, because many mod textures are saved that way. It does not decode cubemaps, DX10 DDS, array textures, 16 bit pixel formats or later mip levels.

### V3O
Original EM4 V3O geometry is normally packed binary and the game's Editor supports unpacking to ASCII. A reliable binary format specification and compatible nonredistributable test fixtures are still needed. The inspector only classifies potential text versus binary; it does not decode geometry. Never unpack the original installation in place—copy files first.

### E4P / E4M
E4P is covered in the sections below, E4M and its floor texture under "Maps".

Source: https://github.com/em4resource/EM4-Modding-Encyclopedia/blob/main/docs/editor-manual-reference.md

## V3O texture-reference research tool

Run `cargo run -p openem4 --bin em4-v3o-textures -- "C:\\path\\to\\unpacked.v3o"` on an unpacked **text** V3O copy. This performs a best-effort scan of DDS/TGA/PNG/BMP references; it does **not** decode packed meshes or validate the complete V3O grammar. The scanner rejects binary text and unsafe paths and does not alter files. Original editor unpack operations overwrite their targets; work only on copies.

## Packed V3O (working parser)
The original sample `asf.V3O` has little-endian magic `0x1337C0D3`, pack-version `1`, a decompressed byte length at offset 8 and zlib data beginning at offset 20. The new `v3o_packed::unpack()` decodes the file in memory, bounds the output to 64 MiB, verifies declared length and checks the `[VNUM=` marker. The original file remains untouched. The same `em4-v3o-textures` command now accepts supported packed models. Geometry parsing and GPU rendering remain future tasks. No user-supplied game asset is committed.

## V3O geometry parsing (experimental)
Use `cargo run -p openem4 --bin em4-v3o-mesh -- "C:\\path\\model.V3O"`.
The verified uploaded `asf.V3O` uses `D` rows for vertices, `P` rows for polygons, `SRF` rows for surfaces, and 1-based vertex and surface indices. Its record headers report 1360 vertices, 792 triangles and 2 surfaces.
The parser validates record counts and indices, converts coordinates to provisional metres (integer / 100), normals (integer / 256) and UVs (integer / 1024). These scales need visual confirmation on varied models. Packed original game files are unpacked in memory automatically; no game assets are checked into Git.
**Not yet included:** GPU model display, final materials, nontriangular faces, animated meshes and production format coverage.

## Models with bones: V3O rows and VMO
A model with bones says `[SKELETAL]` in its header and has two more kinds of rows. Its `D` vertices are not in the space of the model but each in the space of one bone.

`K, name, parent, sibling, child, ...` is a bone. The three numbers count bones from 1, 0 for none. Then come a box of 6 numbers, a matrix of 16 (16384 is 1.0; the identity in every file looked at), 8 numbers, a count and that many pairs of a vertex (from 1) and its weight (1024 is 1.0).

`BP, x, y, z, nx, ny, nz, vertex, bone` gives a vertex that hangs on more than one bone its position and normal in the space of a further bone, in the units of a `D` row. The `D` row itself belongs to the first bone that lists the vertex.

The poses are in a VMO file beside the model, same name. Adults with the usual 20 bones have only their `BindPose` there and share `Models/Persons/adult_anim.vmo` with 187 animations (`idle_i`, `walk`, `run`). The file is binary: `VMOTC`, a byte 1, the number of animations as a u16, of all frames as a u32, of bones as a u32. Each animation is its name ending in a zero byte, 17 bytes, the number of frames and of bones as u16, then for all frames a box of 6 i32 each, a duration in milliseconds as u32 each and 24 more bytes each. After that, for each bone: its name ending in a zero byte and for each frame 16 floats, a 4x4 matrix by rows with the translation in the fourth column, relative to the bone it hangs on. The frames last different times, in `walk` between 11 and 133 milliseconds; the last frame lasts 1 millisecond and repeats the first. openEM4 mixes the two frames around a moment, number by number.

A bone's place in the model is its parent's place times its own matrix. A vertex is the sum over its bones of weight times the bone's place times the position in that bone. The bind pose of `Civilworker02` computed this way fills exactly the box in the header of the model. The `defanim` field of a prototype (a group with one string `name`) names the animation a person shows by default. The commands of its objects stand the same way: a group `commands` holds a group `command` with a string `name` for each, 19 of them in the ambulance of AUBPlus.

## Binary E4P sample (ASF recovery vehicle)
Actual `asf.e4p` (29,228 bytes) contains length-prefixed UTF-16LE strings, rather than the V3O zlib container. The `em4-e4p-inspect` tool now extracts candidate model paths and wheel/door child E4P paths from binary strings. This is not full binary parsing: transforms, vehicle properties and hierarchy semantics still need research. No original E4P file is committed.

The integer field `TaskType` near the end of a prototype says what kind of vehicle it is. Scripts get it from `GetVehicleType` and compare it with names such as `VT_AMBULANCE_RTW`. The numbers behind the names are not in any data file; they are matched here by the base game's prototypes, whose files are called like the endings of the names:

| TaskType | Prototype | Name in scripts |
|---|---|---|
| 0 | civil cars | `VT_NOSQUAD` |
| 1, 2, 3 | `fgr`, `fgrb`, `fgri` | `VT_THW_FGRR_BKF`, `VT_THW_FGRB_BLF`, `VT_THW_FGRI_EKW` |
| 4 to 13 | `asf`, `dekonp`, `dlk`, `rw`, `tlf`, `lf`, `flb`, `lpf`, `fmb`, `tfmb` | `VT_FIREFIGHTERS_` and the file's name |
| 14 to 18 | `sw`, `mtw`, `phc`, `stw`, `waw` | `VT_POLICE_` and the file's name |
| 19 | `getawaycar` | `VT_POLICE_GETAWAY` or `VT_GANGSTER_GETAWAY`, not told apart yet |
| 20 to 24 | `itw`, `nef`, `rhc`, `rhf`, `rtw` | `VT_AMBULANCE_` and the file's name |
| 25, 26, 27, 29 | `civilcarcab01`, `civilcarbus01`, cars ending in `_driver`, `tvheli01` | `VT_TAXI`, `VT_BUS`, `VT_DRIVERCAR`, `VT_TV_HELI` |
| 100 | `fgr_rb_super`, `fgr_rb_dozer` | unknown |
| 101, 102 | `fgr_rb`, `fgr_t` | `VT_THW_FGRR_RL`, `VT_THW_FGRT_BH` |
| 200, 300, 400 | `gtf`, `gtw`, `transevac` | `VT_FIREFIGHTERS_GTF`, `VT_POLICE_GTW`, `VT_AMBULANCE_TRANSEVAC` |

`Gender` of a person is 0 for a man, 1 for a woman, 2 for a child and 3 for an animal. `AnimalRole` tells the animals apart. In the prototypes of the base game 7, 8 and 9 are the three gulls, the only ones with an animation `flying`; maps place them about 800 units above the ground. The sitting dove is 11.

The section `Lights` of a prototype holds one `light` for each light. `points` is the outline of what it lights, four corners at the height the light starts from; what is below gets it if `radiate` is 1, in the shape of the picture `lightmap` (under `Textures/Lightmaps`) and the colour `color` (0xAARRGGBB). After `polydata` come the surfaces of the model that shine themselves, each a `litpolygon` with its corners and a `litpolycolor`: windows, signs, the glass of a lamp. All points are in the space of the model. `corona` 1 adds a glow at `offset` that faces the camera.

`lighttype` is 0 for a plain light, 1 for a brake light, 2 for a beacon, 3 for headlights and tail lights, 4 for what `EnableSpecialLights` switches (the lamp on the mast of the rescue vehicle and the search light of the helicopters), 8 for the left indicator and 9 for the right one; traffic lights use 5 for green, 6 for yellow and 7 for red. The lights for pedestrians are a part of the mast with 5 and 7 only, and face across the way of the cars. The maps of the game say with names how a light switches: the object `traffic_2_3_5` is a light of crossing 2 that is green in the third phase for 5 seconds, and the virtual object `traffic_2_3` is the strip in front of the stop line where cars wait for it. No script of the game mentions these names, so the game itself reads them. Lights that are off are called `traffic_0_0_0`. The terrain `TLRed` in `terrain.xml` is closed for `traffic` alone; AUBPlus gives it to such a strip while the light is red. A train is the vehicles that have the name of a path (`train1` on the freeplay map, three of them). `railgate_a2_1`, `railgatelight_a2_1` and `railgatearea_a2_1` are a gate, a light and the strip for waiting cars at level crossing 2, on side a; `b` is the other side. `railtrigger_2_1` are two triggers on the road beside the rails, which the train does not touch; what they are for is not known. The outline runs so that its second corner has the pixel 0, 0 of `lightmap`, the first the end of the top row and the third the end of the left column: only this way the beams of the vehicles start at the car. `lightvis` is 0 for signal lamps and neon signs, 1 for street lamps and advertisements, and 2 for nearly all windows of houses. openEM4 takes that as always, at night, and at night in some of the houses. `burnstatus` seems to be a mask of the conditions 1, 2 and 4 in which the light is on.

## Maps: E4M and EFT

Both layouts were worked out from the map files themselves: the 28 maps of the original game, its `default.e4m` and the maps of two mods. All values are little-endian.

### E4M

| Field | Type | Notes |
|---|---|---|
| magic | 4 bytes | `EM3M` |
| container version | u32 | 0x103, in `default.e4m` 0x102 |
| map version | u32 | 0x123 in the original maps, 0x124 in newer ones, 0x105 in `default.e4m` |
| (0x124 only) | 1 byte | meaning unknown, shifts everything after it |
| next id | u32 | probably the next free object id; new objects are numbered from here |
| width, height | u32, u32 | heightmap samples per side, 513 x 513 in every map seen |
| heightmap | width * height * u16 | row by row |
| floor texture | u32 length, ASCII, NUL | path of the `.eft` file |
| boundary polygons | repeated | u32 0x102, u32 n, n * 3 floats, u32 colour, 6 floats bounding box; each map has two, the outline of the part to be seen and a line 354 units within it |
| object count | u32 | from version 0x123 on |
| prototype table | u32 count, strings | each string: u32 character count, UTF-16LE, u16 0 |
| object records | repeated | see below |

One heightmap cell is 64 world units wide and the grid is centred on the origin: `x = ix * 64 - half`, `y = half - iy * 64` with `half = (width - 1) * 32`, and `z = (h - 32512) / 16`. Rows run towards negative y. These are the same units V3O models (integer / 100) and E4P offsets use, about 40 to a metre.

An object record starts with the u32 0x103, the kind of the object as a u32 (2 object, 4 house, 8 vehicle, 16 person, 64 virtual object, 8192 house that can be entered; these are the numbers scripts compare `GetType()` with), its id as a u32, its name as a UTF-16 string and a bounding box of 6 floats (lowest corner, highest corner). For objects with a model there follow two u32 (0x118 and a small number), the name of the layer, the prototype path as a UTF-16 string, a u32, the position as 3 floats and a 3x3 rotation matrix as 9 floats (row-major, world = rotation * local). A virtual object has no prototype; the reader keeps its name, id and box, since scripts use such objects as named places. After the matrix come a u32, a float, a u32 count with that many u32 ids (probably the objects it is linked to), a u32 zero, the name of the animation the object plays (`none`, `idle`, `wind`, `sit`) and the commands the map gives this object on top of those of its prototype: a u32 count and that many names. These texts are narrow: a u32 length, the bytes, one zero byte. The freeplay map of AUBPlus gives commands to 446 of its 6876 objects, among them `FOXCM_Schicht` on the object that starts the shift; the map of the original game gives none. The reader does not walk the records. It searches for `.e4p` strings that are followed by a small u32 and a position with an orthonormal matrix, and then compares the number of hits with the object count from the header. The two agree on every map tested.

After the commands and the id of the house comes the condition of the object: a u32 count with that many ids, a u32 (1 unburnt, 2 half burnt, 4 burnt down), another counted list of ids, a byte, and the flags as a u32. The flags are the bits a prototype has in `Flags`, for this one object; bit 1 is on a house that can be entered whose door is locked (concluded: six houses in all maps have it, among them the ones of the hostage taker and of the hacker of mission 9), bit 2 marks what has a use, such as a switch (the maps have it at the switches a script only ever takes the flag from), bit 5 what a person can drag away, bit 6 a house scripts call accessible (concluded: only houses that can be entered have it, down to the invisible ones missions put around people on a mast or a roof), bit 8 what can be shot at (concluded: nearly all persons and vehicles have it, gas bottles, tanks and pumps, and the dummy of the training), bit 12 what the scripts call flotsam (concluded from the 10 objects that have it, among them the girders mission 16 has cut), bit 15 what the shovel of a bulldozer takes (concluded from the rubble, barrels, crates and garbage that have it), bit 31 who is trapped (34 of the 35 persons that something holds have it; what bit 5 means is concluded from the barrels, chairs and bicycles that have it). 5 bytes on is a u32 count of the places that burn or can burn, each with the `ID` of its `FireChild` as a u32, a byte that is 1 while it burns and a byte. Then 2 bytes and the name of the person that lies under the object as a UTF-16 string.

What follows depends on the kind and starts with a u32: 0x101 for an object, 0x108 for a vehicle, 0x10c for a person. A vehicle has two floats (5000), 2 bytes, the name of the path it follows as a UTF-16 string, another string, the name of the person trapped in it, 4 bytes and a speed as a float. A person has a u32, the state as a u32 (0 well, 1 hurt, 3 dead), its health and its life as floats, and the reason it was hurt as a u32 (3 energy, 4 drowning: the 26 persons that have it lie in water). 124 bytes from the start of this part comes the name of the path the person walks, as a UTF-16 string that is mostly empty. Behind its 2 zero bytes stand 10 bytes, the role as a u32 (1 civilian, 2 squad, 4 drowning, 5 animal), a zero byte, a u32 for how it behaves, a byte that is 1 for one who answers what the map has everybody answer, and the narrow name of a group of answers for one who has its own. Where that byte is 0 and the name is empty the person has nothing to say. All maps of the game and the freeplay map of AUBPlus read this way to the end of each record.

To write an object into a map takes a few more fields. Ahead of each record in the list of objects its kind stands once more as a u32. The small number behind 0x118 is the group of the kind (0 object, 1 person, 2 house, 3 vehicle, 5 house that can be entered; 4 and 6 are rare), and the name of the layer is the folder of the prototype, empty for a house that can be entered. The u32 behind the prototype path is mostly the `TerrainClass` of the prototype, for a person 8 together with its role. The u32 behind the matrix says how the object stands: with 0 it is free and the float is its height, otherwise the float is its height above the ground. The flags of an object equal those of its prototype in most cases.

An object and both kinds of houses end with the u32 0x101. A vehicle has two floats, 2 bytes, three texts, 4 bytes and a float. A person has two texts for paths, the one it walks and the one it flees by. The block behind its behaviour is longer for a gangster, who has eight numbers in place of one, and shorter for somebody who drowns. Every object in the 229 maps tried has an id of its own, and the table of prototypes lists every prototype in use. `em4_formats::e4m_write` changes a map this way and copies every byte it does not have to touch; all 229 maps come out as they went in when nothing is changed, but for the next free id. Whether the original game opens a map written by it has not been tried.

Records of other kinds share the head (0x103, kind, id, name, bounding box) and are told apart by the kind: 32 liquid, 128 fire, 256 path, 2048 trigger, 4096 a line without a name (probably a barricade), 16384 spawn point, 32768 a polygon without a name (probably a street), 65536 waiting point, 131072 a polygon with a sound, 262144 bridge install point, 524288 stop point, 1048576 decal. Of these the reader takes the liquids, the fires, the paths, the triggers, the spawn points, the bridge install points and, of the waiting points, the landing stages.

Each kind has a list of its own with its count in front as a u32. Behind the objects come the liquids, then virtual objects, paths, fires, two numbers, triggers, the lines of kind 4096 and spawn points, then the weather, and after that the polygons of kind 32768, waiting points, sounds, bridge points, stops and decals. An empty list is a zero. Of the two numbers the second is 12 in maps on which nothing was drawn yet, otherwise both are 0. A virtual object goes on after its box with the u32 0x104, its height as a float, the name of its ground as narrow text, its outline as a line of points and 8 bytes, which are 0 for most. A path that is followed round and round has one more stretch than the others, back to its first point.

A stop for buses or taxis has the kind 0x80000. After the bounding box come the u32 0x102, the place where people wait and the place where the vehicle stands, 250 units apart, 3 floats each, and a rotation of 9 floats. The trigger zone follows as an area does: the u32 0x102, a count, that many points, a colour and a box of 6 floats. Behind it are a name as a UTF-16 string, `none` in the game, 2 bytes and a u32: 0 for buses, 1 for taxis. The vehicle's place lies 115 to 302 units to the right of the lane that leads past it.

A waiting point goes on after the bounding box with the u32 0x104, a direction and a position of 3 floats each, a float for the size of its zone, a byte that is 1, and a u32 for what it is for: 6 is a landing stage for the boat with its truck, 7 one for the boat alone, 0 an ordinary point where civilians on a path stop, 5 one for gangsters, 8 one in front of a bench. Three floats follow, the likelihood that somebody who comes by stops, the seconds and by how much those may differ, and the radius of the circle one can click in, which is half a side of the bounding box. At a landing stage the direction points to the water. The numbers 6 and 7 were matched to the function types the manual of the editor lists, 5 follows from the names (`gangster01`, `dealer2_a`) and 8 from the benches that stand 22 units behind each: the animation `sit` moves the body back by 26. In mission 12 the stages are on a quay whose ground lies below the water, so the height of the quay is in the position alone.

A fire is a place that can burn without belonging to an object: the puddles of oil in mission 4, or the places called `kaz...` in missions 7, 9, 18 and 20 that show nothing and carry a fire from one thing to the next. After the bounding box, which is the position plus and minus the inner radius, come the u32 0x104, the position as 3 floats, the inner and the outer radius as floats, the name of its material as narrow text, a u32 that is 0 in all maps and two lists, what it shows as a small and as a large fire: a u32 count, and for each the narrow name of an emitter, its place and its turn in degrees as 3 floats each. Seven maps of the game have 59 of them. They stand further apart than the outer radius reaches, but not further than the outer radius of the one and the inner radius of the other together, so a fire seems to have arrived once it touches the inner radius of the next place.

A liquid goes on after the bounding box, two u32 zeros in between, with the u32 0x105 and a line of points: the u32 0x102, the count, and 3 floats per point. All points have the same z, the level of the water. Then come 4 bytes (the first is 1 for an outline and 0 for a river), a second bounding box, two floats, a u32 that is 1 for a river, and the look as a u32 length and plain text, such as `Liquid10` or `River2`. For a lake the points are its outline. For a river they are its course, and the first of the two floats is how far the water reaches to each side: the river of the game's freeplay map has 1050 and a bed about 1800 across. The look names the picture `Textures/liquid<number>.dds`. What the second float and the bytes after the look say is not known.

A path has the same line of points after the u32 0x105, the 4 bytes and the second bounding box. Then come a u32 that says how the path is followed (0 from its first point to its last, 1 from its last to its first, 2 round and round, 3 there and back; the manual of the editor lists the four), one float for each stretch between two points (100 to 500 on roads, 0 to 60 where persons walk; how far to the right of the line it is followed: the manual of the editor says so, and the spawn points of cars and the train lie that far beside their paths), the speed as a float and one byte. A path that goes round and round has the float for the way back to its start between the speed and the byte. The speed is 6 on the roads of the game, 2 for persons, 35 for the train.

A trigger goes on after the bounding box with the u32 0x102, its height as a float, a u32 that says whom it tells the mission of, a name as a UTF-16 string with its length in front, 2 zero bytes and its outline as a line of points. The bits of the u32: 1 objects, 2 vehicles, 4 persons, 8 only those of the name (`customer`, `mobperson`), 16 vehicles of the services, 32 their crews. It is 0 where scripts only ask who is in it. What the bits mean follows from what the missions do with each trigger. The maps of the game have 177 of them.

A spawn point goes on after the bounding box, two u32 zeros in between, with the u32 0x103, a u32 that is 1 where vehicles appear and 0 for persons, the interval in seconds as a float, a second float (5 in the game, 25 to 100 in AUBPlus; not known), 2 bytes, the name of the path as a UTF-16 string with its length in front, 8 zero bytes, the position as 3 floats, a float 100 and the count of prototypes. Each prototype is a UTF-16 string with its length in front, followed by 2 bytes and a float 1. After the last one come a float, about 2 for persons and 5 for the birds of the campaign map, probably how fast they walk, and a u32 for the "trait" of the editor manual: 4 for bus users, 3 for taxi users, else 0. Vehicles appear at the end of the path the direction starts from. Of the 36 spawn points for persons on the base freeplay map 14 name no path.

A bridge install point is a place the mobile bridge vehicle can lay its bridge at. Its bounding box is all zeros, and right behind it come 15 floats: half the length, width and height of the bridge, its middle, and its turn as nine numbers. The maps `m08`, `m13` and `m14` have one each, 668, 3045 and 2363 units long and 164 wide, and they reach from one bank to the other.

Near the end of the file come the start view and the cameras. The start view is 6 floats: the place of the camera itself, then yaw, pitch and roll in degrees. A u32 count follows and that many cameras, each with a name (narrow, u32 length, the bytes, one zero byte) and 6 floats of the same kind. Behind them stand the groups of answers: a u32 count, and for each group its name like that of a camera, a u32 count and that many UTF-16 strings, each with its length in front and 2 zero bytes behind, which are keys of `Lang/<language>/talk.xml`. The name of the group for all who have none of their own follows, such as `Default` or `Civil`. The view goes along (cos yaw, sin yaw), and a positive pitch looks down. That the place is where the camera stands, and not what it looks at, follows from cameras that show one thing from two sides: `cs1` and `cs2` of mission 3 meet at one point of the ground only when read this way. Scripts fly to these cameras by their names. The reader searches for the block from the end of the file. It finds exactly one in 227 of 230 maps of the game and its mods and none in the other three.

A record of the kind 131072 is a sound of the surroundings: a name such as `rain`, which scripts use to turn it up and down, an empty box, the u32 0x101, an outline as a boundary polygon has it, and the name of a file under `Audio/Ambient` as a UTF-16 string. The editor calls them ambient polygons. All 983 of them in the maps looked at read this way.

The weather stands behind the objects, before the polygons of kind 32768. It is five floats from 0 to 1, for rain, fog, storm, snow and lightning, then the colour of the fog as 3 bytes (red, green, blue), then the picture that says how light it is at each hour of the day (u32 length, plain text, NUL), such as `Textures/Timegradients/timegradient_cloudy.tga`. That name is the only TGA in a map, and the reader looks for it to find the block. What each float is follows from the manual of the editor, whose picture of the map properties shows mission 1 with rain 0.20, fog 0.30 and the colour 150, 165, 140, as its map has them, and from the missions: the script of mission 8 reads rain and lightning and its map has 1 and 0.38 there, `d03` reads snow and has 1, mission 20 reads fog and storm and has 0.5 and 0.32. Maps of the free play have 0 everywhere.

The table that scores a mission stands about 65,700 bytes before the end of the map, ahead of a field of 256 x 256 bytes. It has seven rows of three u32: how much is still as good as it gets, how much is as bad as it gets, and the share in percent. The rows are the persons hurt, the dead, the burnt houses, vehicles and objects, the minutes and the budget, as the dialog `UI/Dialogs/scoring.xml` of the editor has them. The shares make 100, which is how the reader finds the block. Two u32 follow: the award (1 rescue, 2 police, 3 fire department, 4 rescue dogs, 5 civil protection, 6 the last one) and the percent it asks for. They agree with `Specs/awards.xml`. The maps of the free play have no such table.

That picture holds the light. It is 64 pixels wide and 128 high in the game and 32 by 64 in some mods. From top to bottom it runs from midnight to midnight, and from left to right from a side that is turned away from the sun to one that faces it. This follows from its colours: the lower and the upper rows are dark, the middle ones bright, blue before noon and red in the evening. A sunny noon reaches 180 of 255, so the reader takes twice the value as the strength of the light.

The same picture explains more of what stands near the end of the file. Behind the scoring table come a byte (bloom on), 4 floats of the bloom (the third is its exponent, the others are bias, scale and offset in an order that is not known), its passes as a u32, then two u32 256 and a grid of that size with one byte for each cell. Behind the grid stand a u32, a direction of 3 floats (not known), the least and the greatest current of the water (0.2 and 1 in mission 8), the lowest corner of a box, a float 1200, the size of a grid as two u32, the u32 0, 256 and 0, and the strength of the shadows of objects and of the ground as a u32 each, from 0 to 255. The picture also shows a time of the map, 8:14:49, which was not found in the file. The reader takes none of these yet.

### Films (`.mpg`)

MPEG-1 program streams. The pictures are track 0xE0, MPEG-1 video with I, P and B pictures: 160 x 120 for the comments, 720 x 416 for the films of the missions, 25 a second. The sound is track 0xC0, MPEG-1 layer II: 32 kHz mono in the comments of the base game, 44.1 kHz stereo in those of the Deluxe missions. The comments lie in `Lang/<language>/Supervisor` under the key of their text. The clock of the stream runs up to 1.8 seconds past the end of the sound, so the length comes from the decoded sound.

### Unit files

`Units/Vehicles/<group>/<unit>/unit.xml` (UTF-16) describes a vehicle the player can call, once under `campaign` and once under `freeplay`: `prototype`, `space` (the seats), `loadspace` (how many it takes to hospital or prison) and `personnel` with a `unit` for each kind of person, whose `defaultcount` says how many come along unless the player chooses otherwise. The prototypes of the base game have 0 for `NumPassengers` and `NumTransports`, so these numbers count there; those of AUBPlus fill both in. `Units/Personnel/<group>/<unit>/unit.xml` names the prototypes of a kind of person, one or more for each `level`.

### EFT

| Field | Type | Notes |
|---|---|---|
| zero | u32 | 0 |
| version | u32 | 0x101 |
| tiles_x, tiles_y | u32, u32 | 16 x 16 on the freeplay maps, 1 x 1 in `default.eft` |
| slot table | 256 * u32 | tile slot in the file for each grid cell, identity in every file seen |
| tiles | 131072 bytes each | 512 x 512 pixels BC1 (DXT1), no mipmaps |

The whole texture is stretched over the map once, with tile row 0 at the +y edge.
