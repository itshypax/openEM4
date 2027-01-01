# What works

What openEM4 does today, area by area, with what is still missing and what is a guess. The [README](../README.md) has the short version. A guess is something the data of the game does not say and nobody has compared with the original yet.

On 1 January 2027 speeds, heat, explosions, extinguishing, dying, treatment, shots, paths and the flight of a helicopter were measured in the running game, by scripts of a small mod that wrote down places and health four times a second. What is called measured below comes from there.

- [Maps, models, textures, water](#maps-models-textures-water)
- [Vehicles, pathfinding, traffic](#vehicles-pathfinding-traffic)
- [Persons](#persons)
- [Script API for mods](#script-api-for-mods)
- [Incidents: fire, medical, police, technical rescue](#incidents-fire-medical-police-technical-rescue)
- [Menus, sound, radio, saving](#menus-sound-radio-saving)
- [Multiplayer, editor](#multiplayer-editor)

## Maps, models, textures, water

The floor of a map lies where its file puts it, repeated around the middle where it is smaller than the map, as in all missions. The two maps of twice the size, of BigMap AUB and BigMap T2, open too. They need a graphics card that takes 1024 layers in one texture.

### Fire, smoke and other effects

A place that burns shows the flames and the smoke its prototype names for it, played from the emitter files of the game: each layer of an effect is a cloud of particles that are born, rise, grow and fade along the curves of the file.

While a fire is more than half as hot as it gets it shows the effects of the large fire, below that those of the small one. A map can have places that burn without an object: the oil in the stadium of mission 4 catches fire puddle by puddle, and the gas of mission 20 runs from place to place.

Fire and light show through panes and glass roofs. A hose shows as a grey band from the connector of the engine to the man who holds it. The water he sprays is the effect `waterjet01` of the game and what comes out of an extinguisher is `useextinguish`; both are picked by their names, the data does not say which the game takes. Their particles are aimed: they leave at the nozzle, rise in an arc of a tenth of the way at most and come down at the fire, whatever range the file gives them.

An object whose prototype is one of particles (`isparticle` 1, with the emitter where others name their model) shows that emitter where it stands and as it is turned: AUBPlus puts the mist of its extinguisher before the man that way, and the sparks and water clouds placed on a map show too.

A layer of an effect either goes on or ends: every explosion, splash and firework in the files has `Type` 0 and every fire, smoke and fountain 1, so a layer of type 0 sends out as many particles as the file allows it, one after the other from its `delay` on, and is over when the last has gone. Where a layer names an `emitter`, each of its particles leaves that effect behind on its way: rockets, splashes and the burning pieces of an explosion are made so.

Of a `direction` only where it points counts, the speed comes from its own curve; that is a guess from the rockets, which burst from a direction of 0. `StartParticleEffect` runs an effect from its beginning, `StopParticleEffect` ends it, and `PushActionEmitParticles` shows one where somebody stands for as long as it says, as the dust does while oil is bound.

The foam carpet of AUBPlus lies under a wreck as the object the mod puts there.

### Doors, gates and animations

A door or a gate stands the way scripts last moved it, from the frames its model brings for that: the station gates of AUBPlus swing up when a vehicle behind them is alarmed, and a garage that was cut open stands open. The model brings the frames of the movement and the milliseconds from each to the next; between two frames every vertex goes in a straight line, and the last frame stays until a script sets another animation. Whether the game repeats an animation that ends as it began, such as a wave, is not known; here all that scripts set run once. What has an animation from the start (`defanim` in its prototype) plays it over and over, also when it is attached to a house: trees and flags move in the wind, wind engines, fans and billboards turn, neon signs blink.

The same goes for what moves by bones: the lamp of a lighthouse, a radar, animals, and the persons of the map in their `idle`. `slice` and `open` are left out, they wait for a script to play them once. The objects of a prototype move out of step in four groups; whether the game does so has not been compared.

The drum of a concrete mixer turns and crews shift about while they stand; those that scripts put up move in step by prototype.

### Shine and transparency

DDS files go to the graphics card packed as they are, with the smaller sizes they bring. PNG, TGA and JPEG files of more than 128 x 128 pixels are packed while a map loads. Textures lie one right behind the other in large blocks of memory, and models share large buffers. wgpu gives each a place of its own instead, which it rounds up to a power of two. On a card without Vulkan the textures are still placed by wgpu. The free map of BFERF, which has 844 PNG files, takes 1.6 GB of the graphics card, AUBPlus takes 1.0 GB, the free map of the game half a gigabyte.

A map is read by all cores of the processor: prototypes, models, pictures, scripts and the ground that things stand on. With the files in the cache of Windows and 16 cores the free map of BFERF shows after about 5 seconds and that of AUBPlus after about 4. The first start after the computer was switched on takes longer, as the files come from the disk; how much has not been measured.

The main menu is the page of the game, `MainMenu/mainmenu.xml`, with its buttons and pictures. The campaign, the saved games, the mods, the settings, the credits and the questions in between have pages of their own in the game and are drawn from those. The maps of the free play, those of a mod and joining somebody are drawn on the page of the free play: a click picks a map, `OK` or a second click starts it, and below the list is what else can be done with it. Esc or `Zurück` leads back.

The campaign page lists all missions, those not yet won in a paler colour. The original lists only the won ones. `Neue Kampagne` asks first, then forgets the won missions and the saved cities, and leaves the old list in `won.before.txt`. A right click on a mission opens it in the editor.

Texts are set in Arial and Arial Black of Windows, so that they stay sharp on a large screen, but where the fonts of the game would put them: how high a capital is, how much room is above it and how far apart lines are was measured in `Fonts/*.dds` and the `.def` files beside them. A text whose file does not say how it is aligned goes in the middle of its field, both ways. If the files are missing, plain pages take their place.

The menu loads a map before it is clicked: the first map of a mod once the mod is chosen, or the one the pointer rests on. It loads in a hidden window, one at a time, and shows a few milliseconds after the click if it is ready by then. Until it is, the menu shows the loading page of the game, `Loading/loading.xml`, with the picture of the mission around it or what the mod has in place of that. The bar follows the map: the models and textures are about half of the time, and placing the objects most of the rest. Esc leads back to the menu. The next mission, a map started again and a saved game come the same way. Changed settings make it start over. Saved games are only loaded after the click. Joining somebody shows the loading page too, with the picture for the multiplayer, and if the host refuses, the menu says why. Only `Bearbeiten` still closes the menu first.

The alpha of a texture says how much one sees of a surface, unless the prototype has `AlphaReflection` 1: there it says how much the place shines, and the surface is drawn solid with the sky on it: `alpha_spec.dds`, a picture of a mirror ball with clouds and the sun, looked up by where the view is thrown back to. Which picture belongs to the field is taken from its name. With `Reflection` 1, which many vehicles have, the sky of `reflection_spec.dds` shows everywhere, on glass and puddles too, which stay as clear as their alpha says. Nearly all of these vehicles have doors without the field; a door takes the shine of its vehicle. How strong the original shines has not been compared.

### Houses that can be entered

A house that can be entered is drawn in two parts, its floor with the furniture, and on top what its prototype lists as the ceiling: the outer walls and every storey above. That top part is left out while somebody of the squad stands inside.

### Limits of the effects

Particles are there for fire, for the water of a hose or an extinguisher, for objects of particles and for what scripts start. A fire counts as burning since the game began, so the puff of smoke it starts with does not show, and a layer that goes on is in full swing at once, whatever its delay says. Particles are drawn from far to near. Flames count as six metres nearer than they are, or a fire would vanish in its own smoke; that distance is a guess.

Particles turn at the speed the files give them, taken as radians a second. Layers with `haze` bend what is behind them: their picture is only an alpha, and where that changes the picture behind is shifted, by an amount that is a guess because no file names one. Where a window cannot be copied from, that layer is left out.

### Weather

A map brings its weather, and scripts read and change it (`Weather::`): it pours in mission 8, snow falls at the airport of `d03`, and the dust of mission 20 settles as time goes by. AUBPlus makes its own weather by the hour, and its calls ask for it: some come only in the rain, others only when it is dry.

Fog takes on the colour the map gives it and grows with the distance. Rain and snow fall in front of the camera wherever it goes, and a storm drives them sideways; under a roof they fall as well. Lightning brightens the picture for a moment, without a bolt. How dense the original has its rain and fog has not been compared.

### Light and time of day

The light follows the hour: every map names a picture with the colours of its day, so a morning is blue, an evening red and a night dark enough for blue lights to stand out. Missions start at the hour their map holds: mission 1 at 16:38, mission 5 at 22:15. The dawn of mission 6 breaks within three minutes, and the free play begins at the hour of its settings.

In the look of the game the sun stands still and nothing throws a shadow. Parts bring parts of their own, such as the signals for pedestrians on a post. From 20 to 6 o'clock the lamps are on: they light the street, the cars and the people below them, neon signs shine on the wall behind them, and about half of the windows are lit. A map can name lights that are out: the whole city in the power cut of mission 9, a few street lamps on six other maps.

The lamps on road blocks, cranes, aircraft and landing pads glow or flash, some by day too, and a switch a mission wants used flashes red until somebody has. Cars the map has standing about stay dark.

### The newer look

F8 or the settings switch between the look of the game and a newer one while playing, and the choice is kept. A new installation begins with the look of the game.

- Every pixel has four samples, also at the edges of leaves and fences, which are holes in a picture.
- Houses, trees, vehicles, persons and hills throw shadows, up to 300 metres from the camera. How dark they are comes from the picture of the light the map names, whose shaded side they take. Rain, fog and snow weaken them, and they are gone at night. A shadow is sharp at the foot of what throws it and gets softer the farther it falls.
- Corners, gaps between houses and the ground below a car are darker, by what stands within two metres of them.
- Water mirrors what stands beside it and the sky, has waves that never line up, glitters in the sun and gets clearer towards the bank. Only its two longest waves bend what is mirrored, the small ones blur it. At hard edges that blur shows as up to four steps when one looks closely. It can only mirror what is in the picture: what lies beyond its edge or behind something else is replaced by the sky.
- At night street lamps, headlights, blue lights and brake lights light the walls, vehicles and persons around them from where they are, up to 128 at a time and eight at one place. Persons, vehicles and houses throw shadows in their light, with soft edges, as from a lamp half a metre wide; that size is a guess. Where several lamps add up to more than a screen can show, the light pales. For the shadows the renderer keeps a picture of how high everything is, seen from above, so whatever one could walk under, such as a bridge, counts as solid down to the ground, and no lamp beside it shines through below. Trees and lamp posts are left out. Where a street lamp hangs is taken from the small circle of light its prototype has at its head; how strongly blue lights and fires light what is around them is a guess.
- Fires light what is around them and flicker, by day only a little.
- Smoke and flames fade within about a metre of walls and the ground, where the look of the game cuts them off along a line.
- Bright lights have a glow around them at night, and in the rain the street shines below them.
- The sun rises in the east and sets in the west, on the way it takes in May over the middle of Germany. How bright the ground is stays as the map has it.

On an RTX 4070 Ti SUPER mission 13 with its water ran in 4K at about 230 pictures a second against 505 with the look of the game, and takes 354 MB more of the graphics card (762 against 408). At night, with the lamps, the free play ran at 100 to 135 pictures a second in both looks, also in 4K, since there the processor is what it waits for; mission 5 ran at about 200 against 285. There the newer look takes 100 MB more at 1600 x 900 and 420 MB more in 4K. Weaker cards were not tried. The table with the strengths of the shadows near the end of a map is not used.

## Vehicles, pathfinding, traffic

### Calling and sending

You call, select and send vehicles; they give way and park. The list names the vehicles as the texts of the game do.

A called vehicle comes in at the gate the map has for its kind. In the free play these are the four garages of the station, which it leaves straight ahead through the door; missions have one gate at the edge of the map, and boats and helicopters have their own. It drives on to the gathering point the gate names, and from there to the place it was called to. Of several called at once each waits until the one before is out of the gate, ten seconds at most. Where a map has more than one gate for a kind, the one nearest to the goal is taken, which is a guess. A map without a gate lets vehicles appear near the camera as before.

The gates of the station open for it and shut behind it. Any trigger of a map called `gate_…` does that for the gates and barriers of the same name while somebody is in it whom it asks for, which 67 of the 230 maps use, for barriers, station doors and a car wash. No manual says so; it follows from the names and from no script touching them. A vehicle that starts behind such a gate waits 1.8 seconds for it.

`H` and the button for it run the game's command to go back to the base: the vehicle drives to the nearest exit and is gone from the map. AUBPlus takes that command away from its vehicles, so there they drive back to the gathering point.

### Boats

The two boats of the fire brigade go on water and only there, round what stands in it. You call the fire boat with the camera over the water. The motor boat comes on its truck: at a landing stage of the map, a right click on the water has the truck back up to the bank and let the boat in, and a right click with the truck on the boat takes it up again.

A right click on the bank there brings the boat in, and whoever it has fished out gets off. It slides off the truck and back up by the three places the prototype has for it there, which takes four seconds, a guess, and then lies in the water at once. The overview map marks the stages, as the help text of the game says of its own; on the ground nothing does. Where people get off is a guess. Where a house of mission 8 has gone under, boats pass over it.

### Traffic

Cars, buses and ships follow the map's paths, those that appear at a spawn point and those the map has standing on a road from the start (58 in the free play of the deluxe version). A police officer with the order for it stops all cars that come towards him, or turns them round into the nearest lane that leads the other way, until he gets another order; that he reaches 250 units is a guess.

Everybody who follows a path keeps to its right, as far beside it as the map says for each stretch. So two directions can share one path, and persons pass each other on it. Driven for more than a minute, the free play of the game, AUBPlus and BFERF had no car inside another at any of 170 to 290 looks. Whoever goes the same way as somebody ahead waits behind him; where paths cross, a car that has waited too long drives on, or a crossing could lock up for good. Under a bridge traffic stays on the road below, and what passes above does not hold it up. The same goes for the suspension railway of BFERF, whose model hangs 300 units over the road it drives along.

Scripts find each of them as a vehicle under the name of its spawn point, and one they delete or hide leaves the road.

### Towing and repair

A police officer of AUBPlus calls a tow truck for a parked car: it drives in at the edge of the map, takes the car on its bed under a tarpaulin and drives off the map again. An engineer repairs a vehicle of yours that stones or shots have damaged, with a right click and ten seconds of work, which is a guess; below a tenth of its strength it is past repair.

The player's own tow trucks take a car or a wreck with a right click, and what they have loaded comes off behind them.

### Crane

A crane has to be set up first; then it lifts whatever the prototype marks for it within 700 units, holds it in the air and lets it down where the next right click says. Its arm rises, turns and slides out over the load, whose rope hangs from the end of it; it does not drive with a load on the hook, and takes the arm in before it drives without one. How high and how fast it goes is a guess.

### Turntable ladder

The turntable ladder parks in front of a house, stands on its supports, rises, turns and draws its four lengths out until the basket is at the window, and packs up by itself before it drives. In the open it raises the basket towards a fire, which a firefighter in it puts out or keeps cool with the cannon there. How high it goes and how far the cannon carries are guesses. How long that takes, how far from the wall it parks and in which order it moves are guesses.

The supports of the ladder, the crane and the bridge layer slide out in the animation their models bring for it and go back in before the vehicle drives. The crane and the bridge layer put them out while they already move; whether the original waits for them was not watched.

### How fast they drive

A vehicle drives at the speed a script gave it with `SetSpeed`; one step is 50 units a second, for paths and trams as well, which was measured. AUBPlus sets 5 for all without blue lights and 6.5 to 7.5 with them, by the kind of vehicle. Without a script it has the speed from its unit file, where 120 km/h are 14.8 steps, and a civilian car has 15. It reaches that within a second. The game stops its vehicles on the spot; here they brake hard. `Specs/terrain.xml` has the share of its speed a car, a truck and a vehicle for rough ground each keep on a kind of ground: half of it on `Land`, which missions 2 and 13 have beside their roads. A road over such ground counts as road. The way a vehicle takes does not avoid soft ground, and the traffic is not slowed down by it. `RemoveFromRouter` takes a thing out of the way: what the map has there gives back its ground, and nobody waits for a vehicle it was called for.

### Bridge layer

The mobile bridge vehicle lays a pontoon bridge where the map has a place for one, which is in the missions 8, 13 and 14. The overview map marks these places, and two rings show the banks while the vehicle is selected. A right click between them sends it to the nearer one, and there it puts one pontoon after another on the water. Once the last lies there, vehicles cross on it and boats no longer pass.

The second each pontoon takes and where the vehicle stands meanwhile are guesses. As in the original, a laid bridge stays, and each vehicle lays only one. Only one vehicle or person at a time crosses it; the others wait on the bank, and the nearest goes next. Whoever stands still on the bridge does not hold the others up, which is a guess.

### Helicopters

Helicopters fly straight to where a right click sends them, land there or hover. The rotor runs up for 2.75 seconds before one leaves the ground, with its sound growing louder, and after the landing it runs down and is heard to stop, in the animations of the model. Two helicopters of AUBPlus have the rotor in the model of the body, it turns as well. A run-up that takes longer in a mod is played faster, so that it is over in that time; that is a guess. The rope hangs from the arm the engineers' helicopter slides out through its side door, and from the middle of the others. It goes down empty and comes up with whom it fetches; the engineer goes down on it and it comes up empty. They fly 1000 units high and as fast as their unit file says, up and down slowly near the ground and faster above, all of it measured with one of the three that fly. How long the rope takes and how fast they turn are guesses. Where a house, a mast or a tree is higher than they fly, they climb over it, and wait in front of it until they are high enough. Who is on the rope hangs in the animation for it, `engineer_roping` or `victim_roping`. For the hurt the empty stretcher goes down and comes up with somebody on it; no prototype names the two models, they are taken by their names, and the engineer stays aboard meanwhile.

### Trams and trains

The trams and trains of AUBPlus run their lines from one end of the map to the other. They stay on their rails: both bogies are on the line and the body lies between them, so in a bend its middle cuts the corner a little. At a stop the script of the mod halts the tram, opens its doors for some ten seconds and sends it on. A vehicle is in a trigger with its front and its sides already, not only with its middle, since the areas of some stops begin just beside the rails.

Everybody else keeps off the rails for the last two and a half seconds before a tram comes, a guess. Who stands on them already is waited for, but not for more than four seconds.

A train of the map that reaches a vehicle on its rails blows it up; a text of mission 14 compares such a hit with a bomb. Cars of the traffic are spared, because one may still stand on a crossing behind a queue when the gates shut. Trams do no harm to vehicles.

What runs on rails is told by the name of its prototype (`tram`, `train`, `bahn`), as nothing in the prototype says so.

### Doors

The doors of vehicles open. Most turn about the hinge their prototype gives, sliding doors and roller shutters play the animation of their model. A person who gets in or out waits until the door for persons is open, and it shuts behind the last one; one who carries a patient takes the door at the rear. Scripts open and shut doors by name, so the compartments, crew doors and tail lifts of AUBPlus open where the mod asks for it. Its prototypes mark hardly any door as one for persons, and those vehicles let people in with the doors shut.

A door plays the samples its prototype names as `OpenSound` and `CloseSound`. The base game and AUBPlus leave both empty; of the mods looked at, only FF Zinnowitz and OF Kieslingen fill them in. A door without them shuts with `CarDoorClose.wav` when somebody has boarded by it or a script moved it by its purpose: no file of the base game names that sample, but eleven mods bring their own, three of them cut down to nothing, so the game most likely plays it by itself.

Doors that scripts move by name stay quiet, AUBPlus plays samples of its own for them. The number that marks a door was matched to the doors that carry it, and that a door takes a second is a guess.

### Lights and traffic lights

Whatever drives has its headlights and tail lights on at night, brakes with its brake lights and blinks before a sharp bend. Headlights and blue lights fall on the road and on whatever stands there, 32 such lights at most, those nearest to the middle of the view first.

The light mast of the rescue vehicle goes up and lights the ground in front of it, and comes down before the vehicle drives off; helicopters have a search light. That a car signals 15 metres ahead and from 35 degrees on is a guess, and it also does so where the road only bends.

Traffic lights switch and the traffic waits at red, while your own vehicles drive on. Vehicles turn in a circle and go backwards to turn round where there is room for it.

## Persons

### Paths and spawn points

Persons stand in their pose, and whoever the map puts on a path walks it at the speed it says: once to its end, round and round, or there and back. Everybody else goes 100 units a second, firefighters without a mask and police officers 200, as measured; that those run is seen from the speed only. More of them appear at the spawn points, each of those named there as often as its weight says. At a waiting point beside their path they stop as often and as long as the map says, in front of a bench they sit down on it, and some are for gangsters only. Nobody stops while fleeing. They make way for each other: two who meet each step aside by half, and who comes up behind somebody slower goes round. In a minute on the map `dfreeplay` one pair still came through each other instead of 52. How the original does it was not watched, and the squad, gangsters on the run and others off a path make no way. All of these are persons like any other, who can fall ill, flee, be selected and be arrested.

Whoever comes to a vehicle that stands across his way goes round it by the shorter side, if the ground there is free, and so does the squad. Traffic that waits is not walked round. How the original does it was not looked at.

### Asking, stopping, sending off

The police can ask civilians with a right click, who stop for it and answer with one of the texts the map has for their group, in turn. The orders of the officers also stop everybody within 250 units or send them off to a place nearby. How long an officer waves for that is a guess.

### Getting in and out

A crew that scripts put into a vehicle gets out at its doors. A click selects one of them, a right click sends it to a point or into a vehicle, and it walks there and gets in through a door while there is a seat.

### Ways on foot

Your people walk round vehicles that stand on their way, also round a whole row with no gap to pass; who finds no free side goes straight on through. Persons walk round each other too: your people make way for whoever stands or walks in front of them, except inside houses and on the last five metres to where they are sent. They go round walls, fences and furniture and through doors and gates, also inside the houses that can be entered. Out of a place that is closed all round, or into one, they go straight through the wall, because the maps put people there. Which house a person is in follows from the floor it stands on. Whoever the map puts on a roof, a stair or an oil rig stands up there, swimmers stay at the surface and gulls fly. Up there a person walks straight to where it is sent, over the edge too, and then stands on the ground below.

### At work

A firefighter of AUBPlus fetches binder and a broom from his vehicle and works on oil with them. A person scripts created stands in the animation they give it, so he is seen at work, with his tool in his hands: spreader, saw, axe, extinguisher, case or rifle, or the model a mod puts there. He also stands and walks the way one does with it.

Kneeling down, sitting down or falling happens once and leaves him where it ends.

Women and children have a walk, a run and a way of standing of their own; which one a person has follows from the `defanim` of the prototype. Who is hurt while on his feet goes down before he lies there. Who treats or examines somebody kneels down first and gets up afterwards, and so do a scout at work and a marksman who takes aim. Repairing, using a switch, negotiating, asking, diving and spraying each have their animation. Which one belongs to which work was told by the names, no file of the game says it. This changes only how it looks: the work takes as long as before. A marksman told to take aim stays down on his knee until he is told to stop, also after a shot.

### Carrying the hurt

A stretcher team takes up a hurt person, is drawn with the patient on the stretcher and carries it into an ambulance. The team walks over the patient, sets the stretcher down and lifts it with him on it; putting down goes the other way. A firefighter has no stretcher: he goes to the feet of the hurt, takes a hurt person over his shoulder, walks, stands and puts it down in the animations for that, and the one he carries moves in its own. How the two fit together is read off their poses, not watched in the game. Put down, it lies in front of him. At the door of the ambulance the team is gone, as the game has no animation for loading a stretcher.

A person the map put there is scenery until scripts hurt it, move it or give it an animation; from then on it lies down, walks and is carried like any other. A witness or passer-by the mod sends home walks to the nearest path for persons and along it off the map.

### Arrests

An officer of the police arrests somebody with the order for it, or with a right click on one who has nothing to say: he goes there, takes hold of the wrist, or fights if the other one does, leads the arrested person behind him and puts it into his car, which takes it off the map.

The police always win such a fight.

### Doors and locks

The doors of houses that can be entered open for whoever walks through them. Some houses are locked: your people stop at the door until a firefighter has broken it with his axe. Whoever is inside comes out as he likes. The axe command of the game also knows locked doors between rooms, but no door of the game or of the mods looked at is locked.

### Running from gangsters

Civilians with nothing to do run from a gangster who shows a weapon and stop once they are far enough away. How near he has to be is a guess where no script says it.

## Script API for mods

### What runs

All scripts but one with damaged data parse and run; a mod's mission sets up its map and fleet and gets its `Update` with every frame.

### Commands

A selected vehicle or person shows the commands its scripts offer, only those that something on the map is there for, and of two that take turns, such as light on and light off, the one that fits; they run on a click or take a target on the map, and a script can send a vehicle on its way.

### Crews, alarm and desks

A script can put a crew into a vehicle, so the alarm of AUBPlus runs to its end: gong, crew, status 3, the drive, status 4. The crew gets out beside the vehicle, and a person a script sends somewhere walks there. What a script tells the player shows at the bottom of the window, and scripts switch a vehicle's blue lights, headlights, brake lights, special lights and indicators, and traffic lights.

The dispatch desks of AUBPlus work: a click on a vehicle's picture puts it on the list, and the alarm command sends all on the list to the point clicked. A right click without a button picks the command with the highest priority that takes the target, as the game does.

### Objects and persons

Scripts play samples and ask whether they still sound. Objects have the commands their map gives them, scripts select things and put them on number keys, find what stands near a thing, and add and scale vectors. They give a thing another prototype, turn persons towards a place, keep what a person holds and put it in an animation. They hurt persons and have others treat them, mark a patient as triaged, have a stretcher team lift it and keep the patients a vehicle transports.

A variable holds to the end of its function wherever it was declared, as in CINT, which the scripts of AUBPlus count on. A method can answer through its arguments, as `GetRotation` does with the nine numbers of a turn, and a thing wrapped as a vehicle or a person is valid only if it is one.

Scripts hide a thing as a step of its list of actions, and a vehicle they delete takes along who sits or lies in it.

### Fire and equipment

A thing can burn at the places its prototype names, each as hot as `materials.xml` lets its material get; scripts light them, read and set their temperature, switch single ones off and on and put them out, and the flags of a vehicle's prototype say what it carries: extinguisher, hose, axe, saw, shears, jump pad, road block, flash grenade.

`ClearFlag` takes such a thing away again, and `GetBoundingRadiusDistXYToObject` measures from the edge of one thing to the edge of another, each a circle around its model.

### Physics

After `StartPhysicsEvent` the mission hears back in `OnPhysicsEvent`, counted in thirtieths of a second as a comment in mission 8 has it, and an object whose physics a script switches on is left to its weight. It falls to the ground or, with `SetFloatage`, onto the water, tips over, slides or rolls, and comes to rest, which `IsPhysicsFreezed` tells. Its prototype says what it weighs, how it grips and bounces, and whether it is a box, a ball or a cylinder; its size is that of its model. `ApplyForce` pushes it at a place of the world, and `SetPhysicsVelocity`, `SetPhysicsFriction`, `SetPhysicsStatic`, `GetPhysicsMass`, `GetPhysicsLinearVelocity` and the calls for its position work too.

A force counts as newtons that last a thirtieth of a second. That is concluded from the forces and masses in missions 1, 2, 17 and 20 and was not measured in the game. Bodies touch the ground and the water. Things that are loose from the start, 56 kinds such as pylons, barrels, bicycles and crates, also push each other aside and come to lie on each other and on vehicles; take the lowest away and the rest comes down. Only the six directions of their sides are tried for that, so two that pass edge to edge count as one step too near. They fall through roofs, and persons and vehicles are not thrown.

A mission with `OnCollision` hears when one body runs into another or into the ground, and with `OnCheckMoveCollision` when a vehicle runs into a person or another vehicle. Bodies meet as boxes turned the way their models are. A thing whose collision mode is off meets nothing. A driven vehicle shoves loose things aside with its own speed; how hard is a guess. What `OnCheckMoveCollision` answers is not used yet, and the modes that keep bodies apart only in part count as full contact.

### Paths and hoses

Scripts find the paths of the map by name, ask for their points and the place nearest to a thing, and set a thing on a path, which it then follows to the end, where it leaves the map. A person takes a hose from an engine and couples it at the nearest of the connectors the engine's prototype names, scripts ask what a hose is coupled to and how many hang on a vehicle, and `EnableAutoTarget` has the holder of a coupled hose fight what burns near him. The hose lies where he walked with it, and shortens when he comes back the same way; any length will do.

### Names, places and numbers

`Math::RotateVector` turns a vector the way a thing is turned, and `PushActionNOP` keeps a thing where it is and as it is. `GetPrototypeName` gives the name a prototype has inside its file, "Garage 02 a" for `garage02.e4p`, which is what AUBPlus picks the objects of its calls by.

`Game::GetFloorHeight` tells how high the terrain lies and `UpdatePlacement` puts a thing on it. `GetResistance` gives what a person withstands of one kind of harm, as its prototype lists it. A prototype says whether a thing is transportable, a vehicle knows whether it is parked, and `PushActionReturnToBase` sends one back to where a script first put it, where it leaves the game.

### Asking the mission first

Before water goes on a thing, to put it out or to cool it, the mission is asked through `OnPreAction` and can have the action left out; AUBPlus lays its foam from there. There a mission also sets how long somebody works on a thing, eight seconds for a mine.

An object stays in the animation `SetAnimation` or `PushActionSwitchAnim` gave it.

### Parts that are objects of their own

A part that a prototype marks as an object of its own, such as each piece of the roof of a house that can burn, comes into the world with that object, under its own name, whether the map has it or a script creates it, and follows where scripts put it.

Names count whatever the case of their letters.

### Areas and triggers

Scripts ask whether a point lies in water or in a virtual object, by its real outline, and collect what stands in one. The triggers of a map tell its mission who walks or drives into them, each for those it is meant for: vehicles, persons, crews, or only those of one name.

A virtual object that is a barricade keeps vehicles out until a script makes a road of it. So does every other kind of ground that `Specs/terrain.xml` of the game or the mod closes to cars, trucks and vehicles for rough ground, such as `No vehicles` in parks and yards, unless an open road lies over it. Rails are closed to all but the vehicles for rough ground, which in the game are two of the technical service and the rescue service (`TerrainClass` 3 in their prototype, counted along the columns of that file), and which cross them at 30 % of their speed. Level crossings are open. Persons walk round what the file closes to them: barricades, roads for the traffic alone, and in AUBPlus the rails. The rooms of a house stay open whatever the map says of the ground below it. Scripts contaminate persons and objects and clean them, give a thing a radius in which people get contaminated, take a carried person out of the arms of its carrier, change how many a vehicle seats and carries, and ask for the place in front of the door of a house or behind it.

### Other models

A script can have a thing show another model in place of its own. Mission 15 breaks the windows of a house with it, each in its place. A shot from outside at somebody in the house still ends at the wall, so it breaks no window by itself; only the two the mission breaks when the gangsters behind them show themselves go. Mission `d01` keeps its rebels off the overview map with `SetDisableGangsterSymbol`.

### What is missing

The scripts of the game and of all installed mods call 36 functions that do nothing here yet, counted from their text whether or not a game gets that far. Seven of them are the check boxes and events of windows that mods build, others turn or lock the camera, and a few are misspelt in the mod, such as `Mission::PlayHin`. In its first minute AUBPlus meets three unknown names.

46 maps of the installed mods, mostly their free play, ran for a minute each without a window. None stopped. 31 of them asked for no unknown name; what the others met most often is something they look for and that is not on the map. AUBMP goes one beyond the end of a list, and AUBMP, AUBPlus and their relatives try to open a file on the disk for a control centre outside of the game, which scripts here cannot do. Three maps name commands that the mod does not bring.

A script goes on with another map through `Game::LoadMap`, as the buttons of the Dortmund mod do that lead to other parts of its town. Money, vehicles and the squad begin anew there, and while others play along the map stays.

Commands that a script puts into a group share one button, that of the leader of the group. When several are selected, the bar shows the commands they all have, as the manual says. A command whose script calls `SetDeselectCaller(true)` ends the selection; whether the game does that after other commands too is not known, since some of its own commands stay armed and say nothing about it.

Scripts open windows of their own with `GameDialog`: they load a dialog file, show or hide the window and its parts by their names, write into its texts and turn its switches. A window shows from the moment it is loaded, which follows from the mods: most never open theirs, and many hide it right after. A click on a button calls `OnClickedElement` of the mission with the names of the window and the button; a switch has turned by then. Between its buttons the map keeps the clicks, as some of these windows cover the whole screen. They stay when a mission hides the windows of the game, since mods do that to put their own in their place. The files are made for a screen of four to three; on a wider one a window keeps to the edge it is nearer to.

This was looked at in pictures of AUBPlus (what a call is about), ERS (the choice of the language), the US Army Mod (its instructions), Helping Peter (the computer in the car) and the Stuttgart mod (its bar with the clock). That clicks and typing arrive is tested with a window made for that. A player who joined the game of somebody else cannot use these windows.

The German texts of game and mod are read, and for a mod without any its English ones, as for five of the mods here.

### Missions of the campaign

The missions of the campaign run with the scripts `Specs/campaign.xml` names for their maps. They set timers and a countdown, are told when somebody enters a trigger, comes to the end of a path or is given a command, which they can refuse, and list what is to be done.

A move of the camera only takes its time.

## Incidents: fire, medical, police, technical rescue

### Where incidents come from

In the free play of the game things go wrong by themselves, as described below. Its files weigh what is open: 15 for a burning house, 8 for a burning object or somebody hurt, and so on. No new incident comes while the sum is above the limit for the level of difficulty.

The challenge works with the same sum. Each minute brings up to 500 points, fewer the nearer the sum is to the limit. The limit grows with time, so more goes wrong at once, and when the sum is 550 above it the challenge is lost. Then the windows of the game show the points, ask for a name and list the ten best on this computer. A challenge cannot be saved. That the file counts 30 ticks a second is a guess. With nobody helping, 3 of 10 runs of 20 minutes were lost, two of them to a fire that ran along fences and hedges.

What is over is cleared up as `cleanup` in the files of the free play says. After 5 to 10 minutes the dead and burnt-out cars of others are taken away, what burnt is whole again and felled trees stand, as long as none of your units and no fire is near: 20 m for the dead and the cars, 100 m for what burnt, 8 m and 50 m for a tree. That the distances are meant so is a guess. Things that were dragged somewhere stay there, and what `deleteobject` and `sliceablecar` are for is not known.

An earthquake shakes the camera for 10 seconds, sets one to three houses on fire and hurts about five people, both numbers by half more or fewer.

In AUBPlus the mod's own call manager does that: the shift starts, calls come in, and when an alarmed vehicle arrives the mod sets up the scene, for an oil spill a vehicle, the oil and a witness.

### Oil spill

The oil spill can be worked to its end: a firefighter spreads binder on each patch and sweeps it up, the group leader questions the witness, and the mod reports the call as finished.

### Hurt people

Blood shows under whoever lies hurt, in one of the three pictures the game has for it. A script of the game switches it off for those the smoke of the tunnel has struck down, so everybody else is taken to have it, except those from the water and the contaminated. That exception and the size are guesses.

A hurt person lies down and loses life until it is treated. A paramedic with the emergency case treats a lightly hurt person on the spot, and the mod reports that call as finished too. A badly hurt one he can only keep as it is; the emergency doctor brings it back to full life.

For the way to hospital the doctor triages the patient, the second paramedic fetches the stretcher from the ambulance and comes back as a team of two, a right click on the patient has the team take it up, and one on the ambulance loads it. Once its crew is back on board, and the doctor too for a patient in a bad state, the ambulance drives to hospital and the doctor's car follows. There the mod takes the patient in, reports the call as finished and puts a rested crew into a fresh ambulance, which drives back to its station about a minute later.

Whoever has too little life left dies on the way, unless a doctor rides along or the vehicle is an ITW, which treats its patients by itself. A message warns when such a patient is loaded. The texts of the game have this rule without numbers; 40 % for the road and 20 % for the helicopter are guesses.

Whose life runs out dies, as in the manual. For 30 seconds after that a doctor can still try to bring the person back, with the same command as for any treatment. He tries for 8 seconds; half the time it works and he goes on treating, else he stops and the person is dead, which is when the mission hears of it. To scripts the dead are hurt as well, so they can be carried away, and AUBPlus has them covered. The hurt lose 2 of 1000 a second unless a mission says otherwise, and a doctor gives back 10 while that goes on. Both were measured, and so were the 30 seconds. How long he tries, the chance and the 50 somebody comes back with are guesses: in the one try that was watched the doctor gave up at once.

### Small fires

Rubbish bags and camp fires burn until somebody puts them out: a firefighter takes an extinguisher from his engine, a right click on the fire has him walk there and spray it, and when nothing burns any more the mod reports the call as finished. One extinguisher is good for one fire.

### Hose and hydrant

For more there is the quick attack the group leader of an engine of AUBPlus orders: one firefighter takes a hose and couples it to the engine, the machinist starts the pump, and the man with the hose fights whatever burns within 15 metres of him, or walks to the fire a right click names.

While he sprays, the mod counts down the water in the tank. A second hose fills it again: a firefighter couples it to a hydrant, or puts a standpipe on one that lies in the ground, and takes the other end to the engine. The mod then counts 48 or 36 units a second into the tank, and none once the hose is off. Each connector takes one hose.

No file marks an object as a hydrant, so it goes by the file name of its prototype, `hydrant01` and the like, which is a guess.

### Vehicle fires

Of the 22 fire calls of AUBPlus, 21 set up their scene, and in twelve something burns that the quick attack puts out: rubbish, camp fires, a grill, a patch of forest, a car, a motorbike, a truck, a coach, an excursion boat. For a vehicle fire the mod takes a parked car or one out of the traffic and puts a burning wreck in its place.

Sixteen of these calls end, the burning car, the motorbike and the coach among them. A wreck that is out still smokes, and the tow truck does not take it like that. So a firefighter fetches the foam pipe from the engine, couples a hose and keeps it on the wreck; the mod lets a carpet of foam rise under it, and after about a minute the smoke is gone. Then a police officer has the wreck towed, a paramedic sees to the driver if one sits beside it, and the mod reports the call as finished.

A burning truck also leaves oil on the road, which has to be swept up. The electric car keeps smoking under foam: a crane lifts its wreck into a skip of water, and with that the call ends.

Since fires go on heating up while they are fought, two fire calls are not finished any more by one man with one hose: the tank of the engine is empty after 200 seconds and the garage is not quite out by then, so it takes a hydrant, and in the house the mod hurts everybody without breathing apparatus, the machinist at the pump too if the engine stands in the flames.

### Garages and containers

A garage, a ship container and a clothes container mostly just smoke at first. A firefighter fetches the cut-off saw from the engine, a right click on the object has him cut it open, which takes half a minute, and then it burns in the open and is put out like any other fire; these three calls end as well.

### Roof fires

For a fire in a roof, a shed or an industrial building the mod swaps a house of the map for one whose roof is made of pieces that are objects of their own, and sets one of them on fire. The jet reaches it from the street, and these three calls end as well; the turntable ladder is not needed for it yet.

### Fires with people inside

The map says for every person which of the houses that can be entered it stands in, and scripts ask such a house who is inside and whether it opens to the ground. With that the fire in a house with people comes about: the mod takes a shop or a flat with somebody in it, sets it on fire and hurts those inside, and reports the call as finished once the fire is out. Seen from the street most of that fire burns behind walls.

Send a firefighter in through the door and the house opens: its outer walls and the storeys above are not drawn while he is inside, and the shop lies open with its shelves, the flames and the people in it. When the last of the squad is out, the house is closed again. That it opens for the squad and for nobody else is an assumption, the original was not watched for it. Whoever is carried out of a house is no longer counted as inside, and one who is put down in a house is. So the people in the burning shop can be fetched: a right click on one who lies there has a firefighter walk in and take it over his shoulder, he carries it out by the door, and a right click on himself lays it down in the street.

While the house burns the mod takes health from everybody in it who does not withstand fire; a firefighter does, by his prototype.

### How fire spreads

A fire grows and spreads by what the files say. Every place that can burn has a material and two radii, and `Specs/materials.xml` says of each material how hot it gets, how long that takes, how much heat it takes up before it burns and how much of it it sheds or withstands each second.

A place that burns gets to its hottest over that time, also while somebody fights it, and it heats the places around it. How much arrives falls with the square of the distance over its outer radius, measured from the edge of the other place, which is as large as its own inner radius. What has taken up enough burns too. An extinguisher takes one degree a second for each unit of energy its command gives. So a fire runs along a hedge and from a bush to the tree beside it, and a burning house sets the hedge in front of it alight, but no hedge a house: a house sheds more heat each second than a hedge gives off.

Places the files mark as unlinked take no part, a thing that is being cooled takes up no heat, and the mission hears of whatever catches fire. The manual of the editor says what each number means but not how the game adds them up. That was measured with materials of round numbers: sixteen places around five fires, nine of which caught fire within the time and at the distance this gives.

### Burnt out and blown up

A place burns for as many seconds at its hottest as its material says, longer while it is cooler, or until somebody puts it out. What has burnt out on all its places shows the burnt model its prototype names, a charred trunk where a tree stood, and does not catch fire again. The model for half burnt down comes after half of that time, as in the game.

A gas bottle or an oil tank blows up instead of catching fire, unless the mission refuses, is a wreck at once and is hot enough for a moment to light what stands around it. Scripts blow things up as well, ask how far something is burnt and hear when a fire is out.

### Harm by heat and blast

Heat hurts whoever stands in it, vehicles and a carrier's shoulder excepted. The material of a person says what it bears, 290 degrees for a civilian and 1500 to 5000 for a firefighter, and once four times that reaches somebody, each degree more takes one of 1000 a second. Who stands close to a large fire without the clothes for it falls within a second.

An explosion hits everybody within the radius its material names, hardest in the middle. Whoever falls drops the hose and the person he carries, takes no more orders and waits for a paramedic, and the mission hears of it. Three tenths of its force are lost right at it, and that falls with the square to nothing at the radius; this was measured with the explosion of a car only. The walls of a house keep a blast and a contamination from who is on the other side, unless the house itself is their source; that is a guess too, and an open door changes nothing. Heat goes through walls.

Walls keep a blast and hazardous material in a house or out of it, until the door is broken open; then both reach as far as the way through the door is long. A blast throws the loose things around it, but breaks neither walls nor windows. A vehicle that blows up shows the explosion its prototype names but keeps its looks, and the smoke of a wreck that is out is not shown.

### Crashes

After a crash people sit trapped in the wrecks. A firefighter looks at the car and the mod says how many; then the crew takes out the glass, puts blocks under the car, or the rescue platform in front of a truck or a bus, starts the generator and fetches spreader and cutter.

The man with the spreader calls for help, a second one holds on, and after about 80 seconds the person lies beside the car. A crashed car may smoke: water or an extinguisher ends that, and otherwise it catches fire or, if it has no place that burns, blows up. When everybody is taken care of, the oil is swept up and the wrecks are towed, the mod reports the call as finished.

The parts of a crashed truck need the rescue platform first, then the cut-off saw and foam before a tow truck takes them. A tram that left its rails is put on blocks and boards and lifted back with the rerailing set, for which a generator has to run; after that somebody sends it on, and it drives off along its line.

### Trees, animals and children

A tree that fell on the road is sawn up piece by piece, and what is cut off is no longer drawn. A branch that hangs in a tree and a cat that sits in one are reached from the basket of the turntable ladder; the test for these two calls does without the ladder.

A child or a dog stuck in a swing is cut free with the shears. The mod reports all five calls as finished.

### Hazardous materials

Leaking tanks, barrels and dead birds contaminate whoever comes near without a suit. A man in a protective suit seals the leak or puts what lies there into a barrel, carries or leads the contaminated to the decontamination containers of AUBPlus, each staffed by two more in suits, and has himself cleaned at the end. Sealing can go wrong, then he lies there and the next one has to go.

The wreck of a military plane has two bombs to be defused once nobody of the public is near. All thirteen of these calls end. Whom a contamination reaches goes by the resistances in the prototype of the person. How fast it wears somebody down until he falls is a guess, and so is that it passes to whoever carries or leads a contaminated person without a suit; walls hold nothing back.

The decontamination vehicle of the base game takes in two at a time through its rear door: a firefighter in a suit leads or carries the contaminated person there, both go in, and ten seconds later both come out clean. The ten seconds are a guess.

### Missions of the campaign

The 20 missions of the campaign and the three on the maps `d01` to `d03` start the way their maps have them: what burns there burns, the hurt lie where they lie, and who is trapped in a car or under a plank has to be freed with the shears or by dragging the plank away before anybody can treat him.

The window lists what the mission wants done and says when it is won or lost and why.

Missions 17 and 18 and the maps `d01` to `d03` begin with a transport plane. Before the map opens the player fills it in the window of the game with up to twelve persons and eight vehicles for a fixed sum, and nobody else can be called later. `Specs/transaid.xml` says what there is for each mission. The counts in it are taken for what is on board at first and -1 for what cannot be had, which is a guess; all five come out below the sum the mission gives. On the map each service stands in the areas named after it, and a second vehicle looks for free ground beside the first. `--cargo` starts such a mission without the window.

On mission 17 no ground was open to vehicles before, because the land beyond the cliffs is larger than the base. Only the part inside the outline of the map counts now when closed off corners are blocked.

### Scenes

In between the missions show scenes: black bars come in within three seconds, as the settings of the game say, the camera flies to what happens, follows it or shakes, and goes back to where you had it. While a scene runs you cannot move the camera, and some of them run in slow motion.

The tower of mission 20 and the burnt house of mission 10 come down piece by piece. The pieces fall straight, neither tilt nor stop on each other, and go through the ground where the script says so. The two scenes with a falling wagon, in missions 8 and 14, wait for it to hit something, which nothing here notices yet; they let the camera go after 30 seconds.

### Crews and right clicks

A vehicle you call brings its crew, and a right click gives each of them the command that fits: the engine puts out what burns, the doctor treats, the stretcher team lifts and loads the patient, who has to be looked at by a doctor first, the shears open a car and the crane lifts what lies on somebody.

The multi-purpose boat picks up who is drowning, a diver swims out and brings up who is trapped in a sunken car or lies under water, and the police arrest and take away dealers, looters and hostage takers.

### Roofs and upper floors

Upper floors and roofs are the work of the turntable ladder: a firefighter goes up in the basket, takes a hurt person over his shoulder or an unhurt one by the hand, and both come down with it. Whoever is in a house the ladder stands at leaves it by the ladder alone.

Up on a roof or a platform a person walks over what one can stand on there: round the edge, round parapets, boxes and containers, and down to the ground by a stair if there is one. On the oil rig of mission 12 two walkers were seen to go round a row of containers; the way down a stair is only tested on a small grid. One that finds no way still walks straight, over the edge too, so that no mission waits for him forever. Rooms above the ground floor of a house are not looked at.

The rescue helicopter hovers over a roof, takes people up on the rope and sets them down where it lands.

### Choosing a crew

Half of the doctors and policemen you call are women, at each level of training. The unit files name both; the share is a guess.

Divers come if you choose them: next to a vehicle in the list to call one from, `Besatzung` lets you put together who rides in it from those its unit file names, as many as it seats.

### Gangsters and marksmen

In the free play a bank robber stays inside for 15 seconds before he runs. Three seconds after a theft the owner of the shop comes out and waves for half a minute. Three of four bombers, a quarter of the pickpockets and one shoplifter in 200 carry a pistol, as the files say. That they stop for a shot when somebody of the squad comes within range is a guess.

Gangsters open fire on whoever of the squad comes into range, with the power, reach and pace a mission sets for them; a negotiator they spare unless the mission says otherwise. Marksmen, who come with the rifle in hand, draw their pistol or aim and shoot back.

The walls of a house take the shots that come from outside. A civilian who stands in the line of fire of your people takes the shot, which the game warns of after mission 5; that a gangster's shots are not stopped that way is a guess. Who flees runs, on the path the mission has for it, and a negotiator talks to those in a house from in front of it. How much a shot hurts where no mission says so is a guess.

### Riots

Rioters throw stones and burning bottles at the squad. A stone hurts whom it hits and lies about for a while, and the mission hears what it struck, which is how a shop window breaks. A bottle bursts into flames that hurt whoever stands in them and light the nearest thing that can burn.

A marksman with a flash grenade blinds everybody round it who is not of the squad: they stop for eight seconds and can be arrested without a fight. How far and how fast one throws, how wide it reaches and how much it hurts are guesses.

### Road blocks and the water cannon

A policeman takes a road block out of a van and rolls it out towards a right click; whoever drives across it cuts the tyres, as the manual says. A car that flees stands for good, and the mission has whoever is in it go on by foot. Your own vehicles drive round it where there is room; one that had to go across needs the repair command before it moves again. The road block can be picked up again.

The player's own vehicles drive over it unharmed, which the texts of the game do not promise. The water cannon of the police, once switched on, turns to the nearest rioter by itself and drives him back; how far it carries is a guess.

### Marks on the map

What a mission wants you to notice has a yellow ring that flashes; how the original shows it was not watched. Round an area it warns of, such as the station square in mission 5, red strips flash on the ground. Smoke and flames grow and fade when a mission says so.

On the oil rig a pipe whose valve is shut burns and no longer blows up.

### Budget

Each mission has the budget of `Specs/campaign.xml` and the vehicles whose unit files name it; to send one costs its price and that of its crew. The two missions and three maps with a budget of 0 have no limit here, which is a guess.

The mission hears who arrives, who dies and who leaves.

### Bulldozer

Rubble that is too heavy for hands and wrong for the crane is work for the bulldozer: it comes on its truck, drives down its ramp when you unload it, scoops the rubble up and drops it where you send it.

### Played through by a test driver

A test driver that uses nothing but such clicks wins all 20 missions of the campaign and the maps `d01`, `d02` and `d03`. On `d01` an engineer clears the mines and opens the gate, and the convoy behind it drives to the refugee camp past the rebels, halting where the mission tells it to.

In mission 13 the laid bridge makes the old one come down, and whoever was on it has to be fetched out of the water. For mission 8 the test driver calls a rescue vehicle full of divers.

In the eleventh mission an airliner comes down after 14 minutes; it brakes to a stop at the end of the runway, or crashes if a wreck still lies on it.

## Menus, sound, radio, saving

### Menu, rating and training

The menu lists the missions of the campaign and the maps of the game and of each mod, and marks the missions that were won, with how well in percent and the awards earned. How well is reckoned by the table in the map of the mission, from the hurt and dead, what burnt down, the time and the money; that it goes straight from best to worst is a guess.

A mission ends with the window of the game for it: a bar and a thumb for each part of the rating, new awards at the top, and buttons for the main menu, the same mission again and the next one. The thumb turns at a third and at two thirds, which is a guess. After a defeat the window gives the reason and also offers the saved games, which the original does not.

First among the maps is "Training", the tutorial of the game: it says at the bottom what to do next, frames the button it means in yellow, lets you do only that, and opens the first mission when you are through or skip it.

### Overview map

At the top right lies the map of the game, with the picture that comes with each map. It shows your vehicles and persons in the colours of their service, the hurt, gangsters on the run, what burns and open incidents, all with the signs of the game or of the mod. Landing stages show while a vehicle with a boat is selected, places for bridges while the bridge layer is. What the others of a shared game command has the grey signs. A click or a drag on it moves the camera there, a right click sends who is selected to that place or has the armed command aim at it. The three eyes keep a view each: a left click keeps the present one or goes back to it, a right click forgets it. The other three buttons hide vehicles, persons or the hurt. Mission 20 changes the picture when the wave has come.

The picture covers the outline that stands at the beginning of the map file; laid over the pictures of six maps, the paths run along the streets. The camera stops at that outline too, which is a guess. The game has a button to hide fires too, but left it out of its window, so it only shows where a mod puts it back. That open incidents get the orange sign is a guess.

### Handbook

F6 opens a page for each vehicle, person and tool, 51 in all, with the texts the game brings for them. Coloured words lead to a hint on how to do that. It opens at the page about what is selected, and so does the tab at the side of the page about a vehicle. For vehicles that a mod names differently it opens where it was left, and the pages stay those of the base game.

### Saving

F5 saves the game at any point and F9 goes back to the last one, as in the original. Esc opens the main menu, whose page for saved games does the same, and before a map is started the menu offers "Fortsetzen" beside a map with a saved game. A name for the next saved game goes into the field on that page; those with a name all stay, and saving under the same name again replaces the old one. Of those without a name the last ten of each map are kept, and both windows list the older ones by how long ago they were saved. A saved game is deleted in either window, after a second click. Everything comes back, the traffic where it was; only games saved by an older openEM4 begin with empty streets.

An openEM4 that keeps other things than the one that saved turns the file away and begins the map from the start.

### Briefing and settings

A mission begins with its briefing, written and spoken; the mission starts when the player shuts the control display that shows it, and the text stays there to be read again. P and Esc have the game and its sounds wait, but for the music. Mission 20 has a second briefing before the flood, which the player reads after the film. How loud it is, how loud the music is, how large the windows are and whether maps fill the screen is set in the menu or while the game waits, and kept in `settings.txt` beside the won missions.

### Windows over the map

The windows come from the dialog files of the game under `UI/Game`: where each button, picture and text goes, and what it looks like idle, under the pointer, pressed and switched off. A mod that replaces such a file or a picture has its own window, as AUBPlus has with clear frames and its own names for the groups. Of the dialogs these are read: the bar at the bottom left, the window about what is selected at the bottom right, the list of vehicles, the page about one, the overview map, the control display at the top, the questions of the training and the main menu. The game was not watched for how it uses them; that follows from its manual, the names in the files and the hints on the buttons.

The bar has the four services, six groups, the speed of the game, the budget, the time, the number of hurt people, the countdown and the commands of what is selected. The time is that of the day, and in a mission of the campaign how long it has gone on. In the free play the points stand where a mission has its countdown. When there are more than 20 commands the last button turns the page. The speed goes up to three times the usual one and is left to nobody while others play along.

The window about what is selected shows its picture, how it is and who sits or lies in it. A click on somebody on a seat has them get out once the vehicle stands. Below stand its name, the command it carries out and what it holds, as in the manual: "Schütze - Bewegen - Waffe". On the right is the picture of what a person holds, or for a doctor at work the patient with the line of the heart, how much life is left and whether that is enough for the way to hospital by road or by helicopter. The window stays while nothing is selected; the manual does not say whether the game does the same.

A service opens the list of its vehicles with what one costs to send and how many wait at the station. A left click opens the page about one, with its seats, its tools and who can come along; a right click sends it right away with the usual crew. Where a mod has no picture for the list, the large one stands in with the name below it. A list of more than nine can be searched.

Beside that page stands another with what the vehicle is for, in the words of the game. A right click on a face shows the same for that person, a click on a tool for the tool, and coloured words bring up a hint. It can be shut and is opened again with the button on the page or the picture of the vehicle.

The control display hangs at the top edge, and its handle or Tab pulls it down. In a mission it has four pages: the orders, the tasks with a red or green light, the map of the region with the place of the mission, and the tips of the game. In the free play and with others it has the incidents, each with what it still waits for; a click shows the place. While it is shut, messages run through the line at its lower edge, one after the other. How fast they run is a guess.

A text a script puts up with `ShowHelpTextWindow` stands above the bar for about eight seconds, which is a guess too, or until the script takes it away. The rating of a mission is still a window of openEM4 in the frame of the game.

While the list of vehicles is open the game waits, as the manual says, but not in the training and not while others play along. At the highest level of difficulty it goes on.

In the free play buying and selling ask first, the grant for the running costs comes in a window of its own, and Esc asks whether to go on, to end the game or to open the main menu. These are the windows of the game, and the game waits for the first two as it does for the list. What the files say about penalties for hurt passers-by and about rising prices is not used, since the manual does not explain it.

The settings are the page of the game, `Options/optionsmenu.xml`, with its four tabs, in the main menu and during a mission. What the player changes counts at once; the cross takes it back. The brightness changes the world and not the windows over it. Two rows of the game have another use, since openEM4 needs neither a resolution nor a colour depth: one switches between window and full screen, the other between the look of the game and the newer one. The size of the windows has the row for voice control.

`Details` mirrors the sky in paint and glass or leaves it out. `Partikeldetails` goes by the manual: low shows only fire, medium smoke as well, high also the hot air. The shadows on things and on the ground can be switched off apart from each other, which only the newer look has. Films have a volume of their own.

`Einführung Fahrzeuge` names the vehicles that no mission before this one had, as the files of the units say, and frames them in the list until the player has looked at them. With `Training` a new campaign begins with that.

The credits roll over the page of the game for them, `Credits/credits.xml`, with the names from its own `credits.txt` after a few lines about openEM4. After the last mission and its film the button for the main menu leads there. The files also have an `EndScreen.xml`, but the Deluxe edition lacks the picture it names, so it is left out.

When openEM4 crashes, `crash.txt` in the folder of the saved games tells where and with which options.

The settings have three levels of difficulty, as in the manual. On the easy one a mission has half as much money again, the free play has fewer incidents at once, and the camera can still look around while the game is paused. On the middle one the camera stands still then. The hard one covers the map during a pause, gives no tips and brings more incidents. By how much the money grows is a guess, the manual only says that it is more.

### City between the missions

From the second mission on the campaign leads through the city, `campaign.e4m`, before each mission. "Kampagne fortsetzen" in the menu goes there, and so does the button after a mission if the next one is not won yet. Otherwise that leads straight to the next one. What is to be done comes from `Specs/campaign_params.xml`: 19 chapters with their goals, the money at the start, what each event brings, the hour, the weather, the areas events happen in and how many may go on at a time.

The control display has the goals in place of the orders, each with a red or green light and a button to buy it. A goal is a kind of vehicle, a course for a service, or three murderers, arsonists or bombers to be caught. Money comes for each event that is dealt with and for each hurt person taken away, and every vehicle that is sent costs some. A vehicle that is still to be bought is not in the list; once it is bought, any number of it can be called. When all is done a light blinks on the map of the region, and a click on it starts the mission.

Courses last for the rest of the campaign. After the second and the third level others ride in the vehicles of that service, those the unit files name, and their files give paramedics the command to treat people after the third. What else a course does stands only in the words of the game. These are guesses: who is fit walks and treats a quarter faster, better clothes keep off 1500 of fire and 100 of a shot, shooters hit half as hard again after the third level, and a marksman kills until he has learnt not to. The engineers have the first level twice in the files and the third in the words; they get the third.

After each goal, and with F5, the city is saved as "Kampagne" with the number of the mission, and the menu takes that up. Who joins the game of somebody else there sees no goals. The progress of the campaign is the list of missions that were won, so there is one campaign which `Neue Kampagne` empties. All 19 chapters were run without a window for four minutes each. Nobody has played one through.

### Sound

The samples scripts play are heard: the gong, the status tone and the siren of AUBPlus, quieter the farther from the camera and louder on the side they come from; how much louder is a guess. Trains, boats, helicopters and the bulldozer are heard while they move; the cars of the game have no such sound.

### Music

Each mission plays its music and changes it with what happens, up to the piece for a win or a defeat.

### Hints, comments and films

The hints of a mission run through the control display and are spoken, one after the other, from the recordings of the game; one a mission puts up stands below the display until it is taken down. In a scene, which hides the windows, they are written at the bottom. The comments of the chief and of the trainer are films, which run with picture and sound in the window game and mods have for them, `Supervisor/supervisor.xml`, below the map; its button closes it until the next one; so do the calls of the free play and what the chief says when a mission is over.

The film before a mission and the one in the middle of mission 20 fill the window, and Esc, space or a click skips them. The screen in the training shows its films too.

### Sirens and voices

Vehicles that drive with their blue lights on sound the siren their prototype names, persons confirm what the player tells them in their own voice, and civilians cry when they fall, flee, are treated or carried, and moan while they lie about.

### Fire and tools

What burns crackles, once for each 25 metres however many places burn there. Extinguishers, hoses and water cannons are heard while they spray, ladders, cranes and the bridge layer while they work, and there is a sound to a hose that is coupled, a tow truck that loads, a jump cushion or a road block that is laid, a tyre that bursts, a door that is broken open, a tree that is felled and somebody who lands on the cushion.

Treating the hurt, a fist fight, the winch of a helicopter and the vehicle that decontaminates are heard as long as they last, and buttons click. The game does not say anywhere which sample belongs to what, so they are chosen by their names. Cars make no sound but for their sirens. How often somebody moans and that a vehicle falls silent when it stops are guesses.

### Surroundings

The surroundings are heard as well: a map says where which sound belongs, and what the camera looks at decides which of them play, such as the rain of mission 1, the surf at a harbour or the crowd in a shopping street. Scripts turn them up and down, so rain and thunder in AUBPlus come and go with its weather. They fade over 30 metres outside their area, which is a guess.

## Multiplayer, editor

One openEM4 has the game: it runs the scripts, moves everybody and decides what happens. Those who join get the whole state of the game as a save file would hold it, and from then on ten times a second what has changed. They draw the same map with it, and glide between two reports for 0.14 seconds, so vehicles do not jump.

The main menu has the two pages of the game for this. "Spiel stellen" asks for a name of the player and of the game, a password, the map or mod, endless or as the challenge, and for two to four players. "Spiel beitreten" lists the games in the network, or takes an address in place of the list. A game that already runs can be opened too, on the page "Multiplayer" of the menu that Esc opens; the original cannot do that, nor let somebody join after the start.

Who opens a game waits in the waiting room of the game with the others. They write to each other there, each guest says when he is ready, the host can send somebody away, and begins once all are ready. Two, three and four players have their own budget, parking space and limits in `Specs/fp_params_*_mp.xml`. A mod that changes the rules for one player keeps them for several.

Vehicles are called in turns. The window in the corner says whose turn it is and how long it lasts; he calls one or passes. Each player's first vehicle is free of turns. A turn lasts 60 seconds, as `freeplayparameters.xml` says. With `--serve` the game begins at once.

Which map is played is told by the host, and the menu looks for the file with the same content among the maps and mods that are installed, so both sides need the same version of a mod.

What the units of a player get done brings him stars, and four of them are a medal. How many points each star takes is read from `Specs/freeplayparameters.xml`. The same file gives points for 21 kinds of deeds but only by number, so here each deed counts 10000, a guess. The control display shows who has how many, and the ranking comes up when the game ends.

The host also tells what its `Scripts`, `Prototypes` and `Specs` are like, those of the mod and of the game below it, and whoever joins with others is told which folders differ. Scripts and rules are compared by content, prototypes by name and size, which takes 0.3 seconds for AUBPlus. The game goes on, because only the host runs scripts; things can look different.

While the page for joining is open, the menu calls into the networks of the computer every four seconds, over UDP on the port of the game, and lists who answers: name, map, number of players, how long the answer took and whether there is a password. Games that have begun are grey. A host answers only addresses of a private network.

A host can set a password. It is never sent itself: the host gives each who connects a number made for him, and what comes back is a hash of the two. A wrong one is answered after a second, but many can be tried at once, so a short word is no protection on the internet. What is played after that is not encrypted.

Everybody has a selection, a camera and command windows of his own. A vehicle and its crew obey only who called them, as the manual of the original describes it, and the list of vehicles shows the name of their owner. What the map brought, and what belonged to somebody who left, obeys everybody. Orders go to the host, who checks them: the vehicle has to belong to the squad and to nobody else, and has to offer that command at the moment.

T opens the field to write to the others, with the last six lines below it; Enter sends it and Esc drops it. It runs through the line for messages, with the name in front. Vehicles are called to the place one is looking at, for the money everybody shares. Messages of the scripts and what a called vehicle cannot do reach everybody.

A pause of the host stops the game for all, one of somebody else only opens his window. Saving and loading are left to the host. Vehicles can be bought and sold by everybody, and all are told of it. When the connection breaks, the picture stands still and a line at the bottom says why. The host is then looked for every three seconds, 60 times, and joined again with the same view as soon as he is back. A host who loads a saved game opens it for the others on the same port with the same password, so they find it by themselves. A host who says nothing for 30 seconds counts as gone.

`--serve` runs a game without showing or playing anything on that computer. It stands still while nobody has joined. A window is still made, though it is hidden, and the models are still loaded into the graphics card.

On `freeplay` a report has about 12 KB, on AUBPlus 3 to 7 KB. Making it takes the host 2.5 and 6 milliseconds, ten times a second.

Not there: the list of games on the internet and the public list of team results, which the original has, and guessing ahead of the host over slow connections. It was tried with two and with three programs on one computer, not between two computers and not over the internet.

### Editor

`Bearbeiten` in the menu or `--edit` opens a map to change it. Its scripts do not run and nobody moves. A click selects an object, and a second click on it holds it so that it can be moved over the ground at the height it had. It can be turned, raised, copied and removed, or be given its place in numbers and the name scripts find it by. The list at the side has every prototype of the game and the mod, about 4000 in the game itself, with a search over folder and name. A click on the ground places the one that was picked. Every change can be undone.

Of several objects under the pointer the one with the smallest box is taken, so that a lamp under the roof of a petrol station can be reached.

A map is saved in the folder `maps` next to the saved games, and never in the folders of the game or a mod. A file next to it says which map it came from, so it keeps the scripts, the overview map and the models of that one. The menu lists it under "Eigene Karten", where it can be played and changed again. To give a map to somebody else, both files have to be copied and the paths in the smaller one adjusted.

The terrain is raised, lowered, smoothed or levelled with a brush, whose size and strength can be set. What stood on the ground goes up and down with it.

Any floor of the game or the mod can be laid under the map, or a picture of your own that is dropped on the window as PNG, TGA or JPG. Its sides have to be multiples of 512 pixels; 8192 by 8192 covers the whole map and takes half a second to convert, and a smaller one lies in the middle and is repeated. It is saved next to the map as a floor file of the game.

"Neue Karte" in the list of the maps of the game or of a mod begins with a flat, empty map that can use all that game or mod brings. Such a map has no script, so nothing happens on it by itself.

The page of the map also gives it goals: all fires out, all victims taken away, all gangsters arrested, everybody decontaminated. It can be lost by dead civilians or after some minutes, and have a budget and a briefing. The editor writes this as a script of a mission next to the map, `<name>.script`, in the language of the game. Such a script takes the place of the one the game has for the map, with everything that happens in it, and no incidents come by themselves any more. Whoever wants more than the editor offers deletes the first line of the script and writes on; the editor then leaves it alone and copies it along when the map is saved under another name. A goal that is reached from the start counts at once.

The same page plans what happens during the mission, each so many seconds after the start: everything of a name catches fire, explodes, is hurt or appears, or the player reads a message. What is to appear is hidden until then. The mission cannot be won before the last of these has happened. They are part of the script the editor writes.

How a mission is scored is set on the page of the map: for each of the seven counts how much is still good, how much is bad and its share. The scoring is saved once the shares make 100.

Places that can burn without belonging to an object are set with how far they reach, their material and what they show. They catch fire from what burns near them or from a script. An object is set on fire from the start in its own panel.

Areas, triggers and paths are shown as lines over the map: paths green with marks for their direction, triggers orange, water blue, and what bars the way red. A click chooses one, its points can be dragged, and a click on the chosen line sets another point. New ones are drawn point by point. For an area one picks the ground from `Specs/terrain.xml`, for a trigger whom it tells the mission of, and for a path its speed and which way it is followed. An area lies at its lowest point, as those of the game do.

How far to the right of its line a path is followed can be set for one stretch or for all.

Spawn points are pink squares. For each one picks persons or vehicles, the path they take, the seconds between two of them and who appears, with a weight for each. Waiting points are rings as wide as they reach, with a mark for the way people look there. One sets for them who stops, how likely that is and for how long. Landing stages for boats are waiting points too.

The places where called vehicles come in and leave are yellow and brown lines. The first point is where they appear, the second where they gather, or the way they drive off. Each is for all vehicles or for one kind, on land, on water or in the air. The game often has one for every kind at the same place, and those have to be moved one by one. The stops of buses and taxis are violet: one point at the kerb, one for the vehicle, always 6.25 metres apart as in the game.

Lakes are drawn along their rim and rivers along their course, with how far they reach to each side. New water stands just below the lowest point of its rim, and its level can be set. It shows only where the ground is lower, so a hollow has to be dug first. The picture follows once the button is let go.

The weather at the start, the colour of the fog, the picture for the light through the day, the hour, the first view and the cameras scripts use can be changed too. The hour counts for missions, since the free play has its own in its settings.

All maps of the game and the installed mods were written again with every area, trigger, path, spawn point, waiting point, stop, gate, camera, liquid and fire rewritten, and came out as long as they had been. What differs are the last digits of some boxes, the boxes of areas without points and the number for the next new object. A stop, a lake and a fire were added to each of them and taken away again.

On the three BigMap maps the place of the scoring was not found, and the page leaves it out there. The places are not shown where deliverers get out, a third kind of stop in 8 maps. 35 of the maps have no sounds of the surroundings, and in those no waiting points can be set. A person that is the very last record of a map cannot be removed, since where it ends is not known. Clicks and keys were called from a test, not made with a mouse.
