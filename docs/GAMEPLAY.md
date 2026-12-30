# Maps and free play

How a map is opened and controlled, what happens on it by itself and how vehicles, traffic and persons find their way.

## Opening a map

`--map` opens an `.e4m` map with its terrain, its floor texture and the objects placed on it. A map below `Mods/<name>/` takes models and textures from the mod first and from the original `Data` folder second. W, A, S, D, the arrow keys or the pointer at the edge of the window move the camera, the mouse wheel or plus and minus on the number pad zoom, dragging with the right or the middle mouse button or Q and E turns it.

A map opens at the start view its author gave it; `--camera` sets another one as x, y, distance, yaw and pitch (angles in degrees). The window title shows the frame rate. The console lists every prototype and texture that could not be loaded.

## Calling vehicles

On the map runs a small freeplay loop. The four buttons at the bottom left list the vehicles of each service under `Units/Vehicles`, the mod's own if it has any, otherwise those of the base game. A right click on one puts it in the middle of the view with its usual crew, and that spot is its station.

A left click opens the page about it. There you choose who comes along and how many of the vehicle, and send them to the middle of the view or, with the button beside that, to the place of your next right click. `--call rtw,nef` starts with vehicles already in service. A left click or the list on the right selects one of your vehicles (a green ring marks it), a right click sends it to that spot. With Ctrl held a click adds more to the selection, and all of them get the order.

A click on the wall of a closed house means the house. Home moves the view to where the last vehicle you called appeared.

## Incidents of the free play

On the maps of the base game incidents happen by the list of the game, `Specs/fp_params_endless.xml`: it says which there are, how often each comes in ten minutes and how long it is quiet in between. The chief announces each one in his words. Somebody falls, faints or has a stroke or a heart attack; a litter bin, a hedge or a house catches fire; a parked car smokes and blows up after a while unless somebody cools it; a gas pipe explodes; an earthquake hurts people and lights houses; a thief runs off with what he took from a shop, a bank or a passer-by and is gone once he reaches the end of his way. Some do harm until somebody stops them: an arsonist lights one thing after the other, a rowdy and a rabid dog go for whoever is near, a gunman shoots at passers-by, demonstrators throw stones and bottles at the squad.

The police arrest or shoot them. A bomb goes off after about two minutes unless an engineer gets to it, a car thief drives off and runs once a road block has taken his tyres, somebody walks into the river, and an armed man holds two people in a house.

Traffic lights go dark and railway gates stay open until an engineer repairs one of them. Somebody at a window jumps after three minutes: a profiler can talk him round with the megaphone, which works one time in four and else buys half a minute, or firefighters lay the jump cushion below.

Somebody on the rails waits for the train and can be talked round as well. For traffic accidents the map has wrecks, debris and trapped people ready, by names such as `ccar_7` and `ccarp_7a`. They are hidden until their number is drawn, and what is left of one goes away five minutes after it is dealt with.

A red ring marks each incident. The list says which services it still needs, in red until a vehicle of that service is there, and a "Zeigen" moves the view to it. It is over when nothing burns, nobody lies hurt, whoever did it is arrested and the wrecks are towed, all of it by the hands of those you send.

## Incidents of the deluxe map

The second map has 13 kinds more. Dead birds have to be picked up by somebody in a protective suit, hail hurts people and damages cars, a driver runs people over, a saboteur goes for your vehicles, a sniper shoots from where he stands, and cars that stand in a jam need the police.

A burst hydrant floods the road and a broken switch box strikes who comes near until an engineer repairs them. Somebody is missing until one of yours or a rescue dog finds them. The dog comes with its leader: sent off it goes round after round further out by itself, barks at the nearest hurt person and stays there until it is called back. How far it smells is a guess, but for mission d02, whose script says so.

A murder is solved by a profiler: once he has looked at the body, the murderer is known and runs. A radioactive cloud drifts over the town and contaminates who it touches. On 31 October zombies come, and on 31 December rockets go up. How fast the cloud drifts, how long it hails and how near a driver has to come are guesses.

## Weather

The weather changes by the `climate` table of the same files, from fair over clouds and mist to rain and a thunderstorm and back, each for one to three minutes, and only in a thunderstorm does lightning strike and set something on fire. Rain and thunder are heard.

## Money and points

The player starts with 75000 credits and the vehicles of `Specs/freeplaybase.xml`. To send one costs money, a new one costs ten times that much without its crew, half of which comes back when it is sold, and one that drove home can be sent again.

A dealt with incident brings the points of `Specs/freeplayparameters.xml` if somebody of yours was there, nobody died and nobody got away; whoever is taken to hospital brings 100 credits. That the grant of 30000 comes at midnight is a guess. Stars and medals are missing. By the hours of `timezones` there are more thieves in the evening and none in the shops at six in the morning.

A script that sets the weather, as that of AUBPlus does, keeps it. How long a car smokes comes from the list too; how fast water cools it and what counts as an incident dealt with are guesses.

## Radio status and keys

The list shows the radio status of each vehicle as German services number it: 2 at its station, 3 on the way to an incident, 4 at the incident, 1 free anywhere else. Keys 1 to 3 send the selected vehicle to the incident of that number, H sends it home, space moves the view to it.

## Pathfinding

Vehicles find their way on a grid of 32 unit cells. A cell is blocked where a model has faces between 25 and 150 units above the ground, where the ground is steep and where there is water. Water is what the map says: a lake has an outline and a level, a river a course, a level and a reach to each side, and the ground below that level is blocked.

Bridges are told by their name and carry vehicles; trees block with their trunk only, gates and barriers not at all. Persons have a finer grid of 16 unit cells, blocked by what stands between 25 and 70 units above the ground or above a floor a few steps up; no slope and no kerb stops them. What scripts take away, a wreck that is towed off or debris that is cleared, gives its ground back, and with it what lay cut off behind; what they put down later stops nobody yet.

`--nav-image grid.png` writes the grid as an image. Your vehicles keep clear of each other. One that finds another in its lane stops; after a second it goes round those that stand, if that is less than 1500 units longer; the same goes for cars in a jam.

After four seconds without a way round it drives through, so that nothing is stuck for good. They park a vehicle's length apart, as close to the goal as the ground allows, and stop before their nose is in a wall or in the car they were sent to.

## Wheels, blue lights and parts

The wheels of a called vehicle are parts of their own: they roll with the distance driven, and those the prototype marks as steered turn towards the route. Where a prototype marks none, as most of AUBPlus do, the front axle steers. A vehicle turns only while it rolls, in a circle of about a third of its length. One whose way lies behind it goes backwards in a bow and then drives on, if there is room: it looks for walls, vehicles and people behind it. Where there is no room it turns on the spot, and so do the cars of the traffic. A real vehicle needs about twice that circle; with it some would leave the road at a corner. All of these numbers are guesses.

While a vehicle is on its way to an incident or at it, its blue lights flash: the lights of type 2 in its prototype, each as the corona texture it names, at the rate and offset it gives. How the game counts that rate is a guess taken from the model viewer, and lights on doors and other children are left out. Children with a name are parts of their own too, so that scripts can switch them.

The init command of AUBPlus takes the swap bodies and the loading light off its vehicles this way. The markers it hangs under its ambulances go the same way; for that the command asks for the type of the vehicle, which is read from the prototype.

A road under a bridge is cut off, and a vehicle under a roof can be clicked through the roof.

## Traffic

The map brings its own traffic. A spawn point names a path, a list of prototypes and an interval; every interval one of the prototypes appears there and follows the path to its end, at the speed the path gives (taken as metres a second). That covers cars, buses, taxis and the ships of AUBPlus, which float at the level of the water.

Buses and taxis stop at the stops the map has for them. They pull over to the right, stand there for ten seconds, a taxi for six, and drive on. A spawn point for persons can say that those who appear there take the bus or a taxi: where their path passes a stop of that kind within 15 metres they go to the kerb and wait, get in with the next one that stands there, and are gone. After three minutes without one they walk on. The times and the 15 metres are guesses, and nobody is seen getting out yet.

A car stops behind the one ahead and behind your vehicles, so a vehicle left on a road builds a jam, and of two cars in each other's way at a crossing the earlier one goes. Your vehicles wait for a car in their lane like for each other. Where a map has traffic lights, one road of a crossing after the other gets green, for the seconds in the name of its light; two seconds of yellow and one of red for all in between are guesses.

The lights for pedestrians on the same mast show green while the cars have red. Those on posts of their own stay dark, since no map says which crossing they belong to, and nobody on foot waits for them. AUBPlus switches its lights with a script of its own.

## Trains

A train the map brings along drives through every four minutes: ten seconds before it is at a level crossing the lights there flash red, the bell sounds, the gates go down and the traffic waits. Both times are guesses. Your own vehicles wait there too, blue lights or not; one that stands on the rails when the train comes is not harmed. Whoever stands there on foot is hurt and bleeds.

## Making way

When a vehicle of yours comes along with its blue lights on, the cars within 40 metres ahead of it move over, to the right as a rule, and stop until it has passed; at a crossing they let it through. How the original does this is not known yet.

At most 16 cars of one spawn point are on the road.

## Passers-by

Persons have spawn points too. One of the prototypes appears there every interval and walks the path to its end, its legs moving as far as it has come. Persons walk round each other and do not look before they cross. A car stops for whoever is in its lane, your vehicles for those who walk there, and after four seconds they drive on, so that nothing is stuck for good; how long the cars of the original wait was not seen.

At most 6 persons of one prototype walk at a time. A spawn point that names no path is not used.

## Water

Water is a flat sheet with the picture of its look, which drifts on a lake and runs along the course of a river. A mission can let it come later: the flood of mission 20 covers the harbour quarter in its second part, closes the streets under it and lets boats in between the roofs.

Small waves tilt it, and the sky is added to it the way it is added to the windows of cars, more so where one looks along the surface. Puddles (`Liquid4`) have no picture; they darken the ground and show the sky. The speeds and the size of the waves are guesses.

Only the direct child parts of a prototype are attached. Game files are only read.
