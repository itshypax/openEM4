# openEM4

A 64-bit engine in Rust and wgpu that plays the content of Emergency 4 (911: First Responders) and its mods unchanged. It needs an installed copy of the game; no original files are included.

**Status:** early development. Maps, free play, the campaign and mods such as AUBPlus run, but this does not replace the game yet.

[Progress](#progress) · [Where each area stands](#where-each-area-stands) · [Getting started](#getting-started) · [Controls](#controls) · [Command line](#command-line) · [Documentation](#documentation)

## Progress

**95 %** of the way to 1.0, estimated by the work that is left, as of 1 January 2027. The [roadmap](docs/ROADMAP.md) has the milestones. 100 % is the game as it was. The newer look comes on top as up to 10 % extra and can be switched off with F8; about 8 of these 10 are done.

<img src="docs/progress/95.svg" width="640" alt="">

| Area | Progress | |
|---|---|--:|
| [Maps, models, textures, water](#maps-models-textures-water) | <img src="docs/progress/95.svg" width="300" alt=""> | **97 %** |
| [Vehicles, pathfinding, traffic](#vehicles-pathfinding-traffic) | <img src="docs/progress/90.svg" width="300" alt=""> | **92 %** |
| [Persons](#persons) | <img src="docs/progress/90.svg" width="300" alt=""> | **91 %** |
| [Script API for mods](#script-api-for-mods) | <img src="docs/progress/95.svg" width="300" alt=""> | **96 %** |
| [Incidents: fire, medical, police, technical rescue](#incidents) | <img src="docs/progress/95.svg" width="300" alt=""> | **98 %** |
| [Menus, sound, radio, saving](#menus-sound-radio-saving) | <img src="docs/progress/95.svg" width="300" alt=""> | **99 %** |
| [Multiplayer, editor](#multiplayer-editor) | <img src="docs/progress/90.svg" width="300" alt=""> | **94 %** |

- **Campaign:** all 20 missions and the maps `d01` to `d03` can be won. So far only a test program without a window has played them through. Between them comes the city with its goals, purchases and courses; nobody has played that part through yet.
- **Free play:** incidents happen by the lists of the game and are cleared up afterwards, on both maps, as the endless game or as the challenge with its list of the best.
- **Multiplayer:** two to four players meet in the waiting room, call vehicles in turns and are ranked at the end. It was only tried with several programs on one computer.
- **Editor:** every map can be opened, changed and saved as a map of your own.
- **AUBPlus:** its calls come in and set up their scenes. Sixteen of its 22 fire calls end, eleven kinds of road accident and all thirteen calls with hazardous materials.

## Where each area stands

The short version. [docs/STATUS.md](docs/STATUS.md) describes every point in full and says which behaviour is a guess that nobody has compared with the original yet.

### Maps, models, textures, water

| Works | Missing or open |
|---|---|
| Terrain, objects, bridges, lakes and rivers | |
| A newer look with shadows, dark corners, water that mirrors its banks, smooth edges and a sun that moves with the hour. At night street lamps, headlights, blue lights and fires light what is around them and throw soft shadows. F8 switches it on and off | It takes 60 to 130 MB more of the graphics card at 1600 x 900, and up to 420 MB in 4K |
| Flames, smoke, explosions and water jets from the emitter files of the game, and air that shimmers over a fire | |
| Rain, snow, fog, storm and lightning | |
| Light by the hour, from the time of day each map begins at, with street lamps, neon signs and lit windows at night | |
| Animated trees, flags, billboards, doors and gates | |
| Shining paint and glass that mirrors the sky | How strong the original shines was not compared |
| Houses that open when the squad goes in | |

### Vehicles, pathfinding, traffic

| Works | Missing or open |
|---|---|
| Called vehicles drive in where the map says, in the free play through the opening gate of their garage, and leave the map again when sent home | In AUBPlus, which takes that command away, they drive back to where they came in |
| Vehicles find their way, back up to turn round, give way to each other and park | Cars of the traffic never go backwards |
| Cars, ships, trams and trains follow the map, buses and taxis stop for those who wait, trams at their stops | How long a car waits at a blocked crossing before it drives on is a guess |
| Traffic lights, level crossings, making way for blue lights; rails stop all but the vehicles for rough ground | A train blows up a vehicle on its rails, a tram does no harm |
| Turntable ladder, crane, bridge layer and bulldozer | |
| Tow trucks, boats and helicopters, which climb over what is in their way | |
| Doors, headlights, brake lights, indicators and light mast | |
| Station gates and barriers of a map open for whoever drives up to them | |
| Slower on soft ground, and as fast as a mod says: AUBPlus drives faster with its blue lights on | How fast the vehicles of the game itself drive is a guess |

### Persons

| Works | Missing or open |
|---|---|
| Passers-by appear at spawn points, walk the paths of the map, stop at its waiting points, sit on benches, make way for each other and walk round parked vehicles | Only where no side is free somebody still walks through a vehicle |
| Ways round walls and through doors, also inside houses, and round ground the map closes to them | |
| Work with the tool in hand, in the animations of the game; women and children walk their own way, who is hurt falls, who treats kneels down and gets up | How tools lie in the hand was not compared |
| Carrying the hurt on a stretcher, over the shoulder or by the hand | The stretcher vanishes at the door of the ambulance, the game has no animation for loading it |
| Arrests, questioning, stopping and sending off civilians | On a roof they walk round what stands there, but straight and over the edge where they find no way |

### Script API for mods

| Works | Missing or open |
|---|---|
| All 4882 scripts of the game and 42 mods parse; the free play of 46 mod maps ran a minute each without stopping | Of the names that mods call only misspelt ones are left without an effect. That each does just what it does in the game was not compared |
| Commands with their icons, targets, priorities and pointers, and windows of a mod's own that can be clicked and written in | Several of the windows were seen in pictures only, nobody has played with them |
| Several that are selected get the buttons they share; buttons in groups show one for the group | Whether the selection ends after every command is unclear |
| Action lists, triggers, timers, objectives and briefings; things that show another model, such as a broken window | |
| English texts where a mod has no German ones | |
| Fleet, dispatch desks, alarm and radio status of AUBPlus | |
| Loose things fall, tip over, roll and come to lie on each other | They fall through roofs |

### Incidents

| Works | Missing or open |
|---|---|
| Fires that spread by the materials of the game; extinguisher, hose, hydrant, foam and cannon | How fast a fire spreads is a guess |
| Treatment, triage, stretcher and the drive to hospital; who gets no help in time dies and can be brought back for a short while | How fast health goes outside the free play and how often that works are guesses |
| Trapped people, crashes, trees and derailed trams | A blast throws loose things but breaks no walls or windows |
| Hazardous materials with suits and decontamination; walls of houses keep them and a blast out | They get through a door that was broken open, but not through windows |
| Gangsters, marksmen, riots and water cannon; civilians in the line of fire are hit, and a road block cuts the tyres of whoever drives over it | Vehicles that blow up keep their looks |
| Scenes, budget, rating and awards of the campaign | |
| Transport plane the player loads before missions 17, 18 and `d01` to `d03` | What is on board at first is a guess |
| City between the missions: goals, vehicles and courses to buy, missions started from the map of the region | What most courses do is a guess |

### Menus, sound, radio, saving

| Works | Missing or open |
|---|---|
| Main menu of the game with its pages for campaign, mods, saved games, settings and credits; maps load behind it before the click | |
| Windows of the game, drawn from its own files or those of the mod: the control display with orders, tasks or incidents, buying and selling, the town's money, leaving the free play, the map of the region and tips, the line messages run through, commands, crew, vehicle lists, the page with what a vehicle, a person or a tool can do, overview map and the main menu over a game that waits | The rating of a mission has a window of openEM4 in the frame of the game. Where the windows go on a wide screen is a guess |
| Game speed up to three times, and six groups of units; the game waits while the list of vehicles is open | |
| Three levels of difficulty | How much more money the easy one gives is a guess |
| The settings of the game with its four tabs, for the game, the picture, the sound and the name in a game together | The rows for voice control are left out |
| The loading page with the picture of the mission or the mod and a bar that follows what is loaded, also for who joins somebody | |
| The credits of the game, which also end the campaign | The page for the end that the files name has no picture in the Deluxe edition |
| The challenge of the free play, which gets harder with time and ends with the ten best results | How fast it gets harder rests on a guess. No list on the internet |
| Handbook with the help texts of the game for vehicles, persons and tools | Mods bring no texts of their own for it |
| Saved games with a name, a small picture, play time and date, and the last ten without a name | |
| Music, voices, sirens, films and the sounds of a place, from the side they come from | |
| Sounds of fire, tools and buttons | Which sample belongs to what is told by its name |

### Multiplayer, editor

| Works | Missing or open |
|---|---|
| The pages of the game to open a game or join one, for two to four players, with a password if the host wants one, and its waiting room; a running game can be opened and joined too | What is sent is not encrypted |
| Who calls a vehicle commands it and its crew, as in the original; what the map brought obeys everybody | |
| Calling in turns, stars and medals for what is done, a ranking at the end | How long a turn lasts and what each deed counts are guesses |
| Writing to each other with T | Only the host saves and ends a pause |
| A list of the games in the same network, and a notice when somebody has other files of the game or mod than the host | No list of games on the internet, those are joined by address. Nobody has tried it between two computers yet |
| Calling, buying and selling vehicles for the money everybody shares | |
| Finding a host again after the connection broke | It gives up after about three minutes |
| A server that shows nothing itself and waits while nobody is there | The server still needs a graphics card |
| Editor for what stands on a map, the terrain, areas, triggers and paths, who appears and waits where, with undo | |
| Beginning a new map, and editing the floor, also with a picture of your own, lakes and rivers, what burns, where called vehicles come in and leave, the stops of buses and taxis, the cameras, the hour, the weather, the light how a mission is won, lost and scored, and what happens after how many seconds: a fire, an explosion, somebody hurt, something that appears, a message | Anything that depends on what the player does takes a script written by hand |
| Changed maps are saved apart from the game and played from the menu | Whether the original game opens them was not tried |

A game is played together on the same map file. Whoever is in another network needs the port 24004 opened at the router of the host, or a VPN.

## Getting started

Install stable Rust from [rustup.rs](https://rustup.rs), then:

```sh
cargo run --release -p openem4
```

openEM4 finds the game in the libraries of Steam. Otherwise it asks for the folder once, or takes it from `--game <folder>`. It opens the menu with the campaign, the maps and the installed mods.

To open a map without the menu:

```sh
cargo run --release -p openem4 -- --map "C:\Games\Emergency 4\Data\Maps\freeplay.e4m"
cargo run --release -p openem4 -- --map "C:\Games\Emergency 4\Mods\MyMod\Maps\freeplay.e4m" --call rtw,nef
```

Files of the game and of mods are only read. Won missions, settings, saved games and maps of your own are kept in `%LOCALAPPDATA%\openEM4`, on Linux in `~/.local/share/openEM4`.

## Controls

| Input | What it does |
|---|---|
| W, A, S, D, arrow keys, pointer at the edge | Move the camera |
| Mouse wheel, plus and minus on the number pad | Zoom |
| Q, E, or drag with the right or middle button | Turn the camera |
| Left click | Select a vehicle or a person; with Ctrl add it to the selection |
| Right click | Drive or walk there, or do what fits the target |
| Ctrl and a number | Put what is selected in the group of that number |
| Number | Select that group |
| F1, F2, F3, F4 | Open the list of fire engines, police cars, ambulances or technical vehicles |
| Tab | Open and close the control display |
| N | Go to the next vehicle or person of the squad |
| Space, M | Go to the next one that has nothing to do |
| H, 0 on the number pad | Send the selected vehicle back to its base |
| P | Pause |
| 1, 2, 3 on the number pad | Speed of the game |
| Home | Show where the last called vehicle appeared |
| F6 | Open and close the handbook, at the page about what is selected |
| F5, F9 | Save, load the last saved game |
| F8 | Switch between the look of the game and the newer one |
| Click on the overview map | Show that place; a right click sends who is selected there |
| Esc | Open the main menu while the game waits; skip a film |

In the editor:

| Input | What it does |
|---|---|
| Left click | Select an object, or place the one picked from the list |
| Drag what is selected | Move it over the ground |
| Hold and drag | Shape the terrain, or move a point of an area or a path |
| R, Shift+R | Turn it by 15 degrees |
| Page up, page down | Raise and lower it |
| Ctrl+D | Pick another one like it to place |
| Delete | Remove it |
| Ctrl+Z, Ctrl+S | Undo, save |
| Esc, Enter | Stop placing or drawing, then deselect |

## Command line

| Option | What it does |
|---|---|
| `--map <file.e4m>` | Open a map |
| `--game <folder>` | Take the game from there |
| `--call <name,name>` | Start with these vehicles in service |
| `--camera x,y,distance,yaw,pitch` | Start view, angles in degrees |
| `--load`, `--load-file <file.save>` | Take up the last saved game of the map, or a certain one |
| `--challenge` | Play a map of the free play as the challenge |
| `--host <port>` | Let others join the game of `--map` from the start |
| `--players <2 to 4>`, `--title <name>` | For how many players it is, 4 if not given, and what others read of it in their list |
| `--serve` | Have the game of `--map` run for others without showing it, on port 24004 unless `--host` says otherwise |
| `--join <address>`, `--name <name>` | Join the game somebody has running on `--map` under this name. For this and for `--host` the password is taken from the environment variable `OPENEM4_PASSWORD` |
| `--edit` | Change the objects of `--map` and save it as a map of your own |
| `--no-scripts` | Open a map without the scripts of game and mod |
| `--no-intro` | Open the menu without the film before it |
| `--credits` | Open the menu with those who made the game |
| `--through` | Open `--map` from the menu, which shows how far it is. Without other options `--map` does so by itself |
| `--volume <0 to 1>`, `--music <0 to 1>` | How loud everything is, and the music in it |
| `--background` | Open the window without taking the focus, and without sound |
| `--nav-image <file.png>` | Save the grid of obstacles as a picture |
| `--scan <folder> --headless` | List the files of an installation as JSON |

Further tools, each run with `cargo run -p openem4 --bin <name> -- <file>`:

| Tool | What it does |
|---|---|
| `em4-script-run` | Runs a map with its scripts for some seconds without a window and lists the names they miss |
| `em4-e4m-inspect` | Prints header and object counts of a map as JSON, with `--objects` every placement |
| `em4-view` | Shows a model or a prototype |
| `em4-assembly` | Lists the parts of a prototype |
| `em4-texture` | Turns a DDS texture into a PNG |

`em4-script-check` in the crate `em4-script` reads whole folders of scripts and lists what it could not make sense of. `cargo test --workspace` runs the tests.

## Documentation

| Document | What is in it |
|---|---|
| [Status](docs/STATUS.md) | What works, what is missing and what is a guess, area by area |
| [Maps and free play](docs/GAMEPLAY.md) | Incidents, money, pathfinding, traffic, water |
| [Scripts](docs/SCRIPTS.md) | How scripts run and what they find of the game |
| [Formats](docs/FORMATS.md) | The files of the game |
| [Viewer and file tools](docs/VIEWER.md) | Notes on the tools for models and textures |
| [Architecture](docs/ARCHITECTURE.md), [compatibility](docs/COMPATIBILITY.md), [roadmap](docs/ROADMAP.md) | How the parts fit together and where it goes |

## License

MIT. Independent and unofficial. Do not redistribute content of the game.
