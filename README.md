# openEM4

Independent modern 64-bit Rust/wgpu engine project targeting compatibility with Emergency 4 / 911: First Responders content and community mods.

**Status:** early development. This is not yet a playable Emergency 4 replacement. No original copyrighted game files are included.

## Progress

**35 %** of the way to 1.0. Estimated by the work that is left, as of 29 December 2026. The numbers move with the code; [docs/ROADMAP.md](docs/ROADMAP.md) has the milestones.

<img src="docs/progress/35.svg" width="640" alt="">

A map loads and comes alive, the calls of AUBPlus come in, and five kinds of call can be worked to their end: the oil spill, a lightly hurt person, a badly hurt one, who is driven to hospital, a car crash, whose trapped people are cut free, and a small fire, which is put out with an extinguisher or with a hose from the engine. Most fire calls of AUBPlus set up their scene by now, and sixteen of them end: three burning vehicles, whose wreck is covered in foam and towed away, an electric car, whose wreck a crane puts into a skip of water, a garage, a ship container and a clothes container, which have to be cut open first, three roof fires and a house with people inside. Eleven kinds of its road accidents end, among them a crashed truck and a tram that left its rails. There is no game to win yet.

| Area | Progress | |
|---|---|--:|
| Maps, models, textures, water | <img src="docs/progress/80.svg" width="300" alt=""> | **80 %** |
| Vehicles, pathfinding, traffic | <img src="docs/progress/55.svg" width="300" alt=""> | **54 %** |
| Persons | <img src="docs/progress/60.svg" width="300" alt=""> | **61 %** |
| Script API for mods | <img src="docs/progress/55.svg" width="300" alt=""> | **55 %** |
| Incidents: fire, medical, police, technical rescue | <img src="docs/progress/65.svg" width="300" alt=""> | **64 %** |
| Menus, sound, radio, saving | <img src="docs/progress/10.svg" width="300" alt=""> | **10 %** |
| Multiplayer, editor | <img src="docs/progress/00.svg" width="300" alt=""> | **0 %** |

Where each area stands:

<details><summary><b>Maps, models, textures, water</b>, 80 %</summary>

Terrain, objects, water, bridges. A place that burns shows the flames and the smoke its prototype names for it, played from the emitter files of the game: each layer of an effect is a cloud of particles that are born, rise, grow and fade along the curves of the file. While a fire is more than half as hot as it gets it shows the effects of the large fire, below that those of the small one. A hose shows as a grey band from the connector of the engine to the man who holds it. The water he sprays is the effect `waterjet01` of the game and what comes out of an extinguisher is `useextinguish`; both are picked by their names, the data does not say which the game takes. Their particles are aimed: they leave at the nozzle, rise in an arc of a tenth of the way at most and come down at the fire, whatever range the file gives them. An object whose prototype is one of particles (`isparticle` 1, with the emitter where others name their model) shows that emitter where it stands and as it is turned: AUBPlus puts the mist of its extinguisher before the man that way, and the sparks and water clouds placed on a map show too. A layer of an effect either goes on or ends: every explosion, splash and firework in the files has `Type` 0 and every fire, smoke and fountain 1, so a layer of type 0 sends out as many particles as the file allows it, one after the other from its `delay` on, and is over when the last has gone. `StartParticleEffect` runs an effect from its beginning, `StopParticleEffect` ends it, and `PushActionEmitParticles` shows one where somebody stands for as long as it says, as the dust does while oil is bound. The foam carpet of AUBPlus lies under a wreck as the object the mod puts there. A door or a gate stands the way scripts last moved it, from the frames its model brings for that: the station gates of AUBPlus swing up when a vehicle behind them is alarmed, and a garage that was cut open stands open. The model brings the frames of the movement and the milliseconds from each to the next; between two frames every vertex goes in a straight line, and the last frame stays until a script sets another animation. Whether the game repeats an animation that ends as it began, such as a wave, is not known; here all that scripts set run once. What has an animation from the start (`defanim` in its prototype) plays it over and over, also when it is attached to a house: trees and flags move in the wind, wind engines, fans and billboards turn, neon signs blink. The same goes for what moves by bones: the lamp of a lighthouse, a radar, animals, and the persons of the map in their `idle`. `slice` and `open` are left out, they wait for a script to play them once. All objects of one kind on a map move in step, whether they do so in the game has not been compared. The objects of a prototype move out of step in four groups. The drum of a concrete mixer turns and crews shift about while they stand; those that scripts put up move in step by prototype. The alpha of a texture says how much one sees of a surface, unless the prototype has `AlphaReflection` 1: there it says how much the place shines, and the surface is drawn solid with the sky on it: `alpha_spec.dds`, a picture of a mirror ball with clouds and the sun, looked up by where the view is thrown back to. Which picture belongs to the field is taken from its name. With `Reflection` 1, which many vehicles have, the sky of `reflection_spec.dds` shows everywhere, on glass and puddles too, which stay as clear as their alpha says. Nearly all of these vehicles have doors without the field; a door takes the shine of its vehicle. How strong the original shines has not been compared. A house that can be entered is drawn in two parts, its floor with the furniture, and on top what its prototype lists as the ceiling: the outer walls and every storey above. That top part is left out while somebody of the squad stands inside. Particles are there for fire, for the water of a hose or an extinguisher, for objects of particles and for what scripts start, not for weather. A fire counts as burning since the game began, so the puff of smoke it starts with does not show, and a layer that goes on is in full swing at once, whatever its delay says; heat haze is left out, no particle spins, and smoke is not sorted by distance. Nested child parts, shadows and anti-aliasing are missing.

</details>

<details><summary><b>Vehicles, pathfinding, traffic</b>, 54 %</summary>

Call, select, send; they give way and park. Cars, buses and ships follow the map's paths. Scripts find each of them as a vehicle under the name of its spawn point, and one they delete or hide leaves the road. A police officer of AUBPlus calls a tow truck for a parked car: it drives in at the edge of the map, takes the car on its bed under a tarpaulin and drives off the map again. The player's own tow trucks take a car or a wreck with a right click, and what they have loaded comes off behind them. A crane has to be set up first; then it lifts whatever the prototype marks for it within 700 units, holds it in the air and lets it down where the next right click says. The load moves and the arm of the crane does not, and how high and how fast it goes is a guess. The trams and trains of AUBPlus run their lines from one end of the map to the other, without stopping. The doors of vehicles open. Most turn about the hinge their prototype gives, sliding doors and roller shutters play the animation of their model. A person who gets in or out waits until the door for persons is open, and it shuts behind the last one; one who carries a patient takes the door at the rear. Scripts open and shut doors by name, so the compartments, crew doors and tail lifts of AUBPlus open where the mod asks for it. Its prototypes mark hardly any door as one for persons, and those vehicles let people in with the doors shut. A door plays the samples its prototype names as `OpenSound` and `CloseSound`. The base game and AUBPlus leave both empty; of the mods looked at, only FF Zinnowitz and OF Kieslingen fill them in. A door without them shuts with `CarDoorClose.wav` when somebody has boarded by it or a script moved it by its purpose: no file of the base game names that sample, but eleven mods bring their own, three of them cut down to nothing, so the game most likely plays it by itself. Doors that scripts move by name stay quiet, AUBPlus plays samples of its own for them. The number that marks a door was matched to the doors that carry it, and that a door takes a second is a guess. No traffic lights, no turning circle.

</details>

<details><summary><b>Persons</b>, 61 %</summary>

They stand in their pose and walk the map's paths. A crew that scripts put into a vehicle gets out at its doors. A click selects one of them, a right click sends it to a point or into a vehicle, and it walks there and gets in through a door while there is a seat. They walk through each other and through vehicles. One who walks into a house that can be entered or out of it goes by the door that leads outside; the walls between its rooms do not stop anybody. Which house a person is in follows from the floor it stands on. A firefighter of AUBPlus fetches binder and a broom from his vehicle and works on oil with them. A person scripts created stands in the animation they give it, so he is seen at work, with his tool in his hands: spreader, saw, axe, extinguisher, case or rifle, or the model a mod puts there. He also stands and walks the way one does with it. Kneeling down, sitting down or falling happens once and leaves him where it ends. A stretcher team takes up a hurt person, is drawn with the patient on the stretcher and carries it into an ambulance. The patient is up at once, without the animation of lifting. A firefighter has no stretcher: he takes a hurt person over his shoulder, walks and stands in the animations for that, and the one he carries lies over his shoulder in its own. How the two fit together is read off their poses, not watched in the game. Put down, it lies in front of him. A person the map put there is scenery until scripts hurt it, move it or give it an animation; from then on it lies down, walks and is carried like any other. A witness or passer-by the mod sends home walks to the nearest path for persons and along it off the map. An officer of the police arrests somebody with a right click: he goes there, takes hold of the wrist, or fights if the other one does, leads the arrested person behind him and puts it into his car, which takes it off the map. The police always win such a fight, nobody runs away and nobody attacks by himself.

</details>

<details><summary><b>Script API for mods</b>, 55 %</summary>

All 4882 scripts parse and run; a mod's mission sets up its map and fleet and gets its `Update` with every frame. A selected vehicle shows the commands its scripts offer; they run on a click or take a target on the map, and a script can send a vehicle on its way. A script can put a crew into a vehicle, so the alarm of AUBPlus runs to its end: gong, crew, status 3, the drive, status 4. The crew gets out beside the vehicle, and a person a script sends somewhere walks there. What a script tells the player shows at the bottom of the window, and scripts switch a vehicle's blue lights. The dispatch desks of AUBPlus work: a click on a vehicle's picture puts it on the list, and the alarm command sends all on the list to the point clicked. A right click without a button picks the command with the highest priority that takes the target, as the game does. Scripts play samples and ask whether they still sound. Objects have the commands their map gives them, scripts select things and put them on number keys, find what stands near a thing, and add and scale vectors. They give a thing another prototype, turn persons towards a place, keep what a person holds and put it in an animation. They hurt persons and have others treat them, mark a patient as triaged, have a stretcher team lift it and keep the patients a vehicle transports. A variable holds to the end of its function wherever it was declared, as in CINT, which the scripts of AUBPlus count on. A method can answer through its arguments, as `GetRotation` does with the nine numbers of a turn, and a thing wrapped as a vehicle or a person is valid only if it is one. Scripts hide a thing as a step of its list of actions, and a vehicle they delete takes along who sits or lies in it. A thing can burn at the places its prototype names, each as hot as `materials.xml` lets its material get; scripts light them, read and set their temperature and put them out, and the flags of a vehicle's prototype say what it carries: extinguisher, hose, axe, saw, shears, jump pad, road block, flash grenade. `ClearFlag` takes such a thing away again, and `GetBoundingRadiusDistXYToObject` measures from the edge of one thing to the edge of another, each a circle around its model. Scripts find the paths of the map by name, ask for their points and the place nearest to a thing, and set a thing on a path, which it then follows to the end, where it leaves the map. A person takes a hose from an engine and couples it at the nearest of the connectors the engine's prototype names, scripts ask what a hose is coupled to and how many hang on a vehicle, and `EnableAutoTarget` has the holder of a coupled hose fight what burns near him. `Math::RotateVector` turns a vector the way a thing is turned, and `PushActionNOP` keeps a thing where it is and as it is. `GetPrototypeName` gives the name a prototype has inside its file, "Garage 02 a" for `garage02.e4p`, which is what AUBPlus picks the objects of its calls by. `Game::GetFloorHeight` tells how high the terrain lies and `UpdatePlacement` puts a thing on it. `GetResistance` gives what a person withstands of one kind of harm, as its prototype lists it. A prototype says whether a thing is transportable, a vehicle knows whether it is parked, and `PushActionReturnToBase` sends one back to where a script first put it, where it leaves the game. Before water goes on a thing, to put it out or to cool it, the mission is asked through `OnPreAction` and can have the action left out; AUBPlus lays its foam from there. An object stays in the animation `SetAnimation` or `PushActionSwitchAnim` gave it. A part that a prototype marks as an object of its own, such as each piece of the roof of a house that can burn, comes into the world with the object a script creates, under its own name, and follows where the script puts that object. Names count whatever the case of their letters. Scripts ask whether a point lies in water or in a virtual object, by its real outline, and collect what stands in one. In its first minute AUBPlus still asks for 112 names of the game in vain, among them dialogs, and no other callback, for triggers or commands, reaches a mission.

</details>

<details><summary><b>Incidents: fire, medical, police, technical rescue</b>, 64 %</summary>

Incidents are rings with a progress bar that the right vehicles fill. In AUBPlus the mod's own call manager runs beside them: the shift starts, calls come in, and when an alarmed vehicle arrives the mod sets up the scene, for an oil spill a vehicle, the oil and a witness. The oil spill can be worked to its end: a firefighter spreads binder on each patch and sweeps it up, the group leader questions the witness, and the mod reports the call as finished. A hurt person lies down and loses life until it is treated. A paramedic with the emergency case treats a lightly hurt person on the spot, and the mod reports that call as finished too. A badly hurt one he can only keep as it is; the emergency doctor brings it back to full life. For the way to hospital the doctor triages the patient, the second paramedic fetches the stretcher from the ambulance and comes back as a team of two, a right click on the patient has the team take it up, and one on the ambulance loads it. Once its crew is back on board, and the doctor too for a patient in a bad state, the ambulance drives to hospital and the doctor's car follows. There the mod takes the patient in, reports the call as finished and puts a rested crew into a fresh ambulance, which drives back to its station about a minute later. Rubbish bags and camp fires burn until somebody puts them out: a firefighter takes an extinguisher from his engine, a right click on the fire has him walk there and spray it, and when nothing burns any more the mod reports the call as finished. One extinguisher is good for one fire. For more there is the quick attack the group leader of an engine of AUBPlus orders: one firefighter takes a hose and couples it to the engine, the machinist starts the pump, and the man with the hose fights whatever burns within 15 metres of him, or walks to the fire a right click names. While he sprays, the mod counts down the water in the tank. A second hose fills it again: a firefighter couples it to a hydrant, or puts a standpipe on one that lies in the ground, and takes the other end to the engine. The mod then counts 48 or 36 units a second into the tank, and none once the hose is off. Each connector takes one hose. No file marks an object as a hydrant, so it goes by the file name of its prototype, `hydrant01` and the like, which is a guess. Of the 22 fire calls of AUBPlus, 21 set up their scene, and in twelve something burns that the quick attack puts out: rubbish, camp fires, a grill, a patch of forest, a car, a motorbike, a truck, a coach, an excursion boat. For a vehicle fire the mod takes a parked car or one out of the traffic and puts a burning wreck in its place. Sixteen of these calls end, the burning car, the motorbike and the coach among them. A wreck that is out still smokes, and the tow truck does not take it like that. So a firefighter fetches the foam pipe from the engine, couples a hose and keeps it on the wreck; the mod lets a carpet of foam rise under it, and after about a minute the smoke is gone. Then a police officer has the wreck towed, a paramedic sees to the driver if one sits beside it, and the mod reports the call as finished. A burning truck also leaves oil on the road, which has to be swept up. The electric car keeps smoking under foam: a crane lifts its wreck into a skip of water, and with that the call ends. A garage, a ship container and a clothes container mostly just smoke at first. A firefighter fetches the cut-off saw from the engine, a right click on the object has him cut it open, which takes half a minute, and then it burns in the open and is put out like any other fire; these three calls end as well. For a fire in a roof, a shed or an industrial building the mod swaps a house of the map for one whose roof is made of pieces that are objects of their own, and sets one of them on fire. The jet reaches it from the street, and these three calls end as well; the turntable ladder is not needed for it yet. The map says for every person which of the houses that can be entered it stands in, and scripts ask such a house who is inside and whether it opens to the ground. With that the fire in a house with people comes about: the mod takes a shop or a flat with somebody in it, sets it on fire and hurts those inside, and reports the call as finished once the fire is out. Seen from the street most of that fire burns behind walls. Send a firefighter in through the door and the house opens: its outer walls and the storeys above are not drawn while he is inside, and the shop lies open with its shelves, the flames and the people in it. When the last of the squad is out, the house is closed again. That it opens for the squad and for nobody else is an assumption, the original was not watched for it. Whoever is carried out of a house is no longer counted as inside, and one who is put down in a house is. So the people in the burning shop can be fetched: a right click on one who lies there has a firefighter walk in and take it over his shoulder, he carries it out by the door, and a right click on himself lays it down in the street. While the house burns the mod takes health from everybody in it who does not withstand fire; a firefighter does, by his prototype. A fire grows and spreads by what the files say. Every place that can burn has a material and two radii, and `Specs/materials.xml` says of each material how hot it gets, how long that takes, how much heat it takes up before it burns and how much of it it sheds or withstands each second. A place that burns gets to its hottest over that time unless somebody fights it, and it heats the places around it, with its whole temperature inside the inner radius and with less and less up to the outer one. What has taken up enough burns too. So a fire runs along a hedge and from a bush to the tree beside it, and a burning house sets the hedge in front of it alight, but no hedge a house: a house sheds more heat each second than a hedge gives off. Places the files mark as unlinked take no part, a thing that is being cooled takes up no heat, and the mission hears of whatever catches fire. The manual of the editor says what each number means but not how the game adds them up, so how fast a fire spreads here is a guess. A place burns for as many seconds as its material says, or until somebody puts it out. What has burnt out on all its places shows the burnt model its prototype names, a charred trunk where a tree stood, and does not catch fire again; when the model for half burnt down shows is a guess too. A gas bottle or an oil tank blows up instead of catching fire, unless the mission refuses, is a wreck at once and is hot enough for a moment to light what stands around it. Scripts blow things up as well, ask how far something is burnt and hear when a fire is out. Heat hurts whoever stands in it, vehicles and a carrier's shoulder excepted. The material of a person says what it bears, 290 degrees for a civilian and 1500 to 5000 for a firefighter, and a fire hotter than that takes health from it until it falls. An explosion hits everybody within the radius its material names, hardest in the middle. Whoever falls drops the hose and the person he carries, takes no more orders and waits for a paramedic, and the mission hears of it. How fast health goes and how steeply a blast falls off are guesses, and walls hold nothing back. A blast moves and breaks no things yet, a vehicle that blows up keeps its looks, and the smoke of a wreck that is out is not shown. After a crash people sit trapped in the wrecks. A firefighter looks at the car and the mod says how many; then the crew takes out the glass, puts blocks under the car, or the rescue platform in front of a truck or a bus, starts the generator and fetches spreader and cutter. The man with the spreader calls for help, a second one holds on, and after about 80 seconds the person lies beside the car. A crashed car may smoke: an extinguisher ends that, and otherwise it catches fire. When everybody is taken care of, the oil is swept up and the wrecks are towed, the mod reports the call as finished. The parts of a crashed truck need the rescue platform first, then the cut-off saw and foam before a tow truck takes them. A tram that left its rails is put on blocks and boards and lifted back with the rerailing set, for which a generator has to run; after that somebody sends it on, and it drives off along its line. A tree that fell on the road is sawn up piece by piece, and what is cut off is no longer drawn. A branch that hangs in a tree and a cat that sits in one are reached from the basket of the turntable ladder, which the ladder does not carry anybody to yet. A child or a dog stuck in a swing is cut free with the shears. The mod reports all five calls as finished.

</details>

<details><summary><b>Menus, sound, radio, saving</b>, 10 %</summary>

A list of incidents and one of vehicles, each under the name its prototype has. The samples scripts play are heard: the gong, the status tone and the siren of AUBPlus, quieter the farther from the camera. No music, no speech, and vehicles and events of the base game make no sound.

</details>

<details><summary><b>Multiplayer, editor</b>, 0 %</summary>

Not started.

</details>

## Build

Install stable Rust from rustup.rs, then:

```sh
cargo run -p openem4 -- --help
cargo run -p openem4
cargo run -p openem4 -- --scan "C:\Games\Emergency 4" --headless
cargo test --workspace
```

Running the app displays a GPU diagnostic grid. The `--scan` option prints JSON inventory and discovered Mods folders; it does not modify original files.

See [architecture](docs/ARCHITECTURE.md), [compatibility](docs/COMPATIBILITY.md) and [roadmap](docs/ROADMAP.md).

MIT licensed, independent and unofficial. Don't redistribute proprietary game content.

## Maps

```sh
cargo run --release -p openem4 -- --map "C:\Games\Emergency 4\Data\Maps\freeplay.e4m"
cargo run --release -p openem4 -- --map "C:\Games\Emergency 4\Mods\MyMod\Maps\freeplay.e4m" --camera 0,0,8000,30,50
cargo run --release -p openem4 -- --map "C:\Games\Emergency 4\Data\Maps\freeplay.e4m" --call rtw,nef
```

`--map` opens an `.e4m` map with its terrain, its floor texture and the objects placed on it. A map below `Mods/<name>/` takes models and textures from the mod first and from the original `Data` folder second. W, A, S, D or the arrow keys move the camera, the mouse wheel zooms, dragging with the right mouse button or Q and E turns it. `--camera` sets the start view as x, y, distance, yaw and pitch (angles in degrees). The window title shows the frame rate. The console lists every prototype and texture that could not be loaded.

On the map runs a small freeplay loop. The window "Fahrzeug rufen" lists the vehicles under `Units/Vehicles`, the mod's own if it has any, otherwise those of the base game; a click puts one in the middle of the view, and that spot is its station. `--call rtw,nef` starts with vehicles already in service. A left click or the list on the right selects one of your vehicles (a green ring marks it), a right click sends it to that spot. Incidents turn up at the vehicles the map places, up to three at a time, each with a red ring. Each kind needs certain services, a traffic accident for example ambulance and police; the list shows them in red until a vehicle of that service is there, and work only goes on once all are. Which services a vehicle belongs to is read from the abbreviation in its name (RTW, HLF, FuSTW and so on). A vehicle sent to a spot inside the ring works on the incident once it has arrived, also where the only room left to park was outside the ring: one needs 20 seconds, two or three are faster. The list shows the radio status of each vehicle as German services number it: 2 at its station, 3 on the way to an incident, 4 at the incident, 1 free anywhere else. Keys 1 to 3 send the selected vehicle to the incident of that number, H sends it home, space moves the view to it.

Vehicles find their way on a grid of 32 unit cells. A cell is blocked where a model has faces between 25 and 150 units above the ground, where the ground is steep and where there is water. Water is what the map says: a lake has an outline and a level, a river a course, a level and a reach to each side, and the ground below that level is blocked. Bridges are told by their name and carry vehicles; trees block with their trunk only, gates and barriers not at all. `--nav-image grid.png` writes the grid as an image. Your vehicles keep clear of each other. One that finds another in its lane stops; after a second it goes round those that stand, if that is less than 1500 units longer, and after four seconds without a way round it drives through, so that nothing is stuck for good. They park a vehicle's length apart, as close to the goal as the ground allows, and stop before their nose is in a wall or in the car they were sent to.

The wheels of a called vehicle are parts of their own: they roll with the distance driven, and those the prototype marks as steered turn towards the route. Where a prototype marks none, as most of AUBPlus do, the front axle steers. A vehicle still turns on the spot when it stands. While a vehicle is on its way to an incident or at it, its blue lights flash: the lights of type 2 in its prototype, each as the corona texture it names, at the rate and offset it gives. How the game counts that rate is a guess taken from the model viewer, and lights on doors and other children are left out. Children with a name are parts of their own too, so that scripts can switch them. The init command of AUBPlus takes the swap bodies and the loading light off its vehicles this way. The markers it hangs under its ambulances go the same way; for that the command asks for the type of the vehicle, which is read from the prototype. A road under a bridge is cut off, and a vehicle under a roof can be clicked through the roof.

The map brings its own traffic. A spawn point names a path, a list of prototypes and an interval; every interval one of the prototypes appears there and follows the path to its end, at the speed the path gives (taken as metres a second). That covers cars, buses, taxis and the ships of AUBPlus, which float at the level of the water. A car stops behind the one ahead and behind your vehicles, so a vehicle left on a road builds a jam, and of two cars in each other's way at a crossing the earlier one goes. Your vehicles wait for a car in their lane like for each other. There are no traffic lights, cars do not pull over for blue lights, and at most 16 cars of one spawn point are on the road.

Persons have spawn points too. One of the prototypes appears there every interval and walks the path to its end, its legs moving as far as it has come. Persons walk through each other and through vehicles, cars do not stop for them, and those that wait for a bus at the end of their path are gone when they reach it. At most 6 persons of one prototype walk at a time. A spawn point that names no path is not used.

Water is a flat sheet with the picture of its look, mixed with a fixed blue because the pictures are nearly black; it neither moves nor mirrors the sky. Persons, animals and other models with bones that the map places stand in the first frame of the animation their prototype names, or in their bind pose; nothing moves them, and vehicles drive through them. Particle effects are not drawn, and only the direct child parts of a prototype are attached. Game files are only read.

`--background` opens the window without taking the focus from the window in use. A test can then run beside other work: messages posted to the window reach it without focus, and it can be read while other windows cover it.

`cargo run -p openem4 --bin em4-e4m-inspect -- <file.e4m>` prints the header and object counts as JSON; `--objects` adds every placement.

## Scripts

The crate `em4-script` reads the scripts of the game and of mods into a tree and runs them. They are written in the part of C++ that the game's interpreter takes: classes (which the game's own scripts call `object`), namespaces, enumerations and statements outside of functions, but no templates and no preprocessor.

    cargo run --release -p em4-script --bin em4-script-check -- "<game>/Data/Scripts" "<game>/Mods"

lists every place it could not make sense of. Of the 4882 scripts of the base game and 42 installed mods it reads all; 425 places are passed over, nearly all of them mistakes that mods copy from each other. The game reads a statement only when it runs it, so scripts ship with lines that never could run, and the parser does the same: such a statement fails when it is reached, and the rest of the function is kept. AUBPlus has one in the branch for its rescue dogs, `if (list.GetNumObjects(); == 0)`, in a function every alarm goes through. A few slips that the game does accept are read as it reads them, among them `< =` for `<=`, a closing bracket too many after a condition, `Object` for `object` and `new` as the name of a variable.

Scripts of AUBPlus start with a short binary header, which is skipped. The game's 24 `.pscript` files and some mods' scripts are packed and cannot be read.

The interpreter (`em4_script::interp`) keeps a script's variables, classes and namespaces, creates the objects it declares, among them its commands, and runs what stands outside of functions. Everything the game offers, such as `Game::GetTime` or the methods of a vehicle, comes from a `Host`, which the caller writes. Where the host does not know a name, the script goes on with nothing in its place and the name is kept. With `--run` the check tool loads every script into a host that knows nothing and lists these names, the most wanted first: all 4882 scripts load, they create 24888 objects and ask for 165 names of the game while doing so.

The application offers scripts a first part of the game (`apps/openem4/src/scripts.rs`): the objects of the map with their names, prototypes, positions, commands and parts, the virtual objects, the texts of the language files, new vehicles, the selection, and for every object a number scripts keep with it, switches for its commands and a list of actions (wait, run a command, delete). The commands are those of the game and of the mod, the mission script is found by the name of the map. The time of day is a clock that scripts read and set (`Game::GetTime`, `Game::SetTime`): it starts at noon and stands still unless a script moves it on, as AUBPlus does every second.

    cargo run --release -p openem4 --bin em4-script-run -- "<game>/Mods/<mod>/Maps/freeplay.e4m" 30

loads a map with its scripts, lets them run for that many seconds without a window and prints what they logged, created, moved and deleted, and which names of the game they still miss. On the freeplay map of AUBPlus the mission sets up the map, spawns the 69 vehicles of the fleet one by one and its init command puts each at its station.

The window runs the scripts of a map as well, unless it is started with `--no-scripts`. Objects the mission hides at the start are neither drawn nor in the way. The files of a vehicle that scripts create, or that joins the traffic, are read on a second thread, and it appears once they are there, so that the picture goes on while AUBPlus sets up its fleet; what a script sends off before that drives when it has appeared. A vehicle that scripts create joins the list of vehicles while it can be seen, stands where the script puts it and takes that place as its station, so the fleet of AUBPlus waits in its halls after about a minute and can be sent out like a called vehicle. A vehicle the mod finds no station for stays where it was created, so its helicopters stand on the road. The models of vehicles that scripts delete again stay in memory. The mission's `Update` runs with every frame and can ask which vehicle is selected; what it does to dialogs is not shown, and triggers, commands and the other callbacks do not reach it yet. The turn a script gives a vehicle is read as a turn about the upright axis only.

A selected vehicle lists the commands scripts offer it, under its row in the list of vehicles: those its prototype or a script gave it, that are switched on, that have a picture and whose `CheckPossible` agrees. The picture is the icon the script sets, or for the game's own commands such as `EmptyCar` and `MoveTo` the file in `UI/Game/Icons/Commands` that is named like the command. Commands without a picture only mark what a vehicle carries and stay hidden. A command restricted to `RESTRICT_SELFEXECUTE` runs on a click, so `VCmdAutoSirenOff` of AUBPlus gives way to `VCmdAutoSirenOn`. The others wait for a target: a click on the button, then a right click on the map. The script's `CheckTarget` decides whether it takes what was clicked, the ground or another vehicle, and a line in the window says so if it does not. The ground is a thing of the kind `ACTOR_FLOOR` to scripts, `Game::GetCommandPos` is the point that was clicked, and `Commands::CheckMoveConditions` lets a vehicle go to any point on the ground and nowhere else. The buttons show these pictures, of which the files hold 46 by 35 pixels in the corner of a square of 64. The name of the command is in the hover text, since the texts of commands are not read yet.

`PushActionMove` hands the drive to the window: the vehicle looks for its way as after a right click, and the action list of the script goes on once it stands, or at once if there is no way. A script that starts a new list stops the drive. With this the alarm command of AUBPlus starts: it rings the gong, names the vehicle on the radio and switches its commands, then creates its crew and waits until all are aboard.

A vehicle keeps its passengers for scripts: `AddPassenger`, `GetNumPassengers`, `GetPassengers` and `GetEnteredCarID` answer, and `PushActionEnterCar` and `PushActionLeaveCar` put a person in or out at once; the walk to the vehicle is a `PushActionMove` of its own. That is enough for AUBPlus to man a vehicle, report status 3, run its siren command, drive to the clicked point and report status 4. A person that scripts created is drawn in its standing pose wherever it is outside of a vehicle. Whoever leaves a vehicle stands on its right side, one beside the other, since the doors of the model are not read yet; with `EmptyCar` the crew of AUBPlus gets out this way. Names of commands are compared without case, as the game does: AUBPlus registers `VCmdSiren` and calls it as `VcmdSiren`.

A person of scripts can be selected with a click like a vehicle and then shows the commands of its own scripts. A right click on the ground sends it there, a right click on a vehicle lets it get in: with the `EnterCar` of the scripts where they have one, otherwise at the side of the vehicle and without asking for a seat. `PushActionMove` of a person works the same way: it walks at 70 units a second in the poses of its walk, the action list of the script goes on when it has arrived, and a new list stops it. Persons use the grid of the vehicles for their way and the straight line where that has none, so they do not enter houses.

AUBPlus alarms from dispatch desks: four vehicles without a place on the map, all named `FOXAZ`, one for each station. `Game::GetGameObjectsWithPrefix` gives each desk the vehicles of its station, and the desk then offers a command with the picture of each, `FOXA_1_KDOW_1` and so on. A click on one puts that vehicle on the list of the desk; `VCmdAlarmSelected` and a right click on the map send the listed vehicles there. In the list of vehicles the desks are numbered, `FOXAZ`, `FOXAZ (2)`, and the list scrolls to whatever is selected.

A right click without a button means what it means in the game: of the commands of the selected vehicle or person that take a target, the one with the highest `SetPriority` whose `SetValidTargets` names the kind of thing clicked and whose `CheckTarget` agrees. Of two with the same priority the one a script gave last counts, so a man with a cutter in his hand cuts; that rule is a guess. A vehicle of AUBPlus in its station is alarmed by a right click on the road (`VCmdAlarm`), a manned one drives on with the mod's `MoveTo`, a desk sends its list (`VCmdAlarmSelected`, priority 203), and a person walks with `MoveTo`. If no command takes the target, the window does what it did before: drive there, walk there, or get into the vehicle clicked. `EnterCar` of AUBPlus takes a person into a vehicle. The prototype says how many it seats (`NumPassengers`, 2 for the command car, and `NumTransports`), `GetFreePassengers` is what is left of that, and `GetChildPosition` gives the door the script picks, `POS_D1` to `POS_D4`, turned with the vehicle. The person walks there, waits a second and sits inside; a vehicle without such parts is entered at its middle. `EmptyCar` puts each of the crew at its door, and `Game::FindFreePosition` moves it aside if somebody stands there already, so the six of a fire engine stand on both sides of it. Nothing takes damage yet, so every vehicle has its full energy, and nobody holds equipment. `IsChildEnabled` and `HasChild` ask the prototype whether a vehicle has the part, so `FOXGetRetp` takes only vehicles that carry one. The keys held count as well: scripts see both Ctrl and both Shift keys, and Alt as their priority key, which is a guess. With the left Ctrl key a patrol of AUBPlus is offered the tow truck, and commands set their priority anew by the keys at every click.

These commands are set up by a helper: the constructor of each calls `AlarmHelper::Init(name)`, a method of another class, without an object. CINT runs such a call on the object it comes from, so the `SetRestrictions` in it marks the command that called. The interpreter does the same when the helper has no fields of its own or is a base of the calling object, and inside the helper its own methods come first. A helper with fields keeps its one object. Script calls may nest 200 deep before they are stopped; the Windows builds get a main stack of 16 MB for that (`.cargo/config.toml`), since 1 MB does not hold them.

What a script shows with `Game::ShowHelpTextWindow` appears at the bottom of the window for eight seconds, the last four lines at most. AUBPlus reports every change of a vehicle's status this way, `FW AUB 01-KDOW-01 // Status 3`. It builds the radio name by cutting the vehicle's name up character by character, so a text is a buffer to scripts: `&name[17]` is the text from there on, `name[4] = 0` ends it there, and `strncmp` compares the first characters. `EnableBlueLights` switches the beacons of a vehicle on and off, which the alarm of AUBPlus does through its command `VCmdBlue`. A vehicle that scripts create starts with them on, as in the game: AUBPlus ends the set-up of each vehicle with that command to switch them off.

Scripts play samples: `Audio::PlaySample` for one that is heard everywhere, `Audio::PlaySample3D` for one at a place, repeated if the script says so. Both hand out a number, which `Audio::StopSample`, `Audio::IsPlaying`, `Audio::UpdatePos` and `Audio::SetVolume` take; `AttachSound` makes a sample move with a thing. A sample that does not repeat ends after the length its file gives, so `IsPlaying` answers the same with and without a window, and a file that is missing never plays. The window plays wave and Ogg Vorbis files through `rodio`. A sample at a place is at full volume within 2000 units of the camera, fades from there and is silent beyond 16000; it is not panned left or right. `--volume 0.5` halves everything, `--volume 0` is silent. The alarm of AUBPlus now sounds: the gong of the station (`GongWache1.wav`), the tone with every change of status, and the siren, `Audio/FX/Car Sounds/<prototype>/siren.wav` on repeat. A helper object keeps the siren going: every two seconds it asks whether the vehicle still drives (`IsMoving`, `IsCurrentAction("EActionFindPath")`, `GetNumActions`) and stops the sample when it does not, so the siren ends within two seconds of the arrival. The mod sets the status of every vehicle while it builds its fleet, which is 70 tones in the first seconds. `Audio::SetMusicLevel` and `Audio::PlaySoundtrack` are not there yet.

A map gives objects commands of their own, on top of those of their prototype. On the freeplay map of AUBPlus the object `toggle` has `FOXCM_Schicht`, which starts the shift. The mod selects that object once its fleet stands (`Select`), so its buttons show without a click. It is not drawn, and neither are the dispatch desks the mod hides; such things are selected by scripts or with the number key a script put them on (`Game::AddToGroup`, 4 and 5 in AUBPlus). With the shift begun, the call manager of the mod picks calls. It keeps the scene of a call hidden until a vehicle it alarmed stands within reach (`GetObjectsInRange`) and then shows it: for the oil spill `FCM_105` a car, the oil and a witness, who looks like one of the map's civilians (`PersonList(ROLE_CIVILIAN)`). A vehicle without a type, such as that car, is drawn but is not the player's: the list leaves it out and a click does not select it. What scripts say with `Mission::PlayHint` and `Game::ShowEvent` shows at the bottom like the help texts. Flags (`SetFlag`, `ClearFlag`, `IsFlagSet`) are kept by their names. Objects that scripts create are drawn where the script puts them, up to 64 of one prototype at a time. Many of them have no model and are only there to run commands. The spoken comments (`Mission::PlayComment`, `.mpg` files) are not played.

The oil spill of AUBPlus can be worked to its end. The crew gets out (`EmptyCar`). A firefighter takes `GetBindemittel` to the vehicle, walks to its equipment door and comes back with the command `UseBindemittel`, which a right click on a patch of oil then means. He walks to the patch, the mod waits ten seconds (`PushActionEmitParticles` shows no particles but takes its time) and gives the patch the prototype of bound oil (`ChangePrototype`), which the window draws in place of the old one. One load of binder lasts for three patches. With the broom (`GetBesen`, `UseBesen`) a bound patch is deleted. When all patches are gone and the group leader has questioned the witness (`AskPerson`), the mod says "Einsatz abgeschlossen". A right click also hits a person, or an object of scripts within 2.5 m of the point where the click meets the ground, and no longer a vehicle below the ground: the mod keeps a marker vehicle 500 units under each patch, and a vehicle a script took off the ground (`SetPlacementNone`) now stays at the height the script gives it.

The scripts of the mod rely on three answers of the game, which are given like this. A thing has a part only if its prototype has it and no script switched it off: the mod switches a part on and then asks `HasChild` to learn whether it exists. `System::GetEnvString("s_language")` is `de`, so the messages of the mod are German texts and no longer bare keys. A thing that is no person answers `GetRole` as a civilian does: the mod asks the vehicle of the scene for its role too and ends the call only if the answer is civilian or animal. What the game answers there has not been observed. The `Role` in the prototype of a person says what it is: 1 a civilian, 2 one of the services, 3 a gangster and 5 an animal. That 4 is one who drowns follows from the gap.

The wrecks of a crash are vehicles scripts create, and the tow truck takes only what is parked. So a civil car that scripts create counts as parked until it is given a path, and a vehicle of the services does not. `SetSmoking` has a car smoke with the emitter `SmokeAccidentCar`; it burns after the seconds of `SetSmokeLevelDuration`, or after 30, which is a guess like the place the smoke comes from. `Game::FindFreePosition` looks for room beside vehicles too, by the outline of their models, so nobody who is freed lies in the wreck.

A virtual object of a map is more than a box: its record holds an outline, a height and the kind of ground it stands for, such as `Barricade`, `Deep Water`, `Rails` or `No vehicles`. That was checked on 1485 of them, on the 28 maps of the base game and the freeplay map of AUBPlus; 5 have no points. `IsInsideVirtualObject`, `IsCollidingWithVirtualObject` and `Game::CollectObstaclesOnVirtualObject` go by outline and height; a thing counts as inside once its middle is. The kind of ground is read and not used yet. `Game::IsWater` is true where a water of the map lies over the ground, at any height, since the scripts of the base game rule out bridges themselves; what its second argument switches is not known.

The game compares names without regard to capitals. Its own missions show it: they ask for `injured`, `hacker` and `ice01` where the maps have `Injured`, `Hacker` and `Ice01`. `OF_CUTABLE`, what a chainsaw takes, is bit 9 of the flags of a prototype: bushes, hedges and trees have it, and AUBPlus added it to the one log its saw is meant for.

What a person holds hangs on the bone `hand_r` of its skeleton and moves with it. `SetEquipment` and `PushActionGetEquipment` choose the model by the name of the equipment (`EQUIP_SHEARS` is `Equipment/jawsoflife.v3o`), and `PlaceObjectInRightHand` puts another one there. Nothing in the data says which model and which pose go with which equipment. The poses are those the scripts of AUBPlus pair with it, and how a tool lies in the hand was found by drawing every tool in its poses: most hang upright at their grip while the arm hangs down, weapons and signs lie in the hand as they are, and extinguisher, chainsaw and axe reach over to the left hand. None of this was compared with the game. A coupled hose leaves its nozzle in the hand. Whoever is hurt or under arrest has empty hands. AUBPlus gives its jackhammer a picture that cannot be seen, because it uses that equipment for the pose alone.

A person stands in the animation a script gives it: `SetAnimation` at once, `PushActionSwitchAnim` when its turn in the list of actions comes, and `SetIdleAnimation` names the one it has while no other is set. The poses come from the model's own `.vmo` file or from `Models/Persons/adult_anim.vmo`, which has 187 animations for all grown persons; a cycle is drawn with 20 poses a second, 60 at most. `Specs/animationinfo.xml` gives each animation a mode. Those of mode 0 play once and stay at their last pose, those of mode 1 repeat until a script sets another; that the modes mean this is read off the lists, falling and sitting down being in the first. A walk ends either. One that an action began also ends when the person has no action left: the firefighter of AUBPlus who spreads binder is in `usesaw` for the ten seconds that takes, and the mod never takes him out of it. What the game does at that point has not been observed. Only persons that scripts created are drawn this way: the persons the map places keep still. Doors and gates move by the frames in their own model, which scripts set off by the same call.

Persons can be hurt. `Injure` lays a person down (`layingwounded01`), and from then on it loses each second what `SetInjuredLifeDrain` says of its life (`GetLife`, `SetLife`), down to nothing. `Kill` makes it dead, which to scripts is something else than hurt (`IsInjured`, `IsDead`). `PushActionHeal` has one person treat another (`treatinjured1`, `IsBeingHealed`): the life comes back by 25 a second up to 1000, and a patient that is whole again stays down and loses no more. With the third argument set, as the scripts of AUBPlus use it, the life only stops running out for as long as the helper stays. The 25 is a guess, and nobody dies of waiting yet. `Hurt` takes from the health instead, less what the person withstands of that kind of harm (`GetResistance`, `SetResistance`, otherwise its prototype), and one without any health left lies down as with `Injure`. One who falls in a fire loses no life by itself, that takes a script.

`PushActionArrest` puts a person under arrest in 2 seconds, or in 5 with the argument for a fight. One further away than 90 units is walked to first, up to 20 times if it moves on. Both are in the poses the game has for this (`arrest`, `arrestidle`, `fistfight`, `fistfightpol`). From then on the two are linked (`IsLinkedWithPerson`, `GetArrested`, `GetArrestedID`), the arrested person follows 45 units behind and does not walk by itself. `PushActionPutInCar` puts it into a vehicle, where it takes one of the places for transport, `PushActionRelease` lets it go, and it is also free when the officer is hurt. A mission hears `EActionArrestPerson` before and `EActionLinkPerson` and `EActionPutInCar` after. Times, distances and the place behind the officer are guesses; the last follows from the arm the pose holds out. `SetBehaviour` and `SetFleeing` are remembered for `GetBehaviour` and `IsFleeing`, and nobody acts by them.

The medical calls of AUBPlus build on this. One of the two paramedics of an ambulance gets out with the emergency case and the command `heal`, which a right click on the victim means. A lightly hurt person sits (`sit02`, command `FOXCMINJURED`), is treated for 20 to 40 seconds, and the mod ends the call. A badly hurt one the paramedic can only hold, and the mod says "Kann Person nicht transportfähig machen!"; the emergency doctor of the NEF takes over and heals it. After that the game has the person carried to the ambulance and driven to hospital. That part is missing, so such a call stays open.

## Format inspection (v0.2 research)

```
cargo run -p openem4 --bin em4-inspect -- "C:\\Games\\Emergency 4\\Mods\\MyMod\\Models\\truck.v3o"
```

This currently identifies packed/text V3O candidates, opaque E4P/E4M files and DDS headers; geometry decoding and model rendering are not yet implemented. See `docs/FORMATS.md`.

## DDS texture preview

`cargo run -p openem4 --bin em4-texture -- "C:\\path\\texture.dds" preview.png`

Supports DXT1, DXT3 and DXT5 (first mip); see `docs/FORMATS.md`. Packed V3O mesh parsing is still research work.

## 3D V3O viewer (experimental)

```powershell
cargo run -p openem4 --bin em4-view -- "C:\\Program Files (x86)\\Steam\\steamapps\\common\\EMERGENCY 4 Deluxe\\Data\\Models\\Vehicles\\TEC\\asf.V3O"
```

Mouse controls: **left-drag** orbit, **right-drag** pan, **wheel** zoom, **R** reset. This loads supported packed V3O geometry and renders shaded, untextured triangles with a depth buffer. Material textures, normal correctness, UV scaling, orientation and full model compatibility still require verification. The original file is only read; never changed.

## Textured V3O viewer (experimental)

The existing `em4-view` command now looks for referenced textures alongside the V3O file (case-insensitive filenames), decodes supported DXT1/DXT3/DXT5 DDS files on the CPU, uploads RGBA textures to wgpu, and draws triangles in surface-specific batches. A checkerboard substitutes for missing or unsupported textures; messages are printed to stderr. Alpha blending is enabled for texture transparency, but sorting/cutout rules have not yet been implemented, so transparent geometry can render imperfectly. TGA and other formats are not yet enabled by the current image decoder configuration.

```powershell
cargo run -p openem4 --bin em4-view -- "C:\\Program Files (x86)\\Steam\\steamapps\\common\\EMERGENCY 4 Deluxe\\Data\\Models\\Vehicles\\TEC\\asf.V3O"
```

UV direction and scale are still experimental pending comparison with the original EM4 editor. The source commit has not been independently compiled or GPU-tested.

## Viewer orientation and normal debug

The viewer now converts V3O positions and normals from an assumed EM4 Z-up axis layout into the Y-up rendering convention (`x, z, -y`). Test against several models to verify handedness and orientation. **W** switches between textured output and normal-vector visualization; **R** resets the camera. Existing orbit/pan/zoom controls remain unchanged. This is a normals diagnostic, not a true wireframe rasterization mode. Alpha blending is still basic and transparent meshes may display sorting artifacts.

## Viewer and prototype research update

The V3O viewer now uses directional plus ambient lighting and a flat ground reference just below the model. Press **G** to toggle the ground; **W** visualises normals; **R** resets the camera. Shadows and advanced transparency sorting are not implemented yet.

To inspect an E4P prototype without changing the source:

```powershell
cargo run -p openem4 --bin em4-e4p-inspect -- "C:\\path\\to\\vehicle.e4p"
```

This research CLI checks whether the file is readable text and lists candidate V3O/E4P path references. It does not yet parse binary prototypes, wheel placement, commands, or vehicle hierarchy. Do not assume it can reconstruct the full vehicle.

## Prototype-based vehicle assembly (experimental)

Use the existing viewer with an `.e4p` path:

```powershell
cargo run -p openem4 --bin em4-view -- "C:\\Program Files (x86)\\Steam\\steamapps\\common\\EMERGENCY 4 Deluxe\\Data\\Prototypes\\Vehicles\\TEC\\asf.e4p"
```

Or inspect attachment references and positions as JSON:

```powershell
cargo run -p openem4 --bin em4-assembly -- "C:\\Program Files (x86)\\Steam\\steamapps\\common\\EMERGENCY 4 Deluxe\\Data\\Prototypes\\Vehicles\\TEC\\asf.e4p"
```

This is an experimental **first assembly pass**: reads the body `ModelName`, locates positioned wheel/door `Filename` records and their `PosX/PosY/PosZ/Rotation` fields, and resolves related child prototypes and V3O assets underneath the game `Data` directory. Geometry is combined in a shared mesh before rendering. Missing components are reported.

Limits: transform units and rotation conventions are provisional; child material texture directories may differ, and this stage does not implement door animation, wheel steering, lights, physics, nested children or a complete E4P parser. The original assets are not modified.

## E4P attachment diagnostics

The prototype viewer now prints every attachment's original coordinates and rotation matrix to the console. Child textures are loaded relative to each child V3O's directory, rather than the body-model directory.

Compare the default rotation convention against the experimental transposed convention:

```powershell
cargo run -p openem4 --bin em4-view -- "C:\\Program Files (x86)\\Steam\\steamapps\\common\\EMERGENCY 4 Deluxe\\Data\\Prototypes\\Vehicles\\TEC\\asf.e4p" --transpose-attachment-rotation
```

The flag alters only the child attachment rotation, not the main vehicle geometry. It is a diagnostic comparison, not a confirmed Emergency 4 matrix convention. For unchanged transforms, omit the flag. Both paths read original game data without writing to it.

**Still pending:** GPU attachment-point gizmos, animation, full wheel rig, and verified local transform composition. Wrong wheel placements require screenshots/console diagnostics.

## ASF wheel-placement scale correction

The original ASF E4P wheel positions use offsets approximately X=+98/+96 for one axle and X=-58/-56 for the other (Y around +/-40, Z around 21). The previous viewer erroneously divided E4P attachment translations by 100 while V3O vertex coordinates were already converted into the viewer's working units. The assembler now preserves the E4P offsets directly. This is based on the ASF model and needs visual confirmation with other prototypes. The `--transpose-attachment-rotation` comparison option remains available for rotation diagnostics.

## Texture filtering improvements

The V3O viewer now builds a complete CPU mipmap pyramid from decoded vehicle textures and enables trilinear filtering. These mipmaps are in GPU memory only; original game DDS files are never changed. Future automatic 2×/4× texture enhancement (including optional AI super-resolution) is in `docs/ROADMAP.md` and **is not yet implemented**.

Rebuild and open the usual `asf.e4p` with `em4-view` to compare distant body/wheel texture aliasing.

## Opaque and transparent material passes

The model viewer now classifies a material as transparent when any decoded texture pixel has alpha below 250. It renders fully opaque surfaces first with depth writes, then draws transparent surfaces with alpha blending and depth writes disabled. This is an initial material heuristic, **not** a verified EM4 surface-mode implementation. Transparency is not yet distance-sorted, and cutout geometry may require alpha-test treatment; visually incorrect windows or wheels should be reported.

**Confirmed future texture enhancement:** 4× spatial upscaling, optional/off switch, and a derived-texture cache outside Emergency 4's installation. The original textures will remain unchanged. The enhancement pipeline and cache are planned, not yet implemented.

## Material rendering refinement

The V3O/E4P viewer now uses three material paths based on decoded DDS alpha:
- **Opaque:** alpha >= 250 everywhere, normal depth writes.
- **Cutout:** alpha values clustered near zero or full coverage; shader discards texels below 0.5 and writes depth for surviving pixels.
- **Blended:** intermediate alpha; depth tests enabled but depth writes disabled, with surface batches ordered back-to-front by approximate camera distance.

Each surface classification is printed at startup to help diagnose wheels or windows. The heuristic does not yet decode EM4-specific material flags, and sorting by surface centre is approximate (overlapping triangles inside one surface can still render incorrectly). Wheel coloration could also be a missing/incorrect child texture, so check console messages before treating it as an alpha problem.

**Test:** `cargo run -p openem4 --bin em4-view -- "C:\\Program Files (x86)\\Steam\\steamapps\\common\\EMERGENCY 4 Deluxe\\Data\\Prototypes\\Vehicles\\TEC\\asf.e4p"`

This update has not been independently compiled or visually validated.

## Lighting and material diagnostics

Vehicle materials now use a directional key light, subtle opposite-side fill and hemispherical ambient illumination. The viewer also logs per-surface texture path, dimensions, material class and minimum/maximum alpha values. Use those logs to diagnose missing wheel textures or unexpectedly transparent materials. This change does not modify original DDS assets. It is not physically based rendering, and original Emergency 4 material flags still require decoding. Build and appearance must be verified locally.

## Experimental vehicle light controls

The V3O/E4P viewer now has a **light state and timing foundation**: H toggles headlights, B toggles brake lights, L and K toggle left/right indicators, and E toggles emergency beacon state. A timer computes indicator and beacon blink phases, and the viewer redraws while timed states are active. These are diagnostic control states only: **no light meshes, emissive surface selection, beams, colored flashing points, or authentic E4P lighting data have been implemented yet**. Console messages confirm toggles. Vehicle geometry and its original textures remain unchanged.

## Visible vehicle-light preview

The V3O viewer now draws **temporary colored diagnostic quads** when vehicle light states are enabled: `E` alternates red/blue markers, `H` shows two white headlight previews, `B` shows rear red brake previews, and `L`/`K` flash amber turn markers. Positions are estimated from the assembled mesh's bounding box, **not parsed from E4P light definitions**. These are unlit/glow-color preview geometry, not actual bloom, point lights or headlight projections, and might be obscured by body geometry. The original mesh and DDS files are unchanged. The marker positions must be replaced with real prototype-driven emitters. The code has not been independently built or visually verified.

## E4P original vehicle light definitions (experimental)

The viewer now reads light point sets directly from the original vehicle `.e4p`. The binary decoder also extracts each light's `coronatex`, `flashfreq`, `flashoffs`, `coronasize`, `lighttype` and `color`. Approximate bounding-box markers are removed. Markers are placed at the mean of each decoded light's point set, converted from EM4 Z-up coordinates to viewer Y-up. Console output lists every recovered light.

Important limitations: this is the first experimental decoder for the observed ASF binary E4P layout, **not a verified complete light definition interpreter**. The markers are still plain coloured quads, not actual textured coronas or lights. The type-to-control mapping uses corona texture filenames as a heuristic; full brake/indicator/headlight categorisation, source colour, polygon orientation, intensity and original game flashing semantics need validation. No original assets are modified. Testing must confirm E4P records decode correctly in the Windows build.

## Source-defined E4P light polygons (ASF correction)

The original ASF file contains 17 binary `light` records with point lists. Some represent a polygon spanning multiple positions, **not** a single emitter centred at the arithmetic mean. The preview now triangulates each recorded list (or draws a small marker for a single point), preserving the recorded coordinates. The prior centroid-based preview could put a floating light in the wrong location.

This is a diagnostic geometry pass. It still does not reproduce the engine's original light texture mapping, corona billboarding, per-light colour/intensity, material flags or complete flash modes. Some recorded polygons can be coplanar with vehicle geometry and hidden by the depth test; source point data should be inspected in console output before assuming a missing light.

## Light-point diagnostic correction

The E4P viewer now shows a small separate marker at **every** parsed light point instead of connecting points into filled red/blue polygons. The light parser also uses a shorter bounded scan and stops at additional prototype section keys to reduce accidentally combining unrelated records. This remains a diagnostic, not confirmed original-game corona rendering; marker positions need validation against source files. The repository update has not been locally compiled.

## E4P light anchor correction

The ASF binary E4P stores a separate `offset` vector (UTF-16 string such as `163, -47, 30`) in each light record. Previous diagnostics incorrectly used `points` as model-space locations, producing distant floating markers. The decoder now extracts the offset into `Light.position` and the viewer renders one marker at that anchor, preserving local polygon points for later corona/area-light geometry decoding. Light entries with no valid offset are not rendered. Full E4P hierarchy transforms, corona visuals and behaviour are not yet validated. Original assets remain read-only.

## Camera-facing, scaled corona previews

The E4P light preview now uses each decoded `offset` anchor with the corresponding `coronasize` (bounded for safety), rather than a fixed-size square. Preview coronas rotate to face the camera and use a soft radial alpha gradient and alpha blending. The existing E4P flash frequency/offset logic and E/H/B/L/K controls remain. This is **procedural corona rendering**, not yet sampling the game's actual `coronatex` TGA texture. Real corona texture loading, light-type mapping, correct per-light orientation and bloom remain future work. Original Emergency 4 files are never modified.

## Original Emergency 4 corona texture sampling

The viewer now looks up each E4P `coronatex` file (including legacy `.tga` files) under the original game's `Data` directory, decodes it with the Image TGA loader, and binds a separate alpha-blended sprite material for each light. Coronas retain their decoded E4P `offset`, `coronasize`, flash frequency and flash offset, and face the camera. Missing/unsupported textures use an in-memory soft radial fallback and report a warning. The original files are never altered. Light category controls remain heuristic, real bloom and precise EM4 light-type semantics are not implemented, and the game Data tree lookup is presently bounded but may be slow on large mod installations. The changes have not been independently compiled or visually tested.

## Corona visibility regression fix

After original TGA support was introduced, emergency-light sprites could disappear because some legacy images have unusable alpha channels or light quads fail the depth test. The viewer now recovers alpha from RGB brightness **only** when the decoded alpha is uniform, applies an additional soft radial falloff, and renders light billboards without depth rejection so source-defined offsets remain visible. This is a deliberate temporary preview trade-off: a light may appear through solid vehicle geometry. Proper occlusion will require source-specific light semantics. Console logs report original TGA loads or procedural fallbacks. This commit does **not** yet include accurate original flash-pattern interpretation, bloom, or a persistent on-disk corona cache. Original data remains unchanged.

## Corona depth comparison and texture lookup reuse

Press **O** in `em4-view` to toggle corona depth occlusion. Default remains **off**, matching the previously visible emergency light previews. With occlusion on, light sprites depth-test against the truck and may disappear if an E4P offset is inside geometry; turn it off to diagnose. Original `coronatex` filename lookups are now reused per prototype by case-insensitive texture name to avoid repeatedly scanning the Data tree for the same file. This is an in-process lookup cache, **not** the future persistent upscaled texture cache. Full EM4 flash patterns, lighting types and bloom remain pending.

## Per-light E4P flash phase — initial behaviour pass

Each light now evaluates its own recorded `flashfreq` and `flashoffs`, using a reusable, tested flash-phase helper. Red/blue corona lights are controlled by the emergency beacon key `E`; the `B` brake key no longer wrongly activates all red emergency beacons. Headlights and amber indicators retain their preview controls. The visual flash interpretation is still **provisional**: the original E4P light-type enum and flash frequency units are not yet fully verified, and categorisation still uses corona filenames. A follow-up pass must decode explicit light types, duration/duty cycle, vehicle-specific groups, and indicator left/right membership without guessing from colours. The update has not yet been independently compiled on Windows.

## Loading Emergency 4 mods

The prototype viewer supports both base-game `Data/Prototypes/...` and installed mods under `Mods/<mod name>/Prototypes/...`, for example:

```powershell
cargo run -p openem4 --bin em4-view -- "C:\\Program Files (x86)\\Steam\\steamapps\\common\\EMERGENCY 4 Deluxe\\Mods\\London Mod v1.3\\Prototypes\\Vehicles\\Metropolitan Police\\astra01.e4p"
```

Relative `mod:` model and child-prototype references resolve against the selected mod root first, and fall back to the base `Data` directory when missing. Corona TGA lookup searches both, preferring the mod override. This fixes the previous fatal `E4P must be within an Emergency 4 Data directory` error. Some mods may use unsupported reference syntaxes or formats; the change has not been independently compiled on Windows.

## Mod vehicle material compatibility

The V3O/E4P viewer now resolves texture references relative to the source V3O first, and supports `mod:` texture paths via the selected mod's root followed by the base-game `Data` fallback. This also applies to vehicle child models (wheels and doors), whose texture paths can be absolute after E4P assembly. Missing textures remain visible as checkerboard fallback and report the missing reference in the console. Unused `Depth.texture` and `Viewer.index_count` warnings have been addressed; the depth texture is still retained for GPU resource lifetime. The changes are source-level and need verification with London Mod assets.

## Door motion preview (experimental)

Press **D** in `em4-view` to toggle a simple open/closed pose for child attachments classified as doors by the E4P assembly parser. The viewer keeps a copy of the closed vertex buffer, then rotates door-only vertices and normals around their decoded E4P child anchor. No source assets are modified. This is **not** yet authentic Emergency 4 door animation: hinge axis and 65-degree opening angle are provisional, child hierarchy/hinge definitions and multiple door controls remain to be reverse-engineered, and it does not update collision or gameplay. If no door child is decoded, D has no visual effect. The code has not been independently built or visually tested.

## Smooth individual door preview

Doors now interpolate smoothly between closed and a provisional 65° pose using eased, time-based motion (~0.77 seconds per full stroke). Press **0** to select all detected doors or **1–9** to select an individual door by its printed assembly order, then press **D** to toggle that selection. The viewer recomputes each frame from untouched closed vertices, avoiding cumulative drift, and redraws while doors move. The hinge and angle are provisional and do not yet decode native door animation. This is viewer-only and leaves original data intact.

## Door hinge preview correction

The previous door animation rotated children around their E4P attachment origin, causing implausible arcs and doors lifting away from the vehicle. The preview now estimates a vertical hinge at the front/rear edge of each door's **closed mesh bounds**, converts that hinge from EM4 Z-up coordinates into the viewer's Y-up system, and gives opposite sides opposite swing directions. The selected door controls (1–9, 0, D) and eased motion remain. Press **J** to print each inferred hinge, assigned swing and animation progress. This is an **inferred hinge**, not yet verified original E4P metadata; unusual door geometry or vehicle orientation may still require per-door overrides. Original assets are never edited.

## E4P door rotation axis and angle

The E4P assembly decoder now recognises `Door` records with `AxisX`, `AxisY`, `AxisZ` and `OpenAngle` immediately preceding the matching child `Filename`. The viewer uses the decoded axis (converted from Emergency 4 Z-up to viewer Y-up) and signed angle with Rodrigues rotation; where unavailable, the already tested geometry-inferred vertical swing and 65° angle remain the fallback. For example, the original ASF recovery platform has an E4P door entry with axis (0, 1, 0) and an open angle of -125°. The precise native hinge pivot and animation speed remain unverified; closed-geometry-based pivot inference still applies. The `D` and `0`–`9` selection controls remain unchanged. Run `cargo test -p em4-formats` to exercise the new decoding test. The changes have not been independently compiled.

## Ramp hinge and side-door regression correction

The E4P viewer now distinguishes **central horizontal-axis equipment** (such as the ASF's recovery ramp) from **off-centre vehicle side doors**. For horizontal equipment near the body's lateral centreline, it uses the E4P child's placement origin as the provisional rotation pivot and the native rotation axis and angle. Ordinary side doors instead keep the previously user-verified geometry hinge and ±65° swing, preventing the London Mod Astra regression introduced when native axes were applied to every door. The classification uses attachment position and body width and remains a heuristic; print `J` diagnostics and visually validate each vehicle. This does not yet decode an explicit native hinge point.

## Mod side-door regression safeguard

After native E4P axes were enabled, the London Mod Astra could rotate door parts across its windscreen. The viewer now **defaults to the last verified geometry-based side-door animation for installed mods**. The base-game ASF keeps its native horizontal ramp mode. To experiment with native equipment axes in a mod, pass `--native-mod-door-axes` after the E4P filename; this flag is for diagnostics and not the recommended default. The viewer prints the chosen pivot, axis and mode. Actual per-prototype door hinge metadata still requires research; avoid applying generic native-axis assumptions to all modded car doors.

## Optional 4× spatial texture upscaling (first implementation)

The V3O/E4P viewer now supports `--texture-upscale=4`, using CPU Catmull–Rom interpolation for decoded material textures, with a BLAKE3 content-addressed PNG cache. Cached results are stored in `%LOCALAPPDATA%\\openEM4\\textures\\spatial-v1` on Windows (or `$XDG_CACHE_HOME/openEM4/textures/spatial-v1` / `~/.cache/openEM4/textures/spatial-v1` on Linux). Delete the directory at any time to regenerate. Original DDS/TGA assets are read-only. Upscaling is disabled by default; this first implementation generates textures on load, not asynchronously, and **does not provide AI super-resolution or new source detail**. Output is limited to 8192 pixels per side and 64 MiB decoded RGBA per texture to control memory usage; larger textures fall back to original resolution. Corona TGA sprites are excluded for now. 

```powershell
cargo run -p openem4 --bin em4-view -- "C:\\Program Files (x86)\\Steam\\steamapps\\common\\EMERGENCY 4 Deluxe\\Mods\\London Mod v1.3\\Prototypes\\Vehicles\\Metropolitan Police\\astra01.e4p" --texture-upscale=4
```

The changes have not been independently compiled in the development environment.

## 4× Lanczos3 and 25% sharpening (October 2026)

Use `--texture-upscale=4` in the V3O/E4P viewer for 4× Lanczos3 enlargement followed by a mild 25% RGB unsharp mask. Alpha is resized but **not sharpened**. This replaces the earlier Catmull–Rom result that softened vehicle lettering and liveries. The resulting PNG cache is versioned separately as `%LOCALAPPDATA%\\openEM4\\textures\\lanczos3-sharp25-v2` on Windows (or under the Linux cache directory); older `spatial-v1` cache files will **not** be reused. Original DDS/TGA assets are never overwritten. The default remains original-size textures, and the chosen framebuffer rendering mode is **native resolution**, not DLSS/FSR/XeSS. Those rendering upscalers are future options, distinct from asset-texture upscaling. The amount is presently fixed at 25%, not a runtime slider. Compare the same camera framing with and without the flag before assessing texture clarity.

Verification: `cargo test -p openem4 --bin em4-view`, then launch your Astra prototype with and without `--texture-upscale=4`. Compilation and image results have not yet been independently verified.

## Automatic texture enhancement for installed mods (preview)

The V3O/E4P viewer now **automatically** checks each loaded material texture, including London Mod models, and chooses whether to enlarge it. No per-mod command is needed. The conservative current rules skip likely normal/specular/roughness maps, corona images, alpha-heavy textures and already-large images; smaller eligible textures use 2× or 4× Lanczos3 plus 25% RGB-only sharpening. Cached PNG results are stored outside Emergency 4 at `%LOCALAPPDATA%\\openEM4\\textures\\automatic-v3` on Windows. Original DDS/TGA files are unchanged.

Launch normally for automatic enhancement, pass `--texture-upscale=off` to disable, or `--texture-upscale=4` to force the older 4× comparison mode. The cache version changed to avoid reusing stale textures. **Current implementation runs synchronously while a model loads**; it is not yet a background streaming manager and may increase initial load times. Heuristic classification cannot identify every asset correctly. Future full-game work includes asynchronous workers, GPU material replacement, VRAM budgeting, and quality-aware data-map handling. Native output rendering stays the default; DLSS/FSR/XeSS remain separate future choices.

## Non-blocking automatic texture enhancement (prototype)

The viewer now renders the original DDS materials as soon as they are decoded, rather than waiting for optional enlargement. Two background worker threads process eligible 2×/4× Lanczos3 enhancement jobs, with a queue limited to 16 pending textures. At most one completed replacement is uploaded to the GPU during each event-loop iteration, and the existing surface material binding is replaced without changing vehicle geometry, doors or lighting. If the queue is full, the original material stays in use. The existing external content-addressed cache is reused. Console progress reports queued jobs and completed GPU replacements. This is not yet full scene streaming, visibility-prioritized enhancement or a strict GPU/VRAM budget; no native rendering upscale is used. Compilation and the visual result still require local verification.

## Background enhancement deduplication

The viewer now groups identical enhancement inputs (decoded RGBA bytes, dimensions and requested upscale factor) into a single background job. Once that job completes, all matching surfaces reuse the resulting GPU material bind group. The grouping records surface indices until the render thread receives the finished texture, avoiding races when the worker finishes before model loading does. The 2-worker/16-pending-job limits remain, originals render immediately, and source files stay untouched. Console output reports queued unique jobs, duplicate requests and upgraded surface counts. More advanced scene visibility priority, VRAM budgeting and persistent cross-session GPU residency are still pending. This source change has not been independently compiled or visually tested.

## Enhanced-texture GPU budget (preview)

The standalone viewer now limits newly uploaded **enhanced** texture resources to an estimated 256 MiB per model session, counting all generated mip levels. When the cap is reached, completed enhancement results are discarded and original textures remain visible. Duplicate surfaces share one enhanced allocation. This is a conservative incremental upgrade allowance, **not** an accurate total VRAM measurement: the baseline textures, geometry, renderer buffers and temporary in-flight copies still consume GPU memory. Runtime adaptive budgeting, visibility priority, eviction and total GPU residency tracking are subsequent milestones. This update does not alter asset files or vehicle animation behavior, and has not been independently compiled.

## Enhancement upload priority (initial)

Instead of submitting texture enhancement jobs immediately in arbitrary V3O surface order, the viewer now stages unique candidates, ranks them by associated mesh triangle count, and sends higher-coverage candidates to the bounded worker queue first. Original textures still render immediately, duplicate content is processed once, and the 256 MiB incremental enhanced-texture GPU allowance remains. This is a **static mesh-complexity proxy**, not actual camera visibility or projected pixel coverage. Later full-game work must add dynamic visible-object priority, cancellation/reprioritization, streaming residency and eviction. No vehicle animation code is changed.

## Initial camera-aware texture enhancement priority

The viewer now ranks pending enhanced-texture jobs using a combination of each material's triangle count, the distance from the opening camera to its surface centre, and whether that centre lies in the camera's forward hemisphere. Shared texture jobs use the highest score among their associated surfaces. This improves first-load prioritisation compared with file order or triangle count alone; it **does not** yet re-sort pending work when the camera moves, account for true occlusion, or calculate exact screen-pixel coverage. The existing two workers, bounded queue, duplicate detection, 256 MiB incremental GPU enhancement budget, and original-texture fallback are unchanged. Full dynamic visibility scheduling remains a future milestone.

## Dynamic camera-prioritized enhancement (viewer preview)

Pending texture enhancement candidates now remain available after model loading instead of being truncated at the first 16 entries. At most two enhancement jobs are in flight. Each time a worker finishes, the viewer recalculates the priority of remaining textures using the **current** orbit/pan/zoom camera position, surface-centre direction, distance and triangle count. The completed original-texture fallback and 256 MiB enhanced GPU allocation allowance remain intact. In-flight jobs are not pre-empted, and this is still a surface-centre heuristic rather than true occlusion or projected pixel coverage. `--texture-upscale=off` continues to disable enhancement. Compile and visual verification required.

## Enhanced GPU texture residency and eviction (preview)

The V3O viewer now retains original GPU material bindings for every surface and tracks which enhanced texture groups are resident within the existing 256 MiB additional-enhancement allowance. If a completed texture would exceed that allowance, the viewer chooses the least relevant enhanced resident based on current camera facing and distance, restores its original material binding, and accounts for the estimated released mipmapped allocation before attempting the new upgrade. Identical surfaces continue to share an enhanced material. This is an **approximate enhancement-only GPU budget**: actual driver memory residency, GPU execution lifetime and total scene VRAM aren't measured, and evicted assets are not yet automatically requeued. Compilation and runtime validation remain necessary.

## Evicted enhancement restoration (streaming preview)

When an enhanced material is evicted due to the 256 MiB incremental GPU allowance, openEM4 retains its original material and remembers the enhancement job. After a 5-second cooldown, an evicted texture can be queued again **if its current camera relevance exceeds the least relevant resident by at least 25%**. Requeued work uses the same content-addressed on-disk cache to avoid recalculating textures when cached. A restored texture replaces its original material on the rendering event loop; the two-worker limit and fallback behaviour remain. This is a basic eviction/restoration feedback loop; exact GPU VRAM usage, sustained-budget fairness, LRU history and true projected-screen-area priority are not implemented yet. This patch has not been independently compiled on Windows.

## Cache management and adapter-sensitive budget

On viewer launch (with enhancement enabled), openEM4 scans only its generated `automatic-v3` texture cache and prunes `.png` files when it exceeds **2 GiB**, oldest modified first, targeting 90% of that capacity. Original `Data/` and `Mods/` trees are not traversed. A prune failure is nonfatal. This is a *cache-size* limit, not a free-disk-space monitor, and access does not currently update file recency. Enhanced GPU allowance is chosen conservatively from the wgpu adapter class: discrete 256 MiB, integrated 96 MiB, virtual/CPU 64 MiB, other 128 MiB. These are heuristic limits, not actual VRAM detection. The viewer retains original materials and logs the chosen budget. Runtime verification on Windows remains required.

## Texture residency accounting and priority guard

The viewer now totals the estimated mipmapped RGBA memory of all baseline material textures and reports this separately from the resident enhanced-texture allowance. An enhancement that would exceed its allowance will not evict a more camera-relevant resident merely because its worker job finished first: a 25% importance margin is required before displacement. Deferred enhancements are flagged for later restoration through the existing cooldown and on-disk cache. These are **per-viewer estimates**, not driver-reported VRAM, and do not yet aggregate textures across a game-wide scene manager; mesh buffers, render targets, transient GPU allocations and texture deduplication of original assets are not fully counted. The current code is pushed but has not been independently built or tested on Windows.

## Shared GPU material foundation

Original vehicle textures are now deduplicated by decoded RGBA content, dimensions and sRGB interpretation, not by mod filename. Surfaces with identical texture content share one `Arc<wgpu::BindGroup>` and one underlying GPU upload instead of allocating identical baseline resources repeatedly. Base texture memory estimates now count unique uploads, with reuse diagnostics logged at load. The original materials remain retained for restoration after enhanced texture eviction. This establishes a viewer-level content-addressed resource registry; a true **game-wide** registry shared between simultaneously loaded objects, render passes and maps is still to be implemented as the scene architecture grows. Compilation and runtime testing on Windows remain outstanding.

## Reusable GPU material registry (engine groundwork)

The viewer now uses `apps/openem4/src/material_registry.rs`, a reusable content-addressed resource registry rather than maintaining its own GPU upload lookup table. The registry deduplicates original RGBA8-sRGB texture materials by dimensions and decoded content, returns shared `Arc<wgpu::BindGroup>` handles, and tracks estimated unique mipmapped texture bytes. The V3O/E4P viewer is its first consumer. This is a foundational reusable module, **not yet a single live global registry across all scene objects**: full-map renderers will need to share one registry tied to the same GPU device, sampler and bind-group layout. Enhanced-texture streaming, residency, and animation behavior are otherwise unchanged. Validate using `cargo test -p openem4 --bin em4-view` and your regular London Mod viewer command; compilation has not been independently verified in this environment.

## Multi-object V3O scene preview (experimental)

The viewer now supports `--instances=N` for **standalone V3O models**, with N from 1 to 16. It arranges N instances of the same parsed mesh on a grid in native EM4 coordinates, then renders the combined scene using a single set of material surfaces and the existing content-addressed material registry. This is a tangible multi-object preview for shared GPU resource handling; it does not yet import arbitrary heterogeneous scene objects or E4M world maps.

Example: `cargo run -p openem4 --bin em4-view -- "C:\\path\\to\\model.v3o" --instances=4`

E4P prototypes continue operating as before with doors, ASF attachments and emergency lights. Instance preview is deliberately rejected for E4P to prevent duplicating attached parts without corresponding animation metadata. Scene assembly is bounded to 16 instances and 2 million vertices/triangles. The implementation has not been independently compiled on Windows.

## Mixed-model V3O scene preview

To inspect multiple **different** V3O meshes together, pass additional models with `--add-v3o=<full path>`. Example (PowerShell):

```powershell
cargo run -p openem4 --bin em4-view -- "C:\path\to\vehicle.v3o" "--add-v3o=C:\path\to\building.v3o"
```

The preview supports up to 16 independently loaded standalone V3O models, places them side by side, remaps vertex indices and surface indices, and resolves each model's texture references against its own original path. The renderer's shared material registry then reuses GPU resources when different models contain identical decoded textures. `--instances=N` remains available for repeated copies of *one* V3O and cannot currently be combined with `--add-v3o`. E4P vehicles cannot yet be merged into mixed scenes because doors, attachments and lighting need independent object-level state. The feature is a combined-mesh **preview**, not yet independent per-object transforms, physics or game-world rendering. Windows compilation and visual confirmation remain outstanding.

## Scene entity foundations

The mixed-V3O preview now constructs individually identified scene records through `apps/openem4/src/scene_entities.rs`. Each `SceneEntity` holds a stable session ID, source name and a validated `Transform` with EM4 Z-up translation, yaw and scale. `scene_mesh::combine_entities` applies each model's position and normal transformations before assembling the preview geometry, and rejects duplicate IDs or invalid transforms. In the current command-line preview all new transforms start at identity and objects are automatically placed in a row by the existing scene assembler. Scene IDs are logged when `--add-v3o` loads additional models.

**Limit:** transforms are currently baked into combined preview geometry. Runtime per-object editing/movement, entity-component lifecycle, separate draw calls, object picking, E4P vehicle entity animation and E4M map loading are subsequent milestones. Original model assets, shared texture registry and existing E4P vehicle animations are unchanged. Verify locally with `cargo test -p openem4 --bin em4-view`; this commit has not been independently compiled.

## Runtime mixed-scene movement (preview)

In a mixed-V3O scene opened with one or more `--add-v3o=...` arguments, `Tab` selects the next loaded scene object. Use `Left/Right` to move it sideways, `Up/Down` to move it in depth, and `Page Up/Page Down` to move it vertically. Each press moves the selected object by 0.5 renderer units. The viewer updates just that entity's vertex-buffer range with `wgpu::Queue::write_buffer`; it does **not** rebuild the whole combined mesh or reupload unaffected geometry. Original source data remains unchanged; the source model's original vertices are retained for deterministic cumulative offsets.

This is **runtime translation** using per-object vertex-buffer ranges, *not yet full shader-driven independent model matrices or independent GPU draw objects*. The preview deliberately enables it only for heterogeneous V3O scenes, leaving E4P animated door/ramp/light handling unchanged. Current camera-distance texture priority still uses load-time surface centres and needs per-entity offset updates later. Compilation and interactive testing remain to be verified.

## Mixed-scene blank view diagnostic

Mixed V3O models can have much larger geometry extents than a standalone vehicle. The viewer now adjusts its far clipping plane from the current camera distance rather than using a fixed projection depth, and prints world-space scene bounds and camera distance. This targets the blank grey viewport seen when previewing London Mod `astra01.v3o` with `Barclays.v3o`; it does not yet verify that the particular source meshes have reasonable bounds. If the preview remains blank, share the `Scene bounds` log line and the renderer diagnostic lines so model coordinate scales can be inspected. This patch has not been independently run with those London Mod assets.

## Mixed-scene runtime rotation

With multiple V3O files loaded using `--add-v3o`, select an entity with **Tab**, translate it with the arrow/Page keys, and use **Q** (rotate -15°) or **T** (rotate +15°) to rotate the selected object around its initial bounding-box centre. Positions and normals are transformed from retained initial geometry on every edit to prevent cumulative drift; only that entity's vertex-buffer range is updated. This is a preview-side vertex update, **not yet per-object shader transform matrices**. The E4P animated vehicle path is unchanged. Compilation and interactive validation are still required.

## Per-entity GPU model matrix preview

Mixed V3O scenes now use a dedicated object-transform uniform bind group (`@group(2)`) in the vertex shader. Each scene entity receives its own model matrix, with translation and yaw about the object's initial XZ bounding-box centre. Press Tab to select an entity, arrow/Page keys to translate, or Q/T to rotate it. Only the selected entity's 64-byte uniform is written when editing, not its whole vertex range; opaque, cutout and transparent surface passes bind the corresponding object's transform. The ground plane and E4P diagnostic light markers use the identity transform, preserving their established placement. The original vehicle E4P door and ramp vertex animations remain on their existing path.

This is a **prototype GPU transform** for combined geometry, not a fully independent draw-object renderer. Current camera-distance/texture priorities and transparent sorting still refer to initial surface centres, and scaling/parenting/object lifecycle are later work. Validate on Windows with `cargo test -p openem4 --bin em4-view` and the working Astra + Barclays `--add-v3o` command; this change has not been independently compiled here.

## Camera-aware priorities after GPU entity movement

Mixed V3O scene objects that move or rotate using GPU model transforms now report transformed surface centres to transparent draw ordering and to the texture-streaming priority, eviction and restoration heuristics. Moving the Astra or Barclays model therefore changes which pending enhancements are considered closest/relevant, and transparent surfaces are sorted according to their moved positions instead of their original load positions. This is still a **surface-centre approximation**, not exact polygon visibility or GPU occlusion culling. The mesh and E4P animation paths are unchanged. This update is committed but has not been independently compiled in this environment.

## Object-addressable index buffers (scene renderer transition)

Mixed `--add-v3o` scenes now build a separate GPU index stream for each V3O object. Opaque, cutout and transparent draw passes bind that object's index buffer and associated material-specific index range, alongside its existing per-entity model transform. The viewer keeps decoded vertices in a shared GPU vertex buffer for now; it therefore does **not** yet have completely independent vertex allocations or draw-object lifecycles. Original single-model and E4P rendering continue using the prior shared index stream, protecting existing door, recovery-ramp and light previews. Content-addressed material sharing and texture streaming remain unchanged. Validate locally with the working Astra/Barclays `--add-v3o` command and `cargo test -p openem4 --bin em4-view`. This update has not been independently compiled or visually verified.

## Independent scene-object vertex and index buffers

Mixed `--add-v3o` scenes now upload a separate vertex buffer for each scene object and use object-local indices in its per-object index buffer. Opaque, cutout and transparent passes bind the corresponding object's vertex buffer, index buffer and GPU model transform. Original single-V3O and E4P prototypes retain their established shared geometry path to protect door, ramp and light animation. GPU materials remain deduplicated across objects through `material_registry.rs`.

This is a renderer milestone, not full scene lifecycle support: loading still assembles a temporary combined CPU mesh, and object creation/destruction, object-specific animation state and true independent E4P vehicles remain future work. Compilation and visual validation on Windows are required.

## Runtime V3O instance spawn/despawn prototype

In a mixed scene loaded with `--add-v3o`, press **Tab** to choose the source model and **N** to spawn another copy of its mesh three render-world units to the side. Press **Delete** to despawn the most recently spawned copy (LIFO). Each spawned copy has a monotonic runtime ID, its own GPU transform uniform and bind group, and a separate draw submission while **reusing** the source object's vertex/index buffers and GPU materials. At most 64 added instances are allowed in this preview. Original loaded source objects are not deleted by Delete, and spawned copies cannot yet be selected/moved with the standard transform controls. This is an initial instance lifecycle, not a full scene graph or dynamic asset loader; it does not instantiate E4P animated parts, and translucent instance sorting is still approximate. Test with the working Astra/Barclays mixed-V3O command. Compilation and interactive operation have not been independently verified.

## Selecting and controlling spawned V3O instances

In a mixed V3O preview, **Tab** cycles through both original source objects and dynamically spawned instances. **N** creates a copy of the selected object's source mesh and immediately selects the new instance. Arrow and Page keys move the selected object, and **Q/T** rotate it; spawned instances update their own GPU model uniform without modifying shared geometry. **Delete** removes only the selected spawned instance, regardless of creation order. Source objects remain protected against deletion. Runtime instance IDs increase monotonically during the viewer session, and deleting an instance does not change other instance IDs. Up to 64 dynamically spawned objects are supported. Selection is currently keyboard/cycle based, not ray picking, and E4P object lifecycle and parent-child transforms remain future milestones. The patch is committed but Windows compile and interactive validation are outstanding.

## Experimental parent transforms for spawned instances

In the multi-V3O preview, press **N** to spawn and select a model instance, then **P** to attach/detach it to/from its source model. Attached instances inherit the source model's translation and yaw via composed GPU model matrices. Moving or rotating the source refreshes attached-instance transforms; independent child movement and rotation remain possible. This first parenting pass deliberately supports a single source-parent level only, not arbitrary nested hierarchies. Attachment uses the existing child local offset and can produce a visible position change when attaching/detaching; keeping world transforms unchanged will require a follow-up keep-world transform conversion. Source objects remain non-deletable. No changes were made to E4P door, ramp or lights code. Windows compilation and interactive behaviour have not yet been verified.

## Scene parenting v0.2 — nested hierarchy, keep-world reparenting

In mixed V3O previews, **P** toggles attaching a spawned entity to its original source entity. **H** reparents the currently selected spawned entity to the most recently created *other* spawned instance. Both operations preserve the selected object's world-space translation and yaw so attaching or detaching does not visibly jump. Parent motion now propagates through arbitrary-depth instance hierarchies using composed GPU model transforms. Cycles, self-parenting and missing parent targets are rejected. Deleting a spawned parent detaches its direct children in place, preserving their world transforms; loaded source entities remain protected. This is a transform hierarchy for the preview, not yet gameplay component parenting or E4P animation instancing. After pulling, run `cargo check -p openem4 --bin em4-view` and inspect Astra/Barclays preview; the code has not been independently compiled or interactively tested.

## Multi-E4P scene preview (first milestone)

The mixed-scene viewer now accepts `--add-e4p=PATH` alongside `--add-v3o=PATH`. For example: `cargo run -p openem4 --bin em4-view -- "C:\\path\\to\\astra01.e4p" "--add-e4p=C:\\path\\to\\another.e4p"`. Each E4P prototype is resolved into its body and attached 3D geometry, then loaded as an independent scene source with GPU model transforms, shared materials, per-object buffers and runtime V3O-style spawn/selection controls. Static mixed scenes intentionally do **not** activate independent E4P door/ramp animations or emergency light markers yet. The original single-E4P preview (`em4-view <vehicle.e4p>` without extra models) retains existing attachment animation and emergency lights. A mixed preview therefore verifies multi-prototype geometry only; it is not yet the finished independently animated fleet renderer. Run `cargo check -p openem4 --bin em4-view` before trying the example. Compilation and testing of this change remain unverified.

## Controls and prototype-path correction (October 2026)

The viewer uses **H** for headlights, **J** for E4P hinge diagnostics and **Y** to parent a selected spawned scene instance to another spawned instance. **P** continues to toggle source parenting. This resolves the formerly duplicated H binding without breaking J diagnostics. Missing `.e4p` paths now report a hint that Emergency 4 stores vehicle prototypes under `Prototypes/Vehicles`, whereas 3D model geometry typically resides under `Models/Vehicles`; if the matching `Prototypes` path exists, the viewer suggests it explicitly. The unused initial assignment in the texture enhancement counter was also removed. The changes are committed but have not been independently built on Windows.

## Mixed-E4P light-marker fix

Mixed E4P previews now parse the original light/corona definitions for every loaded vehicle prototype and draw each marker with that vehicle's GPU model transform. Model layout offsets are applied to light anchors, and spawned preview instances reuse the source vehicle's corona geometry with their own transforms. **H** toggles the headlight-category markers and **B** toggles emergency beacon markers, as in the original single-E4P viewer. These are E4P corona preview effects, not full physical projected headlights, emissive mesh animations, or independently controlled per-vehicle emergency-light states. Current toggles are global across vehicles; those features remain separate milestones. Validate with `cargo check -p openem4 --bin em4-view` and your correct `Prototypes/Vehicles` E4P files. Changes are not independently compiled/visually tested in this environment.

## Per-vehicle E4P corona controls

In mixed E4P scenes, **Tab** selects a loaded vehicle or spawned copy; **H** toggles that vehicle's headlight coronas, **B** toggles its red/blue emergency beacons, **L** toggles left indicator coronas, and **K** toggles right indicator coronas. Every original scene entity and spawned instance maintains separate light state, and each light marker renders only for vehicles with the matching control enabled. The original single-E4P preview retains its state. This change controls E4P corona overlays; the legacy single shared-material shader uniform and physical headlight illumination are not yet per-vehicle. Validate with `cargo check -p openem4 --bin em4-view` and a two-E4P scene; compilation was not performed here.

## Mixed-E4P vehicle doors — Stage 2a

Each **loaded source E4P vehicle** in a mixed scene now holds its own door targets and animation progress. Select a source vehicle using Tab, then use D to toggle its decoded doors; numerical door selection continues to use the preview's existing input. Animation updates only that source's GPU vertex buffer while retaining model transform matrices and vehicle lighting controls. The original single-E4P door animation remains on its existing path. **Limitation:** spawned copies currently reuse their source vehicle's animated vertex buffer, so their doors mirror the source rather than animating independently; per-spawn dynamic door geometry/state is the next stage. Parent/child scene transforms and emergency corona overlays are unchanged. This change was pushed but not independently compiled or visually tested.
