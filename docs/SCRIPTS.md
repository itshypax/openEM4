# Scripts

How the scripts of the game and of mods are read and run, and what they find of the game. AUBPlus is the mod most of it was tried with.

## Reading scripts

The crate `em4-script` reads the scripts of the game and of mods into a tree and runs them. They are written in the part of C++ that the game's interpreter takes: classes (which the game's own scripts call `object`), namespaces, enumerations and statements outside of functions, but no templates and no preprocessor.

    cargo run --release -p em4-script --bin em4-script-check -- "<game>/Data/Scripts" "<game>/Mods"

lists every place it could not make sense of. Of the 5088 scripts of the base game and 42 installed mods 5087 are read; 366 places are passed over, nearly all of them mistakes that mods copy from each other. The game reads a statement only when it runs it, so scripts ship with lines that never could run, and the parser does the same: such a statement fails when it is reached, and the rest of the function is kept.

AUBPlus has one in the branch for its rescue dogs, `if (list.GetNumObjects(); == 0)`, in a function every alarm goes through. A few slips that the game does accept are read as it reads them, among them `< =` for `<=`, a closing bracket too many after a condition, `Object` for `object` and `new` as the name of a variable.

Scripts of AUBPlus start with a short binary header, which is skipped. Some mods pack their scripts the way the game packs its models, and they are unpacked when they are read. The `.pscript` files are copies the game makes of scripts it has read: each of the 163 in the game and 42 mods has its `.script` beside it, so they are left alone. Scripts a mod took from there begin with the path, the namespace and the length of the text, which are skipped. Four mods have 180 packed scripts. The one that is not read is the main script of Wegberg 8, whose data breaks off after 7 of 342 kB.

## Running scripts

The interpreter (`em4_script::interp`) keeps a script's variables, classes and namespaces, creates the objects it declares, among them its commands, and runs what stands outside of functions. Everything the game offers, such as `Game::GetTime` or the methods of a vehicle, comes from a `Host`, which the caller writes. Where the host does not know a name, the script goes on with nothing in its place and the name is kept. With `--run` the check tool loads every script into a host that knows nothing and lists these names, the most wanted first: all 4882 scripts load, they create 24888 objects and ask for 165 names of the game while doing so.

## The part of the game scripts find

The application offers scripts a first part of the game (`apps/openem4/src/scripts.rs`): the objects of the map with their names, prototypes, positions, commands and parts, the virtual objects, the texts of the language files, new vehicles, the selection, and for every object a number scripts keep with it, switches for its commands and a list of actions (wait, run a command, delete).

The commands are those of the game and of the mod, the mission script is found by the name of the map. The time of day is a clock that scripts read and set (`Game::GetTime`, `Game::SetTime`): it starts at noon and stands still unless a script moves it on, as AUBPlus does every second.

    cargo run --release -p openem4 --bin em4-script-run -- "<game>/Mods/<mod>/Maps/freeplay.e4m" 30

loads a map with its scripts, lets them run for that many seconds without a window and prints what they logged, created, moved and deleted, and which names of the game they still miss. On the freeplay map of AUBPlus the mission sets up the map, spawns the 69 vehicles of the fleet one by one and its init command puts each at its station.

## Scripts in the window

The window runs the scripts of a map as well, unless it is started with `--no-scripts`. Objects the mission hides at the start are neither drawn nor in the way. The files of a vehicle that scripts create, or that joins the traffic, are read on a second thread, and it appears once they are there, so that the picture goes on while AUBPlus sets up its fleet; what a script sends off before that drives when it has appeared.

A vehicle that scripts create joins the list of vehicles while it can be seen, stands where the script puts it and takes that place as its station, so the fleet of AUBPlus waits in its halls after about a minute and can be sent out like a called vehicle.

A vehicle the mod finds no station for stays where it was created, so its helicopters stand on the road. The models of vehicles that scripts delete again stay in memory. The mission's `Update` runs with every frame and can ask which vehicle is selected; what it does to dialogs is not shown.

The turn a script gives a vehicle is read as a turn about the upright axis only.

## Commands and their buttons

A selected vehicle lists the commands scripts offer it, under its row in the list of vehicles: those its prototype or a script gave it, that are switched on, that have a picture and whose `CheckPossible` agrees. The picture is the icon the script sets, or for the game's own commands such as `EmptyCar` and `MoveTo` the file in `UI/Game/Icons/Commands` that is named like the command.

Commands without a picture only mark what a vehicle carries and stay hidden. A command restricted to `RESTRICT_SELFEXECUTE` runs on a click, so `VCmdAutoSirenOff` of AUBPlus gives way to `VCmdAutoSirenOn`. The others wait for a target: a click on the button, then a right click on the map.

The script's `CheckTarget` decides whether it takes what was clicked, the ground or another vehicle, and a line in the window says so if it does not. The ground is a thing of the kind `ACTOR_FLOOR` to scripts, `Game::GetCommandPos` is the point that was clicked, and `Commands::CheckMoveConditions` lets a vehicle go to any point on the ground and nowhere else.

The buttons show these pictures, of which the files hold 46 by 35 pixels in the corner of a square of 64. The name of the command is in the hover text, since the texts of commands are not read yet. A command says what it asks for besides (`SetRestrictions`, `SetPossibleEquipment`, `SetPossibleCallers`, `SetNeedsConnectedHose`, `SetNeedsCarWithFlagSet`): a target that burns or does not, is hurt, wrecked or under arrest, the tool in hand, a coupled hose, a vehicle on the map that has the equipment.

The commands of the base game leave much to this, so without it a fire engine would cool what it should put out.

## Driving

`PushActionMove` hands the drive to the window: the vehicle looks for its way as after a right click, and the action list of the script goes on once it stands, or at once if there is no way. A script that starts a new list stops the drive. With this the alarm command of AUBPlus starts: it rings the gong, names the vehicle on the radio and switches its commands, then creates its crew and waits until all are aboard.

## Passengers

A vehicle keeps its passengers for scripts: `AddPassenger`, `GetNumPassengers`, `GetPassengers` and `GetEnteredCarID` answer, and `PushActionEnterCar` and `PushActionLeaveCar` put a person in or out at once; the walk to the vehicle is a `PushActionMove` of its own. That is enough for AUBPlus to man a vehicle, report status 3, run its siren command, drive to the clicked point and report status 4.

A person that scripts created is drawn in its standing pose wherever it is outside of a vehicle. With `EmptyCar` the crew of AUBPlus gets out. Names of commands are compared without case, as the game does: AUBPlus registers `VCmdSiren` and calls it as `VcmdSiren`.

## Persons

A person of scripts can be selected with a click like a vehicle and then shows the commands of its own scripts. A right click on the ground sends it there, a right click on a vehicle lets it get in: with the `EnterCar` of the scripts where they have one, otherwise at the side of the vehicle and without asking for a seat.

`PushActionMove` of a person works the same way: it walks at 70 units a second in the poses of its walk, the action list of the script goes on when it has arrived, and a new list stops it. Persons find their way on a grid of their own and take the straight line where that has none or where it would be more than eight times as far.

## Dispatch desks of AUBPlus

AUBPlus alarms from dispatch desks: four vehicles without a place on the map, all named `FOXAZ`, one for each station. `Game::GetGameObjectsWithPrefix` gives each desk the vehicles of its station, and the desk then offers a command with the picture of each, `FOXA_1_KDOW_1` and so on.

A click on one puts that vehicle on the list of the desk; `VCmdAlarmSelected` and a right click on the map send the listed vehicles there. In the list of vehicles the desks are numbered, `FOXAZ`, `FOXAZ (2)`, and the list scrolls to whatever is selected.

## Right clicks

A right click without a button means what it means in the game: of the commands of the selected vehicle or person that take a target, the one with the highest `SetPriority` whose `SetValidTargets` names the kind of thing clicked and whose `CheckTarget` agrees. Of two with the same priority the one a script gave last counts, so a man with a cutter in his hand cuts; that rule is a guess.

A vehicle of AUBPlus in its station is alarmed by a right click on the road (`VCmdAlarm`), a manned one drives on with the mod's `MoveTo`, a desk sends its list (`VCmdAlarmSelected`, priority 203), and a person walks with `MoveTo`. If no command takes the target, the window does what it did before: drive there, walk there, or get into the vehicle clicked.

`EnterCar` of AUBPlus takes a person into a vehicle. The prototype says how many it seats (`NumPassengers`, 2 for the command car, and `NumTransports`), `GetFreePassengers` is what is left of that, and `GetChildPosition` gives the door the script picks, `POS_D1` to `POS_D4`, turned with the vehicle.

The person walks there, waits a second and sits inside; a vehicle without such parts is entered at its middle. `EmptyCar` puts each of the crew at its door, and `Game::FindFreePosition` moves it aside if somebody stands there already, so the six of a fire engine stand on both sides of it.

`IsChildEnabled` and `HasChild` ask the prototype whether a vehicle has the part, so `FOXGetRetp` takes only vehicles that carry one. The keys held count as well: scripts see both Ctrl and both Shift keys, and Alt as their priority key, which is a guess. With the left Ctrl key a patrol of AUBPlus is offered the tow truck, and commands set their priority anew by the keys at every click.

While somebody is selected the pointer is the picture the game has in `UI/Game/Icons/Cursor` for what a right click there would do: the one its script names with `SetCursor`, else the one named like the command. With a button picked it turns into the red sign where the command does not apply.

## Calls without an object

These commands are set up by a helper: the constructor of each calls `AlarmHelper::Init(name)`, a method of another class, without an object. CINT runs such a call on the object it comes from, so the `SetRestrictions` in it marks the command that called. The interpreter does the same when the helper has no fields of its own or is a base of the calling object, and inside the helper its own methods come first.

A helper with fields keeps its one object. Script calls may nest 200 deep before they are stopped; the Windows builds get a main stack of 16 MB for that (`.cargo/config.toml`), since 1 MB does not hold them.

## Messages and names

What a script shows with `Game::ShowHelpTextWindow` appears at the bottom of the window for eight seconds, the last four lines at most. AUBPlus reports every change of a vehicle's status this way, `FW AUB 01-KDOW-01 // Status 3`. It builds the radio name by cutting the vehicle's name up character by character, so a text is a buffer to scripts: `&name[17]` is the text from there on, `name[4] = 0` ends it there, and `strncmp` compares the first characters.

`EnableBlueLights` switches the beacons of a vehicle on and off, which the alarm of AUBPlus does through its command `VCmdBlue`. A vehicle that scripts create starts with them on, as in the game: AUBPlus ends the set-up of each vehicle with that command to switch them off.

## Samples

Scripts play samples: `Audio::PlaySample` for one that is heard everywhere, `Audio::PlaySample3D` for one at a place, repeated if the script says so. Both hand out a number, which `Audio::StopSample`, `Audio::IsPlaying`, `Audio::UpdatePos` and `Audio::SetVolume` take; `AttachSound` makes a sample move with a thing. A sample that does not repeat ends after the length its file gives, so `IsPlaying` answers the same with and without a window, and a file that is missing never plays.

The window plays wave and Ogg Vorbis files through `rodio`. A sample at a place is at full volume within 2000 units of the camera, fades from there and is silent beyond 16000; what is to the left or the right of the picture is louder on that side. `--volume 0.5` halves everything, `--volume 0` is silent.

The alarm of AUBPlus now sounds: the gong of the station (`GongWache1.wav`), the tone with every change of status, and the siren, `Audio/FX/Car Sounds/<prototype>/siren.wav` on repeat. A helper object keeps the siren going: every two seconds it asks whether the vehicle still drives (`IsMoving`, `IsCurrentAction("EActionFindPath")`, `GetNumActions`) and stops the sample when it does not, so the siren ends within two seconds of the arrival.

The mod sets the status of every vehicle while it builds its fleet, which is 70 tones in the first seconds.

## Soundtracks

`Audio::PlaySoundtrack` puts on one of the soundtracks in `Audio/Soundtracks/soundtracks.xml`, that of the mod if it has one of the name, else that of the game. A soundtrack is a list of pieces, each with a level, the piece that follows it (`prev` for the last one that does not lead back itself, `stop` for silence) and the levels it may change to.

`Audio::SetMusicLevel` changes to the piece of a level: with `start` from its beginning, with `fade_sync` at the place where the old one was, since the two are the same music in a loud and a quiet version. A change the piece does not list is left out, and a piece that lists none allows every change. That rule and the length of the fades, one and three seconds, are guesses.

No script starts music in the free play, so the game puts on `freeplay`, or `freeplay_d` on the map of the Deluxe edition; the short pieces of these two are not used yet. `--music` sets how loud the music is beside the samples, 0.5 if it is not given.

## Shift and calls of AUBPlus

A map gives objects commands of their own, on top of those of their prototype. On the freeplay map of AUBPlus the object `toggle` has `FOXCM_Schicht`, which starts the shift. The mod selects that object once its fleet stands (`Select`), so its buttons show without a click. It is not drawn, and neither are the dispatch desks the mod hides; such things are selected by scripts or with the number key a script put them on (`Game::AddToGroup`, 4 and 5 in AUBPlus). With the shift begun, the call manager of the mod picks calls. It keeps the scene of a call hidden until a vehicle it alarmed stands within reach (`GetObjectsInRange`) and then shows it: for the oil spill `FCM_105` a car, the oil and a witness, who looks like one of the map's civilians (`PersonList(ROLE_CIVILIAN)`).

A vehicle without a type, such as that car, is drawn but is not the player's: the list leaves it out and a click does not select it. What scripts say with `Mission::PlayHint` and `Game::ShowEvent` shows at the bottom like the help texts. Flags (`SetFlag`, `ClearFlag`, `IsFlagSet`) are kept by their names.

Objects that scripts create are drawn where the script puts them, up to 64 of one prototype at a time. Many of them have no model and are only there to run commands.

## The oil spill of AUBPlus

The oil spill of AUBPlus can be worked to its end. The crew gets out (`EmptyCar`). A firefighter takes `GetBindemittel` to the vehicle, walks to its equipment door and comes back with the command `UseBindemittel`, which a right click on a patch of oil then means. He walks to the patch, the mod waits ten seconds (`PushActionEmitParticles` shows no particles but takes its time) and gives the patch the prototype of bound oil (`ChangePrototype`), which the window draws in place of the old one. One load of binder lasts for three patches. With the broom (`GetBesen`, `UseBesen`) a bound patch is deleted. When all patches are gone and the group leader has questioned the witness (`AskPerson`), the mod says "Einsatz abgeschlossen".

A right click also hits a person, or an object of scripts within 2.5 m of the point where the click meets the ground, and no longer a vehicle below the ground: the mod keeps a marker vehicle 500 units under each patch, and a vehicle a script took off the ground (`SetPlacementNone`) now stays at the height the script gives it.

## Answers AUBPlus relies on

The scripts of the mod rely on three answers of the game, which are given like this. A thing has a part only if its prototype has it and no script switched it off: the mod switches a part on and then asks `HasChild` to learn whether it exists.

`System::GetEnvString("s_language")` is `de`, so the messages of the mod are German texts and no longer bare keys. A thing that is no person answers `GetRole` as a civilian does: the mod asks the vehicle of the scene for its role too and ends the call only if the answer is civilian or animal. What the game answers there has not been observed.

The `Role` in the prototype of a person says what it is: 1 a civilian, 2 one of the services, 3 a gangster and 5 an animal. That 4 is one who drowns follows from the gap.

## Wrecks and smoke

The wrecks of a crash are vehicles scripts create, and the tow truck takes only what is parked. So a civil car that scripts create counts as parked until it is given a path, and a vehicle of the services does not. `SetSmoking` has a car smoke with the emitter `SmokeAccidentCar`; it burns after the seconds of `SetSmokeLevelDuration`, or after 30, which is a guess like the place the smoke comes from.

`Game::FindFreePosition` looks for room beside vehicles too, by the outline of their models, so nobody who is freed lies in the wreck.

## Virtual objects

A virtual object of a map is more than a box: its record holds an outline, a height and the kind of ground it stands for, such as `Barricade`, `Deep Water`, `Rails` or `No vehicles`. That was checked on 1485 of them, on the 28 maps of the base game and the freeplay map of AUBPlus; 5 have no points.

`IsInsideVirtualObject`, `IsCollidingWithVirtualObject` and `Game::CollectObstaclesOnVirtualObject` go by outline and height; a thing counts as inside once its middle is, and what is hidden is not collected. `Game::IsWater` is true where a water of the map lies over the ground, at any height, since the scripts of the base game rule out bridges themselves; what its second argument switches is not known.

## Names and flags

The game compares names without regard to capitals. Its own missions show it: they ask for `injured`, `hacker` and `ice01` where the maps have `Injured`, `Hacker` and `Ice01`. `OF_CUTABLE`, what a chainsaw takes, is bit 9 of the flags of a prototype: bushes, hedges and trees have it, and AUBPlus added it to the one log its saw is meant for.

## Tools in hand

What a person holds hangs on the bone `hand_r` of its skeleton and moves with it. `SetEquipment` and `PushActionGetEquipment` choose the model by the name of the equipment (`EQUIP_SHEARS` is `Equipment/jawsoflife.v3o`), and `PlaceObjectInRightHand` puts another one there. Nothing in the data says which model and which pose go with which equipment.

The poses are those the scripts of AUBPlus pair with it, and how a tool lies in the hand was found by drawing every tool in its poses: most hang upright at their grip while the arm hangs down, weapons and signs lie in the hand as they are, and extinguisher, chainsaw and axe reach over to the left hand.

None of this was compared with the game. A coupled hose leaves its nozzle in the hand. Whoever is hurt or under arrest has empty hands. AUBPlus gives its jackhammer a picture that cannot be seen, because it uses that equipment for the pose alone.

## Animations

A person stands in the animation a script gives it: `SetAnimation` at once, `PushActionSwitchAnim` when its turn in the list of actions comes, and `SetIdleAnimation` names the one it has while no other is set. The poses come from the model's own `.vmo` file or from `Models/Persons/adult_anim.vmo`, which has 187 animations for all grown persons; a cycle is drawn with 20 poses a second, 60 at most.

`Specs/animationinfo.xml` gives each animation a mode. Those of mode 0 play once and stay at their last pose, those of mode 1 repeat until a script sets another; that the modes mean this is read off the lists, falling and sitting down being in the first.

A walk ends either. One that an action began also ends when the person has no action left: the firefighter of AUBPlus who spreads binder is in `usesaw` for the ten seconds that takes, and the mod never takes him out of it. What the game does at that point has not been observed.

Doors and gates move by the frames in their own model, which scripts set off by the same call.

## Hurting and healing

Persons can be hurt. `Injure` lays a person down (`layingwounded01`), and from then on it loses each second what `SetInjuredLifeDrain` says of its life (`GetLife`, `SetLife`), down to nothing. `Kill` makes it dead, which to scripts is something else than hurt (`IsInjured`, `IsDead`). `PushActionHeal` has one person treat another (`treatinjured1`, `IsBeingHealed`): the life comes back by 25 a second up to 1000, and a patient that is whole again stays down and loses no more. With the third argument set, as the scripts of AUBPlus use it, the life only stops running out for as long as the helper stays.

The 25 is a guess, and nobody dies of waiting yet. `Hurt` takes from the health instead, less what the person withstands of that kind of harm (`GetResistance`, `SetResistance`, otherwise its prototype), and one without any health left lies down as with `Injure`. One who falls in a fire loses no life by itself, that takes a script.

## Arrests

`PushActionArrest` puts a person under arrest in 2 seconds, or in 5 with the argument for a fight. One further away than 90 units is walked to first, up to 20 times if it moves on. Both are in the poses the game has for this (`arrest`, `arrestidle`, `fistfight`, `fistfightpol`).

From then on the two are linked (`IsLinkedWithPerson`, `GetArrested`, `GetArrestedID`), the arrested person follows 45 units behind and does not walk by itself. `PushActionPutInCar` puts it into a vehicle, where it takes one of the places for transport, `PushActionRelease` lets it go, and it is also free when the officer is hurt.

A mission hears `EActionArrestPerson` before and `EActionLinkPerson` and `EActionPutInCar` after. Times, distances and the place behind the officer are guesses; the last follows from the arm the pose holds out. `SetBehaviour` and `SetFleeing` are remembered for `GetBehaviour` and `IsFleeing`; who is set to flee runs along the path the mission has for it.

## Medical calls of AUBPlus

The medical calls of AUBPlus build on this. One of the two paramedics of an ambulance gets out with the emergency case and the command `heal`, which a right click on the victim means. A lightly hurt person sits (`sit02`, command `FOXCMINJURED`), is treated for 20 to 40 seconds, and the mod ends the call.

A badly hurt one the paramedic can only hold, and the mod says "Kann Person nicht transportfähig machen!"; the emergency doctor of the NEF takes over and heals it. After that the game has the person carried to the ambulance and driven to hospital.
