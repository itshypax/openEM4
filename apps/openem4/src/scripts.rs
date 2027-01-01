//! Runs the scripts of the game and of a mod against the things on the map.
//! Scripts see every object as a `Thing`. What they change is listed in `Stage::changes`,
//! which the world reads to follow them.
use serde::{Deserialize,Serialize};
use std::{cell::RefCell,collections::{BTreeMap,BTreeSet,HashMap,VecDeque},fs,path::{Path,PathBuf},rc::Rc,sync::Arc};
use em4_formats::{e4m::{self,Ambience,Area,BridgePoint,Condition,Course,Gate,Halt,Landing,Liquid,Map,Medium,Scoring,Stop,Talk,Trigger,View,Waits,EVERYONE},e4p_assembly::{self,FireChild,RigidBody},emitter};
use em4_script::interp::{format,Host,Interp,Module,Value};
use crate::{funds::Funds,game::{word,Word},hud};
use crate::{airlift::Freight,assets,daylight,goals,film::{above,Film},ladder::{self,Ladder},music::Music,rails::{Event,Rails},signals::{self,Crossing},voices::{self,State},weather::Weather};
mod bodies;
pub mod city;
mod crowd;
mod desk;
mod exists;
mod more;
pub(crate) mod freeplay;
pub mod saved;
pub mod shared;
mod signs;
pub use crowd::{lane_of,Direct};
pub use desk::{Desk,Dialog};
use bodies::{Fall,Shape,Strike};
use crowd::Source;

/// The kinds of things by the names scripts use, with the numbers the map stores for them.
// Scripts ask for the kind of a thing as `ACTOR_` and for all things of a kind as `TYPE_`.
const KINDS:[(&str,i64);15]=[("ACTOR_PATH",PATH),("ACTOR_SPAWNPOINT",SPAWN),("ACTOR_FLOOR",FLOOR),("ACTOR_STREET",STREET),("ACTOR_OBJECT",OBJECT),("ACTOR_HOUSE",HOUSE),("ACTOR_VEHICLE",VEHICLE),("ACTOR_PERSON",PERSON),("ACTOR_VIRTUAL",VIRTUAL),("ACTOR_OPEN_HOUSE",OPEN_HOUSE),
 ("TYPE_OBJECT",OBJECT),("TYPE_HOUSE",HOUSE),("TYPE_VEHICLE",VEHICLE),("TYPE_PERSON",PERSON),("TYPE_OPEN_HOUSE",OPEN_HOUSE)];
pub const OBJECT:i64=2;
pub const VEHICLE:i64=8;
pub const PERSON:i64=16;
pub const HOUSE:i64=4;
/// A house that can be entered.
pub const OPEN_HOUSE:i64=8192;
/// How high a door may lie above the ground to be walked into, and how far from the floor of a house one may stand to be in it. About 40 units are a metre.
const STEP:f64=100.0;
/// Where those who leave a vehicle stand: this far from its middle to the side, and this far from each other.
const BESIDE:f64=90.0;
const APART:f64=40.0;
/// How near to the middle of a person a shot has to pass to hit it, and how far up or down that is looked for.
const GIRTH:f64=15.0;
const LEVEL:f64=60.0;
/// How far the middle of a person stays off a vehicle, and how far the end of the longest one is from its middle.
const CLEAR:f64=15.0;
const LONGEST:f64=500.0;
// No object of a map is the ground or a street, so these two numbers are free.
const FLOOR:i64=1;
const STREET:i64=1<<20;
const VIRTUAL:i64=64;
/// A place of the map that can burn, apart from every object.
const LOOSE_FIRE:i64=128;
/// The lines of a map are no things. The number is this engine's own.
const PATH:i64=0x7005;
const SPAWN:i64=0x7006;
/// Where a new action goes in the list of a thing. Scripts only pass these names on, so the numbers are free.
const ORDERS:[(&str,i64);3]=[("ACTION_NEWLIST",NEW_LIST),("ACTION_APPEND",APPEND),("ACTION_INSERT",INSERT)];
const APPEND:i64=1;
/// The roles of persons by the numbers in the `Role` field of their prototypes. No prototype has the 4, which leaves it for the one who drowns.
const CIVILIAN:i64=1;
const SQUAD:i64=2;
const GANGSTER:i64=3;
/// What the mission answers when it is asked how it stands, and what it wants of a thing at the end of its path.
const FAILED:i64=1;
const SUCCEEDED:i64=2;
const STAY:i64=1;
/// How far apart the places are at which a hose bends.
const LAYS:f64=60.0;
/// The ways a line of the map can be followed, as scripts call them.
const COURSES:[(&str,Course);4]=[("PATH_FORWARD",Course::Forward),("PATH_BACKWARD",Course::Backward),("PATH_CIRCLE",Course::Circle),("PATH_PINGPONG",Course::Returns)];
const ROLES:[(&str,i64);5]=[("ROLE_CIVILIAN",CIVILIAN),("ROLE_SQUAD",SQUAD),("ROLE_GANGSTER",3),("ROLE_DROWNING",4),("ROLE_ANIMAL",ANIMAL)];
const NEW_LIST:i64=0;
/// The bit in the restrictions of a command that makes a click run it at once, on the caller itself.
/// Scripts join restrictions with `|`, so it lies above every number an unknown name stands for.
const SELF_EXECUTE:i64=1<<40;
/// The flag of what has a use, such as a switch. The maps have it at those a script only takes it from.
const USABLE:i64=0x4;
/// What the restrictions of a command ask of its target by the flags it has, each a bit above that one, and after those what
/// they ask of its state. `FREE` are those that nothing here can answer yet, which stop no command.
const MARKS:[(&str,i64);16]=[("RESTRICT_SHOOTABLE",SHOOTABLE),("RESTRICT_FLOTSAM",FLOTSAM),("RESTRICT_USABLE",USABLE),("RESTRICT_PULLABLE",PULLABLE),("RESTRICT_CUTABLE",CUTTABLE),("RESTRICT_TRANSPORTABLE",TRANSPORTABLE),("RESTRICT_RECOVERABLE",RECOVERABLE),
 ("RESTRICT_HASFIREEXT",HAS_EXTINGUISHER),("RESTRICT_HASSHEARS",0x20000),("RESTRICT_HASCHAINSAW",0x40000),("RESTRICT_HASFIREHOSE",0x80000),
 ("RESTRICT_HASJUMPPAD",0x100000),("RESTRICT_HASROADBLOCK",0x200000),("RESTRICT_HASFLASHGRENADE",0x400000),("RESTRICT_HASFIREAXE",0x800000),
 // Nothing in the data of the base game is marked for this, so its bit is not known and `Planate` has no target.
 ("RESTRICT_BULLDOZABLE",0)];
const STATES:[&str;7]=["RESTRICT_BURNING","RESTRICT_NOTBURNING","RESTRICT_NOTDESTROYED","RESTRICT_NOTINJURED","RESTRICT_NOTARRESTED","RESTRICT_NOTLINKED","RESTRICT_COOLABLE"];
const FREE:[&str;1]=["RESTRICT_IDLE"];
fn restriction(name:&str)->Option<i64>{
 if name=="RESTRICT_SELFEXECUTE"{return Some(SELF_EXECUTE);}
 if FREE.contains(&name){return Some(0);}
 MARKS.iter().map(|(name,_)|name).chain(&STATES).position(|known|*known==name).map(|i|SELF_EXECUTE<<(i+1))
}
/// Whether a command wants the hose of who carries one coupled to something, or not.
const COUPLED:i64=1;
const UNCOUPLED:i64=2;
/// What a command asks of who carries it out and of its target, besides what its own script checks. The game's commands
/// leave to this what mods still have in `CheckPossible`.
#[derive(Clone,Default)]
struct Rules {
 /// What has to be on the map for the player to be shown it.
 exists:i64,
 restrictions:i64,equipment:Option<i64>,callers:Option<i64>,hose:i64,source:i64,
 /// Whether it fetches equipment, which the game keeps in a menu of its own, and whether a double click has it done to oneself.
 fetches:bool,twice:bool,
 /// Whether it stays chosen after a click on a target, for the next one.
 stays:bool,
 /// Whether who carries it out is no longer selected after that.
 // shortcut: only where a script says so. The game says for many that it is not, and for none that it is, yet fighting a fire goes on to the next one only with somebody selected.
 frees:bool,
 /// Those of one group share a place among the buttons, which the first of them takes where several could have it.
 group:i64,leads:bool}
/// What a mission answers to have an action left out.
const SKIP:i64=1;
/// How far a thing is burnt down, as scripts compare it with `GetBurningStatus`.
pub const HALF_BURNT:i64=1;
pub const BURNT:i64=2;
const INSERT:i64=2;
/// Actions of one thing that may run in one step, so that a command which calls itself without a wait cannot hang the game.
const ACTIONS_PER_STEP:usize=64;
/// The life of a person that is whole; the scripts of AUBPlus give a hurt one between 1 and 999.
const WHOLE:f64=1000.0;
/// The commands that fetch equipment share a group, and the button that unfolds them goes by this name.
const GEAR_GROUP:i64=GROUPS;
/// The groups of commands the game itself has, above all the numbers mods take for theirs.
const GROUPS:i64=1<<24;
/// How a thing stands on the ground: not at all, or in one of several ways that make no difference here.
const PLACEMENTS:[(&str,i64);5]=[("PLACEMENT_NONE",0),("PLACEMENT_CUSTOM_PLACEMENT",1),("PLACEMENT_AXISALIGNED",2),("PLACEMENT_BOXALIGNED",3),("PLACEMENT_ALIGNED_CORNERS",4)];
const COMMAND_GROUPS:[&str;16]=["GETEQUIPMENT","UNLOADVEHICLE","SHIPDROP","SEARCHLIGHT","PICKUP","LIGHT","CRANE","CANNON_WAW","INSTALL","DRAW_WEAPON","DLK_BASKET","CARRY_PERSON","ARREST","DOG","PULLING","FIREHOSE"];
/// The restriction of a command for a hydrant that one also gives by a click on oneself, as taking the hose off.
const HYDRANT_OR_SELF:i64=4;
pub const FETCH:&str="GetEquipment";
const NEGOTIATOR:&str="profiler";
/// Who somebody of the squad is, by how the name of his prototype begins.
// shortcut: no prototype says it in a number, and mods may name theirs otherwise; ask the units who rides in what once one does.
const PERSON_TYPES:[(&str,&str);13]=[("doctor","PT_DOCTOR"),("paramedic","PT_PARAMEDIC"),("firefighternorm","PT_FIREFIGHTER_NORMAL"),("firefightermask","PT_FIREFIGHTER_MASK"),
 ("firefighterabc","PT_FIREFIGHTER_ABC"),("diver","PT_DIVER"),("leaderrescuedog","PT_LEADERRESCUEDOG"),("policeman","PT_POLICEMEN"),(NEGOTIATOR,"PT_PSYCHOLOGIST"),
 ("scout","PT_SCOUT"),("sharpshooter","PT_SHARPSHOOTER"),("shooter","PT_SHOOTER"),("engineer","PT_ENGINEER")];
/// Life a treatment gives back each second, while the injury goes on taking `BLEEDING`.
const HEALING:f64=10.0;
/// Life a hurt person loses each second where neither map nor script says how much.
const BLEEDING:f64=2.0;
/// How long whoever has run out of life can be brought back, how long a doctor tries, how often it works, and the life it gives.
// shortcut: only the first was measured in the game, which speaks of tries that fail; the others are guesses until somebody is brought back there.
const REVIVABLE:f64=30.0;
const ATTEMPT:f64=8.0;
const REVIVES:f64=0.5;
const REVIVED:f64=50.0;
/// What training does: how much faster who is fit walks and treats, what better clothes keep off of fire and shots, and how
/// much harder somebody hits who has learnt to aim.
// shortcut: all guesses, the game only has words for it; a firefighter withstands 3000 of fire and a pistol does 200. Measure them in the game.
pub const FIT:f64=1.25;
const CLOTHES:[(i64,f64);2]=[(FIRE,1500.0),(SHOT,100.0)];
const SKILLED:f64=1.5;
/// How much life a hurt person needs to outlive the way to hospital: on the road, and in the faster helicopter.
// shortcut: the texts of the game have the rule but no numbers, so both are guesses; read them off the symbols in its info bar.
const OUTLIVES:[f64;2]=[400.0,200.0];
/// The vehicle that treats whom it carries, with no doctor aboard.
const ITW:i64=20;
/// How far ahead of its bearer the place of one carried over the shoulder is: the two animations of such a pair were
/// made with the hurt person lying before the one who takes it up, and they keep that distance.
// shortcut: read off the poses, where 55 puts the body on the bearer's shoulder; measure it in the game.
pub const BURDEN_AHEAD:f32=55.0;
/// How far from its bearer somebody lies before and after that. The poses of lying begin 10 further ahead than the pair does.
const LAID:f32=45.0;
/// How far ahead the place is that somebody looks at who is to look in a direction.
const AHEAD:f32=100.0;
/// The animation of who takes somebody over the shoulder or down from there, the one that goes with it, and its seconds.
pub const HEAVES:[(&str,&str,f32);2]=[("getinjuredup","getinjuredup02",2.134),("putinjuredup","putinjuredup02",4.167)];
/// How a stretcher team lifts the stretcher and sets it down, whether somebody lies on it or not.
const STRETCHER:[(&str,f32);2]=[("paramedicget",1.168),("paramedicput",1.167)];
/// The animations of a person that lies hurt and of one that treats it.
// shortcut: one for every injury, pick it by the reason of the injury once it is known which the game takes.
pub const LYING:&str=crate::assets::LIES;
pub const TREATING:&str="treatinjured1";
/// The one of a marksman who aims.
const AIMS:&str="targetrifle";
/// The one of a diver who goes down.
pub const DIVING_DOWN:&str="diverdown";
/// What a fire loses of its temperature each second for each unit of energy it is fought with.
const QUENCHING:f64=1.0;
/// The bits in the `Flags` field of a prototype that say what its objects carry.
/// Read off the data: the info texts of the base game list what is on board of each vehicle, and the flags of their
/// prototypes differ by just as many bits. The engine has extinguisher and axe, the tanker the hose besides, the
/// personnel carrier the road block and the van of the special unit the flash grenade besides. Shears, saw and jump
/// pad are all on the rescue vehicle alone; which of its three bits is which follows from who has them in AUBPlus.
const HAS_EXTINGUISHER:i64=0x10000;
/// What a tow truck or a crane may take away, a flag of the prototype as the others are.
const TRANSPORTABLE:i64=0x10;
/// The emitter of the game for a car that smokes after a crash, and where on the car its bonnet is.
const CAR_SMOKE:(&str,[f32;3])=("SmokeAccidentCar",[50.0,0.0,40.0]);
/// How many seconds a car smokes before it burns while no script says otherwise.
const SMOULDER:f64=30.0;
/// The types of vehicles that belong to nobody who comes to help: a car, a taxi and a bus.
const CIVIL_CARS:[i64;3]=[0,25,26];
/// What a crane may lift: cars, trucks, wrecks and rubble have it, read off the data as the others.
const RECOVERABLE:i64=0x800;
/// What fits in the shovel of a bulldozer: rubble, barrels, crates and garbage have it, read off the data as well.
const SHOVELABLE:i64=0x8000;
/// What a chainsaw or an axe may cut down. Bushes, hedges and trees have it, and AUBPlus gave it to the log its saw takes.
const CUTTABLE:i64=0x200;
/// What a person can drag away: barrels, chairs, bicycles and the smaller rubble have it. The highest bit is no prototype's: in
/// the maps those persons have it who are trapped in a vehicle or under rubble.
const PULLABLE:i64=0x20;
const TRAPPED:i64=1<<31;
/// The flag of a vehicle somebody is trapped in. Its bit is not known, because the maps name who it is instead.
const ENCLOSING:i64=1<<41;
/// The bit of a house that can be entered; those that cannot be got at do not have it.
const ACCESSIBLE:i64=0x40;
/// The bit of a house that can be entered whose door is locked: six houses in the maps have it, that of the hostages for one.
const LOCKED:i64=0x2;
/// The bit of what one may shoot at: all persons and vehicles have it, and of the objects gas bottles, tanks and pumps.
const SHOOTABLE:i64=0x100;
/// The bit of what a command wants that asks for flotsam: the field to throw at in the tutorial, the girders of mission 16.
const FLOTSAM:i64=0x1000;
/// The tools that free somebody, as the numbers of what is held.
const SHEARS:i64=0x8;
const CHAINSAW:i64=0x40;
const CUSHION:i64=0x200;
const CARRIED:[(&str,i64);10]=[("OF_USABLE",USABLE),("OF_USABLE_WITH_MEGAPHONE",TALKABLE),("OF_HAS_FIRE_EXTINGUISHER",HAS_EXTINGUISHER),("OF_HAS_SHEARS",0x20000),("OF_HAS_CHAINSAW",0x40000),("OF_HAS_HOSE",0x80000),
 ("OF_HAS_JUMPPAD",0x100000),("OF_HAS_ROADBLOCK",0x200000),("OF_HAS_FLASHGRENADE",0x400000),("OF_HAS_FIREAXE",0x800000)];
/// The flag of a house somebody inside can be talked to in. No map sets it, only the script of mission 3, so its bit is not known;
/// this one lies above those of the maps.
const TALKABLE:i64=1<<40;
/// How civilians behave who are beside themselves. The number is this engine's own.
const PANIC:i64=0x7180;
/// Within which distance a person takes hold of another, for how many seconds it has to until that one is under arrest, and for
/// how many if the other fights back.
// shortcut: guesses, and the police always win; measure them in the game and let the weaker side lose once persons fight on their own.
const GRASP:f64=90.0;
const ARREST:(f32,f32)=(2.0,5.0);
/// How often one follows who walks away from an arrest before giving up.
const CHASES:u8=20;
/// How far behind the one who leads it an arrested person walks: it stretches an arm out to him.
// shortcut: read off that pose, measure it in the game.
pub const LED_BEHIND:f32=45.0;
/// The animations of an arrest: who makes it and who suffers it, without a fight and with one, and an arrested person standing.
const ARRESTING:[(&str,&str);2]=[("arrest",ARRESTED),("fistfightpol","fistfight")];
pub const ARRESTED:&str="arrestidle";
/// A person that is neither hurt nor carried nor arrested.
const NORMAL:i64=0;
/// How many times the `heatres` of its material a person bears before each degree more takes one of its health a second,
/// and how large a person is for the heat that reaches it.
const BEARS:f64=4.0;
const WARMED:f64=50.0;
/// How many seconds of smoke a second of cooling makes up for.
const UNSMOKING:f64=10.0;
/// How many seconds what an explosion throws up can be seen: longer than any effect of one lasts.
const EXPLOSION:f64=15.0;
/// What an explosion sounds like: one of six samples.
// shortcut: no data names them, so which one belongs to what is a guess; listen for it in the game.
const BOOM:&str="mod:Audio/FX/destruction/explosion0";
/// The share of the force of an explosion that somebody right at it loses of its health.
// shortcut: measured at a car only, whose force is 3500; measure a second material once an explosion seems too weak or too strong.
const SHATTERS:f64=0.3;
/// The reasons for an injury that the engine itself gives, numbered like the resistances in a prototype.
// shortcut: which reason the game gives for an explosion is not known; take it over once a script is seen to ask for it.
const FIRE:i64=1;
/// The injury the maps give those who are in the water.
const DROWNED:i64=4;
const ANIMAL:i64=5;
const GANGSTER_ROLE:i64=3;
/// How gangsters behave, by the names scripts use. The numbers are this engine's own.
const GANGSTERS:[&str;10]=["ATTACKALL","ATTACKSQUAD","ATTACKSQUAD_SMART","CIVILARMED","CIVILUNARMED","FISTFIGHT","GUARDHOSTAGE","GUARDPASSAGE","THROWMOLOTOV","THROWSTONES"];
const BEHAVIOURS:i64=0x7100;
/// Those that open fire by themselves on whoever they have in range.
const HOSTILE:[&str;3]=["ATTACKALL","ATTACKSQUAD","ATTACKSQUAD_SMART"];
const PISTOL:i64=0x1;
const RIFLE:i64=0x2;
/// What scripts give to whoever stands at a gun of the map: the gun is seen and heard to fire, and the mission sees to that.
const GUN:i64=0x4;
/// How wide a person sees to both sides, in degrees, unless a script says otherwise.
// shortcut: a guess, the scripts only ever widen it to 360; watch when the machine guns of the map d01 open fire in the game.
const SIGHT:f64=180.0;
/// What missions read in place of a target from somebody who looks round for mines: -2.
const AROUND:u64=u64::MAX-1;
const SHOT:i64=2;
/// What a shot does: how much health it takes, how far it reaches, the seconds from one to the next, how it looks, and where the muzzle is then.
// Those of pistol and rifle are in the settings of the game, `em4.cfg`, but for the power of the rifle.
struct Weapon {power:f64,reach:f64,pause:f64,shoots:&'static str,muzzle:[f32;3]}
const WEAPONS:[Weapon;3]=[Weapon{power:200.0,reach:750.0,pause:1.0,shoots:"pistolshoot",muzzle:[25.0,0.0,90.0]},Weapon{power:1000.0,reach:2048.0,pause:2.0,shoots:"shootrifle",muzzle:[45.0,0.0,65.0]},
 Weapon{power:200.0,reach:2048.0,pause:1.5,shoots:"",muzzle:[0.0;3]}];
/// How often a gunman walks after a target that is out of range before he gives up.
const PURSUITS:u8=3;
/// The share of the reach somebody goes up to, so that a step of the target does not take it out of range again.
const CLOSER:f64=0.8;
/// The units of the numbers `SetShootRange` takes: the missions divide the ranges of theirs by it.
const SHOOT_UNIT:f64=50.0;
/// What is thrown: what the script calls to throw it, what the game calls the action, what it is held as and its model.
struct Missile {call:&'static str,event:&'static str,gear:i64,model:&'static str,swing:&'static str}
const MISSILES:[Missile;3]=[Missile{call:"PushActionThrow",event:"EActionThrow",gear:0x2000,model:"flashgrenade",swing:"throwgrenade01"},
 Missile{call:"PushActionThrowMolotov",event:"EActionThrowMolotov",gear:0x4000,model:"bottle",swing:"throwgrenade02"},
 Missile{call:"PushActionThrowStone",event:"EActionThrowStone",gear:0,model:"demonstr_brick01",swing:"throwgrenade02"}];
const GRENADE:usize=0;
const MOLOTOV:usize=1;
const STONE:usize=2;
/// How far one throws, how fast it flies, how high it rises for each unit it goes, and the seconds until it leaves the hand and until the next.
// shortcut: guesses, but for the seconds in the hand, which are those of the animation; no file has them.
const THROW:(f64,f64,f64,f32,f32)=(800.0,700.0,0.25,0.5,3.0);
/// How far from where it lands a grenade blinds and for how many seconds, how far a bottle burns people and how
/// close a stone hits, and what each takes of their health.
// shortcut: guesses. The game says that a grenade blinds for a few seconds and hurts nobody.
const BLINDS:(f64,f64)=(300.0,8.0);
const BURNS:(f64,f64)=(120.0,500.0);
const STONES:(f64,f64)=(60.0,100.0);
/// How far from the middle of a thing its places to burn can be.
const SPREADS:f64=1500.0;
/// How near an armed gangster has to be for civilians to run, unless a script says otherwise, and how far they then run for each unit of that.
// shortcut: guesses. Missions only ever switch this off for some of their gangsters, so the others do scare people, from how far no file says.
const SCARES:(f64,f64)=(400.0,1.5);
const BANG:&str="mod:Audio/FX/equipment/Stungrenade01.wav";
const BLAZE:&str="mod:Audio/FX/destruction/molotov01.wav";
const SHOT_SOUND:&str="mod:Audio/FX/equipment/Shot01.wav";
/// How long the flash shows, by its file.
const FLASH:f64=0.35;
const MUZZLE:&str="muzzleflash01";
/// How long somebody waits for a bus that does not come, in seconds, how near a path has to pass a stop, and how much of
/// the way from the kerb to the middle of the bus is left to walk. All three are guesses.
const PATIENCE:f32=180.0;
const TO_STOP:f64=600.0;
const TO_DOOR:f64=0.6;
/// How near the end of a path somebody has arrived, if a script does not say.
const ARRIVED:f64=100.0;
/// The areas somebody can dive in, by the terrain the maps give them.
const DIVING:&str="Diver";
/// The units a second one step of the speed of `PushActionMoveToPoint` is, and the speed of what has none of its own yet.
const PACE:(f64,f64)=(20.0,10.0);
/// The units a second one step of every other speed is: that of vehicles, of persons and of paths.
pub const STRIDE:f64=50.0;
/// How fast persons go, those apart who are in a hurry, and a vehicle that no unit file gives a speed.
const WALKS:f64=2.0;
const HURRIES:(f64,[&str;2])=(4.0,["firefighternorm","policeman_"]);
const DRIVES:f64=15.0;
/// The units of a map in a metre.
const METRE:f64=40.0;
/// Work one person does on something, as the action a script gives, the name missions hear it by, its seconds and how it looks.
// shortcut: the animations go by their names, no file of the game says which work they are for; compare with the game.
const WORK:[(&str,&str,f64,&str);6]=[("PushActionUse","EActionUse",3.0,"useobjmid"),("PushActionNegotiate","EActionNegotiate",5.0,"talkmegaphone"),("PushActionAskPerson","EActionAskPerson",3.0,"talkto"),
 ("PushActionScoutHouse","EActionScout",5.0,"scout_work"),("PushActionCheckVictim","EActionCheckVictim",5.0,TREATING),("PushActionRepair","EActionRepair",10.0,"useobjmid")];
const BLAST:i64=0;
/// The dog of a dog team, the animations it searches and barks in, and how loud it does.
const RESCUE_DOG:&str="mod:Prototypes/Persons/Ambulance/rescuedog.e4p";
const SNIFFING:&str="snif";
const BARKING:&str="bark";
const BARK_SOUND:&str="mod:Audio/FX/animals/dog01.wav";
/// How far off a dog notices who lies hurt, how far it goes from one place to sniff at to the next, how far the rounds
/// it makes lie apart, and for how many seconds it sniffs and is quiet between two barks.
// shortcut: guesses but for the 4000 that mission d02 gives its dogs; watch a dog in the game.
const SCENT:f64=1500.0;
const STRAY:f64=1000.0;
const ROUNDS:f64=2000.0;
const SNIFFS:f32=2.0;
const BARKS:f32=3.0;
/// The kinds of contamination. Each has the number of the injury it leads to, as AUBPlus takes one for the other. Of the
/// eight resistances the suits against such substances have only the last three, and the light one leaves out the first.
const CONTAMINATIONS:[(&str,&str,i64);3]=[("CONTAMINATION_ATOMIC","INJUREREASON_CONTAM_ATOM",5),("CONTAMINATION_CHEMICAL","INJUREREASON_CONTAM_CHEM",6),("CONTAMINATION_BIOLOGICAL","INJUREREASON_CONTAM_BIO",7)];
/// What a contaminated person loses of its health each second.
// shortcut: the game's own texts say that such people get worse until they are hurt, not how fast; measure it in the game.
const SICKENING:f64=5.0;
/// How far the jet of a hose carries and how hard it hits when its holder picks the fire himself.
// shortcut: the reach is a guess and the energy is what AUBPlus gives its own order for a hose, measure both in the game.
const JET:(f64,f64)=(600.0,20.0);
/// The place on a vehicle a hose is coupled at, as `PushActionMove` is told it. The number is this engine's own.
const CONNECTOR:i64=0x7001;
/// The place on a vehicle where its load comes down, as `GetTargetPoint` is asked for it.
const UNLOAD_POINT:i64=0x7002;
/// Where one gets into the basket of a turntable ladder, and where the ladder parks to reach the window of a house.
const BASKET_BASE:i64=0x7003;
const WINDOW_PARKING:i64=0x7004;
/// Behind a vehicle, where the hurt go in.
const REAR_DOOR:i64=0x7006;
/// The bank from which the bridge layer puts its bridge over the water.
const BANK:i64=0x7007;
/// In front of a house, where those inside hear a megaphone, and how far from its door that is.
// shortcut: ten metres are a guess, measure it in the game.
const MEGAPHONE:i64=0x7008;
const HEARD:f64=400.0;
/// Where a thing is in range of the weapon somebody holds.
const IN_RANGE:i64=0x7009;
/// On the bank at a landing stage, where the truck lets its boat into the water. The stage is given by its number.
const SLIP:i64=0x700a;
/// How far from the middle of a landing stage the truck and the boat are, and where people get off, as shares of its radius.
const BERTH:(f64,f64)=(0.7,0.4);
/// The piece of the bridge, half its length, the seconds each takes, how far beside the bridge a click still means it and
/// how far from its end the vehicle stands meanwhile.
// shortcut: the pieces lie end to end and a little into each other, and all but the first number is a guess; watch the game lay one.
const PONTOON:(&str,f32,f32,f64,f64)=("mod:Prototypes/Vehicles/TEC/fgrb_ponton_super.e4p",112.6,1.0,120.0,260.0);
/// What a thing that falls may pass through: everything, or the ground alone. The numbers are our own.
const THROUGH:[(&str,i64);2]=[("PHYSIC_COLLISION_NONE",0x7101),("PHYSIC_COLLISION_NOWORLD",0x7102)];
/// How far below the ground what falls through it is let go.
const ABYSS:f64=2000.0;
/// The seconds of a step of the physics, as mission 8 counts them, and how much faster what falls gets each second.
const PHYSICS:(f64,f64)=(1.0/30.0,392.0);
/// How far from the wall the ladder parks and how far in front of it one gets into the basket, how far from the window
/// the basket stops, and the seconds it takes to stand on its supports and to get the basket up.
// shortcut: guesses from the length of the vehicle; measure them in the game.
const LADDER:(f64,f64,f64,f32,f32)=(330.0,190.0,60.0,4.0,10.0);
/// The seconds a vehicle takes to stand on its supports.
pub const BRACING:f32=LADDER.3;
/// Where the basket of a ladder that stands in the open goes to fight a fire: how far ahead of the turntable and how high.
/// Then how far its cannon carries and how fast the ladder turns to the next fire, in radians a second.
// shortcut: guesses as well.
const SPOUT:(f64,f64,f64,f64)=(350.0,400.0,1000.0,0.5);
/// How a helicopter flies: how high above the ground and what it hovers over, how fast it goes at most, gains speed, gains
/// height and turns, each in a second, and the seconds somebody is on its rope.
// shortcut: how fast it turns and how long the rope takes are guesses, the rest was measured in the game.
pub const FLIGHT:(f64,f64,f64,f64,f64,f32)=(1000.0,987.0,1000.0,600.0,1.2,8.0);
/// Near the ground it goes up and down the slower the lower it is: what it makes of its height each second, and the least.
const LIFT:[(f64,f64);2]=[(0.75,80.0),(1.35,100.0)];
/// How far ahead a helicopter looks out for what is in its way, the room its rotor needs to each side of it and how far
/// above it flies. Guesses too.
const CLEARANCE:(f64,f64,f64)=(1500.0,150.0,150.0);
/// How high above the feet of a person the rope holds: at the hip, which is the origin of the two animations for that.
pub const HARNESS:f64=54.0;
/// How far below its end the middle of the stretcher hangs.
pub const LITTER:f64=16.0;
/// How many seconds the vehicle for it takes to decontaminate whom it takes in at a time.
// shortcut: a guess, and nothing shows the time that is left; measure it in the game.
const WASHING:f32=10.0;
/// How far from a helicopter that lands no vehicle and no house may stand.
const LANDING:f64=350.0;
/// How far a crane reaches, how high it lifts a load and how fast it moves one, in units and in units a second.
// shortcut: AUBPlus says itself that beyond 700 a load is too far; height and speed are guesses, measure them in the game.
const CRANE:(f64,f64,f64)=(700.0,150.0,80.0);
/// How many seconds a crane needs to put its arm out or to take it in.
// shortcut: a guess, measure it in the game.
const ARM_OUT:f32=6.0;
/// The flag of a thing that is out of sight, the same as hiding it. The number is this engine's own.
const HIDDEN:i64=0x7003;
/// How far outside a connector the person stands who couples a hose to it.
const COUPLING:f32=35.0;
/// A fire hose in a person's hands, one of `GEAR`.
const HOSE:i64=0x10;
const AXE:i64=0x100;
const EXTINGUISHER:i64=0x80;
/// Where the samples of tools lie.
const TOOL_SOUNDS:&str="mod:Audio/FX/equipment/";
/// What a command asks for that fights fires: a hose or an extinguisher.
const QUENCHERS:i64=HOSE|EXTINGUISHER;
const ROADBLOCK:i64=0x400;
/// Marks what a road block can be taken from.
const HAS_ROADBLOCK:i64=0x200000;
const HAS_CUSHION:i64=0x100000;
/// A road block as it rolls out and once it lies, how long it is, how far ahead of whoever lays it it starts, and the
/// seconds it takes, which are those of its animation.
const BLOCKS:([&str;2],f64,f64,f64)=(["mod:Prototypes/Objects/Equipment/roadblock.e4p","mod:Prototypes/Objects/Equipment/roadblock02.e4p"],500.0,40.0,1.33);
/// How far a water cannon carries, and for how many seconds those it hits do nothing but back off.
// shortcut: both are guesses, measure them in the game.
const CANNON:(f64,f64)=(800.0,2.0);
/// How far from a door one stands before or behind it, unless a script says how far.
// shortcut: a guess, a little more than a person is wide; measure it in the game.
const THRESHOLD:f64=50.0;
/// The height of a person.
const TALL:f32=70.0;
/// The radius of a person.
const BODY:f64=20.0;
/// What persons hold: the name scripts have for it, its number, its model and how one stands and walks with it. The
/// numbers are this engine's own, each a bit, as scripts add up what somebody may hold.
// shortcut: models and poses are matched by their names and by where the hands are in a pose; watch in the game which ones it takes.
const GEAR:[(&str,i64,&str,&str,&str);20]=[
 ("EQUIP_FIREHOSE",HOSE,"firehose01","idleequipped","walkequipped"),
 ("EQUIP_PISTOL",0x1,"gun","idlegun","walkgun"),
 ("EQUIP_RIFLE",0x2,"rifle","idlerifle","walkrifle"),
 ("EQUIP_DUMMYRIFLE",0x4,"dummyrifle","idlerifle","walkrifle"),
 ("EQUIP_SHEARS",0x8,"jawsoflife","idleequipped2","walkequipped2"),
 ("EQUIP_JACKHAMMER",0x20,"jackhammer","idleequipped2","walkequipped2"),
 ("EQUIP_CHAINSAW",0x40,"chainsaw","idleequipped2","walkequipped2"),
 ("EQUIP_FIRE_EXTINGUISHER",0x80,"fireextinguisher","idleequipped2","walkequipped2"),
 ("EQUIP_FIREAXE",0x100,"fireaxe","idleequipped3","walkequipped3"),
 // It is as long as a man is broad, and no walk has the arms for that.
 ("EQUIP_JUMPPAD",0x200,"jumppad01","holdobj2","runequipped4"),
 ("EQUIP_ROADBLOCK",0x400,"roadblock","idleequipped","walkequipped"),
 ("EQUIP_REDIRECTSIGN",0x800,"scoop","idleequipped","walkequipped"),
 ("EQUIP_STARTERFLAG",0x1000,"starterflag","idleequipped","walkequipped"),
 ("EQUIP_FLASHGRENADE",0x2000,"flashgrenade","idleequipped","walkequipped"),
 ("EQUIP_BOTTLE",0x4000,"bottle","idleequipped","walkequipped"),
 ("EQUIP_EMERGENCY_CASE",0x8000,"emcase","idleequipped","walkequipped"),
 ("EQUIP_THW_CASE",0x10000,"thwbag","idleequipped","walkequipped"),
 ("EQUIP_DEALERCASE",0x20000,"dealerbag","idleequipped","walkequipped"),
 ("EQUIP_LAPTOP",0x40000,"scoutlaptop01","idleequipped","walkequipped"),
 ("EQUIP_TVCAMERA",0x80000,"tvcamera","idlecam","walkequipped"),
];
/// Where the models are that scripts name without a folder of their own.
const MODELS:&str="mod:Models/Objects/";
// shortcut: one size for all vehicles and one for the rest, read the bounds of the model once parking has to fit.
fn radius(kind:i64)->f64{if kind==VEHICLE{150.0}else{25.0}}
/// A place where a thing burns is told by the id of the thing and its number among the thing's places, which are fewer than this.
const FIRES:u64=256;

/// Seconds a door of a vehicle takes to open or to shut, and for how long it stays open behind the one who boards.
// shortcut: a guess; scripts give a number with each door, nearly always 1, take that once its meaning is known.
pub const DOOR_TIME:f64=1.0;
/// What a light mast is for as the part of a vehicle that `door_open` tells about, and the seconds its model takes to go up or down.
pub const MAST:i64=-1;
const MAST_TIME:f32=1.0;
/// What the doors of a vehicle are for, as the `ActionType` of its prototype counts it: those persons get in and out by, and
/// those a stretcher goes through. Scripts open them by these names too.
// shortcut: matched by the doors that have each number, the front ones 2 and the rear ones of ambulances 3; see it in the game.
const DAT_PERSON:i64=2;
const DAT_SPECIAL:i64=3;
/// The doors of a vehicle one means: the one of this name in small letters, or all for a purpose.
#[derive(Debug,Clone,PartialEq,Eq,Hash,Serialize,Deserialize)]
enum Doors {Named(String),For(i64)}
/// Doors that are open from one second of the game until another, and whether they were heard opening.
#[derive(Debug,Clone,PartialEq,Serialize,Deserialize)]
struct Ajar {from:f64,until:f64,heard:bool}
/// A door of a vehicle as its prototype has it: its name, what it is for and the samples it opens and shuts with.
struct Hinged {name:String,purpose:i64,sounds:[String;2]}
/// Where the samples of vehicles lie, and what a door shuts with that names none when somebody has boarded by it.
// shortcut: nothing in the data of the game names this sample and yet mods replace it, some by silence, so the engine is taken to play it; listen for when it does in the game.
const VEHICLE_SAMPLES:&str="mod:Audio/FX/Vehicles/";
const DOOR_SHUTS:&str="CarDoorClose";
/// The file of a sample a prototype names, which it does without the ending and mostly without the folder.
fn sample(name:&str)->String{
 let file=if name.contains(['/','\\']){name.to_string()}else{format!("{VEHICLE_SAMPLES}{name}")};
 if file.to_lowercase().ends_with(".wav"){file}else{file+".wav"}
}

#[derive(Debug,Clone,PartialEq,Serialize,Deserialize)]
pub enum Action {
 Wait(f32),
 /// Shows an effect where the thing stands: its emitter, the seconds that are left of it and those it takes in all.
 Emit(String,f32,f32),
 Execute{command:String,target:u64,child:i64},
 /// The world takes the thing there; `going` once it has been told.
 Move{to:[f64;3],going:bool},
 /// Boards this vehicle, or with `false` gets out of it.
 Board(u64,bool),
 /// Turns to face this place, where this thing stands, or 0 for none.
 Turn([f64;3],u64),
 /// Works on this thing for this many seconds. The name is the one the game has for the action.
 Work{#[serde(deserialize_with="word")] name:Word,target:u64,left:f32},
 /// Takes this out of the water, as a boat does.
 Fish(u64),
 /// Goes in a straight line to where this thing is and turns as it is turned.
 Glide(Box<Glide>),
 /// Goes this far up, or down a rope, at this speed.
 Slide{by:f64,pace:f64},
 /// Tells the mission that the actions before it are done.
 Tag(String),
 /// Stands in this animation from now on.
 Animate(String),
 /// Treats this hurt person until it is whole, or with `hold` keeps it from getting worse for as long as it stays.
 Heal{patient:u64,hold:bool},
 /// Takes up this hurt person to carry it, once it stands where it can.
 Lift(u64,bool),
 /// Puts down what it carries: a person the one on its arms, a vehicle its load.
 Unload,
 /// Puts this person under arrest, who may fight back: the seconds that takes from now on, and how often it is still followed.
 Arrest{target:u64,fight:bool,left:f32,chases:u8},
 /// Puts whom it leads or carries into this vehicle.
 PutIn(u64),
 /// Lets go of whom it leads.
 Release,
 /// Hands in whom it leads, who is not seen again.
 HandIn,
 /// Looks for hurt people, as a dog does, and barks at the one it found: the seconds until it goes on, whom it found,
 /// where it began and at how many places it has been.
 Search{left:f32,found:Option<u64>,from:Option<[f64;3]>,places:u32},
 /// Runs after this one until it is this near.
 Follow{target:u64,near:f64},
 /// Goes to the one who called it and is led from then on.
 Heel(u64),
 /// Takes this onto its bed, as a tow truck does.
 Haul(u64),
 /// Lifts this off the ground with its crane.
 Hoist(u64),
 /// Takes this into its shovel, or with nothing empties that, and how long it still needs.
 Shovel(Option<u64>,f32),
 /// Swings what hangs on its crane over this place and lets it down there.
 Lower([f64;3]),
 /// Goes out of sight, or with `false` comes back.
 Hide(bool),
 /// Fights the fire of this thing with this much energy until it is out.
 Extinguish{target:u64,energy:f64},
 /// Takes this into its hands.
 Equip(i64),
 /// Couples the hose in its hands to this thing, or takes off the hose it has coupled.
 Hose(u64),
 /// Uses what it has in its hands on this thing, for this many seconds.
 Use(u64,f32),
 /// Takes hold of this thing to drag it along, or lets go of what it drags.
 Drag(Option<u64>),
 /// Keeps water on this thing for as long as nothing else is ordered.
 Cool(u64),
 /// Asks the mission before the action behind it starts, by the name the game has for that action and with
 /// what scripts read as its parameters: its target and its energy.
 Announce{#[serde(deserialize_with="word")] name:Word,target:u64,energy:f64},
/// Stands on its supports, to reach this house or none, as a turntable ladder does.
 Install(Option<u64>),
 /// Takes the basket down and the supports in.
 Deinstall,
 /// Brings the basket up to the window, or with `false` down.
 Basket(bool),
 /// Takes the rifle to the shoulder, or with `false` down.
 Aim(bool),
 /// Shoots at this thing until it is down: the seconds to the next shot, and how often it is still followed.
 Shoot{target:u64,left:f32,chases:u8},
 /// Throws one of `MISSILES` to this place with this much power, at this thing or at none. `left` counts down to when it leaves
 /// the hand, and below nothing until the next can follow.
 Throw{what:usize,to:[f64;3],power:f64,at:Option<u64>,left:Option<f32>},
 /// Lays the bridge at this place of the map.
 Bridge(u32),
 /// Rolls the road block it holds out towards a place, or straight ahead.
 Lay(Option<[f64;3]>),
 /// Takes up a road block that lies on the ground.
 Gather(u64),
 /// Turns the water cannon on or off.
 Pour(bool),
 /// Puts the light mast up and its light on, or both away.
 Shine(bool),
 /// Lets the boat it carries into the water at this landing stage.
 Launch(u32),
 /// Stands where it is and has the public within this distance do something, until it gets another order.
 Direct{how:Direct,reach:f64},
 /// Has everybody within this distance go to a place, once this many seconds are over.
 SendOff{to:[f64;3],reach:f64,left:f32},
 /// Has everybody aboard go ashore at the landing stage the boat lies at.
 Ashore,
 /// Turns the ladder whose basket it stands in to this thing.
 Swing(u64),
 /// Gets into the basket of this ladder.
 Mount(u64),
 /// Gets out of the basket, into the house or onto the ground, and goes there.
 Dismount(Option<[f64;3]>),
 /// Flies there and hovers, or lands. `pace` is how fast it goes, `exact` flies at just this height, and with `after` it
 /// stays above that thing for as long as nothing else is ordered.
 Fly{to:[f64;3],land:bool,turn:Option<f64>,pace:f64,exact:bool,after:Option<u64>},
 /// Pulls this person up on the rope of a helicopter, the hurt on a stretcher.
 Winch{person:u64,stretcher:bool,left:f32},
 /// Lets its engineer down on the rope.
 LetDown{engineer:Option<u64>,left:f32},
 /// Takes whom it has on its stretcher off that.
 Unfasten,
 Delete,
 /// Has come to the end of this path of the map.
 Finish(usize),
 /// Waits at this stop for a bus or a taxi, but no longer than this many seconds.
 Ride(usize,f32),
 /// Turns this thing about the vertical by so many degrees, in this many seconds.
 Rotate{target:u64,by:f64,left:f32},
}

/// A place for a bridge and how far it is done.
#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
pub struct Span {
 pub place:BridgePoint,
 /// The last vehicle that laid on, and the end the first one started from.
 by:Option<u64>,
 side:f64,
 laid:f32,
 pieces:usize,
}
impl Span {
 fn all(&self)->usize{(self.place.half[0]/PONTOON.1).ceil() as usize}
 pub fn done(&self)->bool{self.pieces>=self.all()}
 /// How far a point is from the middle of it, along the bridge and across.
 fn offset(&self,at:[f64;3])->[f64;2]{
  let (d,turn)=([at[0]-f64::from(self.place.position[0]),at[1]-f64::from(self.place.position[1])],self.place.rotation.map(f64::from));
  [d[0]*turn[0]+d[1]*turn[3],d[0]*turn[1]+d[1]*turn[4]]
 }
 /// A point on its line, `along` from the middle.
 pub fn spot(&self,along:f64)->[f64;3]{world(self.place.position.map(f64::from),&self.place.rotation.map(f64::from),[along as f32,0.0,0.0])}
}

/// How a turntable ladder stands.
#[derive(Clone,Copy,Default,Debug,PartialEq,Serialize,Deserialize)]
struct Stand {house:Option<u64>,out:f32,up:f32,
 /// Where on the map it points while it stands in the open and fights a fire.
 bearing:Option<f64>}
/// A timer of the mission: when it started, when it is up, and after how long again if it goes on.
#[derive(Serialize,Deserialize)]
struct Timer {name:String,started:f64,due:f64,every:Option<f64>,
 /// How long it still had to run when a script stopped the clock for it.
 #[serde(default)]
 held:Option<f64>}
/// What the mission wants done, with the comments that are played when it is done and when it is open again.
#[derive(Serialize,Deserialize)]
pub struct Objective {name:String,pub text:String,pub done:bool,reopened:String,accomplished:String}
/// How a mission ended, why it was lost or what is said to the win, and how well it was won.
#[derive(Debug,Clone,PartialEq,Serialize,Deserialize)]
pub struct Outcome {pub won:bool,pub reason:String,pub score:Option<Score>}
/// How well a mission was won, from 0 to 1: on the whole, by what became of persons, of things, by the time and by the
/// money. Then the seconds and the money themselves.
#[derive(Debug,Clone,Copy,PartialEq,Serialize,Deserialize)]
pub struct Score {pub efficiency:f64,pub persons:f64,pub things:f64,pub time:f64,pub budget:f64,pub seconds:f64,pub spent:i64}
impl Score {pub fn percent(&self)->u32{(self.efficiency*100.0+1e-6) as u32}}
/// How often it is looked at who is in a trigger, and how often the mission is asked whether it is over, in seconds.
const LOOKS:(f64,f64)=(0.5,1.0);
/// How close to where a part of a house belongs something of its kind has to stand to be that part.
const SAME_PLACE:f64=20.0;
/// A trigger called like this opens the gates of the same name while somebody is in it.
const GATE:&str="gate_";
/// How many seconds who starts behind such a gate waits for it to open. The gates of the free play take 1.3.
const GATE_TIME:f32=1.8;
/// How far apart the places of a vehicle are at which it is looked for in a trigger.
const LOOK_ALONG:f64=20.0;

/// The types of vehicles by the names scripts use. The numbers are those in the `TaskType` field of the
/// base game's prototypes; each name is matched to the prototype whose file is called like its ending.
/// The types that go on water: the fire boat and the multi-purpose boat.
pub const BOATS:[u32;2]=[10,12];
/// The vehicle types that fly, and the samples of the rotor of each: while it turns and as it runs down.
pub const HELICOPTERS:[(i64,[&str;2]);4]=[(16,["sekrotor01","sekrotor03"]),(22,["Rotor02","Rotor03"]),(29,["Rotor02","Rotor03"]),(102,["ThwRotor01","ThwRotor03"])];
/// The seconds a rotor turns faster and faster before the helicopter leaves the ground, as the bodies of the game have it.
const RUN_UP:f64=2.75;
/// What else is heard while it moves: trains, those a diesel engine pulls apart from the others, boats and the bulldozer.
// shortcut: nothing in the data says which sample is whose, the deeper one is taken for the diesel, and the cars of the game have none; listen to the game for the trains.
const ENGINES:[&str;4]=["Train01","Train04","Motorboat02","caterpillar02"];
const BRIDGE_LAYER:i64=2;
/// What burns sounds like one of these, and once in each square of the map this wide.
const FIRE_SOUND:([&str;3],f64)=(["Fire01","Fire02","Fire03"],1000.0);
/// The bulldozer and the truck that brings it.
pub const BULLDOZER:i64=100;
pub const BULLDOZER_TRUCK:i64=101;
/// How far above the water something has to be to be a bridge.
const DECK:f64=30.0;
const BOAT:i64=12;
const BOAT_TRUCK:i64=13;
/// The vehicles that come on another one.
pub const RIDES:[(i64,i64);2]=[(BULLDOZER,BULLDOZER_TRUCK),(BOAT,BOAT_TRUCK)];
/// How many seconds a bulldozer needs to fill its shovel or to empty it, and how far ahead of it that meets the ground:
/// both read off the animations `pickup` and `laydown` of its model.
const SHOVELING:f32=3.3;
/// What the game calls it when the bulldozer drives something into the ground.
const PLANATE:&str="EActionPlanate";
/// The seconds somebody looks over a vehicle.
// shortcut: a guess, as is how far doctors look for the hurt by themselves: a mod gives its own 500 when it lets them again.
const EXAMINING:f32=5.0;
const TENDS:f64=500.0;
/// What counts as done well for the player whose unit did it, beside fires put out.
const MERITS:[&str;15]=["EActionTreatPerson","EActionArrestPerson","EActionEvacuatePerson","EActionUnfastenPerson","EActionPutInCar","EActionUnloadPerson","EActionLiftWithRope","EActionRepair","EActionNegotiate",
 "EActionLoadUp","EActionLiftWithCrane","EActionPull","EActionPlanate","EActionDive","EActionShoot"];
/// How near a doctor stands to whom he treats.
const AT_HAND:f64=50.0;
/// The type of a vehicle gangsters flee in.
const GETAWAY:i64=19;
const SHOVEL_AHEAD:f32=200.0;
/// The parts of the truck that show the bulldozer on its bed, half down the ramp and at the foot of it.
pub const ON_TRUCK:[&str;3]=["rl","rl1","rl2"];
/// How many seconds the way from the bed to the foot takes.
// shortcut: a guess, time it in the game.
const SLIDE:f64=4.0;
/// The boat on its truck, and as it slides off.
pub const BOAT_ON_TRUCK:[&str;3]=["fmb","fmb1","fmb2"];
const SIGNALS:[(&str,i64);4]=[("TLT_NONE",signals::DARK as i64),("TLT_GREEN",signals::GREEN as i64),("TLT_YELLOW",signals::YELLOW as i64),("TLT_RED",signals::RED as i64)];
/// What a level crossing sounds like while its gates are down.
const BELL:&str="mod:Audio/FX/misc/railcrossing01.wav";
/// Where the recordings of the hints lie; some mods have theirs in the second folder.
const VOICES:[&str;3]=["Lang/de/Audio/FX/voices/Hints","Audio/FX/voices/Hints","Lang/de/tutorial"];
/// Which indicators blink, a bit for each side.
const BLINKERS:[(&str,i64);4]=[("BLT_NONE",0),("BLT_LEFT",BLINKS_LEFT),("BLT_RIGHT",BLINKS_RIGHT),("BLT_BOTH",BLINKS_LEFT|BLINKS_RIGHT)];
pub const BLINKS_LEFT:i64=1;
pub const BLINKS_RIGHT:i64=2;
/// What scripts have on of a vehicle, besides what it switches on by itself as it drives.
#[derive(Clone,Copy,Default,PartialEq,Debug,Serialize,Deserialize)]
pub struct Lights {pub head:bool,pub special:bool,pub brake:bool,pub blinker:i64}
const VEHICLE_TYPES:[(&str,i64);35]=[("VT_NOSQUAD",0),("VT_THW_FGRR_BKF",1),("VT_THW_FGRB_BLF",2),("VT_THW_FGRI_EKW",3),
 ("VT_FIREFIGHTERS_ASF",4),("VT_FIREFIGHTERS_DEKONP",5),("VT_FIREFIGHTERS_DLK",6),("VT_FIREFIGHTERS_RW",7),("VT_FIREFIGHTERS_TLF",8),
 ("VT_FIREFIGHTERS_LF",9),("VT_FIREFIGHTERS_FLB",10),("VT_FIREFIGHTERS_LPF",11),("VT_FIREFIGHTERS_FMB",12),("VT_FIREFIGHTERS_TFMB",13),
 ("VT_POLICE_SW",14),("VT_POLICE_MTW",15),("VT_POLICE_PHC",16),("VT_POLICE_STW",17),("VT_POLICE_WAW",18),("VT_GANGSTER_GETAWAY",19),
 ("VT_AMBULANCE_ITW",20),("VT_AMBULANCE_NEF",21),("VT_AMBULANCE_RHC",22),("VT_AMBULANCE_RHF",23),("VT_AMBULANCE_RTW",24),
 ("VT_TAXI",25),("VT_BUS",26),("VT_DRIVERCAR",27),("VT_TV_HELI",29),("VT_THW_FGRR_RL",BULLDOZER),("VT_THW_FGRR_TRL",BULLDOZER_TRUCK),("VT_THW_FGRT_BH",102),
 ("VT_FIREFIGHTERS_GTF",200),("VT_POLICE_GTW",300),("VT_AMBULANCE_TRANSEVAC",400)];
/// Whether vehicles of that kind belong to the services. The getaway car (19), taxis, buses, delivery vans and the helicopter
/// of the television have a kind of their own as well.
fn serves(kind:i64)->bool{!matches!(kind,0|19|25..=29)}

/// A game object as scripts see it.
#[derive(Serialize,Deserialize)]
pub struct Thing {
 pub id:u64,
 pub name:String,
 /// The path of the prototype as the game writes it, such as `mod:Prototypes/Vehicles/a.e4p`.
 pub prototype:String,
 /// The model a script had it show in place of its own, such as a broken window.
 #[serde(default)]
 pub remade:Option<String>,
 /// Whether the map keeps quiet about it when it is a gangster on the run.
 #[serde(default)]
 pub unmarked:bool,
 #[serde(default)]
 upgrade:i64,
 /// How near somebody hurt has to lie for it to see to him unasked, if a script said so.
 #[serde(default)]
 tends:Option<f64>,
 /// Whether nobody shoots out of it, which scripts ask of getaway cars.
 #[serde(default)]
 holds_fire:bool,
 /// The siren a script gave it in place of its own, and how wide it said its jet is at the end.
 #[serde(default)]
 siren:Option<String>,
 #[serde(default)]
 spread:Option<f64>,
 pub kind:i64,
 pub position:[f64;3],
 /// Row-major 3x3 as in the map file: world = rotation * local.
 pub rotation:[f64;9],
 pub commands:BTreeSet<String>,
 /// The parts a script switched on or off, by name in small letters: AUBPlus writes both `Ast` and `AST`.
 pub children:HashMap<String,bool>,
 /// The doors of it that are open or were until just now.
 #[serde(default)]
 ajar:HashMap<Doors,Ajar>,
 pub hidden:bool,
 /// Deleted things keep their place, so that the others keep theirs.
 pub gone:bool,
 /// A number scripts keep with the thing.
 pub data:i64,
 /// Whether the player may give it orders.
 pub commandable:bool,
 /// Whether a script said it is in the water or is not, however deep that is.
 wet:Option<bool>,
 /// The number of its siren while that sounds, and 0 else.
 wail:i64,
 /// Where it was seen last, and until which second of the game it counts as driving because it had moved.
 rolled:([f64;3],f64),
 /// How a person was when it was last listened to, and the second of the game it moans at next.
 heard:Option<(State,f64)>,
 /// Whether its blue lights are on, and what else scripts switched on of it.
 pub blue:bool,
 pub lights:Lights,
 /// What it shows as a traffic light, one of `signals`.
 pub signal:u32,
 /// What it pulls, from front to back: how far each is behind the one before, and its turn against the way there.
 waggons:Vec<(u64,f64,f64)>,
 /// Whether the player may select it.
 pub selectable:bool,
 /// Whether a script wants the player to notice it.
 #[serde(default)]
 pub highlighted:bool,
 /// How many times over scripts have said that nothing harms it.
 #[serde(default)]
 pub spared:u32,
 /// Whether it lies there without the blood that others have under them.
 #[serde(default)]
 pub dry:bool,
 /// How much less than usual its effect shows, of 1.
 #[serde(default)]
 pub faded:f64,
 /// Whether a script took it off the ground, so that it stays at the height the script gives it.
 pub free:bool,
 /// Who sits in it, and for a person the vehicle it sits in.
 passengers:Vec<u64>,
 inside:Option<u64>,
 /// The house that can be entered in which it stands.
 house:Option<u64>,
 /// The hurt persons that lie in a vehicle, the one a person carries, and for one carried who does.
 transports:Vec<u64>,
 /// How many passengers and how many who are transported it takes, where a script changed what its prototype says.
 places:[Option<i64>;2],
 carries:Option<u64>,
 carrier:Option<u64>,
 /// What a tow truck has on its bed or a crane on its hook.
 cargo:Option<u64>,
 /// Whether the one who carries it has it over the shoulder, with no stretcher.
 shoulder:bool,
 /// Whether a person is under arrest, who leads it, and for that one whom it leads.
 arrested:bool,
 guard:Option<u64>,
 leads:Option<u64>,
 /// How far off a dog notices the hurt, if a script says so.
 scent:Option<f64>,
 /// How scripts want a person to behave, as the number the name stands for, and whether it is to flee.
 // shortcut: only the `HOSTILE` ones act by it; have the others throw stones, guard a door or panic once a mission waits for it.
 behaviour:i64,
 fleeing:bool,
 /// The path it takes once it flees.
 escape:Option<usize>,
 /// Whether triage has put a hurt person in a category.
 classified:bool,
 /// The name of the person trapped in or under it.
 traps:String,
 /// The flags the map gave it, which count in place of those of its prototype.
 marks:Option<i64>,
 /// What it drags along, and how far behind.
 drags:Option<(u64,f64)>,
 /// The places where it can burn, in the order of its prototype: whether each burns and how hot it is.
 fires:Vec<(bool,f64)>,
 /// For how many seconds each of them has burnt, how far it is burnt down by that, as `HALF_BURNT` and `BURNT`,
 /// whether it burnt a step ago and whether a script had it blow up.
 spent:Vec<f64>,
 burnt:i64,
 alight:bool,
 blast:bool,
 /// The places that take no part in any fire for now, because scripts have switched them off.
 #[serde(default)]
 quiet:BTreeSet<usize>,
 /// The vehicle or hydrant its hose is coupled to.
 hose:Option<u64>,
 /// Where on that thing its hose is plugged in, if the prototype has places for hoses.
 plug:Option<[f32;3]>,
 /// Where that hose lies between there and the hands, as it was carried.
 #[serde(default)]
 laid:Vec<[f64;3]>,
 /// Whether it takes on fires by itself, which scripts switch with `EnableAutoTarget`.
 auto:bool,
 /// Whether a vehicle stands parked, which scripts ask before they have it towed away.
 parking:bool,
 /// Where a script first put it.
 pub home:Option<[f64;3]>,
 /// Commands it has that are switched off, in small letters.
 disabled:BTreeSet<String>,
 /// The flags scripts set on it or took from it, each as the number its name stands for.
 flags:BTreeMap<i64,bool>,
 /// What a person is to the game, such as `CIVILIAN`.
 role:i64,
 /// What a person holds, as the number scripts gave it: `EQUIP_NONE` is 0.
 equipment:i64,
 /// The model a script put in its hand, in place of the one its equipment has. Empty for none.
 held:String,
 /// The animation a script put a person in, and the one it stands in while it has none.
 animation:String,
 idle:String,
 /// Whether an action put it in its animation, which then lasts as long as its actions do.
 acting:bool,
 /// The command it carries out.
 #[serde(default)]
 doing:String,
 /// Why a person is hurt, as the number scripts gave, and whether it died of it.
 hurt:Option<i64>,
 dead:bool,
 /// What is left of its life, what a hurt person loses of it each second, and its health, which scripts keep.
 life:f64,
 drain:f64,
 /// Once its life has run out: how long it can still be brought back, and how long somebody has tried to.
 #[serde(default)]
 lapsed:Option<(f64,f64)>,
 /// What a treatment gives it back each second, where a script says so.
 gain:Option<f64>,
 health:f64,
 /// What scripts have it withstand, by the reason for an injury, in place of what its prototype says.
 resistance:HashMap<i64,f64>,
 /// What it is contaminated with, and what it contaminates others with, up to how far.
 tainted:BTreeSet<i64>,
 taints:Option<(i64,f64)>,
 actions:VecDeque<Action>,
 /// The line of the map a script set it on, as its number in `Stage::paths`, and whether it follows it from first to last.
 path:Option<(usize,bool)>,
 /// How fast a script has it follow the path it is on, in the steps of `STRIDE`.
 #[serde(default)]
 strides:Option<f64>,
 /// Whether it stands on its way along that until a script lets it go on.
 paused:bool,
 /// Whether a policeman has it stand still on its way.
 stopped:bool,
 /// The group of `Stage::talk` it answers from if it is asked, see `Condition::talk`.
 talk:Option<String>,
 /// Whether the player has it though it is none of the services' vehicles, or it stands on the map from the start.
 yours:bool,
 /// How much a vehicle takes before it blows up, of which its health is what is left.
 strength:f64,
 /// How wide a script has it see, in degrees, and since when it is in the animation a script put it in.
 sight:Option<f64>,
 posed:f64,
 /// The thing it came into the world with as a part of, and its place and turn on that.
 part:Option<(u64,[f32;3],[f32;9])>,
 /// Whether parts of it stand in the world as objects of their own.
 apart:bool,
 /// Whether it is such a part and belongs to what covers a house that can be entered.
 cover:bool,
 /// Whether scripts took off what covers it.
 bare:bool,
/// How a turntable ladder stands: the house it is to reach, how far its supports are out and its basket is up, 0 to 1.
 ladder:Option<Stand>,
 /// Where the arm of a crane has its hook, and how far it is out, 0 to 1.
 boom:Option<([f64;3],f32)>,
 /// Whether it stands in the basket of the vehicle it is in.
 basket:bool,
 /// In the air: how high above the ground its origin is when it stands. The rotor is heard as this sample.
 aloft:Option<f64>,
 hum:i64,
 /// How far what it has loaded is on its way off the bed, 0 to 1.
 #[serde(default)]
 slid:f64,
 /// How far its rotor has run up, 0 to 1.
 #[serde(default)]
 spin:f64,
 /// Whom a helicopter has on its stretcher.
 stretcher:Option<u64>,
 /// Whether it has its rifle at the shoulder, whom it shoots at rather than at others, and what a script set for its
 /// shots: power, reach and the seconds between them.
 aiming:bool,
 favours:Option<u64>,
 shots:[Option<f64>;3],
 /// Whether it shoots at a negotiator as at any other of the squad.
 ruthless:bool,
 /// The type of vehicle a script made of it.
 service:Option<i64>,
 /// When it last fired.
 fired:Option<f64>,
 /// How near civilians let it come before they run, if a script said so.
 scares:Option<f64>,
 /// Whether it runs from a gangster.
 scared:bool,
 /// For how many seconds the stones it throws lie about.
 stones:Option<f64>,
 /// Until when it is blinded and can do nothing.
 dazed:Option<f64>,
 /// Until when somebody backs off from the water of a cannon or from the heat of a fire, and whether it never does.
 retreats:Option<f64>,
 steadfast:bool,
 /// Where the water cannon of a vehicle aims while it is on.
 pours:Option<[f64;3]>,
 /// When a road block has rolled out.
 unrolls:Option<f64>,
 /// Whether a road block has cut the tyres.
 flat:bool,
 /// Where it flies that was thrown.
 flight:Option<Flight>,
 /// How fast it goes from thing to thing, in the steps of `PACE`, and by itself, in metres a second.
 speed:Option<f64>,
 /// The levels of training somebody of the player's has had: to be fit, better clothes, and more of his own trade.
 #[serde(default)]
 pub skills:Vec<u32>,
 /// Whether vehicles drive through it.
 #[serde(default)]
 pub passable:bool,
 /// How it moves while it is left to its weight, whether a script fixed it, whether water carries it, and whether the ground does not.
 #[serde(default)]
 fall:Option<Fall>,
 #[serde(default)]
 rooted:bool,
 floats:bool,
 sinks:bool,
 /// Whether nothing runs into it, not even what it falls through.
 #[serde(default)]
 ghost:bool,
 /// Who went into it to be decontaminated, and the seconds left.
 washing:Vec<(u64,f32)>,
 /// When the effect it shows started: when it came into the world or caught fire, or when a script started it.
 /// An object of particles whose effect a script stopped has none.
 effect:Option<f64>,
 /// When it blew up.
 blew:Option<f64>,
 /// Since when it smokes, and how many seconds later it burns.
 smoking:Option<f64>,
 smoulder:f64,
 /// The commands scripts gave it, the last one at the end.
 given:Vec<String>,
}
/// What was thrown: which of `MISSILES`, by whom, from where to where, since when, with what power, and whether the mission hears what it hits.
#[derive(Clone,Serialize,Deserialize)]
struct Flight {what:usize,by:u64,from:[f64;3],to:[f64;3],since:f64,power:f64,tells:bool}
impl Thing {
 pub fn new(id:u64,name:&str,prototype:&str,kind:i64,position:[f64;3])->Thing{
  Thing{id,strides:None,skills:Vec::new(),passable:false,ghost:false,name:name.to_string(),prototype:prototype.to_string(),remade:None,unmarked:false,upgrade:0,tends:None,holds_fire:false,siren:None,spread:None,laid:Vec::new(),kind,position,highlighted:false,quiet:BTreeSet::new(),spared:0,dry:false,faded:0.0,rotation:[1.0,0.0,0.0,0.0,1.0,0.0,0.0,0.0,1.0],commands:BTreeSet::new(),children:HashMap::new(),ajar:HashMap::new(),wet:None,wail:0,rolled:(position,0.0),spin:0.0,slid:0.0,heard:None,hidden:false,gone:false,data:0,commandable:true,blue:false,lights:Lights::default(),signal:signals::DARK,waggons:Vec::new(),selectable:true,free:false,passengers:Vec::new(),inside:None,house:None,transports:Vec::new(),places:[None;2],carries:None,carrier:None,cargo:None,shoulder:false,arrested:false,guard:None,leads:None,scent:None,behaviour:0,fleeing:false,classified:false,traps:String::new(),marks:None,drags:None,disabled:BTreeSet::new(),flags:BTreeMap::new(),role:0,equipment:0,held:String::new(),animation:String::new(),idle:String::new(),acting:false,doing:String::new(),hurt:None,dead:false,life:WHOLE,drain:BLEEDING,lapsed:None,gain:None,health:WHOLE,resistance:HashMap::new(),tainted:BTreeSet::new(),taints:None,actions:VecDeque::new(),ladder:None,boom:None,basket:false,aloft:None,hum:0,stretcher:None,washing:Vec::new(),fall:None,rooted:false,floats:false,sinks:false,aiming:false,escape:None,favours:None,shots:[None;3],ruthless:false,service:None,fired:None,scares:None,scared:false,stones:None,dazed:None,retreats:None,steadfast:false,pours:None,unrolls:None,flat:false,flight:None,speed:None,path:None,paused:false,stopped:false,talk:None,yours:false,strength:WHOLE,sight:None,posed:0.0,hose:None,plug:None,auto:false,parking:false,home:None,fires:Vec::new(),spent:Vec::new(),burnt:0,alight:false,blast:false,part:None,apart:false,cover:false,bare:false,effect:Some(0.0),smoking:None,blew:None,smoulder:SMOULDER,given:Vec::new()}
 }
 /// The game takes names whatever the case of their letters: its own missions ask for `injured` where the map has `Injured`.
 /// The line of the map it is on its way along.
 pub fn line(&self)->Option<usize>{match self.actions.back(){Some(&Action::Finish(path))=>Some(path),_=>None}}
 /// Whether it is a tram or a train, which keeps to the line it is on.
 // shortcut: told by the names of prototypes, as nothing in them says it; look for wheels once a mod calls its trams otherwise.
 pub fn on_rails(&self)->bool{runs_on_rails(&self.prototype)}
 /// The places it goes through one after the other from now on.
 pub fn way(&self)->Vec<[f32;2]>{self.actions.iter().map_while(|action|match action{Action::Move{to,..}=>Some([to[0] as f32,to[1] as f32]),_=>None}).collect()}
 /// Whether it only passes the place it is heading for.
 pub fn passes(&self)->bool{self.line().is_some()&&matches!(self.actions.get(1),Some(Action::Move{..}))}
 /// Whether the player commands it though the services did not send it.
 pub fn yours(&self)->bool{self.yours}
 /// Whether blood shows under it. A script of the game switches it off for those the smoke has struck down, so it is there else.
 // shortcut: that the water and what contaminates leave none is a guess; compare with the game.
 pub fn bleeds(&self)->bool{
  self.hurt.is_some_and(|reason|reason!=DROWNED&&CONTAMINATIONS.iter().all(|kind|kind.2!=reason))&&!self.dry&&self.role!=ANIMAL&&!self.hidden&&self.inside.is_none()&&self.carrier.is_none()
 }
 fn halts(&self)->bool{self.dazed.is_some()||(self.paused||self.stopped)&&self.line().is_some()}
 pub fn is_named(&self,name:&str)->bool{self.name.eq_ignore_ascii_case(name)}
 fn begins(&self,prefix:&str)->bool{self.name.get(..prefix.len()).is_some_and(|start|start.eq_ignore_ascii_case(prefix))}
 /// A person lies down hurt. Its health is used up: AUBPlus has those in a burning house with health left wave for help.
 fn fall(&mut self,reason:i64){
  (self.hurt,self.health,self.acting)=(Some(reason),0.0,false);
  // Every animal of the game has this one and none has that of people.
  self.animation=if self.role==ANIMAL{"dead"}else{LYING}.into();
 }
 /// Stands as one who holds the nozzle of a hose or an extinguisher.
 fn spray(&mut self){
  let looks=match self.equipment{_ if self.kind!=PERSON=>return,EXTINGUISHER=>"useextinguis",HOSE=>"usehose",_ if self.hose.is_some()=>"usehose",_=>return};
  if self.animation!=looks{(self.animation,self.acting)=(looks.into(),true);}
 }
 /// Takes something else in its hands. Scripts may name the model for it before or after; with nothing left to hold it goes too.
 fn equip(&mut self,what:i64){
  self.equipment=what;
  if what==0{self.held.clear();}
 }
 fn gear(&self)->Option<&'static (&'static str,i64,&'static str,&'static str,&'static str)>{GEAR.iter().find(|gear|gear.1==self.equipment)}
 /// The model in its right hand. Whoever lies hurt or is led away has empty hands.
 pub fn held(&self)->Option<String>{
  if self.hurt.is_some()||self.arrested{return None;}
  if !self.held.is_empty(){return Some(self.held.clone());}
  // Once it is coupled one no longer carries the hose, but has its nozzle in hand.
  let model=if self.hose.is_some(){"firehose02"}else{self.gear()?.2};
  Some(format!("{MODELS}Equipment/{model}.v3o"))
 }
 /// The animations it stands and walks in for what it holds, or in the air.
 pub fn stance(&self)->Option<(&'static str,&'static str)>{
  if self.free&&self.role==ANIMAL{return Some(("flying","flying"));}
  let runs=match self.equipment{PISTOL=>"rungun",RIFLE=>"runrifle",_=>"run"};
  self.gear().map(|gear|(gear.3,if self.fleeing{runs}else{gear.4})).or((self.fleeing||self.hurries()).then_some(("",runs)))
 }
 pub fn flees(&self)->bool{self.fleeing}
 /// Whether it is somebody who runs to where it is sent.
 fn hurries(&self)->bool{let file=self.prototype.rsplit(['/','\\']).next().unwrap_or_default().to_lowercase();self.kind==PERSON&&HURRIES.1.iter().any(|kind|file.starts_with(kind))}
 /// Whether it is a helicopter in the air.
 pub fn aloft(&self)->bool{self.aloft.is_some()}
 pub fn spin(&self)->f32{self.spin as f32}
 pub fn slid(&self)->f32{self.slid as f32}
 /// Whether it sits in a vehicle. Who stands in the basket of a ladder is out in the open.
 pub fn seated(&self)->bool{self.inside.is_some()&&!self.basket}
 /// What its hose is coupled to.
 pub fn hose(&self)->Option<u64>{self.hose}
 /// Whether parts of it stand in the world as objects of their own, so that its model is to be drawn without them.
 pub fn apart(&self)->bool{self.apart}
 /// The house whose cover it is a part of.
 pub fn covers(&self)->Option<u64>{self.part.filter(|_|self.cover).map(|of|of.0)}
 /// Whether it is on fire.
 pub fn burning(&self)->bool{self.fires.iter().any(|fire|fire.0)}
 /// How far it is burnt down: not, `HALF_BURNT` or `BURNT`.
 pub fn burnt(&self)->i64{self.burnt}
 /// Whether somebody carries it, so that it is not on the map by itself.
 pub fn carried(&self)->bool{self.carrier.is_some()}
 // shortcut: nothing in a prototype or a map marks a hydrant, and mods replace just these files, so the engine is taken to go by the name; watch in the game whether another name works.
 pub fn hydrant(&self)->bool{
  let file=self.prototype.rsplit(['/','\\']).next().unwrap_or_default().to_ascii_lowercase();
  file.strip_prefix("hydrant").is_some_and(|rest|rest.starts_with(|c:char|c.is_ascii_digit()))
 }
 /// Who leads it, if it is under arrest.
 pub fn guard(&self)->Option<u64>{self.guard}
 /// Where whom it leads stands, as it has it: behind it, and beside it in a basket.
 pub fn led(&self)->[f32;3]{if self.basket{[0.0,-LED_BEHIND/2.0,0.0]}else{[-LED_BEHIND,0.0,0.0]}}
 /// Whether it stands in the world to be seen; what a tow truck has taken in does not.
 /// Whether it stands on the map by itself and has a look, so that it can be placed.
 pub fn placeable(&self)->bool{self.part.is_none()&&!self.prototype.is_empty()}
 pub fn visible(&self)->bool{!self.hidden&&!self.carried()}
 /// Whether the player can select it as one of his own, and whether it has nothing to do.
 pub fn unit(&self)->bool{matches!(self.kind,PERSON|VEHICLE)&&self.commandable&&self.selectable&&self.visible()&&!self.seated()}
 pub fn idle(&self)->bool{self.actions.is_empty()}
 /// Whether it stands there on its own feet and goes where it wants.
 pub fn upright(&self)->bool{self.visible()&&!self.seated()&&self.guard.is_none()&&self.hurt.is_none()}
 /// The house that can be entered in which it stands.
 pub fn house(&self)->Option<u64>{self.house}
 /// Who carries it over the shoulder: there the world draws it, while a stretcher team shows its patient itself.
 pub fn shouldered(&self)->Option<u64>{self.carrier.filter(|_|self.shoulder)}
 /// The animation scripts have a person stand in; empty for the pose of its prototype.
 pub fn animation(&self)->&str{if self.animation.is_empty(){&self.idle}else{&self.animation}}
 /// The name of the prototype's file without folder and ending, which is how scripts tell prototypes apart.
 pub fn prototype_name(&self)->&str{
  let file=self.prototype.rsplit(['/','\\']).next().unwrap_or("");
  file.rsplit_once('.').map_or(file,|(stem,_)|stem)
 }
}

/// What a script did to a thing that the world has to follow. `Moved` is also a turn;
/// `Ground` says that vehicles may now drive over an area or no longer, `Water` that waters have come or gone. `Sent` asks the world to take the thing to its `Stage::goal`, or to stop it if it has none.
#[derive(Debug,Clone,Copy,PartialEq)]
pub enum Change {Created(u64),Moved(u64),Child(u64),Hidden(u64),Deleted(u64),Sent(u64),Ground(u64),Water}

/// What marks the edge of an area a mission warns of.
pub const AREA_LIGHT:&str="mod:Prototypes/Objects/Dummy/arealight.e4p";
/// Places along a closed outline, on each of its sides evenly and no farther from each other than asked for, and which
/// way the side goes there.
fn around(outline:&[[f32;3]],apart:f64)->Vec<([f64;2],f64)>{
 if apart<=0.0{return Vec::new();}
 outline.iter().zip(outline.iter().cycle().skip(1)).flat_map(|(a,b)|{
  let (a,b)=(a.map(f64::from),b.map(f64::from));
  let steps=((b[0]-a[0]).hypot(b[1]-a[1])/apart).ceil().max(1.0) as usize;
  (0..steps).map(move |i|{let t=i as f64/steps as f64;([a[0]+(b[0]-a[0])*t,a[1]+(b[1]-a[1])*t],(b[1]-a[1]).atan2(b[0]-a[0]))})
 }).collect()
}
/// A sample a script plays. The world gives it a voice; the stage knows until when it sounds.
#[derive(Debug,Clone,PartialEq,Serialize,Deserialize)]
pub struct Sound {
 /// The file as the script names it, `mod:Audio/...`.
 pub file:String,
 /// Where it sounds; a sample without a place is heard everywhere.
 pub at:Option<[f64;3]>,
 pub looped:bool,
 /// How loud, of 1.
 pub volume:f64,
 /// The thing it moves with.
 follows:Option<u64>,
 /// The seconds of the game at which it began and at which it has run out.
 #[serde(default)]
 since:f64,
 ends:f64,
}

/// The game as scripts see it.
#[derive(Default,Serialize,Deserialize)]
#[serde(default)]
pub struct Stage {
 things:Vec<Thing>,
 by_id:HashMap<u64,usize>,
 /// The texts of the game by their keys, which `Game::GetGameString` hands out.
 #[serde(skip)]
 pub strings:HashMap<String,String>,
 /// What the player reads for the units of the game, by their prototypes.
 #[serde(skip)]
 pub labels:HashMap<String,String>,
 /// How fast the vehicles are that can be had here, in the steps of `STRIDE`, by their prototypes in lower case.
 #[serde(skip)]
 pub rated:HashMap<String,f64>,
 /// Who comes as somebody else half of the time, see `assets::others`.
 #[serde(skip)]
 others:HashMap<String,String>,
 /// Script objects with the name their constructor gave to `CommandScript`.
 #[serde(skip)]
 named:Vec<(Value,String)>,
 /// Commands whose constructor set an icon, those it made run at once, and the priorities it gave.
 #[serde(skip)]
 icons:Vec<(Value,String)>,
 /// The same for the pointer that `SetCursor` gives them.
 #[serde(skip)]
 pointers:Vec<(Value,String)>,
 #[serde(skip)]
 pub grounds:assets::Grounds,
 #[serde(skip)]
 rules:Vec<(Value,Rules)>,
 #[serde(skip)]
 priorities:Vec<(Value,i64)>,
 /// The kinds of things a command said it takes as its target.
 #[serde(skip)]
 targets:Vec<(Value,i64)>,
 #[serde(skip)]
 pub changes:Vec<Change>,
 /// The calls that ask for a key, `Input::LCtrlPressed`, whose key is down.
 #[serde(skip)]
 pub keys:Vec<&'static str>,
 /// Where the mouse is in the window, in pixels.
 #[serde(skip)]
 pub mouse:[f64;2],
 /// What scripts wrote with `System::Log`.
 #[serde(skip)]
 pub log:Vec<String>,
 /// What scripts told the player in passing, and whether some of it still shows.
 pub messages:Vec<String>,
 #[serde(skip)]
 pub reading:bool,
 /// The map a script wants to go on with, as the buttons of a mod do that lead to other parts of its town.
 #[serde(skip)]
 pub onward:Option<PathBuf>,
 /// What they show him with `Game::ShowHelpTextWindow`, and since which second of the game.
 #[serde(skip)]
 pub hint:Option<(String,f64)>,
 /// What scripts put up for the player with `ScriptInterface::ShowTutorialInstruction` and have not taken down.
 pub instruction:Option<String>,
 pub desk:desk::Desk,
 /// The films that are to run in the whole window before the game goes on.
 #[serde(skip)]
 pub cinema:VecDeque<String>,
 /// The films that run on textures of the map: the film, whether it starts over, and the second of the game it began at.
 #[serde(default)]
 pub screens:BTreeMap<String,(String,bool,f64)>,
 /// Title and text of what the mission is about.
 pub briefing:Option<(String,String)>,
 /// Whether a script wants the player to read it now.
 pub recap:bool,
 /// The sample of whoever speaks to the player now, and those that wait for their turn.
 voice:i64,
 to_say:VecDeque<String>,
 next_id:u64,
 /// Where the prototypes of the map are found: the folder of the mod or of the game.
 #[serde(skip)]
 pub root:Option<PathBuf>,
 /// What the prototype files read so far say: the type of a vehicle, the commands of its objects and the names of its parts.
 #[serde(skip)]
 prototypes:HashMap<String,Prototype>,
 /// How many seconds an animation of a prototype takes, by both their names.
 #[serde(skip)]
 lengths:HashMap<(String,String),f64>,
 /// What each material does in a fire, once the file that says it was read.
 #[serde(skip)]
 materials:Option<HashMap<String,Material>>,
 /// The heat that places which do not burn have taken up from the fires near them, by thing and number of the place.
 heated:HashMap<(u64,usize),f64>,
 /// The ground vehicles of a prototype cover, as far as somebody asked: the least and the greatest x and y.
 #[serde(skip)]
 extents:HashMap<String,Option<[f64;4]>>,
 /// The bodies of the prototypes of which something has fallen.
 #[serde(skip)]
 shapes:HashMap<String,Shape>,
 /// How high above its origin the model of each prototype ends that hung on a crane.
 #[serde(skip)]
 tops:HashMap<String,f64>,
 /// The houses that can be entered with the floor of each, once somebody was looked for in them.
 #[serde(skip)]
 floors:Option<Vec<(u64,Arc<Floor>)>>,
 /// The ground of the map: its size in points and the height at each.
 #[serde(skip)]
 pub ground:Option<(usize,usize,Vec<u16>)>,
 /// The virtual objects with their outlines, and the waters of the map.
 pub areas:Vec<Area>,
 /// The cars of the traffic that are on the road.
 traffic:BTreeSet<u64>,
 #[serde(skip)]
 triggers:Vec<Trigger>,
 #[serde(skip)]
 liquids:Vec<Liquid>,
 /// The lines of the map that persons and vehicles follow, with their names.
 #[serde(skip)]
 pub paths:Vec<(String,Vec<[f64;3]>)>,
 /// How each of them is followed and how fast, in metres a second.
 courses:Vec<(Course,f32)>,
 /// How far to the right of each stretch of a path it is followed.
 besides:Vec<Vec<f32>>,
 /// The things the player has selected; a script may select one too.
 pub selected:Vec<u64>,
 /// Who is no longer selected once the command just given is carried out.
 let_go:Vec<u64>,
 /// The things scripts put on a number key.
 groups:HashMap<i64,Vec<u64>>,
 /// Seconds the game has run.
 seconds:f64,
 /// The time of day in seconds after midnight, noon as long as nothing sets it, and how many of them pass in one of the game.
 clock:Option<f64>,
 pace:f64,
 /// The sounds of the surroundings and how loud each is, of 1.
 pub ambience:Vec<(Ambience,f64)>,
 /// The samples that sound now, by the number scripts know each by.
 sounds:BTreeMap<i64,Sound>,
 last_sound:i64,
 /// What is heard of those at work and of fires: the sample and the number of its sound, by who works or where it burns.
 #[serde(default)]
 bustling:BTreeMap<(u64,i64),(String,i64)>,
 /// The samples of `audioscreams.xml` and `audiocommands.xml`, once read, and the number of what was last answered.
 #[serde(skip)]
 lines:Option<[HashMap<String,Vec<String>>;2]>,
 answer:i64,
 pub music:Option<Music>,
 pub freeplay:freeplay::FreePlay,
 /// Where the player clicked to give the last command, and the thing that stands for the ground there.
 command_pos:[f64;3],
 floor:Option<u64>,
 /// What the last method answers through its arguments.
 #[serde(skip)]
 handed:Option<Vec<Value>>,
 /// The action the mission is asked about: whose it is and what scripts read as its parameters.
 #[serde(skip)]
 asked:Option<(u64,[f64;4])>,
 /// How much units did of what counts for their player since somebody last asked.
 #[serde(skip)]
 pub merits:BTreeMap<u64,u32>,
 /// The places a script asked for to write to, by the number of the parameter.
 #[serde(skip)]
 written:RefCell<HashMap<u64,Value>>,
 /// Who went into a house or came out of one, for the mission to hear of.
 crossed:Vec<(u64,u64,bool)>,
 /// What the mission keeps with the game: its timers, what it wants done, what it added to a count, the triggers it
 /// switched off and the paths at whose end nobody disappears.
 timers:Vec<Timer>,
 pub objectives:Vec<Objective>,
 counted:HashMap<String,i64>,
 asleep:BTreeSet<String>,
 /// The gates that stand open for whoever is in the trigger of their name.
 #[serde(default)]
 ajar:BTreeSet<String>,
 /// The names of the waters that are not there and of the landing stages out of use, for now.
 dry:BTreeSet<String>,
 closed:BTreeSet<String>,
 lasting:BTreeSet<usize>,
 /// The places where persons and vehicles of the map appear, by name, and those that scripts keep shut.
 #[serde(default)]
 spawns:Vec<(String,[f64;3])>,
 #[serde(default)]
 resting:BTreeSet<usize>,
 /// What the public answers, and how often somebody was asked.
 talk:Talk,
 asked_so_far:usize,
 /// Where persons appear, and those who did, with the place among these they came from.
 sources:Vec<Source>,
 passers:BTreeMap<u64,usize>,
 /// When the countdown the mission shows is up.
 countdown:Option<f64>,
 /// The colour it is shown in, if the mission said so, and the count the mission shows next to its aims.
 pub alarm:Option<[f32;3]>,
 tally:Option<String>,
 puffs:Vec<more::Puff>,
 /// How long the last step was.
 tick:f64,
 /// The scenes the mission shows.
 pub film:Film,
 pub weather:Weather,
 /// The crossings whose traffic lights the map switches.
 crossings:Vec<Crossing>,
 rails:Rails,
 /// The bell of each closed level crossing, by its first gate.
 bells:HashMap<u64,i64>,
 /// The picture a script gave the overview map.
 pub radar:Option<String>,
 /// Where the map lets boats land.
 #[serde(skip)]
 landings:Vec<Landing>,
 #[serde(skip)]
 gates:Vec<Gate>,
 /// Where buses and taxis stop, and at which of these places one stands now.
 #[serde(skip)]
 halts:Vec<Halt>,
 #[serde(skip)]
 pub boarding:Vec<usize>,
 /// Where the map has those on a path stop for a while.
 #[serde(skip)]
 stops:Vec<Stop>,
 /// Where the map lets a bridge be laid.
 pub spans:Vec<Span>,
 /// Whom the mission wants to hear of again, and when.
 watched:Vec<(u64,f64)>,
 /// Persons that were ever hurt or killed, with their role, whether they are still there or not.
 injured:HashMap<u64,i64>,
 /// What the map scores its mission by, and what came of it once it is won.
 scoring:Option<Scoring>,
 score:Option<Score>,
 killed:HashMap<u64,i64>,
}

/// Where a person stands beside a vehicle: there it gets out, and there it walks to before it gets in.
// shortcut: one spot on the vehicle's right side, for scripts that do not take a person to a door themselves; the game picks a door.
fn beside(vehicle:&Thing)->[f64;3]{
 let (place,turn,along,aside)=(vehicle.position,vehicle.rotation,APART,-BESIDE);
 [place[0]+turn[0]*along+turn[1]*aside,place[1]+turn[3]*along+turn[4]*aside,place[2]]
}
/// The script of a map, and whether the map is a mission of the campaign.
fn script_of(root:&Path,map:&str)->(Option<PathBuf>,bool){
 let script=|name:String|assets::lookup_in_root(root,&format!("Scripts/Game/Mission/{name}.script"));
 if let Some(play)=script(format!("fp_{map}")){return (Some(play),false);}
 // Some missions have a script named like their map too, as maps of the free play do.
 let mission=assets::mission_script(root,map);
 let campaign=mission.is_some();
 (mission.or_else(||script(map.to_string())),campaign)
}
/// The picture of a command.
fn icon_file(root:&Path,name:&str)->Option<PathBuf>{assets::resolve_game_ref(root,&format!("UI/Game/Icons/Commands/{name}_normal.dds"))}
fn file_stem(prototype:&str)->&str{prototype.rsplit(['/','\\',':']).next().unwrap_or(prototype)}
pub fn runs_on_rails(prototype:&str)->bool{
 let name=prototype.to_lowercase();
 ["tram","train"].iter().any(|word|name.contains(word))||name.contains("bahn")&&!name.contains("autobahn")
}
fn truth(yes:bool)->Value{Value::Int(yes as i64)}
fn handle(id:u64)->Value{Value::Native(Rc::from("Thing"),id)}
/// Whether an area is under water, where only boats go.
pub fn floods(area:&Area)->bool{area.terrain.eq_ignore_ascii_case("Deep Water")}
/// Whether an area lies above or below a place. Wrecks lie under the water those who dive for them swim on.
fn spans(area:&Area,at:[f64;3])->bool{area.contains([at[0] as f32,at[1] as f32,area.min[2]])}
fn id_of(value:Option<&Value>)->Option<u64>{match value?.plain(){Value::Native(_,id)=>Some(id),_=>None}}

/// What a material does in a fire, as its line in `Specs/materials.xml` says: how hot it gets and in how many seconds, the heat
/// it takes up before it burns, what it loses of that each second and what it withstands of the heat that reaches it each second.
#[derive(Debug,Clone,Copy,Default,PartialEq)]
struct Material {hottest:f64,charge:f64,combustion:f64,cooling:f64,resistance:f64,
 /// How many seconds it burns before it is burnt out, and whether it blows up where others catch fire.
 burns:f64,explodes:bool,
 /// How hard it hits those around it when it blows up, and how far from it.
 force:f64,radius:f64}
/// A place where the objects of a prototype can burn: its name, where it sits on the model and its material. Its heat
/// is whole within the first radius of `reach` and gone at the second, and those that are `linked` heat each other.
#[derive(Clone,Default)]
struct Place {name:String,id:u32,at:[f32;3],material:Material,reach:[f64;2],linked:bool,
 /// Whether it burns behind the walls of a house.
 inside:bool}
/// What a prototype file says that scripts ask for: the type of a vehicle, the commands of its objects,
/// its named parts with their place on it, and its seats. `other` is the second prototype of a stretcher
/// team: the one with a patient on the stretcher is named like the empty one with `injured` at the end, as
/// the game's own `paramedic` and `paramedicinjured`.
#[derive(Default)]
struct Prototype {ladder:Option<Ladder>,model:String,
 /// Its siren, and the folder with its voice.
 siren:Option<String>,voice:Option<String>,
 name:Option<String>,kind:i64,role:i64,gender:i64,flies:bool,rifle:bool,commands:Vec<String>,parts:Vec<(String,[f32;3])>,passengers:i64,transports:i64,other:Option<String>,
 /// Its named parts that the game makes objects of their own: name, prototype, place and turn on it, and whether they cover it.
 own:Vec<(String,String,[f32;3],[f32;9],bool)>,
 /// The places where its objects can burn.
 fires:Vec<Place>,
 /// What each of those places shows while it burns: whether it belongs to the fire at its height, the
 /// emitter, its place on the model and how far it is turned about the upright axis, in degrees.
 effects:Vec<Vec<(bool,String,[f32;3],f32)>>,
 /// The bits of its `Flags` field.
 flags:i64,
 /// The emitter its objects show, when it is one of particles, and how long that shows if it ends.
 particle:Option<String>,
 lasts:Option<f64>,
 /// The emitter a vehicle of it shows when it blows up.
 explosion:Option<String>,
 /// What a person of it withstands, by the number of the reason for an injury.
 resistance:Vec<f32>,
 /// What its objects weigh and how they slide and bounce.
 body:Option<RigidBody>,
 /// What persons and vehicles of it are made of: the heat a person bears unharmed, the blast of a vehicle.
 made:Material,
 /// Where its doors that lead outside sit on it, and its floor: what a house that can be entered has.
 doors:Vec<[f32;3]>,
 /// Where the jump cushion goes in front of it.
 cushion:Option<[f32;3]>,
 /// The doors of a vehicle.
 hinged:Vec<Hinged>,
 floor:Option<Arc<Floor>>}
/// The floor of a house that can be entered: the triangles of its model one can stand on and the box around them on the ground.
struct Floor {low:[f32;2],high:[f32;2],triangles:Vec<[[f32;3];3]>}
impl Floor {
 fn new(triangles:Vec<[[f32;3];3]>)->Option<Arc<Floor>>{
  let reach=|start:f32,pick:fn(f32,f32)->f32|std::array::from_fn(|i|triangles.iter().flatten().fold(start,|far,corner|pick(far,corner[i])));
  let (low,high)=(reach(f32::MAX,f32::min),reach(f32::MIN,f32::max));
  (!triangles.is_empty()).then(||Arc::new(Floor{low,high,triangles}))
 }
 /// How far above the floor a place lies, as the house has it: above that of its levels which is nearest. Nothing beside the floor.
 fn above(&self,at:[f64;3])->Option<f64>{
  if (0..2).any(|i|at[i]<self.low[i].into()||at[i]>self.high[i].into()){return None;}
  self.triangles.iter().filter_map(|corners|{
   let [a,b,c]=corners.map(|corner|corner.map(f64::from));
   let (ab,ac,to)=([b[0]-a[0],b[1]-a[1]],[c[0]-a[0],c[1]-a[1]],[at[0]-a[0],at[1]-a[1]]);
   let area=ab[0]*ac[1]-ac[0]*ab[1];
   let (u,v)=((to[0]*ac[1]-ac[0]*to[1])/area,(ab[0]*to[1]-to[0]*ab[1])/area);
   (u>=0.0&&v>=0.0&&u+v<=1.0).then(||at[2]-(a[2]+u*(b[2]-a[2])+v*(c[2]-a[2])))
  }).min_by(|a,b|a.abs().total_cmp(&b.abs()))
 }
}
fn distance(a:[f64;3],b:[f64;3])->f64{(0..3).map(|i|(a[i]-b[i]).powi(2)).sum::<f64>().sqrt()}
/// How much of the heat of a fire reaches something of a size: it falls off with the square over the outer radius of the
/// fire, whose inner one counts for nothing. A place that can burn is as large as its own inner radius.
fn arriving(from:[f64;3],at:[f64;3],reach:f64,size:f64)->f64{(1.0-(distance(from,at)-size).max(0.0)/reach.max(1e-3)).max(0.0).powi(2)}
/// The way of a thing to another: the speed it ends with, how long it turns on the spot, and once it is under way where
/// it began, how it was turned, how fast it was and for how long it has been going.
#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
pub struct Glide {aim:u64,end:f64,turning:f64,from:Option<([f64;3],[f64;9],f64)>,gone:f64}
/// The way a thing is turned that is this share between two others.
fn between(a:&[f64;9],b:&[f64;9],share:f64)->[f64;9]{
 let row=|n:usize|->[f64;3]{std::array::from_fn(|i|a[3*n+i]+(b[3*n+i]-a[3*n+i])*share)};
 let unit=|v:[f64;3]|{let long=v.iter().map(|n|n*n).sum::<f64>().sqrt().max(1e-9);v.map(|n|n/long)};
 let cross=|a:[f64;3],b:[f64;3]|[a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0]];
 let x=unit(row(0));
 let z=unit(cross(x,row(1)));
 let y=cross(z,x);
 [x[0],x[1],x[2],y[0],y[1],y[2],z[0],z[1],z[2]]
}
/// Where a place on a thing is in the world.
fn world(place:[f64;3],turn:&[f64;9],part:[f32;3])->[f64;3]{
 let part=part.map(f64::from);
 std::array::from_fn(|i|place[i]+turn[3*i]*part[0]+turn[3*i+1]*part[1]+turn[3*i+2]*part[2])
}
/// The place on a line that is nearest to `at`, and the number of the stretch it lies on.
fn nearest(points:&[[f64;3]],at:[f64;3])->Option<(usize,[f64;3])>{
 let stretch=|i:usize|{
  let (a,b)=(points[i],points[(i+1).min(points.len()-1)]);
  let along=[b[0]-a[0],b[1]-a[1]];
  let length=along[0]*along[0]+along[1]*along[1];
  let part=if length>0.0{(((at[0]-a[0])*along[0]+(at[1]-a[1])*along[1])/length).clamp(0.0,1.0)}else{0.0};
  let spot:[f64;3]=std::array::from_fn(|k|a[k]+(b[k]-a[k])*part);
  ((spot[0]-at[0]).hypot(spot[1]-at[1]),spot)
 };
 (0..points.len().saturating_sub(1).max(points.len().min(1))).map(|i|(i,stretch(i))).min_by(|a,b|a.1.0.total_cmp(&b.1.0)).map(|(i,(_,spot))|(i,spot))
}
fn read_prototype(root:Option<&Path>,materials:&HashMap<String,Material>,path:&str)->Prototype{
 let bytes=root.and_then(|root|assets::resolve_game_ref(root,path)).and_then(|file|std::fs::read(file).ok()).unwrap_or_default();
 let attached=e4p_assembly::parse(&bytes).map_or(Vec::new(),|assembly|assembly.attachments);
 let hinged=attached.iter().filter(|part|part.door_axis.is_some()).map(|part|Hinged{name:part.name.to_lowercase(),purpose:part.purpose.into(),sounds:part.sounds.clone()}).collect();
 let mut ladder=Ladder::new(&attached);
 if let Some(crane)=ladder.as_mut().filter(|ladder|ladder.is_crane()) {
  let last=attached.iter().filter(|part|part.name.to_lowercase().starts_with("arm")).max_by_key(|part|part.name.to_lowercase());
  if let Some([_,_,ahead,_])=last.zip(root).and_then(|(part,root)|assets::extent(root,&part.prototype)){crane.ends(ahead);}
 }
 let named:Vec<_>=attached.into_iter().filter(|part|!part.name.is_empty()).collect();
 let own=named.iter().filter(|part|part.own).map(|part|(part.name.clone(),part.prototype.clone(),part.position,part.rotation,part.category=="ceiling")).collect();
 let parts=named.into_iter().map(|part|(part.name,part.position)).collect();
 let (passengers,transports)=e4p_assembly::seats(&bytes);
 let stem=path.strip_suffix(".e4p").unwrap_or(path);
 let other=Some(stem.strip_suffix("injured").map_or_else(||format!("{stem}injured.e4p"),|empty|format!("{empty}.e4p")))
  .filter(|other|root.is_some_and(|root|assets::resolve_game_ref(root,other).is_some()));
 let (fires,effects)=e4p_assembly::fire_children(&bytes).into_iter().map(|fire|fire_place(materials,fire)).unzip();
 let particle=e4p_assembly::particle(&bytes);
 let lasts=particle.as_ref().and_then(|name|{
  let file=assets::resolve_game_ref(root?,&format!("Emitters/{name}.xml"))?;
  emitter::duration(&emitter::layers(&assets::read_text(&file).ok()?)).map(f64::from)
 });
 let made=e4p_assembly::material(&bytes).map(|name|material(materials,&name)).unwrap_or_default();
 let (doors,cushion)=(e4p_assembly::entrances(&bytes),e4p_assembly::jump_target(&bytes));
 let floor=root.filter(|_|!doors.is_empty()).and_then(|root|Floor::new(assets::level(root,path)));
 let [siren,gender,voice]=e4p_assembly::sounds(&bytes).map(i64::from);
 Prototype{ladder,model:e4p_assembly::model(&bytes).unwrap_or_default(),siren:voices::siren(siren),voice:voices::folder(gender,voice),gender,name:e4p_assembly::name(&bytes),kind:e4p_assembly::task_type(&bytes).map_or(0,i64::from),role:e4p_assembly::role(&bytes).map_or(0,i64::from),flies:e4p_assembly::flies(&bytes),rifle:e4p_assembly::default_animation(&bytes).is_some_and(|name|name.eq_ignore_ascii_case("idlerifle")),commands:e4p_assembly::commands(&bytes),parts,own,
  passengers:passengers.into(),transports:transports.into(),other,fires,effects,flags:e4p_assembly::flags(&bytes).into(),particle,lasts,explosion:e4p_assembly::explosion(&bytes),resistance:e4p_assembly::resistances(&bytes),body:e4p_assembly::body(&bytes),made,doors,cushion,hinged,floor}
}
fn material(materials:&HashMap<String,Material>,name:&str)->Material{materials.get(&name.to_lowercase()).copied().unwrap_or_default()}
/// A place that can burn and what it shows then.
fn fire_place(materials:&HashMap<String,Material>,fire:FireChild)->(Place,Vec<(bool,String,[f32;3],f32)>){
 (Place{material:material(materials,&fire.material),name:fire.name,id:fire.id,at:fire.position,reach:fire.reach.map(f64::from),linked:!fire.unlinked,inside:fire.inside},
  fire.effects.into_iter().map(|effect|(effect.large,effect.name,effect.position,effect.turn)).collect())
}
/// The materials of `Specs/materials.xml` by their names in small letters.
fn materials(text:&str)->HashMap<String,Material>{
 let value=|line:&str,key:&str|line.split_once(key).and_then(|(_,rest)|rest.split('"').next().map(str::to_string));
 let number=|line:&str,key:&str|value(line,key).and_then(|number|number.parse().ok());
 text.split("<material ").skip(1).filter_map(|line|Some((value(line,"name=\"")?.to_lowercase(),Material{hottest:number(line,"maxtemp=\"")?,
  charge:number(line,"chargetime=\"").unwrap_or(0.0),combustion:number(line,"combustion=\"").unwrap_or(0.0),
  cooling:number(line,"cooling=\"").unwrap_or(0.0),resistance:number(line,"heatres=\"").unwrap_or(0.0),
  burns:number(line,"burntime=\"").unwrap_or(0.0),explodes:number(line,"explode=\"")==Some(1.0),force:number(line,"force=\"").unwrap_or(0.0),radius:number(line,"forceradius=\"").unwrap_or(0.0)}))).collect()
}
/// Sets a place on fire. One whose material takes time to get hot starts as cold as it is.
fn light(fire:&mut (bool,f64),material:&Material){
 fire.0=true;
 if fire.1<=0.0&&material.charge<=0.0{fire.1=material.hottest;}
}

/// How far beside its leader a dog waits.
const DOG_BESIDE:f64=25.0;
/// Where somebody stands on an area beside a transport plane, looking along its longer side: a vehicle in the middle, and the
/// persons in rows of four.
// shortcut: a second vehicle of a service begins where the first does, and the world looks for free ground beside it.
fn berth(area:&Area,person:Option<usize>)->([f64;3],[f64;9]){
 let (low,high)=(area.min,area.max);
 let edge=if let [a,b,c,d]=area.points[..]{[a,b,c,d]}else{[low,[high[0],low[1],low[2]],[high[0],high[1],low[2]],[low[0],high[1],low[2]]]};
 let corner=|i:usize|edge[i].map(f64::from);
 let (from,mut along,mut across)=(corner(0),corner(1),corner(3));
 if distance(from,along)<distance(from,across){std::mem::swap(&mut along,&mut across);}
 let (s,t)=person.map_or((0.5,0.5),|i|(((i%4) as f64+0.5)/4.0,((i/4%3) as f64+0.5)/3.0));
 let turn=(along[1]-from[1]).atan2(along[0]-from[0]);
 (std::array::from_fn(|k|from[k]+(along[k]-from[k])*s+(across[k]-from[k])*t),[turn.cos(),-turn.sin(),0.0,turn.sin(),turn.cos(),0.0,0.0,0.0,1.0])
}
impl Stage {
 pub fn seconds(&self)->f64{self.seconds}
 fn prototype(&mut self,path:&str)->&Prototype{
  if !self.prototypes.contains_key(path){self.meet(&[path]);}
  &self.prototypes[path]
 }
 /// Reads the prototypes of these paths on all cores.
 fn meet(&mut self,paths:&[&str]){
  self.materials();
  let (root,materials)=(self.root.as_deref(),self.materials.as_ref().unwrap());
  self.prototypes.extend(assets::on_all_cores(paths,|path|(path.to_string(),read_prototype(root,materials,path))));
 }
 /// What the game says of its materials.
 fn materials(&mut self)->&HashMap<String,Material>{
  let root=&self.root;
  self.materials.get_or_insert_with(||materials(&root.as_ref().and_then(|root|assets::resolve_game_ref(root,"Specs/materials.xml")).and_then(|file|assets::read_text(&file).ok()).unwrap_or_default()))
 }
 /// Adds a place of the map that can burn: a thing nobody sees or clicks, with a prototype of its own that has just this place.
 fn add_fire(&mut self,fire:&FireChild){
  let (place,effects)=fire_place(self.materials(),FireChild{position:[0.0;3],..fire.clone()});
  let prototype=format!("fire {}",fire.id);
  self.prototypes.insert(prototype.clone(),Prototype{fires:vec![place],effects:vec![effects],..Prototype::default()});
  self.add(Thing::new(fire.id.into(),&fire.name,&prototype,LOOSE_FIRE,fire.position.map(f64::from)));
 }
 /// The places where a thing can burn as its prototype has them; the thing gets one fire for each.
 fn fire_places(&mut self,id:u64)->Vec<Place>{
  let Some(prototype)=self.thing(id).map(|thing|thing.prototype.clone()) else{return Vec::new()};
  let places=self.prototype(&prototype).fires.clone();
  if let Some(thing)=self.thing_mut(id){thing.fires.resize(places.len(),(false,0.0));}
  places
 }
 /// The corners of a path one way or the other, each with the place to the right of it where who follows the path passes.
 fn right_side(&self,path:usize,forward:bool)->Vec<([f64;3],[f64;3])>{
  let Some((_,points))=self.paths.get(path) else{return Vec::new()};
  let (mut points,mut beside)=(points.clone(),self.besides.get(path).cloned().unwrap_or_default());
  if !forward{beside=e4m::turned(&beside,points.len());points.reverse();}
  let right=e4m::right_of(&points,&beside);
  points.into_iter().zip(right).collect()
 }
 /// Has a thing go along a line of the map from where it is to the line's end.
 fn follow(&mut self,id:u64,path:usize,forward:bool,order:i64)->Option<()>{
  let points=&self.paths.get(path)?.1;
  let (stretch,_)=nearest(points,self.thing(id).filter(|thing|!thing.flat)?.position)?;
  // Each corner with the place to the right of it where it is passed.
  let (there,back)=(self.right_side(path,true),self.right_side(path,false));
  let mut way=if forward{there[stretch+1..].to_vec()}else{back[points.len()-1-stretch..].to_vec()};
  // One without an end comes back to where it began, from where it is followed anew.
  match self.course(path) {
   Course::Circle=>way.extend(if forward{there.first()}else{back.first()}),
   Course::Returns if forward=>way.extend(back.iter().skip(1)),
   Course::Returns=>way.extend(there.iter().skip(1)),
   Course::Forward|Course::Backward=>{},
  }
  let (mut stops,ride)=(self.stops_on(id,path),self.ride(id,path));
  let mut way:Vec<Action>=way.into_iter().flat_map(|(corner,to)|{
   let mut there=vec![Action::Move{to,going:false}];
   for (_,stop) in stops.iter_mut().filter(|stop|stop.0==corner){there.extend(self.linger(stop));}
   if let Some((_,halt))=ride.filter(|ride|ride.0==corner){there.extend([Action::Move{to:self.halts[halt].kerb.map(f64::from),going:false},Action::Ride(halt,PATIENCE)]);}
   there
  }).collect();
  // The trams of AUBPlus are set on their line and never taken off the map by a script: what reaches the end of its path is gone.
  way.push(Action::Finish(path));
  for (i,action) in way.into_iter().enumerate(){self.push(id,if i==0{order}else{APPEND},action);}
  Some(())
 }
 /// Tells the player something, by the key of its text or in plain words.
 fn tell(&mut self,text:String){
  if !text.is_empty(){self.messages.push(self.strings.get(&text.to_lowercase()).cloned().unwrap_or(text));}
 }
 /// Has the recording of a text spoken once the voices before it are done, if there is one.
 fn say(&mut self,key:&str)->bool{
  let recording=self.recording(key);
  let found=recording.is_some();
  self.to_say.extend(recording);
  self.speak();
  found
 }
 /// The recording of a text by the key of that text. The supervisor has his in films.
 fn recording(&self,key:&str)->Option<String>{
  let root=self.root.as_ref()?;
  if key.is_empty(){return None;}
  VOICES.iter().map(|folder|format!("mod:{folder}/{key}.wav")).chain([format!("mod:Lang/de/Supervisor/{key}.mpg")]).find(|file|assets::resolve_game_ref(root,file).is_some())
 }
 /// Reads the player the briefing with this key, as the game does while a mission loads.
 fn brief(&mut self,title:&str,key:&str){
  let Some(text)=self.strings.get(&key.to_lowercase()) else{return};
  let text=text.split("\\n").map(str::trim).collect::<Vec<_>>().join("\n").trim().to_string();
  self.briefing=Some((self.strings.get(&title.to_lowercase()).cloned().unwrap_or_default(),text));
  self.voice=self.play(format!("mod:Lang/de/Audio/FX/voices/Mission/{key}.wav"),None,false);
 }
 /// Reads a line of `audioscreams.xml` or, with 1, of `audiocommands.xml`: one of its samples, `turn` telling which.
 fn line(&mut self,table:usize,entry:&str,turn:usize)->Option<String>{
  let root=&self.root;
  let lines=self.lines.get_or_insert_with(||["audioscreams","audiocommands"].map(|name|{
   let file=root.as_ref().and_then(|root|assets::resolve_game_ref(root,&format!("Specs/{name}.xml")));
   voices::table(&file.and_then(|file|assets::read_text(&file).ok()).unwrap_or_default())
  }));
  let samples=lines[table].get(&entry.to_lowercase())?;
  samples.get(turn%samples.len().max(1)).cloned()
 }
 /// Has somebody confirm an order of the player, or for a vehicle the one in front. An answer cuts off the one before.
 pub fn answer(&mut self,id:u64,command:&str){
  let Some(line)=self.line(1,command,self.last_sound as usize) else{return};
  let speaker=self.thing(id).filter(|thing|thing.kind!=PERSON).map_or(Some(id),|vehicle|vehicle.passengers.first().copied());
  let own=speaker.and_then(|id|self.thing(id)).map(|thing|(thing.kind==PERSON,thing.prototype.clone()));
  let voice=match own {
   Some((true,prototype))=>match self.prototype(&prototype).voice.clone(){Some(voice)=>voice,None=>return},
   // Nobody sits in a vehicle whose crew is about, yet it does as it is told.
   _=>"voices/man/0/".into(),
  };
  self.sounds.remove(&self.answer);
  self.answer=self.play(format!("mod:Lang/de/Audio/FX/{voice}{line}"),None,false);
 }
 /// The player picks somebody, who says that he is listening.
 pub fn select(&mut self,chosen:&[u64]){
  let before=std::mem::replace(&mut self.selected,chosen.to_vec());
  if let Some(id)=chosen.last().copied().filter(|id|!before.contains(id)&&self.thing(*id).is_some_and(|thing|thing.kind==PERSON)){self.answer(id,"Select");}
 }
 /// Lets the sirens sound of those who drive with their blue lights on.
 // shortcut: a vehicle that stands is silent, which nobody has watched the game do.
 fn wail(&mut self){
  let now=self.seconds;
  let mut turned=Vec::new();
  for thing in self.things.iter_mut().filter(|thing|thing.kind==VEHICLE&&(thing.blue||thing.wail!=0)) {
   // The window sends vehicles to incidents by itself, without a move of theirs.
   if distance(thing.rolled.0,thing.position)>1.0{thing.rolled=(thing.position,now+1.0);}
   let on=thing.blue&&!thing.gone&&thing.visible()&&(thing.rolled.1>now||matches!(thing.actions.front(),Some(Action::Move{..})));
   if on!=(thing.wail!=0){turned.push((thing.id,thing.prototype.clone(),std::mem::take(&mut thing.wail)));}
  }
  for (id,prototype,before) in turned {
   if before!=0{self.sounds.remove(&before);continue;}
   let Some(siren)=self.thing(id).and_then(|thing|thing.siren.clone()).or_else(||self.prototype(&prototype).siren.clone()) else{continue};
   let wail=self.play(siren,None,true);
   if let Some(sound)=self.sounds.get_mut(&wail){sound.follows=Some(id);}
   if let Some(thing)=self.thing_mut(id){thing.wail=wail;}
  }
 }
 /// Lets trains, boats and the bulldozer be heard while they move.
 fn rumble(&mut self){
  let now=self.seconds;
  let trains=self.rails.middles();
  let vehicles:Vec<u64>=self.things().filter(|thing|thing.kind==VEHICLE).map(|thing|thing.id).collect();
  let engines:Vec<(u64,&str)>=vehicles.into_iter().filter_map(|id|{
   let of=if let Some((_,first))=trains.iter().find(|(middle,_)|*middle==id) {
    usize::from(!self.thing(*first)?.prototype.to_lowercase().contains("dieselloc"))
   }else{match self.vehicle_type(id) {
    BULLDOZER=>3,
    kind if BOATS.iter().any(|boat|i64::from(*boat)==kind)=>2,
    _=>return None,
   }};
   Some((id,ENGINES[of]))
  }).collect();
  for (id,sample) in engines {
   let Some(thing)=self.thing_mut(id) else{continue};
   if distance(thing.rolled.0,thing.position)>1.0{thing.rolled=(thing.position,now+1.0);}
   let on=thing.rolled.1>now&&thing.visible()&&!thing.gone;
   if on==(thing.hum!=0){continue;}
   let before=std::mem::take(&mut thing.hum);
   if !on{self.sounds.remove(&before);continue;}
   let hum=self.play(format!("{VEHICLE_SAMPLES}{sample}.wav"),None,true);
   if let Some(sound)=self.sounds.get_mut(&hum){sound.follows=Some(id);}
   if let Some(thing)=self.thing_mut(id){thing.hum=hum;}
  }
 }
 /// Lets water and foam be heard while they spray, ladders, cranes, winches and the bridge layer while they work, who
 /// treats, fights and washes, and what burns.
 // shortcut: which sample is whose is told by its name, and which of the three a fire has by where it is; listen to the game for both.
 fn bustle(&mut self){
  let mut heard:BTreeMap<(u64,i64),(&str,[f64;3])>=BTreeMap::new();
  for thing in self.things().filter(|thing|thing.visible()) {
   let sample=match thing.actions.front(){
    Some(Action::Bridge(_))=>"Vehicles/Thwbridge01",
    Some(Action::Hoist(_)|Action::Lower(_)|Action::Deinstall) if thing.boom.is_some()=>"Vehicles/crane01",
    Some(Action::Install(_)|Action::Basket(_)|Action::Swing(_)|Action::Deinstall)=>"Vehicles/Basket01",
    Some(Action::Winch{..}|Action::LetDown{..})=>"Vehicles/Winch01",
    Some(Action::Heal{..}) if thing.animation==TREATING=>"misc/reanimation01",
    Some(Action::Arrest{fight:true,left,..}) if *left<ARREST.1=>"misc/fistfight01",
    _ if !thing.washing.is_empty()=>"Vehicles/decontaminate",
    _=>continue,
   };
   heard.insert((thing.id,0),(sample,thing.position));
  }
  for (who,at,_,water) in self.jets() {
   let vehicle=self.thing(who).is_some_and(|who|who.kind==VEHICLE);
   heard.insert((who,0),(if vehicle{"Vehicles/extinguish02"}else if water{"equipment/Hose01"}else{"equipment/fireextinguisher02"},at));
  }
  // A house that burns in ten places is one fire to the ear.
  for at in self.flames() {
   let [x,y]=[at[0],at[1]].map(|v|(v/FIRE_SOUND.1).floor() as i64);
   heard.entry((u64::MAX,x*100_000+y)).or_insert((FIRE_SOUND.0[(x+y).rem_euclid(3) as usize],at));
  }
  let before=std::mem::take(&mut self.bustling);
  for (key,(sample,sound)) in before {
   if heard.get(&key).is_some_and(|(now,_)|*now==sample){self.bustling.insert(key,(sample,sound));}else{self.sounds.remove(&sound);}
  }
  let heard:Vec<_>=heard.into_iter().map(|(key,(sample,at))|(key,sample.to_string(),at)).collect();
  for (key,sample,at) in heard {
   if let Some((_,sound))=self.bustling.get(&key) {
    if let Some(sound)=self.sounds.get_mut(sound){sound.at=Some(at);}
    continue;
   }
   let folder=if sample.starts_with("Fire"){"Ambient"}else{"FX"};
   let sound=self.play(format!("mod:Audio/{folder}/{sample}.wav"),Some(at),true);
   self.bustling.insert(key,(sample,sound));
  }
 }
 /// Lets those cry who fall, flee, are treated or die, and those moan who lie about.
 // shortcut: one moans every 12 to 30 seconds, which is a guess; count it in the game.
 fn cry(&mut self){
  let now=self.seconds;
  let treated:BTreeSet<u64>=self.things().filter_map(|t|match t.actions.front(){Some(&Action::Heal{patient,..})=>Some(patient),_=>None}).collect();
  let mut cries=Vec::new();
  for person in self.things.iter_mut().filter(|t|t.kind==PERSON&&!t.gone&&t.role!=ANIMAL) {
   let state=if person.dead||person.lapsed.is_some(){State::Dead}else if person.hurt.is_some() {
    if person.carried(){State::Carried}else if treated.contains(&person.id){State::Treated}else if person.hurt==Some(SHOT){State::Shot}else{State::Hurt}
   }else if person.fleeing{State::Fleeing}else if !person.tainted.is_empty(){State::Tainted}else{State::Well};
   let turn=person.id.wrapping_mul(7).wrapping_add(now as u64);
   let next=now+12.0+(turn%18) as f64;
   // Those a map starts with hurt have cried before the player came.
   let Some((before,due))=person.heard.replace((state,next)) else{continue};
   let said=before.cry(state).or_else(||state.moan().filter(|_|due<=now));
   if said.is_none()&&before==state{person.heard=Some((state,due));}
   // Nobody hears who sits in a vehicle or is hidden.
   if let Some(said)=said.filter(|_|!person.hidden&&!person.seated()){cries.push((person.id,person.prototype.clone(),said,turn as usize));}
  }
  for (id,prototype,said,turn) in cries {
   let Some((voice,file))=self.prototype(&prototype).voice.clone().zip(self.line(0,said,turn)) else{continue};
   // The game has recorded cries for some of the voices only.
   let first=voice.trim_end_matches('/').rsplit_once('/').map(|(kind,_)|format!("{kind}/0/")).unwrap_or_default();
   let Some(file)=[voice,first].map(|voice|format!("mod:Audio/FX/{voice}{file}")).into_iter().find(|file|self.root.as_ref().is_some_and(|root|assets::resolve_game_ref(root,file).is_some())) else{continue};
   let cry=self.play(file,None,false);
   if let Some(sound)=self.sounds.get_mut(&cry){sound.follows=Some(id);}
  }
 }
 /// Ends what is being said.
 pub fn hush(&mut self){self.sounds.remove(&self.voice);}
 /// Has the next voice speak once the one before is done.
 fn speak(&mut self){
  if self.sounds.contains_key(&self.voice){return;}
  if let Some(file)=self.to_say.pop_front(){self.voice=self.play(file,None,false);}
 }
 /// The name of the count the mission shows, and how much it is.
 pub fn tally(&self)->Option<(&str,i64)>{self.tally.as_deref().map(|name|(name,self.count(name)))}
 /// How many seconds the countdown of the mission has left.
 pub fn countdown(&self)->Option<f64>{self.countdown.map(|due|(due-self.seconds).max(0.0))}
 /// What a mission counts. "Injured" and "Dead" are those who lie there now, "injuries" and "deaths" all there ever were.
 // shortcut: read off how missions use the names; the game was not watched for it. Hurt animals lie about in one of them that nobody can take away.
 fn count(&self,what:&str)->i64{
  let what=what.to_lowercase();
  let burns=|thing:&&Thing|thing.burning();
  let house=|thing:&&Thing|matches!(thing.kind,HOUSE|OPEN_HOUSE);
  let object=|thing:&&Thing|!house(thing)&&thing.kind!=LOOSE_FIRE;
  // Whom a mission beds down in a house and leaves blocked there is seen to: d03 is won with five of them in its tent.
  let bedded=|thing:&Thing|thing.house.is_some()&&thing.flags.get(&TRAPPED)==Some(&true);
  let lying=|dead:bool,role:Option<i64>|self.things().filter(|thing|thing.kind==PERSON&&!thing.hidden&&!bedded(thing)&&thing.role!=ANIMAL&&thing.hurt.is_some()&&thing.dead==dead&&role.is_none_or(|role|thing.role==role)).count();
  let ever=|all:&HashMap<u64,i64>,role:Option<i64>|all.values().filter(|had|role.is_none_or(|role|**had==role)).count();
  let role=[("civil",CIVILIAN),("squad",SQUAD),("gangster",GANGSTER),("animal",ANIMAL)].iter().find(|(name,_)|what.contains(name)).map(|role|role.1);
  let counted=match what.as_str() {
   "burning objects"=>self.things().filter(|thing|burns(thing)&&object(thing)).count(),
   "burning houses"=>self.things().filter(|thing|burns(thing)&&house(thing)).count(),
   // Only the scripts of the editor ask for these: the fires a map has on its ground.
   "burning places"=>self.things().filter(|thing|thing.kind==LOOSE_FIRE&&burns(thing)).count(),
   "burnt objects"=>self.things().filter(|thing|thing.burnt==BURNT&&object(thing)).count(),
   "burnt vehicles"=>self.things().filter(|thing|thing.burnt==BURNT&&thing.kind==VEHICLE).count(),
   "burnt houses"=>self.things().filter(|thing|thing.burnt==BURNT&&house(thing)).count(),
   "contaminated persons"=>self.things().filter(|thing|!thing.tainted.is_empty()).count(),
   "contaminated civils"|"contaminated squads"|"contaminated gangsters"|"contaminated animals"=>self.things().filter(|thing|!thing.tainted.is_empty()&&Some(thing.role)==role).count(),
   "injured persons"|"injured civils"|"injured squads"|"injured gangsters"=>lying(false,role),
   "dead persons"|"dead civils"|"dead squads"|"dead gangsters"=>lying(true,role),
   "dead animals"=>self.things().filter(|thing|thing.role==ANIMAL&&!thing.hidden&&thing.dead).count(),
   "drowning"=>self.things().filter(|thing|thing.hurt==Some(DROWNED)&&!thing.dead&&!thing.carried()&&self.is_water(thing.position)).count(),
   "person injuries"|"civil injuries"|"squad injuries"|"gangster injuries"|"animal injuries"=>ever(&self.injured,role),
   "person deaths"|"civil deaths"|"squad deaths"|"gangster deaths"|"animal deaths"=>ever(&self.killed,role),
   _=>0,
  };
  counted as i64+self.counted.get(&what).copied().unwrap_or(0)
 }
 /// How well the mission went so far, if its map says what counts.
 // shortcut: the table has the best, the worst and the share of each, that it goes straight in between is a guess; compare it with a result of the game.
 fn scored(&self)->Option<Score>{
  let rows=self.scoring?.rows;
  let burnt=|vehicle:bool|self.things().filter(|thing|thing.burnt==BURNT&&if vehicle{thing.kind==VEHICLE}else{thing.kind==OBJECT}).count() as f64;
  let spent=self.freeplay.funds.as_ref().map_or(0,|funds|funds.spent());
  let had=[self.count("person injuries") as f64,self.count("person deaths") as f64,self.count("burnt houses") as f64,burnt(true),burnt(false),self.seconds/60.0,spent as f64];
  let part=|range:std::ops::Range<usize>|{
   let (mut sum,mut most)=(0.0,0.0);
   for i in range {
    let [best,worst,share]=rows[i].map(f64::from);
    sum+=share*if had[i]<=best{1.0}else{((worst-had[i])/(worst-best).max(1.0)).max(0.0)};
    most+=share;
   }
   if most>0.0{sum/most}else{1.0}
  };
  Some(Score{efficiency:part(0..7),persons:part(0..2),things:part(2..5),time:part(5..6),budget:part(6..7),seconds:self.seconds,spent})
 }
 /// The waters that are there: a flood of the mission may be still to come.
 fn waters(&self)->impl Iterator<Item=&Liquid>{self.liquids.iter().filter(|water|self.flows(&water.name))}
 pub fn flows(&self,name:&str)->bool{!self.dry.contains(&name.to_lowercase())}
 fn stages(&self)->impl Iterator<Item=&Landing>{self.landings.iter().filter(|landing|!self.closed.contains(&landing.name.to_lowercase()))}
 fn is_water(&self,at:[f64;3])->bool{
  let ground=self.floor_height(at[0],at[1]).unwrap_or(f64::MIN);
  self.waters().any(|water|water.points.first().is_some_and(|p|ground<f64::from(p[2]))&&water.covers([at[0] as f32,at[1] as f32]))
 }
 /// Whether something stands, swims or lies in the water, and not on a bridge over it.
 fn in_water(&self,at:[f64;3])->bool{self.is_water(at)&&self.water_level(at).is_some_and(|level|at[2]<level+DECK)}
 /// The level of the water over a point.
 fn water_level(&self,at:[f64;3])->Option<f64>{
  self.waters().filter(|water|water.covers([at[0] as f32,at[1] as f32])).filter_map(|water|water.points.first()).map(|p|f64::from(p[2])).reduce(f64::max)
 }
 /// Whether a vehicle has a bridge to lay and the map a place for it.
 pub fn can_bridge(&mut self,vehicle:u64)->bool{
  let Some(prototype)=self.thing(vehicle).map(|v|v.prototype.clone()) else{return false};
  self.prototype(&prototype).kind==BRIDGE_LAYER&&self.spans.iter().any(|span|!span.done())&&!self.laid_by(vehicle)
 }
 fn laid_by(&self,vehicle:u64)->bool{self.spans.iter().any(|span|span.done()&&span.by==Some(vehicle))}
 /// Lays on at a bridge for `passed` seconds and says whether it is done.
 fn lay(&mut self,vehicle:u64,place:u32,passed:f32)->bool{
  let Some(index)=self.spans.iter().position(|span|span.place.id==place&&!span.done()) else{return true};
  let from=self.thing(vehicle).map_or([0.0;3],|vehicle|vehicle.position);
  let span=&mut self.spans[index];
  if span.by.replace(vehicle).is_none(){span.side=if span.offset(from)[0]<0.0{-1.0}else{1.0};}
  span.laid+=passed/PONTOON.2;
  let (all,half)=(span.all(),f64::from(span.place.half[0]));
  let mut fresh=Vec::new();
  while span.pieces<all&&span.laid>=span.pieces as f32+1.0 {
   // The first piece lies at the bank of the vehicle.
   fresh.push(span.spot(span.side*half*(1.0-(2*span.pieces+1) as f64/all as f64)));
   span.pieces+=1;
  }
  let (done,turn,middle)=(span.done(),span.place.rotation.map(f64::from),span.place.position.map(f64::from));
  let level=self.water_level(middle).unwrap_or(middle[2]);
  for [x,y,_] in fresh {
   let id=self.next_id;
   let mut piece=Thing::new(id,"","",OBJECT,[x,y,level]);
   piece.prototype=PONTOON.0.into();
   piece.rotation=turn;
   self.add(piece);
   self.changes.push(Change::Created(id));
   self.play("mod:Audio/FX/misc/splashponton.wav".into(),Some([x,y,level]),false);
  }
  if let Some(vehicle)=self.thing_mut(vehicle){vehicle.children.insert("boat".into(),false);}
  self.changes.push(Change::Child(vehicle));
  done
 }
 /// What the shots of a person do, by what it holds and what scripts set.
 fn weapon(&self,person:&Thing)->Option<Weapon>{
  let Weapon{power,reach,pause,shoots,muzzle}=WEAPONS[match person.equipment{PISTOL=>0,RIFLE=>1,GUN=>2,_=>return None}];
  let [own_power,own_reach,own_pause]=person.shots;
  let aims=if person.skills.contains(&3){SKILLED}else{1.0};
  Some(Weapon{power:own_power.unwrap_or(power)*aims,reach:own_reach.unwrap_or(reach),pause:own_pause.unwrap_or(pause),shoots,muzzle})
 }
 /// The seconds since a person fired, while it shows that.
 pub fn since_shot(&self,id:u64)->Option<f64>{self.thing(id).filter(|person|WEAPONS.iter().any(|weapon|!weapon.shoots.is_empty()&&weapon.shoots==person.animation))?.fired.map(|at|self.seconds-at)}
 /// Whether there is something left to shoot at.
 fn is_mark(&self,target:u64)->bool{
  self.thing(target).is_some_and(|mark|!mark.hidden&&mark.inside.is_none()&&!mark.arrested&&mark.hurt.is_none()&&!mark.dead&&mark.burnt!=BURNT)
 }
 /// What a script wrote to a parameter of the action it was told of, if anything but nothing.
 fn wrote(&self,parameter:u64)->Option<f64>{self.written.borrow().get(&parameter).map(|place|place.plain().float()).filter(|&value|value!=0.0)}
 /// What somebody threw leaves the hand. Gives its number.
 fn hurl(&mut self,by:u64,what:usize,to:[f64;3],power:f64)->Option<u64>{
  let at=self.thing(by)?.position;
  let (id,from)=(self.next_id,[at[0],at[1],at[2]+70.0]);
  let mut missile=Thing::new(id,MISSILES[what].model,&format!("mod:Prototypes/Objects/Equipment/{}.e4p",MISSILES[what].model),OBJECT,from);
  missile.flight=Some(Flight{what,by,from,to,since:self.seconds,power,tells:false});
  self.add(missile);
  self.changes.push(Change::Created(id));
  Some(id)
 }
 /// Moves what flies. Gives what has come down.
 fn soar(&mut self)->Vec<(u64,Flight)>{
  let now=self.seconds;
  let mut landed=Vec::new();
  for thing in self.things.iter_mut().filter(|thing|thing.flight.is_some()&&!thing.gone) {
   let Some(flight)=&thing.flight else{continue};
   let far=distance(flight.from,flight.to);
   let way=((now-flight.since)*THROW.1/far.max(1.0)).min(1.0);
   thing.position=std::array::from_fn(|i|flight.from[i]+(flight.to[i]-flight.from[i])*way);
   thing.position[2]+=4.0*THROW.2*far*way*(1.0-way);
   self.changes.push(Change::Moved(thing.id));
   if way>=1.0{landed.extend(thing.flight.take().map(|flight|(thing.id,flight)));}
  }
  landed
 }
 /// Blinds everybody but the squad round a place: they stop and can do nothing for a while.
 fn blind(&mut self,at:[f64;3]){
  let until=self.seconds+BLINDS.1;
  let hit:Vec<u64>=self.standing().filter(|person|person.role!=SQUAD&&person.guard.is_none()&&distance(at,person.position)<=BLINDS.0).map(|person|person.id).collect();
  for id in hit {
   let Some(person)=self.thing_mut(id) else{continue};
   person.dazed=Some(until);
   (person.animation,person.acting)=("getblended".into(),true);
   if let Some(Action::Move{going,..})=person.actions.front_mut(){if std::mem::take(going){self.changes.push(Change::Sent(id));}}
  }
 }
 /// Has a road block roll out from the feet of who holds it.
 fn unroll(&mut self,by:u64,to:Option<[f64;3]>)->Option<u64>{
  if self.thing(by)?.equipment!=ROADBLOCK{return None;}
  if let Some(to)=to{self.face(by,to);}
  let id=self.next_id;
  let layer=self.thing_mut(by)?;
  layer.equip(0);
  let mut block=Thing::new(id,"roadblock",BLOCKS.0[0],OBJECT,world(layer.position,&layer.rotation,[BLOCKS.2 as f32,0.0,0.0]));
  block.rotation=layer.rotation;
  block.flags.insert(HAS_ROADBLOCK,true);
  (block.animation,block.unrolls)=("rollout".into(),Some(self.seconds+BLOCKS.3));
  self.play(format!("{TOOL_SOUNDS}Roadblock01.wav"),Some(block.position),false);
  self.add(block);
  self.changes.push(Change::Created(id));
  Some(id)
 }
 /// Points along every road block that lies there, which the player's vehicles keep off. Those who flee do not see it.
 pub fn spikes(&self,step:f64)->Vec<[f32;2]>{
  self.things().filter(|thing|thing.prototype==BLOCKS.0[1]&&!thing.hidden).flat_map(|thing|(0..=(BLOCKS.1/step).ceil() as usize)
   .map(|i|{let p=world(thing.position,&thing.rotation,[(i as f64*step).min(BLOCKS.1) as f32,0.0,0.0]);[p[0] as f32,p[1] as f32]})).collect()
 }
 /// Stops the vehicles that cross a road block. Only an engineer gets one of the player's going again.
 fn puncture(&mut self){
  let now=self.seconds;
  for id in self.things().filter(|thing|thing.unrolls.is_some_and(|at|at<=now)).map(|thing|thing.id).collect::<Vec<_>>() {
   let Some(block)=self.thing_mut(id) else{continue};
   (block.unrolls,block.prototype)=(None,BLOCKS.0[1].into());
   block.animation.clear();
   self.changes.extend([Change::Deleted(id),Change::Created(id)]);
  }
  let blocks:Vec<([f64;3],[f64;9])>=self.things().filter(|thing|thing.prototype==BLOCKS.0[1]&&!thing.hidden).map(|thing|(thing.position,thing.rotation)).collect();
  if blocks.is_empty(){return;}
  let driving:Vec<(u64,[f64;3],[f64;9],String)>=self.things().filter(|thing|thing.kind==VEHICLE&&!thing.flat&&!thing.hidden&&!thing.free&&thing.carrier.is_none()
   &&matches!(thing.actions.front(),Some(Action::Move{going:true,..}))).map(|thing|(thing.id,thing.position,thing.rotation,thing.prototype.clone())).collect();
  for (id,at,turn,prototype) in driving {
   let front=self.extent(&prototype).map_or(0.0,|[_,_,_,front]|front);
   // From the middle of the vehicle to its front axle, as seen from the block.
   let across=[0.0,front*0.7].map(|ahead|{let p=world(at,&turn,[ahead as f32,0.0,0.0]);move |(place,turn):&([f64;3],[f64;9])|{let (x,y)=(p[0]-place[0],p[1]-place[1]);[turn[0]*x+turn[3]*y,turn[1]*x+turn[4]*y]}});
   let hit=blocks.iter().any(|block|{
    let [[x,y],[to_x,to_y]]=[across[0](block),across[1](block)];
    // Half of what a fast car covers in a step counts as on it.
    let near=y.abs().min(to_y.abs())<=25.0||(y<0.0)!=(to_y<0.0);
    near&&(0.0..=BLOCKS.1).contains(&((x+to_x)/2.0))
   });
   if !hit{continue;}
   if let Some(vehicle)=self.thing_mut(id) {
    (vehicle.flat,vehicle.path)=(true,None);
    // shortcut: a guess, the command to repair only takes a vehicle that has lost some of its strength.
    if vehicle.yours{vehicle.health=vehicle.health.min(vehicle.strength*0.9);}
   }
   self.play("mod:Audio/FX/destruction/tiredamage01.wav".into(),Some(at),false);
   self.push(id,NEW_LIST,Action::Wait(0.0));
  }
 }
 /// Turns each water cannon that is on to the nearest rioter outdoors, who backs off.
 fn pour(&mut self){
  let now=self.seconds;
  let cannons:Vec<(u64,[f64;3],[f64;9])>=self.things().filter(|thing|thing.pours.is_some()&&!thing.hidden).map(|thing|(thing.id,thing.position,thing.rotation)).collect();
  for (id,from,turn) in cannons {
   let hit=self.standing().filter(|person|person.role==GANGSTER_ROLE&&!person.arrested&&person.guard.is_none()&&person.house.is_none())
    .map(|person|(distance(from,person.position),person.id,person.position,person.retreats.is_some_and(|until|until>now)))
    .filter(|&(far,..)|far<=CANNON.0).min_by(|a,b|a.0.total_cmp(&b.0));
   let aim=hit.map_or_else(||world(from,&turn,[CANNON.0 as f32*0.6,0.0,0.0]),|(_,_,at,_)|at);
   if let Some(vehicle)=self.thing_mut(id){vehicle.pours=Some(aim);}
   let Some((far,person,at,false))=hit else{continue};
   self.back_off(person,from,at,CANNON.0*1.1/far.max(1.0));
  }
 }
 /// Sends somebody away from what it cannot bear, to this many times as far as it stands from it.
 fn back_off(&mut self,person:u64,from:[f64;3],at:[f64;3],share:f64){
  let until=self.seconds+CANNON.1;
  if let Some(person)=self.thing_mut(person){(person.retreats,person.path)=(Some(until),None);}
  self.push(person,NEW_LIST,Action::Move{to:[from[0]+(at[0]-from[0])*share,from[1]+(at[1]-from[1])*share,at[2]],going:false});
 }
 /// The point of a thing that is nearest to a click: a road block is long, everything else is taken where it stands.
 pub fn grip(&self,thing:&Thing,at:[f64;3])->[f64;3]{
  if !BLOCKS.0.contains(&thing.prototype.as_str()){return thing.position;}
  let along=(at[0]-thing.position[0])*thing.rotation[0]+(at[1]-thing.position[1])*thing.rotation[3];
  world(thing.position,&thing.rotation,[along.clamp(0.0,BLOCKS.1) as f32,0.0,0.0])
 }
 /// Lights the nearest place that can burn round here. Gives the thing it belongs to.
 fn ignite(&mut self,at:[f64;3])->Option<u64>{
  let near:Vec<(u64,[f64;3],[f64;9])>=self.things().filter(|thing|!thing.hidden&&thing.burnt!=BURNT&&distance(at,thing.position)<=SPREADS).map(|thing|(thing.id,thing.position,thing.rotation)).collect();
  let mut best:Option<(f64,u64,usize,Material)>=None;
  for (id,place,turn) in near {
   for (index,spot) in self.fire_places(id).into_iter().enumerate() {
    let far=distance(at,world(place,&turn,spot.at));
    if far<=2.0*BURNS.0&&best.as_ref().is_none_or(|best|far<best.0){best=Some((far,id,index,spot.material));}
   }
  }
  let (_,id,index,material)=best?;
  let now=self.seconds;
  let thing=self.thing_mut(id)?;
  if !thing.burning(){thing.effect=Some(now);}
  light(thing.fires.get_mut(index)?,&material);
  Some(id)
 }
 /// Civilians with nothing to do run from gangsters who show a weapon, and stop once they are far enough.
 fn scatter(&mut self){
  let free=|person:&Thing|person.house.is_none()&&!person.arrested&&person.guard.is_none();
  let scary:Vec<([f64;3],f64)>=self.standing().filter(|person|person.role==GANGSTER_ROLE&&free(person)&&person.dazed.is_none()
   &&(self.weapon(person).is_some()||matches!(person.actions.front(),Some(Action::Throw{..}))))
   .map(|person|(person.position,person.scares.unwrap_or(SCARES.0))).filter(|&(_,reach)|reach>0.0).collect();
  let idle:Vec<(u64,bool,Option<[f64;3]>)>=self.standing().filter(|person|person.role==CIVILIAN&&person.actions.is_empty()&&person.path.is_none()&&!person.yours&&person.dazed.is_none()&&free(person))
   .filter_map(|person|{
    let at=person.position;
    let near=scary.iter().filter(|(from,reach)|distance(at,*from)<*reach).min_by(|a,b|distance(at,a.0).total_cmp(&distance(at,b.0)));
    let away=near.map(|&(from,reach)|{
     let far=distance(at,from).max(1.0);
     let share=reach*SCARES.1/far;
     [from[0]+(at[0]-from[0])*share,from[1]+(at[1]-from[1])*share,at[2]]
    });
    (away.is_some()||person.scared).then_some((person.id,person.scared,away))
   }).collect();
  for (id,scared,away) in idle {
   if let Some(person)=self.thing_mut(id){person.scared=away.is_some();if scared||away.is_some(){person.fleeing=away.is_some();}}
   if let Some(to)=away{self.push(id,NEW_LIST,Action::Move{to,going:false});}
  }
 }
 /// What somebody in this car shoots with: a rifle a script put in, or what one of the gangsters in it carries.
 fn gun(&self,car:u64)->Option<Weapon>{
  let car=self.thing(car)?;
  self.weapon(car).or_else(||car.passengers.iter().filter_map(|&one|self.thing(one)).filter(|one|one.role==GANGSTER_ROLE&&one.hurt.is_none()).find_map(|one|self.weapon(one)))
 }
 /// The getaway cars out of which somebody shoots now, each with whom of the squad it is at.
 fn drive_by(&mut self)->Vec<(u64,u64)>{
  let now=self.seconds;
  let cars:Vec<u64>=self.things().filter(|car|car.kind==VEHICLE&&car.service==Some(GETAWAY)&&!car.holds_fire&&!car.hidden&&car.burnt!=BURNT&&!car.passengers.is_empty()&&car.dazed.is_none()).map(|car|car.id).collect();
  let shots:Vec<(u64,u64)>=cars.into_iter().filter_map(|id|{
   let (car,gun)=(self.thing(id)?,self.gun(id)?);
   if car.fired.is_some_and(|at|now-at<gun.pause){return None;}
   let near=|mark:&Thing|self.is_mark(mark.id)&&mark.house.is_none()&&distance(mark.position,car.position)<=gun.reach;
   let mark=car.favours.filter(|&mark|self.thing(mark).is_some_and(near)).or_else(||self.standing().filter(|mark|mark.role==SQUAD&&near(mark))
    .min_by(|a,b|distance(a.position,car.position).total_cmp(&distance(b.position,car.position))).map(|mark|mark.id))?;
   Some((id,mark))
  }).collect();
  for (car,_) in &shots{if let Some(car)=self.thing_mut(*car){car.fired=Some(now);}}
  shots
 }
 /// Has doctors with nothing to do see to who lies hurt beside them, and others for whom a script says how far they look.
 fn tend(&mut self){
  let free:Vec<(u64,f64,[f64;3],Option<u64>)>=self.standing().filter(|one|one.role==SQUAD&&one.actions.is_empty()&&one.carries.is_none()&&one.path.is_none())
   .map(|one|(one.id,one.tends.unwrap_or(if file_stem(&one.prototype).to_lowercase().starts_with("doctor"){TENDS}else{0.0}),one.position,one.house)).filter(|one|one.1>BODY).collect();
  for (id,far,at,house) in free {
   let patient=self.things().filter(|lying|lying.kind==PERSON&&lying.hurt.is_some()&&!lying.dead&&!lying.hidden&&!lying.seated()&&!lying.carried()&&lying.tainted.is_empty()&&lying.house==house&&(lying.life<WHOLE||!lying.classified))
    .filter(|lying|distance(lying.position,at)<=far&&!self.held_fast(lying.id)&&!self.things().any(|other|matches!(other.actions.back(),Some(&Action::Heal{patient,..}) if patient==lying.id)))
    .min_by(|a,b|distance(a.position,at).total_cmp(&distance(b.position,at))).map(|lying|(lying.id,lying.position));
   let Some((patient,to))=patient else{continue};
   let gap=distance(to,at).max(1.0);
   if gap>AT_HAND{self.push(id,NEW_LIST,Action::Move{to:std::array::from_fn(|i|to[i]+(at[i]-to[i])*AT_HAND/gap),going:false});}
   self.push(id,APPEND,Action::Turn(to,patient));
   self.push_asked(id,APPEND,"EActionTreatPerson",patient,0.0,Action::Heal{patient,hold:false});
  }
 }
 /// The first civilian in the line of fire of somebody of the squad, who takes the shot, and where.
 // shortcut: the game only warns of this; whether a gangster's shot is stopped as well was not seen.
 fn bystander(&self,by:u64,from:[f64;3],to:[f64;3])->Option<(u64,[f64;3])>{
  let shooter=self.thing(by).filter(|by|by.role==SQUAD)?;
  let (along,far)=([to[0]-from[0],to[1]-from[1]],(to[0]-from[0]).hypot(to[1]-from[1]).max(1.0));
  self.standing().filter(|one|one.role==CIVILIAN&&one.house==shooter.house&&(one.position[2]-from[2]).abs()<LEVEL).filter_map(|one|{
   let off=[one.position[0]-from[0],one.position[1]-from[1]];
   let (ahead,aside)=((off[0]*along[0]+off[1]*along[1])/far,(off[0]*along[1]-off[1]*along[0]).abs()/far);
   (ahead>0.0&&ahead<far-GIRTH&&aside<GIRTH).then_some((ahead,one.id,one.position))
  }).min_by(|a,b|a.0.total_cmp(&b.0)).map(|(_,id,at)|(id,at))
 }
 /// Has gunmen with nothing else to do turn on whom they were told to, or on the nearest of the squad they can reach.
 // shortcut: they see through walls but not into houses, never take cover, and the squad does not shoot back unasked.
 fn attack(&mut self){
  let marks:Vec<(u64,[f64;3],Option<u64>,bool)>=self.standing().filter(|person|person.role==SQUAD).map(|person|(person.id,person.position,person.house,file_stem(&person.prototype).to_lowercase().starts_with(NEGOTIATOR))).collect();
  let named=|thing:&Thing|usize::try_from(thing.behaviour-BEHAVIOURS).ok().and_then(|at|GANGSTERS.get(at)).copied().unwrap_or_default();
  let throws=|thing:&Thing|match named(thing){"THROWMOLOTOV"=>Some(MOLOTOV),"THROWSTONES"=>Some(STONE),_=>None};
  let hostile=|thing:&Thing|thing.dazed.is_none()&&(HOSTILE.contains(&named(thing))||throws(thing).is_some());
  let orders:Vec<(u64,u64,bool,Option<usize>)>=self.standing().filter(|thing|thing.role==GANGSTER_ROLE&&thing.actions.is_empty()&&!thing.arrested&&thing.guard.is_none()&&hostile(thing)).filter_map(|thing|{
   let armed=self.weapon(thing);
   let what=throws(thing);
   let reach=if what.is_some(){THROW.0}else{armed.as_ref().map_or(WEAPONS[0].reach,|weapon|weapon.reach)};
   let near=|at:[f64;3]|distance(thing.position,at)<=reach;
   let favoured=thing.favours.filter(|&mark|self.is_mark(mark)&&self.thing(mark).is_some_and(|mark|mark.house==thing.house&&near(mark.position)));
   let nearest=||marks.iter().filter(|mark|mark.2==thing.house&&near(mark.1)&&(thing.ruthless||!mark.3)).min_by(|a,b|distance(thing.position,a.1).total_cmp(&distance(thing.position,b.1))).map(|mark|mark.0);
   Some((thing.id,favoured.or_else(nearest)?,armed.is_some(),what))
  }).collect();
  for (id,target,armed,what) in orders {
   if let Some(what)=what {
    let Some(to)=self.thing(target).map(|mark|mark.position) else{continue};
    self.push(id,NEW_LIST,Action::Throw{what,to,power:0.0,at:Some(target),left:None});
    continue;
   }
   if !armed{if let Some(thing)=self.thing_mut(id){thing.equip(PISTOL);}}
   self.push(id,NEW_LIST,Action::Shoot{target,left:0.0,chases:0});
  }
 }
 /// The animations a diver swims on the spot and on in, if he is in the water and not on a bridge over it.
 pub fn swims(&self,id:u64)->Option<(&'static str,&'static str)>{
  let diver=self.thing(id).filter(|thing|self.dives(id)&&!thing.free&&thing.house.is_none()&&self.is_water(thing.position))?;
  Some(if diver.carries.is_some(){("swimpersonidle","swimperson")}else{("swimidle","swim")})
 }
 /// Whether a person swims where others would sink.
 pub fn dives(&self,id:u64)->bool{self.thing(id).is_some_and(|thing|thing.kind==PERSON&&thing.commands.iter().any(|command|command.eq_ignore_ascii_case("Dive")))}
 /// The area somebody can dive in at this place.
 fn dive_area(&self,at:[f64;3])->Option<usize>{self.areas.iter().position(|area|area.terrain==DIVING&&spans(area,at))}
 /// The timers that are up, each with the seconds since it was started.
 fn ring(&mut self)->Vec<(String,f64)>{
  let now=self.seconds;
  let up:Vec<(String,f64)>=self.timers.iter().filter(|timer|timer.due<=now).map(|timer|(timer.name.clone(),now-timer.started)).collect();
  self.timers.retain_mut(|timer|timer.due>now||timer.every.is_some_and(|every|{timer.due=now+every;true}));
  up
 }
 /// Opens the gates somebody came to, and shuts those nobody is at any more.
 fn swing_gates(&mut self,now:BTreeSet<String>){
  let before=std::mem::replace(&mut self.ajar,now);
  let turned:Vec<(u64,bool)>=self.things().filter(|thing|thing.kind!=PERSON&&thing.kind!=VEHICLE).filter_map(|thing|{
   let name=thing.name.get(..GATE.len()).filter(|start|start.eq_ignore_ascii_case(GATE)).map(|_|thing.name.to_lowercase())?;
   let open=self.ajar.contains(&name);
   (open!=before.contains(&name)).then_some((thing.id,open))
  }).collect();
  for (id,open) in turned {
   if let Some(gate)=self.thing_mut(id){gate.animation=if open{"open"}else{"close"}.into();}
   self.changes.push(Change::Child(id));
  }
 }
 /// Everybody in a trigger that is switched on, as the name of the trigger and the thing. All virtual objects are triggers.
 /// A vehicle is in one with its front already: the trams of AUBPlus would else pass their stops between two looks.
 /// Some of those areas begin just beside the rails, so its sides count as well.
 // shortcut: persons, vehicles and what follows a path are looked at, and of vehicles their middle and both sides at some places from end to end.
 fn triggered(&mut self)->Vec<(String,u64)>{
  let models:Vec<String>=if self.triggers.iter().any(|trigger|trigger.by&(2|16)!=0){self.things().filter(|thing|thing.kind==VEHICLE&&matches!(thing.actions.front(),Some(Action::Move{..}))&&!self.extents.contains_key(&thing.prototype)).map(|thing|thing.prototype.clone()).collect()}else{Vec::new()};
  for model in models{self.extent(&model);}
  let this=&*self;
  let awake:Vec<&Trigger>=this.triggers.iter().filter(|trigger|trigger.by!=0&&!this.asleep.contains(&trigger.area.name.to_lowercase())).collect();
  this.things().filter(|thing|(matches!(thing.kind,PERSON|VEHICLE)||thing.path.is_some())&&!thing.hidden&&!thing.seated()).flat_map(|thing|{
   let squad=this.side(thing)==SQUAD;
   let bits=match thing.kind{VEHICLE=>2|if squad{16}else{0},PERSON=>4|if squad{32}else{0},_=>1};
   awake.iter().filter(move |trigger|trigger.by&bits!=0&&(trigger.by&8==0||thing.begins(&trigger.name))&&{
    // Some begin a little above the ground, those of the tutorial by one unit: a thing reaches up into them.
    let within=|at:[f64;3]|{let [x,y,z]=at.map(|v|v as f32);trigger.area.contains([x,y,if z<trigger.area.min[2]{(z+TALL).min(trigger.area.min[2])}else{z}])};
    let long=if thing.kind==VEHICLE{this.extents.get(&thing.prototype).copied().flatten()}else{None};
    within(thing.position)||long.is_some_and(|[rear,right,front,left]|{
     let (low,high)=(trigger.area.min,trigger.area.max);
     let reach=front.max(-rear)+left.max(-right);
     let near=(0..2).all(|i|thing.position[i]>f64::from(low[i])-reach&&thing.position[i]<f64::from(high[i])+reach);
     let steps=((front-rear)/LOOK_ALONG).ceil().max(1.0) as usize;
     near&&(0..=steps).any(|step|[0.0,right,left].iter().any(|&side|within(world(thing.position,&thing.rotation,[(rear+(front-rear)*step as f64/steps as f64) as f32,side as f32,0.0]))))
    })
   })
    .map(|trigger|(trigger.area.name.clone(),thing.id))
  }).collect()
 }
 /// What scripts ask of a line of the map.
 fn path(&mut self,index:usize,name:&str,args:&[Value])->Option<Value>{
  if name=="SetPathType" {
   if let (Some(course),Some(to))=(self.courses.get_mut(index),usize::try_from(args.first()?.int()).ok().and_then(|n|COURSES.get(n))){course.0=to.1;}
   return Some(Value::Void);
  }
  if name=="SetOnFinishDeleteObject" {
   if args.first().is_some_and(Value::truth){self.lasting.remove(&index);}else{self.lasting.insert(index);}
   return Some(Value::Void);
  }
  let (label,points)=self.paths.get(index)?;
  Some(match name {
   "IsValid"=>Value::Int(1),
   "GetName"=>Value::text(label),
   "HasName"=>truth(label.eq_ignore_ascii_case(&args.first()?.to_text())),
   "HasNamePrefix"=>truth(label.to_lowercase().starts_with(&args.first()?.to_text().to_lowercase())),
   "GetID"=>Value::Int(index as i64),
   "GetStartPosition"=>points.first().map_or(Value::Void,|&point|Value::vector(point)),
   "GetPointID"=>Value::Int(args.first().map_or(0,Value::int)),
   "GetDistance"=>nearest(points,args.first()?.as_vector()?).map_or(Value::Float(f64::MAX),|(_,spot)|Value::Float(distance(spot,args[0].as_vector().unwrap_or(spot)))),
   "GetPathSpeed"=>Value::Float(self.courses.get(index).map_or(0.0,|course|course.1.into())),
   "GetNumPoints"=>Value::Int(points.len() as i64),
   "GetPoint"=>usize::try_from(args.first()?.int()).ok().and_then(|i|points.get(i)).map_or(Value::Void,|&point|Value::vector(point)),
   "GetNearestPointIndex"=>{
    let at=args.first()?.as_vector()?;
    Value::Int((0..points.len()).min_by(|&a,&b|distance(points[a],at).total_cmp(&distance(points[b],at))).map_or(-1,|index|index as i64))
   },
   "GetNearestPoint"=>nearest(points,args.first()?.as_vector()?).map_or(Value::Void,|(_,spot)|Value::vector(spot)),
   _=>return None,
  })
 }
 /// The free hose connector of a thing that is nearest to a place, where its prototype has it: the parts called `connector...`.
 fn connector(&self,thing:&Thing,near:[f64;3])->Option<[f32;3]>{
  let far=|at:&[f32;3]|{let at=world(thing.position,&thing.rotation,*at);(at[0]-near[0]).hypot(at[1]-near[1])};
  let taken=|at:&[f32;3]|self.things().any(|other|other.hose==Some(thing.id)&&other.plug==Some(*at));
  self.prototypes.get(&thing.prototype)?.parts.iter().filter(|(name,_)|name.to_ascii_lowercase().starts_with("connector")).map(|&(_,at)|at).filter(|at|!taken(at)).min_by(|a,b|far(a).total_cmp(&far(b)))
 }
 /// How far from the middle of a thing somebody stands who has to do with it.
 // shortcut: a vehicle is one size and the rest is as wide as its fires lie apart; read the bounds of the model once persons keep out of vehicles.
 fn reach(&mut self,id:u64)->Option<f64>{
  let kind=self.thing(id)?.kind;
  let fires=self.fire_places(id).iter().map(|fire|f64::from(fire.at[0].hypot(fire.at[1]))).fold(0.0,f64::max);
  Some(radius(kind).max(fires)+30.0)
 }
 /// What scripts ask of one place where a thing can burn.
 fn fire(&mut self,id:u64,index:usize,name:&str,args:&[Value])->Option<Value>{
  let Place{name:label,at:place,material,..}=self.fire_places(id).get(index)?.clone();
  if name=="GetEnergy"||name=="HasName"||name=="HasNamePrefix" {
   let spent=self.thing(id)?.spent.get(index).copied().unwrap_or(0.0);
   let asked=args.first().map_or(String::new(),Value::to_text).to_lowercase();
   return Some(match name {
    // What is left to burn, from 1 down to 0.
    "GetEnergy"=>Value::Float(if material.burns>0.0{(1.0-spent/material.burns).max(0.0)}else{1.0}),
    "HasName"=>truth(label.to_lowercase()==asked),
    _=>truth(label.to_lowercase().starts_with(&asked)),
   });
  }
  let now=self.seconds;
  let thing=self.thing_mut(id)?;
  if name=="Burn"&&!thing.burning()&&!thing.quiet.contains(&index){thing.effect=Some(now);}
  let (position,rotation)=(thing.position,thing.rotation);
  if name=="Restart" {
   if let Some(spent)=thing.spent.get_mut(index){*spent=0.0;}
   thing.burnt=0;
   self.changes.push(Change::Child(id));
   return Some(Value::Void);
  }
  let fire=thing.fires.get_mut(index)?;
  Some(match name {
   "IsValid"=>Value::Int(1),
   "Burn"=>{if !thing.quiet.contains(&index){light(fire,&material);}Value::Void},
   "SetActive"=>{if args.first().is_none_or(Value::truth){thing.quiet.remove(&index);}else{thing.quiet.insert(index);fire.0=false;}Value::Void},
   "IsActive"=>truth(!thing.quiet.contains(&index)),
   "Stop"=>{fire.0=false;Value::Void},
   "Large"=>{if fire.0{fire.1=fire.1.max(material.hottest);}Value::Void},
   "IsBurning"=>Value::Int(fire.0 as i64),
   "GetTemperature"=>Value::Float(fire.1),
   // Heat alone lights nothing here, scripts call `Burn` for that.
   "SetTemperature"=>{fire.1=args.first().map_or(0.0,Value::float).max(0.0);Value::Void},
   "GetMaxMaterialTemperature"=>Value::Float(material.hottest),
   "GetName"=>Value::text(&label),
   "GetPosition"=>Value::vector(world(position,&rotation,place)),
   _=>return None,
  })
 }
 /// The places of a thing that burn, in the world.
 fn ablaze<'a>(&'a self,thing:&'a Thing)->impl Iterator<Item=[f64;3]>+'a{
  let places=self.prototypes.get(&thing.prototype).map_or(&[][..],|prototype|&prototype.fires[..]);
  thing.fires.iter().zip(places).filter(|(fire,_)|fire.0).map(|(_,place)|world(thing.position,&thing.rotation,place.at))
 }
 /// Lets what burns get hotter, burn down and heat what lies in its reach. Gives what the mission has to be told of it:
 /// `OnStartBurning`, `OnStopBurning`, `OnObjectFullburned` and `OnExplode`, each with the thing.
 /// A place that burns gets to its hottest evenly over `chargetime`, also while it is fought, and hands on its temperature
 /// as heat each second. It lasts for `burntime` at its hottest and longer while it is cooler. A place burns once the heat it
 /// took up, less `heatres` and `cooling` each second, has reached `combustion`; one with `Unlink` set neither gives nor takes.
 fn spread(&mut self,dt:f64)->Vec<(&'static str,u64)>{
  let mut cooled=Vec::new();
  for thing in self.things() {
   match thing.actions.front() {
    Some(&Action::Cool(target))=>cooled.push(target),
    _=>{},
   }
  }
  let (mut sources,mut told)=(Vec::new(),Vec::new());
  let now=self.seconds;
  for thing in self.things.iter_mut().filter(|thing|!thing.gone&&!thing.hidden) {
   // Water takes back ten times as fast what has built up, until it smokes no more.
   // shortcut: the pace is a guess, measure it in the game.
   if cooled.contains(&thing.id){thing.smoking=thing.smoking.map(|since|since+UNSMOKING*dt).filter(|&since|since<now);}
   // shortcut: that a car which smokes burns in the end follows from the scripts, which have firefighters cut the battery
   // off to prevent it. That it takes the length of one level of smoke is a guess.
   // One without a place that burns blows up as a whole.
   let flares=thing.smoking.is_some_and(|since|now-since>=thing.smoulder);
   if flares&&thing.fires.is_empty(){(thing.smoking,thing.blast)=(None,true);}
   if flares&&!thing.fires.is_empty() {
    if !thing.burning(){thing.effect=Some(now);told.push(("OnStartBurning",thing.id));}
    thing.smoking=None;
    let places=self.prototypes.get(&thing.prototype).map_or(&[][..],|prototype|&prototype.fires[..]);
    for (_,(fire,place)) in thing.fires.iter_mut().zip(places).enumerate().filter(|(number,_)|!thing.quiet.contains(number)){light(fire,&place.material);}
   }
   let mut blast=std::mem::take(&mut thing.blast);
   if let Some(prototype)=self.prototypes.get(&thing.prototype).filter(|_|thing.burning()) {
    thing.spent.resize(thing.fires.len(),0.0);
    for ((fire,spent),place) in thing.fires.iter_mut().zip(&mut thing.spent).zip(&prototype.fires).filter(|((fire,_),_)|fire.0) {
     let Material{hottest,charge,burns,explodes,..}=place.material;
     // One that had burnt out and burns was lit again by a script.
     if burns>0.0&&*spent>=burns{*spent=0.0;}
     let blows=explodes&&*spent==0.0;
     blast|=blows;
     if charge>0.0{fire.1=fire.1.max((fire.1+hottest/charge*dt).min(hottest));}
     *spent+=if hottest>0.0{dt*(fire.1/hottest).min(1.0)}else{dt};
     // The mission may still say no to an explosion, so it heats nothing yet.
     if !blows{sources.push((world(thing.position,&thing.rotation,place.at),fire.1,place.reach[1],place.linked||explodes));}
     if burns>0.0&&*spent>=burns{*fire=(false,0.0);}
    }
    let shares:Vec<f64>=thing.spent.iter().zip(&prototype.fires).enumerate().filter(|(number,(spent,_))|**spent>0.0||!thing.quiet.contains(number)).map(|(_,share)|share).filter(|(spent,place)|place.material.burns>0.0&&!place.material.explodes&&(place.linked||**spent>0.0))
     .map(|(spent,place)|(spent/place.material.burns).min(1.0)).collect();
    let burnt=if shares.is_empty(){0}else if shares.iter().all(|&share|share>=1.0){BURNT}else if shares.iter().sum::<f64>()>=shares.len() as f64/2.0{HALF_BURNT}else{0};
    if burnt>thing.burnt {
     thing.burnt=burnt;
     self.changes.push(Change::Child(thing.id));
     if burnt==BURNT{told.push(("OnObjectFullburned",thing.id));}
    }
   }
   if blast{told.push(("OnExplode",thing.id));}
   if thing.alight&&!thing.burning(){told.push(("OnStopBurning",thing.id));}
   thing.alight=thing.burning();
  }
  // Persons feel every fire, also one that is not linked to other things that burn.
  // Each counts for itself: the manual has one that is cooler than what somebody bears do nothing to it.
  // shortcut: walls hold no heat back; ask for the house a person and a fire are in once somebody is seen to fall behind one.
  let scorched:Vec<(u64,f64,[f64;3],f64)>=self.standing().filter_map(|person|{
   // What the prototype withstands of an injury by fire keeps off none of the heat.
   let clothes=if person.skills.contains(&2){CLOTHES[0].1}else{0.0};
   let bears=clothes+person.resistance.get(&FIRE).copied().unwrap_or(0.0)+BEARS*self.prototypes.get(&person.prototype).map_or(0.0,|prototype|prototype.made.resistance);
   let heat:f64=sources.iter().map(|&(from,heat,reach,_)|(heat*arriving(from,person.position,reach,WARMED)-bears).max(0.0)).sum();
   let (from,_,reach,_)=sources.iter().max_by(|a,b|(a.1*arriving(a.0,person.position,a.2,WARMED)).total_cmp(&(b.1*arriving(b.0,person.position,b.2,WARMED))))?;
   (heat>0.0).then_some((person.id,heat,*from,*reach))
  }).collect();
  for (id,heat,from,reach) in scorched {
   if self.harm(id,FIRE,heat,dt){told.push(("OnPersonInjured",id));continue;}
   if let Some(at)=self.thing(id).filter(|person|self.gives_way(person)).map(|person|person.position){self.back_off(id,from,at,reach*1.1/distance(from,at).max(1.0));}
  }
  sources.retain(|source|source.3);
  if sources.is_empty()&&self.heated.is_empty(){return told;}
  let (mut heated,mut lit)=(HashMap::new(),Vec::new());
  for (index,thing) in self.things.iter().enumerate().filter(|(_,thing)|!thing.gone&&!thing.hidden&&thing.burnt<BURNT&&!cooled.contains(&thing.id)) {
   let Some(prototype)=self.prototypes.get(&thing.prototype) else{continue};
   for (number,place) in prototype.fires.iter().enumerate().filter(|(number,place)|place.linked&&!thing.quiet.contains(number)&&!thing.fires.get(*number).is_some_and(|fire|fire.0)
    &&!thing.spent.get(*number).is_some_and(|&spent|place.material.burns>0.0&&spent>=place.material.burns)) {
    let at=world(thing.position,&thing.rotation,place.at);
    let reaching:f64=sources.iter().map(|&(from,heat,reach,_)|heat*arriving(from,at,reach,place.reach[0])).sum();
    let material=place.material;
    let taken=(reaching-material.resistance).max(0.0);
    let has=(self.heated.get(&(thing.id,number)).copied().unwrap_or(0.0)+(taken-material.cooling)*dt).max(0.0);
    if taken>0.0&&has>=material.combustion{lit.push((index,number,prototype.fires.len(),material));}else if has>0.0{heated.insert((thing.id,number),has);}
   }
  }
  self.heated=heated;
  let now=self.seconds;
  for (index,number,places,material) in lit {
   let thing=&mut self.things[index];
   if !thing.burning(){thing.effect=Some(now);told.push(("OnStartBurning",thing.id));}
   if thing.fires.len()<places{thing.fires.resize(places,(false,0.0));}
   light(&mut thing.fires[number],&material);
  }
  told
 }
 /// The persons whom fire and explosions can reach: those who stand somewhere on their own feet.
 fn standing(&self)->impl Iterator<Item=&Thing>{
  self.things().filter(|thing|thing.kind==PERSON&&!thing.hidden&&!thing.seated()&&!thing.carried()&&thing.hurt.is_none())
 }
 /// Whether somebody leaves the heat of a fire: a civilian who has nothing else to do but its way.
 // shortcut: who stands on a roof or a platform stays there; let them look for a way down once a scene needs it.
 fn gives_way(&self,person:&Thing)->bool{
  person.role==CIVILIAN&&!person.steadfast&&!person.arrested&&person.spared==0&&person.house.is_none()
   &&person.retreats.is_none_or(|until|until<=self.seconds)&&(person.actions.is_empty()||self.passers.contains_key(&person.id))
   &&self.floor_height(person.position[0],person.position[1]).is_none_or(|floor|person.position[2]<floor+STEP)
 }
 /// What a person withstands of a kind of harm.
 fn withstood(&self,person:&Thing,reason:i64)->f64{
  let clothes=if person.skills.contains(&2){CLOTHES.iter().find(|kept|kept.0==reason).map_or(0.0,|kept|kept.1)}else{0.0};
  clothes+person.resistance.get(&reason).copied().unwrap_or_else(||self.prototypes.get(&person.prototype)
   .and_then(|prototype|prototype.resistance.get(usize::try_from(reason).ok()?)).map_or(0.0,|&withstood|withstood.into()))
 }
 /// Contaminates a person that has nothing against it.
 fn expose(&mut self,id:u64,what:i64){
  if self.thing(id).is_some_and(|person|person.kind==PERSON&&self.withstood(person,what)<=0.0) {
   if let Some(person)=self.thing_mut(id){person.tainted.insert(what);}
  }
 }
 /// Contaminates who comes too near to what gives it off, or carries or leads somebody who has it, and makes those
 /// worse who have it. Says who fell.
 fn sicken(&mut self,dt:f64)->Vec<u64>{
  let sources:Vec<(u64,[f64;3],i64,f64)>=self.things().filter(|thing|!thing.hidden).filter_map(|thing|thing.taints.map(|(what,reach)|(thing.id,thing.position,what,reach))).collect();
  let rooms:Vec<Option<Option<u64>>>=sources.iter().map(|source|self.room(source.0,source.1)).collect();
  let gaps=if sources.is_empty(){Vec::new()}else{self.gaps()};
  let mut reached:Vec<(u64,i64)>=self.things().filter(|person|person.kind==PERSON&&!person.hidden&&!person.seated()&&!person.carried())
   .flat_map(|person|sources.iter().zip(&rooms).filter(|(source,room)|source.0!=person.id&&Self::leaks(**room,&gaps,source.1,person).is_some_and(|far|far<=source.3)).map(|(source,_)|(person.id,source.2))).collect();
  for person in self.things() {
   for held in [person.carries,person.leads].into_iter().flatten().filter_map(|id|self.thing(id)){reached.extend(held.tainted.iter().map(|&what|(person.id,what)));}
  }
  for (id,what) in reached{self.expose(id,what);}
  let sick:Vec<(u64,i64)>=self.standing().filter_map(|person|Some((person.id,*person.tainted.first()?))).collect();
  sick.into_iter().filter(|&(id,what)|self.harm(id,what,SICKENING,dt)).map(|(id,_)|id).collect()
 }
 /// Takes from the health of a person a share of the harm that it does not withstand. `true` if that made it fall.
 /// Whether a thing has a flag: what a script said of it counts before what the map says, and that before its prototype.
 fn marked(&mut self,id:u64,flag:i64)->bool{
  let Some(thing)=self.thing(id) else{return false};
  if let Some(&set)=thing.flags.get(&flag){return set;}
  let (marks,prototype)=(thing.marks,thing.prototype.clone());
  marks.unwrap_or_else(||self.prototype(&prototype).flags)&flag!=0
 }
 /// Whether a thing meets the restrictions of a command that is to be aimed at it.
 fn allowed(&mut self,id:u64,restrictions:i64)->bool{
  let asked=|name:&str|restriction(name).is_some_and(|bit|restrictions&bit!=0);
  if MARKS.iter().any(|&(name,flag)|asked(name)&&!self.marked(id,flag)){return false;}
  if asked("RESTRICT_COOLABLE")&&self.fire_places(id).is_empty(){return false;}
  let Some(thing)=self.thing(id) else{return true};
  !(asked("RESTRICT_BURNING")&&!thing.burning()||asked("RESTRICT_NOTBURNING")&&thing.burning()||asked("RESTRICT_NOTDESTROYED")&&thing.burnt==BURNT
   ||asked("RESTRICT_NOTINJURED")&&thing.hurt.is_some()||asked("RESTRICT_NOTARRESTED")&&thing.arrested||asked("RESTRICT_NOTLINKED")&&thing.leads.or(thing.guard).is_some())
 }
 /// Whether a thing can carry out a command as it is: with what it holds, its hose, and where it would fetch something.
 fn able(&mut self,id:u64,rules:&Rules)->bool{
  let Some(thing)=self.thing(id) else{return false};
  if rules.callers.is_some_and(|kinds|kinds&thing.kind==0){return false;}
  let (person,holds,coupled)=(thing.kind==PERSON,thing.equipment,thing.hose.is_some());
  // Who stands at the cannon of a ladder needs nothing in hand to fight a fire.
  let gear=rules.equipment.filter(|gear|gear&QUENCHERS!=QUENCHERS||!self.at_cannon(id));
  if person&&(gear.is_some_and(|gear|if gear==0{holds!=0}else{gear&holds==0})||rules.hose==UNCOUPLED&&coupled||rules.hose==COUPLED&&holds==HOSE&&!coupled){return false;}
  if rules.source==0{return true;}
  let all:Vec<u64>=self.things().filter(|thing|thing.kind==VEHICLE&&thing.visible()).map(|thing|thing.id).collect();
  all.into_iter().any(|car|self.marked(car,rules.source))
 }
 /// Who is trapped in or under a thing.
 fn trapped(&self,id:u64)->Option<u64>{
  let name=&self.thing(id)?.traps;
  if name.is_empty(){return None;}
  self.things().find(|person|person.kind==PERSON&&person.is_named(name)).map(|person|person.id)
 }
 /// Frees who is trapped in or under a thing. Out of a vehicle one comes to lie beside it.
 fn rescue(&mut self,id:u64){
  let Some(person)=self.trapped(id) else{return};
  let Some(thing)=self.thing_mut(id) else{return};
  thing.traps.clear();
  thing.flags.remove(&ENCLOSING);
  let out=(thing.kind==VEHICLE).then(||beside(thing));
  let out=out.map(|at|self.free_spot(person,at,4.0*APART).unwrap_or(at));
  let Some(freed)=self.thing_mut(person) else{return};
  freed.flags.insert(TRAPPED,false);
  if let Some(at)=out{freed.position=at;}
  self.changes.push(Change::Moved(person));
 }
 /// Whether somebody lies trapped, so that nobody can treat or carry it.
 fn held_fast(&self,person:u64)->bool{
  self.thing(person).is_some_and(|person|person.flags.get(&TRAPPED).copied().unwrap_or(person.marks.is_some_and(|marks|marks&TRAPPED!=0)))
 }
 /// Has what persons drag along follow them.
 fn drag(&mut self){
  let pairs:Vec<(u64,u64,f64,bool,[f64;3])>=self.things().filter_map(|who|who.drags.map(|(what,gap)|(who.id,what,gap,who.hurt.is_some()||who.inside.is_some(),who.position))).collect();
  for (who,what,gap,lost,at) in pairs {
   let Some(from)=self.thing(what).filter(|_|!lost).map(|what|what.position) else{if let Some(who)=self.thing_mut(who){who.drags=None;}continue};
   let far=(from[0]-at[0]).hypot(from[1]-at[1]);
   if far<=gap{continue;}
   let to=[at[0]+(from[0]-at[0])*gap/far,at[1]+(from[1]-at[1])*gap/far];
   // It lies as high above the ground as it did before.
   let height=from[2]-self.floor_height(from[0],from[1]).unwrap_or(from[2]);
   let ground=self.floor_height(to[0],to[1]).unwrap_or(from[2]-height);
   if let Some(what)=self.thing_mut(what){what.position=[to[0],to[1],ground+height];}
   self.changes.push(Change::Moved(what));
  }
 }
 /// Puts a thing in the state the map has it in: burnt or burning, hurt or dead, trapped or trapping, in an animation.
 /// The places where a thing can burn by their `ID`, and whether each does.
 pub fn hearths(&mut self,id:u64)->Vec<(u32,bool)>{
  let places=self.fire_places(id);
  self.thing(id).map_or(Vec::new(),|thing|places.iter().zip(&thing.fires).map(|(place,fire)|(place.id,fire.0)).collect())
 }
 /// Has just these of its places burn.
 pub fn set_alight(&mut self,id:u64,burning:&[u32]){
  let (places,now)=(self.fire_places(id),self.seconds);
  let Some(thing)=self.thing_mut(id) else{return};
  for (fire,place) in thing.fires.iter_mut().zip(&places){*fire=if burning.contains(&place.id){(true,place.material.hottest)}else{(false,0.0)};}
  thing.effect=Some(now);
 }
 fn begin(&mut self,id:u64,animation:&str,state:&Condition){
  let places=if state.burning.is_empty(){Vec::new()}else{self.fire_places(id)};
  let now=self.seconds;
  let Some(thing)=self.thing_mut(id) else{return};
  thing.marks=Some(i64::from(state.flags));
  thing.traps=state.traps.clone();
  thing.burnt=match state.burnt{2=>HALF_BURNT,4=>BURNT,_=>0};
  for (fire,place) in thing.fires.iter_mut().zip(&places).filter(|(_,place)|state.burning.contains(&place.id)) {
   *fire=(true,place.material.hottest);
   thing.effect=Some(now);
  }
  let Some(person)=&state.person else{
   // A gate stands as the map has it. What else has an animation runs it over and over from the start.
   if ["opened","closed","open","close"].iter().any(|gate|animation.eq_ignore_ascii_case(gate)){thing.animation=animation.to_string();self.changes.push(Change::Child(id));}
   return;
  };
  (thing.health,thing.life)=(f64::from(person.health),f64::from(person.life));
  let shown=!matches!(animation,""|"none"|"dead"|"BindPose");
  if person.state!=0{thing.fall(i64::from(person.reason));thing.dead=person.state==3;}
  if shown{if person.state==0{thing.idle=animation.to_string();}else{thing.animation=animation.to_string();}}
  // The map shows its persons standing about, which most of them do.
  if person.state!=0||shown&&!animation.starts_with("idle"){self.changes.push(Change::Child(id));}
 }
 fn harm(&mut self,id:u64,reason:i64,harm:f64,share:f64)->bool{
  let Some(lost)=self.thing(id).filter(|person|person.hurt.is_none()&&person.spared==0).map(|person|(harm-if reason==FIRE{0.0}else{self.withstood(person,reason)}).max(0.0)*share) else{return false};
  let Some(person)=self.thing_mut(id) else{return false};
  person.health=(person.health-lost).max(0.0);
  if lost<=0.0||person.health>0.0{return false;}
  person.fall(reason);
  // Whoever falls lets go of everything: what it was about to do, its hose and the one on its shoulder.
  let walked=person.actions.drain(..).any(|action|matches!(action,Action::Move{going:true,..}));
  if person.hose.take().is_some(){person.equip(0);}
  if walked{self.changes.push(Change::Sent(id));}
  self.unload(id);
  self.changes.push(Change::Child(id));
  true
 }
 /// A thing blows up: nothing is left of it but its wreck, and the blast hits those around it. Says who fell.
 // shortcut: the window shows no wreck of a vehicle; give vehicles their burnt model once one of them blows up in view.
 fn explode(&mut self,id:u64)->Vec<u64>{
  let mut places=self.fire_places(id);
  let now=Some(self.seconds);
  let Some(thing)=self.thing_mut(id) else{return Vec::new()};
  (thing.burnt,thing.blew)=(BURNT,now);
  let (position,rotation)=(thing.position,thing.rotation);
  self.changes.push(Change::Child(id));
  // A vehicle without a place that burns blows up as what it is made of.
  if places.is_empty(){places.extend(self.thing(id).and_then(|thing|self.prototypes.get(&thing.prototype)).map(|prototype|Place{material:prototype.made,..Place::default()}));}
  // One thing is one explosion, as strong as the strongest of its places.
  let Some(place)=places.iter().max_by(|a,b|(a.material.explodes,a.material.force).partial_cmp(&(b.material.explodes,b.material.force)).unwrap_or(std::cmp::Ordering::Equal)) else{return Vec::new()};
  let (centre,Material{force,radius,..})=(world(position,&rotation,place.at),place.material);
  self.play(format!("{BOOM}{}.wav",id%6+1),Some(centre),false);
  self.throw(id,centre,force,radius);
  let (room,gaps)=(self.room(id,centre),self.gaps());
  let hit:Vec<(u64,f64)>=self.standing().filter_map(|person|Some((person.id,Self::leaks(room,&gaps,centre,person)?))).filter(|&(_,far)|far<radius).collect();
  hit.into_iter().filter(|&(id,far)|self.harm(id,BLAST,force*SHATTERS*(1.0-far/radius).powi(2),1.0)).map(|(id,_)|id).collect()
 }
 /// Every place that burns, in the world.
 pub fn flames(&self)->Vec<[f64;3]>{
  self.things().filter(|thing|!thing.hidden&&thing.burning()).flat_map(|thing|self.ablaze(thing)).collect()
 }
 /// What the places that burn, the objects of particles and those who were told to emit some show: a number of its own
 /// for each effect, its emitter, where it sits in the world and how it is turned there, and for how many seconds it has run.
 // shortcut: every place of a fire counts from when its object caught fire, also one lit later or one that went from its
 // small effect to its large one; count for each place once an effect is seen to start wrong.
 // shortcut: a place shows its large fire while it is more than half as hot as it gets and its small one below,
 // which nobody has watched the game do; set the mark by what the game shows.
 pub fn effects(&self)->Vec<(u64,&str,[f64;3],[f64;9],f64)>{
  let mut found=Vec::new();
  let blew=|thing:&Thing|thing.blew.map(|since|self.seconds-since).filter(|&since|since<EXPLOSION);
  for thing in self.things().filter(|thing|!thing.hidden&&(thing.burning()||blew(thing).is_some())) {
   let Some(prototype)=self.prototypes.get(&thing.prototype) else{continue};
   // What exploded has burnt out before its effect is over.
   for (place,((fire,spot),effects)) in thing.fires.iter().zip(&prototype.fires).zip(&prototype.effects).enumerate().filter(|(_,((fire,spot),_))|fire.0||spot.material.explodes&&blew(thing).is_some()) {
    let large=fire.1>spot.material.hottest/2.0;
    // A place that has nothing for the fire it is at shows what it has for the other.
    let large=large==effects.iter().any(|effect|effect.0==large);
    for (index,effect) in effects.iter().enumerate().filter(|(_,effect)|effect.0==large) {
     let (sin,cos)=f64::from(effect.3).to_radians().sin_cos();
     let by=&thing.rotation;
     let turn=std::array::from_fn(|i|match i%3{0=>by[i]*cos+by[i+1]*sin,1=>by[i]*cos-by[i-1]*sin,_=>by[i]});
     found.push((thing.id<<16|(place as u64)<<8|index as u64,effect.1.as_str(),world(thing.position,by,effect.2),turn,self.seconds-thing.effect.unwrap_or(0.0)));
    }
   }
  }
  found.extend(self.things().filter(|thing|!thing.hidden).filter_map(|thing|
   Some((thing.id<<16,self.prototypes.get(&thing.prototype)?.particle.as_deref()?,thing.position,thing.rotation,self.seconds-thing.effect?))));
  found.extend(self.things().filter(|thing|!thing.hidden).filter_map(|thing|{
   let prototype=self.prototypes.get(&thing.prototype).filter(|prototype|!prototype.fires.iter().any(|place|place.material.explodes))?;
   Some((thing.id<<16|0xfffb,prototype.explosion.as_deref()?,thing.position,thing.rotation,blew(thing)?))
  }));
  // shortcut: the smoke sits where a car of common length has its bonnet, take the place from the model once a bus is seen to smoke from its middle.
  found.extend(self.things().filter(|thing|!thing.hidden&&thing.kind==VEHICLE).filter_map(|thing|
   Some((thing.id<<16|0xfffe,CAR_SMOKE.0,world(thing.position,&thing.rotation,CAR_SMOKE.1),thing.rotation,self.seconds-thing.smoking?))));
  found.extend(self.things().filter(|thing|!thing.hidden).filter_map(|thing|{
   let since=self.seconds-thing.fired?;
   let muzzle=self.weapon(thing).filter(|_|since<FLASH)?.muzzle;
   Some((thing.id<<16|0xfffd,MUZZLE,world(thing.position,&thing.rotation,muzzle),thing.rotation,since))
  }));
  // The rag of a bottle burns while it flies.
  found.extend(self.things().filter_map(|thing|thing.flight.as_ref().filter(|flight|flight.what==MOLOTOV).map(|flight|
   (thing.id<<16|0xfffc,"molotov01",thing.position,thing.rotation,self.seconds-flight.since))));
  found.extend(self.things().filter(|thing|!thing.hidden).filter_map(|thing|match thing.actions.front(){
   Some(Action::Emit(effect,left,all))=>Some((thing.id<<16|0xffff,effect.as_str(),thing.position,thing.rotation,f64::from(all-left))),
   _=>None,
  }));
  found.extend(self.puffs());
  found
 }
 /// The stretches of the hoses that lie out, each hose from what it is coupled to to who holds it.
 pub fn hoses(&self)->Vec<([f64;3],[f64;3])>{
  self.things().filter_map(|thing|{
   let from=self.thing(thing.hose?)?;
   let plug=thing.plug.map_or(from.position,|at|world(from.position,&from.rotation,at));
   let line:Vec<[f64;3]>=std::iter::once(plug).chain(thing.laid.iter().copied()).chain([thing.position]).collect();
   Some(line.windows(2).map(|pair|(pair[0],pair[1])).filter(|(a,b)|a!=b).collect::<Vec<_>>())
  }).flatten().collect()
 }
 /// Lays hoses out behind those who carry them, and takes up what they come back over.
 fn lay_hoses(&mut self){
  for thing in self.things.iter_mut().filter(|thing|thing.hose.is_some()&&!thing.seated()) {
   let at=thing.position;
   if let Some(back)=thing.laid.iter().position(|spot|distance(*spot,at)<LAYS*0.7){thing.laid.truncate(back+1);}
   else if thing.laid.last().is_none_or(|last|distance(*last,at)>LAYS){thing.laid.push(at);}
  }
 }
 /// The jets in the air: who sends each out, from where, to the first place that burns or whom it drives back, and
 /// whether it is water from a hose or a cannon.
 pub fn jets(&self)->Vec<(u64,[f64;3],[f64;3],bool)>{
  self.things().filter_map(|thing|{
   let to=match thing.actions.front(){
    Some(&Action::Extinguish{target,..})=>self.ablaze(self.thing(target)?).next()?,
    Some(&Action::Cool(target))=>self.thing(target)?.position,
    _=>thing.pours.filter(|_|!thing.hidden)?,
   };
   // The water from a basket comes out of the cannon of the ladder.
   Some((thing.inside.filter(|_|thing.basket).unwrap_or(thing.id),thing.position,to,thing.hose.is_some()||thing.basket||thing.kind==VEHICLE))
  }).collect()
 }
 /// Takes a thing in, with the commands its prototype gives it.
 pub fn add(&mut self,mut thing:Thing){
  let (commands,role,flies,kind,rifle)={let prototype=self.prototype(&thing.prototype);(prototype.commands.clone(),prototype.role,prototype.flies,prototype.kind,prototype.rifle)};
  // Marksmen come with the rifle in hand: they have no command to draw one, and aiming asks for it.
  if thing.kind==PERSON&&rifle{thing.equip(RIFLE);}
  for part in match kind{BULLDOZER_TRUCK=>&ON_TRUCK[..],BOAT_TRUCK=>&BOAT_ON_TRUCK,_=>&[]}{thing.children.entry((*part).into()).or_insert(false);}
  if thing.kind==PERSON&&thing.role==0{thing.role=role;}
  thing.free|=flies;
  thing.commands.extend(commands);
  thing.effect=Some(self.seconds);
  self.next_id=self.next_id.max(thing.id+1);
  if thing.kind==OPEN_HOUSE{self.floors=None;}
  self.by_id.insert(thing.id,self.things.len());
  self.things.push(thing);
 }
 /// Makes objects of the parts of a thing that the game has as such, the roof of a house or its windows, under their own names.
 // shortcut: not for parts of parts, and for vehicles they stay in the model.
 fn divide(&mut self,id:u64){self.divide_but(id,|_,_|false);}
 /// The same without those that `there` says stand at their place already.
 fn divide_but(&mut self,id:u64,there:impl Fn(&str,[f64;3])->bool){
  let Some((prototype,at,turned))=self.thing(id).filter(|whole|matches!(whole.kind,OBJECT|HOUSE|OPEN_HOUSE)).map(|whole|(whole.prototype.clone(),whole.position,whole.rotation)) else{return};
  for (name,prototype,place,turn,cover) in self.prototype(&prototype).own.clone() {
   if there(&prototype,world(at,&turned,place)){if let Some(whole)=self.thing_mut(id){whole.apart=true;}continue;}
   let mut part=Thing::new(self.next_id,&name,&prototype,OBJECT,[0.0;3]);
   (part.part,part.cover)=(Some((id,place,turn)),cover);
   self.changes.push(Change::Created(part.id));
   self.add(part);
   if let Some(whole)=self.thing_mut(id){whole.apart=true;}
  }
  self.settle(id);
 }
 /// Puts the parts of a thing that are objects of their own where it has them now.
 // shortcut: they follow where scripts put the thing, not where it drives or is carried; move them with every step once such a thing moves.
 fn settle(&mut self,id:u64){
  let Some((place,turn))=self.thing(id).filter(|whole|whole.apart).map(|whole|(whole.position,whole.rotation)) else{return};
  for part in self.things.iter_mut().filter(|part|!part.gone) {
   let Some((_,at,by))=part.part.filter(|of|of.0==id) else{continue};
   part.position=world(place,&turn,at);
   part.rotation=std::array::from_fn(|i|(0..3).map(|k|turn[3*(i/3)+k]*f64::from(by[3*k+i%3])).sum());
   self.changes.push(Change::Moved(part.id));
  }
 }
 /// For whoever changes a map: puts a thing somewhere, adds one, takes one away with its parts and brings it back.
 pub fn shift(&mut self,id:u64,position:[f64;3],rotation:[f64;9]){
  let Some(thing)=self.thing_mut(id) else{return};
  (thing.position,thing.rotation)=(position,rotation);
  self.changes.push(Change::Moved(id));
  self.settle(id);
 }
 pub fn build(&mut self,prototype:&str,kind:i64,position:[f64;3],rotation:[f64;9])->u64{
  let id=self.next_id;
  let mut thing=Thing::new(id,"Unnamed",prototype,kind,position);
  thing.rotation=rotation;
  self.add(thing);
  self.changes.push(Change::Created(id));
  self.divide(id);
  id
 }
 /// Gives a thing another name, and what it was called before.
 pub fn rename(&mut self,id:u64,name:String)->Option<String>{self.thing_mut(id).map(|thing|std::mem::replace(&mut thing.name,name))}
 pub fn take_away(&mut self,id:u64){self.set_gone(id,true);}
 pub fn bring_back(&mut self,id:u64){self.set_gone(id,false);}
 fn set_gone(&mut self,id:u64,gone:bool){
  for thing in self.things.iter_mut().filter(|thing|thing.id==id||thing.part.is_some_and(|part|part.0==id)) {
   thing.gone=gone;
   self.changes.push(if gone{Change::Deleted(thing.id)}else{Change::Created(thing.id)});
  }
 }
 pub fn thing(&self,id:u64)->Option<&Thing>{self.by_id.get(&id).map(|&i|&self.things[i]).filter(|t|!t.gone)}
 fn thing_mut(&mut self,id:u64)->Option<&mut Thing>{self.by_id.get(&id).map(|&i|&mut self.things[i]).filter(|t|!t.gone)}
 pub fn things(&self)->impl Iterator<Item=&Thing>{self.things.iter().filter(|t|!t.gone)}
 /// Whether a vehicle is one the player selects and commands. The cars of civilians have no type.
 pub fn unit(&mut self,id:u64)->bool{
  let Some((selectable,prototype))=self.thing(id).map(|thing|(thing.selectable,thing.prototype.clone())) else{return false};
  selectable&&(serves(self.prototype(&prototype).kind)||self.thing(id).is_some_and(|thing|thing.yours))
 }
 /// What the player reads for a thing: the name inside its prototype. The one scripts give is for them to find it by,
 /// and AUBPlus calls its whole fleet `DummyInit`.
 pub fn title(&mut self,id:u64)->String{
  let Some((name,prototype))=self.thing(id).map(|thing|(thing.name.clone(),thing.prototype.clone())) else{return String::new()};
  if let Some(label)=self.labels.get(&prototype.to_lowercase()){return label.clone();}
  self.prototype(&prototype).name.clone().filter(|title|!title.trim().is_empty()).unwrap_or(name)
 }
 /// Tells scripts where a thing is now that the world has moved it.
 pub fn place(&mut self,id:u64,position:[f64;3],rotation:[f64;9]){
  if let Some(thing)=self.thing_mut(id){thing.position=position;thing.rotation=rotation;}
  self.rehouse(id);
  self.lead(id);
 }
 /// The house that can be entered on whose floor a place lies.
 fn house_at(&mut self,at:[f64;3])->Option<u64>{
  if self.floors.is_none() {
   let houses:Vec<(u64,String)>=self.things.iter().filter(|thing|thing.kind==OPEN_HOUSE).map(|thing|(thing.id,thing.prototype.clone())).collect();
   self.floors=Some(houses.into_iter().filter_map(|(id,prototype)|self.prototype(&prototype).floor.clone().map(|floor|(id,floor))).collect());
  }
  self.floors.as_ref()?.iter().filter_map(|(id,floor)|{
   let house=self.thing(*id).filter(|house|!house.hidden)?;
   // The place as the house has it: its turn the other way round.
   let from:[f64;3]=std::array::from_fn(|i|at[i]-house.position[i]);
   let own:[f64;3]=std::array::from_fn(|i|house.rotation[i]*from[0]+house.rotation[3+i]*from[1]+house.rotation[6+i]*from[2]);
   floor.above(own).map(f64::abs).filter(|&above|above<STEP).map(|above|(*id,above))
  // Flats lie on top of each other: the one whose floor is nearest has it.
  }).min_by(|a,b|a.1.total_cmp(&b.1)).map(|(id,_)|id)
 }
 /// The house whose walls keep in what comes from a thing, or nothing around it if it stands outside. No walls hold what
 /// comes from a house itself.
 // shortcut: a house has no rooms here, and its windows let nothing through; tell them apart once it shows.
 fn room(&mut self,id:u64,at:[f64;3])->Option<Option<u64>>{
  let kind=self.thing(id)?.kind;
  (kind&(HOUSE|OPEN_HOUSE)==0).then(||if kind==PERSON{self.thing(id).and_then(|person|person.house)}else{self.house_at(at)})
 }
 /// The doors that were broken open, by their house: what the walls keep in comes out there.
 fn gaps(&mut self)->Vec<(u64,[f64;3])>{
  let open:Vec<u64>=self.things().filter(|house|house.kind&(HOUSE|OPEN_HOUSE)!=0&&!house.hidden&&house.ajar.values().any(|ajar|self.seconds<ajar.until)).map(|house|house.id).collect();
  open.into_iter().filter_map(|house|Some((house,self.entrance(house,true,0.0)?))).collect()
 }
 /// How far it is from a place to a person for what walls keep back, if it gets there. `room` is what `room` says of the place.
 fn leaks(room:Option<Option<u64>>,gaps:&[(u64,[f64;3])],from:[f64;3],person:&Thing)->Option<f64>{
  if room.is_none_or(|room|room==person.house){return Some(distance(from,person.position));}
  let house=match (room.flatten(),person.house){(Some(house),None)|(None,Some(house))=>house,_=>return None};
  gaps.iter().find(|gap|gap.0==house).map(|&(_,door)|distance(from,door)+distance(door,person.position))
 }
 /// Finds the house a person stands in anew, after it was moved.
 fn rehouse(&mut self,id:u64){
  let Some(at)=self.thing(id).filter(|thing|thing.kind==PERSON&&!thing.carried()).map(|thing|thing.position) else{return};
  let house=self.house_at(at);
  let Some(thing)=self.thing_mut(id) else{return};
  let before=std::mem::replace(&mut thing.house,house);
  if before!=house{self.crossed.extend(before.map(|left|(id,left,false)).into_iter().chain(house.map(|new|(id,new,true))));}
 }
 /// The houses that can be entered in which somebody of the squad stands.
 pub fn entered(&self)->BTreeSet<u64>{self.things().filter(|thing|thing.bare).map(|thing|thing.id).chain(self.things().filter(|thing|thing.kind==PERSON&&thing.role==SQUAD&&!thing.seated()).filter_map(|thing|thing.house)).collect()}
 /// Whether a roof keeps a person out of sight, and so from being clicked on.
 pub fn roofed(&mut self,id:u64)->bool{
  let Some(at)=self.thing(id).filter(|thing|thing.kind==PERSON).map(|thing|thing.position) else{return false};
  self.house_at(at).is_some_and(|house|!self.entered().contains(&house))
 }
 /// The doors a person goes through on its way: out of the house it stands in and into the one its goal lies in.
 // shortcut: one door for each house, the one that keeps the way shortest as the crow flies, for those upstairs, whose walls do not count. The world keeps a walker on the ground, so nobody gets into a flat up there; walk the rooms and the stairs once storeys have grids of their own.
 pub fn doors(&mut self,from:[f64;3],to:[f64;3])->Vec<[f64;3]>{
  let (out,into)=(self.house_at(from),self.house_at(to));
  if out==into{return Vec::new();}
  let (mut way,mut at)=(Vec::new(),from);
  for house in [out,into].into_iter().flatten() {
   let Some((prototype,place,turn))=self.thing(house).map(|house|(house.prototype.clone(),house.position,house.rotation)) else{continue};
   let far=|door:&[f64;3]|(door[0]-at[0]).hypot(door[1]-at[1])+(door[0]-to[0]).hypot(door[1]-to[1]);
   let door=self.prototype(&prototype).doors.iter().map(|&door|world(place,&turn,door)).min_by(|a,b|far(a).total_cmp(&far(b)));
   if let Some(door)=door{way.push(door);at=door;}
  }
  way
 }
 /// The place in front of the door where one of the squad has to stop whose goal lies in a house that is locked. Those the
 /// scripts keep in there go in and out as they like.
 fn barred(&mut self,id:u64,to:[f64;3])->Option<[f64;3]>{
  let inside=self.thing(id).filter(|thing|thing.kind==PERSON&&thing.role==SQUAD)?.house;
  let house=self.house_at(to).filter(|&house|Some(house)!=inside)?;
  if self.marked(house,LOCKED){self.entrance(house,true,THRESHOLD)}else{None}
 }
 /// Opens the door of a house for good.
 fn break_open(&mut self,house:u64){
  let now=self.seconds;
  let at=self.thing(house).map(|house|house.position);
  self.play("mod:Audio/FX/destruction/doordown01.wav".into(),at,false);
  if let Some(house)=self.thing_mut(house) {
   house.flags.insert(LOCKED,false);
   house.ajar.insert(Doors::For(0),Ajar{from:now,until:f64::INFINITY,heard:false});
  }
 }
 /// Whether a door of a house gives way to a person that walks up to it.
 pub fn lets_through(&mut self,house:u64,person:u64)->bool{
  self.thing(person).is_some_and(|person|person.role!=SQUAD||person.house==Some(house))||!self.marked(house,LOCKED)
 }
 /// Whether a house can be walked into from the ground: one of its doors that lead outside is no higher above it than a
 /// step. A flat on an upper floor is a house of its own with such a door too.
 fn ground_entrance(&mut self,house:u64)->bool{
  let Some((prototype,place,turn))=self.thing(house).map(|house|(house.prototype.clone(),house.position,house.rotation)) else{return false};
  let doors:Vec<[f64;3]>=self.prototype(&prototype).doors.iter().map(|&door|world(place,&turn,door)).collect();
  doors.iter().any(|door|self.floor_height(door[0],door[1]).is_none_or(|ground|door[2]-ground<STEP))
 }
 /// Where on the ground the jump cushion goes in front of a house.
 fn cushion_place(&mut self,house:u64)->Option<[f64;3]>{
  let (prototype,place,turn)=self.thing(house).map(|house|(house.prototype.clone(),house.position,house.rotation))?;
  let mut at=world(place,&turn,self.prototype(&prototype).cushion?);
  at[2]=self.floor_height(at[0],at[1]).unwrap_or(at[2]);
  Some(at)
 }
 /// A place in front of the door of a house that leads outside, or behind it, so far from the door. Of several doors the
 /// first one counts.
 fn entrance(&mut self,house:u64,outside:bool,far:f64)->Option<[f64;3]>{
  let (prototype,place,turn)=self.thing(house).map(|house|(house.prototype.clone(),house.position,house.rotation))?;
  let built=self.prototype(&prototype);
  let door=built.doors.first()?.map(f64::from);
  // A door lies on the edge of the floor: outside is where a step along one of the sides of the house leaves it and one back does not.
  let on=|by:[f64;2]|built.floor.as_ref().is_some_and(|floor|floor.above([door[0]+by[0],door[1]+by[1],door[2]]).is_some());
  let out=[[1.0,0.0],[-1.0,0.0],[0.0,1.0],[0.0,-1.0]].into_iter().find(|side|!on(side.map(|v|v*THRESHOLD))&&on(side.map(|v|-v*THRESHOLD))).unwrap_or_else(||{
   let length=door[0].hypot(door[1]).max(1e-3);
   [door[0]/length,door[1]/length]
  });
  let by=if outside{far}else{-far};
  Some(world(place,&turn,[door[0]+out[0]*by,door[1]+out[1]*by,door[2]].map(|v|v as f32)))
 }
 /// How high the ground of the map lies at a place.
 // shortcut: the terrain alone, so a thing on a bridge is put under it; ask the world once scripts place things on bridges.
 fn floor_height(&self,x:f64,y:f64)->Option<f64>{
  let (width,height,heights)=self.ground.as_ref()?;
  Some(e4m::ground_z(*width,*height,heights,x as f32,y as f32).into())
 }
 /// Whether a point lies in a virtual object of that name.
 /// Whom a thing belongs to: a person by its role, a vehicle to the squad unless it is of the public.
 fn side(&self,thing:&Thing)->i64{
  match thing.kind {
   PERSON=>thing.role,
   VEHICLE if self.prototypes.get(&thing.prototype).is_some_and(|prototype|serves(prototype.kind))=>SQUAD,
   _=>CIVILIAN,
  }
 }
 /// Whether a place is in a trigger of that name.
 fn trips(&self,name:&str,at:[f64;3])->bool{self.triggers.iter().any(|trigger|trigger.area.name.eq_ignore_ascii_case(name)&&trigger.area.contains(at.map(|v|v as f32)))}
 fn within(&self,name:&str,at:[f64;3])->bool{self.areas.iter().any(|area|area.name.eq_ignore_ascii_case(name)&&area.contains(at.map(|v|v as f32)))}
 /// Takes in a vehicle the world drives by itself, a car of the traffic. Scripts find it under the name of the place it appeared at.
 pub fn drive_in(&mut self,name:&str,prototype:&str,position:[f64;3])->u64{
  let id=self.next_id;
  self.add(Thing::new(id,name,prototype,VEHICLE,position));
  self.traffic.insert(id);
  id
 }
 /// Forgets such a vehicle once it has left the map. Traffic comes and goes for hours, so nothing of it stays.
 pub fn drive_out(&mut self,id:u64)->Option<Thing>{
  let at=self.by_id.remove(&id)?;
  self.traffic.remove(&id);
  let gone=self.things.swap_remove(at);
  if let Some(moved)=self.things.get(at){self.by_id.insert(moved.id,at);}
  Some(gone)
 }
 /// Where the world shall take a thing whose turn it is to move.
 pub fn goal(&self,id:u64)->Option<[f64;3]>{
  self.thing(id).filter(|thing|!thing.halts()).and_then(|thing|match thing.actions.front()?{Action::Move{to,..}=>Some(*to),_=>None})
 }
 /// Ends the move of a thing: it is there, or there is no way. `false` while the move is not its turn.
 pub fn arrived(&mut self,id:u64)->bool{
  let Some(thing)=self.thing_mut(id) else{return false};
  let moving=matches!(thing.actions.front(),Some(Action::Move{going:true,..}));
  if moving{thing.actions.pop_front();}
  moving
 }
 /// The player sends a thing to a point, in place of what it was doing.
 pub fn send(&mut self,id:u64,to:[f64;3]){
  // A ladder is the only way out of the house it stands at.
  let house=self.thing(id).and_then(|thing|thing.house).filter(|house|self.things().any(|ladder|ladder.ladder.is_some_and(|stand|stand.house==Some(*house))));
  if house.is_some()&&self.house_at(to)!=house{return;}
  if self.obeys(id) {
   self.push(id,NEW_LIST,Action::Move{to,going:false});
   self.answer(id,"MoveTo");
  }
 }
 /// Where called vehicles of a prototype come onto the map, or where they leave it: the nearest gate for their kind, else
 /// the nearest for everyone.
 pub fn gate(&mut self,prototype:&str,leaves:bool,near:[f64;2])->Option<Gate>{
  let own=self.prototype(prototype).kind;
  let medium=if HELICOPTERS.iter().any(|heli|heli.0==own){Medium::Air}else if BOATS.iter().any(|&boat|i64::from(boat)==own){Medium::Water}else{Medium::Land};
  let far=|gate:&Gate|(f64::from(gate.position[0])-near[0]).hypot(f64::from(gate.position[1])-near[1]);
  [own,EVERYONE.into()].into_iter().find_map(|kind|self.gates.iter().filter(|gate|(gate.leaves,gate.medium)==(leaves,medium)&&i64::from(gate.kind)==kind).min_by(|a,b|far(a).total_cmp(&far(b)))).cloned()
 }
 /// Whether a vehicle is a turntable ladder or a crane that does not stand as it drives.
 pub fn stands(&self,id:u64)->bool{self.thing(id).is_some_and(|thing|thing.ladder.is_some()||thing.boom.is_some())}
 /// How far the supports of a vehicle are to be out, 0 to 1.
 // shortcut: a crane and a bridge layer put them out while they already work; have them wait once that is seen in the game.
 pub fn braced(&self,id:u64)->f32{
  let Some(thing)=self.thing(id) else{return 0.0};
  match thing.ladder{Some(stand)=>stand.out,None=>f32::from(u8::from(thing.boom.is_some()||matches!(thing.actions.front(),Some(Action::Bridge(_)|Action::Winch{..}|Action::LetDown{..}))))}
 }
 /// Who stands in the basket of a ladder.
 fn in_basket(&self,ladder:u64)->Option<u64>{self.things().find(|thing|thing.basket&&thing.inside==Some(ladder)).map(|thing|thing.id)}
 /// What somebody in the basket of a ladder can get out into: a house, or nothing for the ground. `None` while it moves or for others.
 fn landing(&self,person:u64)->Option<Option<u64>>{
  let ladder=self.thing(person).filter(|person|person.basket)?.inside?;
  let ladder=self.thing(ladder)?;
  let stand=ladder.ladder.unwrap_or_default();
  if matches!(ladder.actions.front(),Some(Action::Basket(_)|Action::Deinstall)){return None;}
  if stand.up<=0.0{Some(None)}else if stand.up>=1.0{Some(Some(stand.house?))}else{None}
 }
 /// The ladder in whose basket somebody stands, if its cannon can be used as it stands: up at a house, or anywhere in the open.
 fn at_cannon(&self,person:u64)->bool{
  let Some(ladder)=self.thing(person).filter(|person|person.basket).and_then(|person|self.thing(person.inside?)) else{return false};
  ladder.ladder.is_some_and(|stand|stand.out>=1.0&&(stand.house.is_none()||stand.up>=1.0))&&!matches!(ladder.actions.front(),Some(Action::Basket(_)|Action::Deinstall))
 }
 /// Whether somebody fights a fire from the basket of a ladder.
 fn sprays(&self,person:u64)->bool{
  self.thing(person).is_some_and(|person|person.basket&&matches!(person.actions.front(),Some(Action::Extinguish{..}|Action::Cool(_)|Action::Swing(_))))
 }
 /// Has a ladder that is up in the open come down, so that who is in its basket can get out.
 fn lower(&mut self,ladder:u64){
  if self.thing(ladder).is_some_and(|ladder|ladder.ladder.is_some_and(|stand|stand.house.is_none()&&stand.up>0.0)&&!matches!(ladder.actions.front(),Some(Action::Basket(false)|Action::Deinstall))) {
   self.push(ladder,NEW_LIST,Action::Basket(false));
  }
 }
 /// Has a person step out of the basket.
 fn dismount(&mut self,person:u64){
  let Some(ladder)=self.thing(person).and_then(|person|person.inside) else{return};
  let spot=match self.landing(person).flatten(){Some(house)=>self.entrance(house,false,THRESHOLD),None=>self.basket_base(ladder)};
  let Some(gone)=self.thing_mut(person) else{return};
  (gone.inside,gone.basket,gone.free)=(None,false,false);
  let (spot,turn)=(spot.unwrap_or(gone.position),gone.rotation);
  self.place(person,spot,turn);
  self.lead(person);
  self.changes.push(Change::Moved(person));
 }
 /// Where on the ground one gets into the basket: in front of the vehicle, over which it lies.
 fn basket_base(&self,ladder:u64)->Option<[f64;3]>{
  let ladder=self.thing(ladder)?;
  let [x,y,z]=world(ladder.position,&ladder.rotation,[LADDER.1 as f32,0.0,0.0]);
  Some([x,y,self.floor_height(x,y).unwrap_or(z)])
 }
 /// How the parts of a turntable ladder or a crane are to be drawn, if it is one.
 pub fn ladder(&mut self,id:u64)->Option<(&Ladder,ladder::Pose)>{
  let (prototype,place,turn,stand)=self.thing(id).map(|thing|(thing.prototype.clone(),thing.position,thing.rotation,thing.ladder))?;
  let to=stand.filter(|stand|stand.up>0.0).and_then(|stand|Some((match (stand.house,stand.bearing) {
   (Some(house),_)=>self.entrance(house,true,LADDER.2)?,
   (None,bearing)=>{let (sin,cos)=bearing?.sin_cos();[place[0]+cos*SPOUT.0,place[1]+sin*SPOUT.0,place[2]+SPOUT.1]},
  },stand.up)));
  let boom=self.thing(id)?.boom;
  let ladder=self.prototype(&prototype).ladder.as_ref()?;
  let pose=boom.or(to).map_or(ladder::Pose::default(),|(to,up)|{
   let from:[f64;3]=std::array::from_fn(|i|to[i]-place[i]);
   let to=std::array::from_fn(|i|turn[i]*from[0]+turn[3+i]*from[1]+turn[6+i]*from[2]);
   if ladder.is_crane(){ladder.hang(to,up.into())}else{ladder.reach(to,up.into())}
  });
  Some((ladder,pose))
 }
 /// The samples of the rotor of a helicopter, `None` for anything else.
 pub fn flies(&mut self,id:u64)->Option<[&'static str;2]>{
  let prototype=self.thing(id).filter(|thing|thing.kind==VEHICLE)?.prototype.clone();
  let kind=self.prototype(&prototype).kind;
  HELICOPTERS.iter().find(|heli|heli.0==kind).map(|heli|heli.1)
 }
 /// The time of day in seconds after midnight.
 pub fn set_hour(&mut self,seconds:f64){self.clock=Some(seconds);}
 pub fn hour(&self)->f64{self.clock.unwrap_or(daylight::NOON)}
 /// How high the top of a prototype is above its origin.
 fn top(&mut self,prototype:&str)->f64{
  if let Some(&top)=self.tops.get(prototype){return top;}
  let top=self.root.as_ref().and_then(|root|assets::heights(root,prototype)).map_or(0.0,|(_,top)|top);
  self.tops.insert(prototype.to_string(),top);
  top
 }
 /// The tops of what stands on the way of a helicopter, each with how far ahead it is.
 fn in_flight(&mut self,from:[f64;3],to:[f64;3])->Vec<(f64,f64)>{
  let (dx,dy)=(to[0]-from[0],to[1]-from[1]);
  let far=dx.hypot(dy);
  let reach=far.min(CLEARANCE.0);
  // No house of the game is longer than what is added here.
  let near:Vec<_>=self.things().filter(|thing|matches!(thing.kind,HOUSE|OPEN_HOUSE|OBJECT)&&!thing.hidden&&!thing.carried()&&thing.inside.is_none()&&distance(thing.position,from)<reach+3000.0)
   .map(|thing|(thing.prototype.clone(),thing.position,thing.rotation)).collect();
  near.into_iter().filter_map(|(prototype,at,turn)|{
   let [back,right,front,left]=self.extent(&prototype)?;
   let steps=(reach/100.0).ceil() as usize;
   let hit=(0..=steps).map(|step|reach.min(step as f64*100.0)).find(|along|{
    let share=if far>0.0{along/far}else{0.0};
    let off=[from[0]+dx*share-at[0],from[1]+dy*share-at[1]];
    let own=[turn[0]*off[0]+turn[3]*off[1],turn[1]*off[0]+turn[4]*off[1]];
    (back-CLEARANCE.1..=front+CLEARANCE.1).contains(&own[0])&&(right-CLEARANCE.1..=left+CLEARANCE.1).contains(&own[1])
   })?;
   Some((hit,at[2]+self.top(&prototype)))
  }).collect()
 }
 /// Moves a helicopter on for so many seconds, and says whether it has done what it was to do.
 fn fly(&mut self,id:u64,seconds:f64)->bool{
  let Some(&Action::Fly{to,land,turn,pace,exact,after})=self.thing(id).and_then(|thing|thing.actions.front()) else{return true};
  let Some((mut place,rotation,aloft))=self.thing(id).map(|thing|(thing.position,thing.rotation,thing.aloft)) else{return true};
  let to=match after{Some(target)=>match self.thing(target).filter(|thing|!thing.hidden){Some(thing)=>thing.position,None=>return true},None=>to};
  if !(to.iter().chain(&place).chain(&rotation).all(|v|v.is_finite())){return true;}
  let floor=self.floor_height(place[0],place[1]).unwrap_or(0.0);
  let below=floor.max(self.floor_height(to[0],to[1]).unwrap_or(0.0)).max(to[2]);
  let rest=aloft.unwrap_or(if (place[2]-floor).abs()<=STEP{place[2]-floor}else{0.0});
  if aloft.is_none() {
   let hum=self.flies(id).map_or(0,|[turns,_]|self.play(format!("{VEHICLE_SAMPLES}{turns}.wav"),None,true));
   if let Some(sound)=self.sounds.get_mut(&hum){sound.follows=Some(id);}
   // One that a script put into the air flies already.
   let spin=f64::from(u8::from(place[2]-floor>STEP));
   if let Some(thing)=self.thing_mut(id){(thing.aloft,thing.free,thing.hum,thing.spin)=(Some(rest),true,hum,spin);}
  }
  let ahead=if exact{Vec::new()}else{self.in_flight(place,to)};
  let fastest=self.haste(id);
  let Some(thing)=self.thing_mut(id) else{return true};
  if thing.spin<1.0 {
   thing.spin=(thing.spin+seconds/RUN_UP).min(1.0);
   let (spin,hum)=(thing.spin,thing.hum);
   if let Some(sound)=self.sounds.get_mut(&hum){sound.volume=spin;}
   return false;
  }
  let (dx,dy)=(to[0]-place[0],to[1]-place[1]);
  let far=dx.hypot(dy);
  // It is as fast as it is high, and stops at once where it was sent.
  let risen=((place[2]-floor)/FLIGHT.0).clamp(0.0,1.0);
  let top=if exact{fastest}else{(fastest*risen.powf(1.5)).max(100.0)};
  // It waits in front of what it is not above yet.
  let open=ahead.iter().filter(|(_,top)|place[2]<top+CLEARANCE.2/2.0).map(|&(along,_)|along-100.0).fold(f64::INFINITY,f64::min);
  let pace=(pace+FLIGHT.2*seconds).min(top).min((FLIGHT.2*open.max(0.0)).sqrt());
  let way=(pace*seconds).min(far);
  if far>0.0{place[0]+=dx/far*way;place[1]+=dy/far*way;}
  let there=far-way<1.0;
  if there{(place[0],place[1])=(to[0],to[1]);}
  let now=rotation[3].atan2(rotation[0]);
  let wanted=if far>LANDING/2.0{dy.atan2(dx)}else{turn.unwrap_or(now)};
  use std::f64::consts::PI;
  let off=(wanted-now+PI).rem_euclid(2.0*PI)-PI;
  let turned=off.abs()<=FLIGHT.4*seconds;
  let (sin,cos)=if turned{wanted}else{now+off.signum()*FLIGHT.4*seconds}.sin_cos();
  let height=if exact{to[2]}else if land&&there&&turned{to[2].max(floor)+rest}else{ahead.iter().map(|&(_,top)|top+CLEARANCE.2).fold(below+FLIGHT.0,f64::max)};
  let climb=height-place[2];
  let (share,least)=LIFT[usize::from(climb<0.0)];
  let lift=if exact{FLIGHT.3}else{((place[2]-floor)*share).clamp(least,FLIGHT.3)}*seconds;
  let level=climb.abs()<=lift;
  place[2]=if level{height}else{place[2]+climb.signum()*lift};
  let done=there&&turned&&level&&after.is_none();
  let Some(thing)=self.thing_mut(id) else{return true};
  (thing.position,thing.rotation)=(place,[cos,-sin,0.0,sin,cos,0.0,0.0,0.0,1.0]);
  if let Some(Action::Fly{pace:now,..})=thing.actions.front_mut(){*now=pace;}
  if done&&land {
   (thing.aloft,thing.free,thing.spin)=(None,false,0.0);
   let hum=std::mem::take(&mut thing.hum);
   self.sounds.remove(&hum);
   if let Some([_,ends])=self.flies(id){
    let last=self.play(format!("{VEHICLE_SAMPLES}{ends}.wav"),None,false);
    if let Some(sound)=self.sounds.get_mut(&last){sound.follows=Some(id);}
   }
  }
  self.changes.push(Change::Moved(id));
  done
 }
 /// Pushes the flight of a helicopter to a place, over which it hovers.
 fn hover(to:[f64;3])->Action{Action::Fly{to,land:false,turn:None,pace:0.0,exact:false,after:None}}
 /// Whom a helicopter has on its stretcher.
 fn stretched(&self,heli:u64)->Option<u64>{self.thing(heli)?.stretcher.filter(|&person|self.thing(person).is_some_and(|person|person.inside==Some(heli)))}
 /// The engineer aboard a helicopter: who can repair.
 fn engineer(&self,heli:u64)->Option<u64>{
  self.riders(heli).into_iter().find(|&rider|self.thing(rider).is_some_and(|rider|rider.commands.iter().any(|command|command.eq_ignore_ascii_case("Repair"))))
 }
 /// Somebody on the rope of a helicopter whose orders changed is let go again.
 fn unwinch(&mut self,person:u64){
  if let Some(person)=self.thing_mut(person).filter(|person|person.free&&person.inside.is_none()){person.free=false;}
  self.changes.push(Change::Moved(person));
 }
 /// Takes whoever stands in the basket to where that is now.
 fn hoist_basket(&mut self,ladder:u64){
  let Some(person)=self.in_basket(ladder) else{return};
  let Some((place,turn))=self.thing(ladder).map(|thing|(thing.position,thing.rotation)) else{return};
  let at=match self.ladder(ladder){Some((ladder,pose))=>world(place,&turn,ladder.basket(pose).map(|v|v as f32)),None=>place};
  if let Some(person)=self.thing_mut(person){(person.position,person.rotation,person.free,person.house)=(at,turn,true,None);}
  self.lead(person);
  self.changes.push(Change::Moved(person));
 }
 /// The house whose floor a ray meets first: of those a ladder is needed for, or of those on the ground whose roof is on.
 /// What the player sees of them is the wall, so the ray may pass so far above the floor.
 pub fn house_under(&mut self,from:[f64;3],along:[f64;3],grounded:bool)->Option<(f64,u64)>{
  let entered=self.entered();
  let houses:Vec<(u64,String,[f64;3],[f64;9])>=self.things().filter(|thing|thing.kind==OPEN_HOUSE&&!thing.hidden).map(|thing|(thing.id,thing.prototype.clone(),thing.position,thing.rotation)).collect();
  houses.into_iter().filter(|house|!grounded||!entered.contains(&house.0)).filter_map(|(id,prototype,place,turn)|{
   let floor=self.prototype(&prototype).floor.clone().filter(|_|self.ground_entrance(id)==grounded)?;
   let own=|v:[f64;3]|->[f64;3]{std::array::from_fn(|i|turn[i]*v[0]+turn[3+i]*v[1]+turn[6+i]*v[2])};
   let (from,along)=(own(std::array::from_fn(|i|from[i]-place[i])),own(along));
   let heights=floor.triangles.iter().flatten().map(|corner|f64::from(corner[2]));
   let (low,high)=heights.fold((f64::MAX,f64::MIN),|(low,high),z|(low.min(z),high.max(z)));
   let sides=[(floor.low[0].into(),floor.high[0].into()),(floor.low[1].into(),floor.high[1].into()),(low-STEP,high+STEP)];
   let (mut near,mut far)=(0.0f64,f64::MAX);
   for (i,(low,high)) in sides.into_iter().enumerate() {
    let (a,b)=((low-from[i])/along[i],(high-from[i])/along[i]);
    (near,far)=(near.max(a.min(b)),far.min(a.max(b)));
   }
   (near<=far).then_some((near,id))
  }).min_by(|a,b|a.0.total_cmp(&b.0))
 }
 /// Whether a thing does what the player tells it: whoever lies there hurt does not.
 fn obeys(&self,id:u64)->bool{self.thing(id).is_some_and(|thing|thing.hurt.is_none())}
 /// The player has a person walk to a vehicle and get in.
 // shortcut: any person gets into any vehicle; ask `Commands::CheckEnterCarConditions` once the host has it.
 pub fn enter(&mut self,person:u64,vehicle:u64){
  let Some(spot)=self.thing(vehicle).filter(|_|self.obeys(person)).map(|v|beside(v)) else{return};
  self.send(person,spot);
  self.push(person,APPEND,Action::Board(vehicle,true));
 }
 /// Puts a person into a vehicle, or with `false` out of it and beside it.
 /// The nearest spot to a point where a person has room: the point, or one on the rings around it out to `range`.
 // shortcut: room means no other person and no vehicle within reach; ask the map for walls once persons are blocked by them.
 fn free_spot(&mut self,person:u64,at:[f64;3],range:f64)->Option<[f64;3]>{
  let near:Vec<([f64;3],[f64;9],String)>=self.things().filter(|t|t.kind==VEHICLE&&!t.hidden&&t.carrier.is_none()&&t.id!=person&&(t.position[0]-at[0]).hypot(t.position[1]-at[1])<=range+LONGEST)
   .map(|t|(t.position,t.rotation,t.prototype.clone())).collect();
  let vehicles:Vec<_>=near.into_iter().filter_map(|(place,turn,prototype)|Some((place,turn,self.extent(&prototype)?))).collect();
  let inside=|spot:&[f64;3]|vehicles.iter().any(|(place,turn,[left,back,right,front])|{
   let (x,y)=(spot[0]-place[0],spot[1]-place[1]);
   // The turn is taken back by its transpose.
   let (x,y)=(turn[0]*x+turn[3]*y,turn[1]*x+turn[4]*y);
   x>left-CLEAR&&x<right+CLEAR&&y>back-CLEAR&&y<front+CLEAR
  });
  let taken:Vec<[f64;3]>=self.things().filter(|t|t.kind==PERSON&&!t.hidden&&t.inside.is_none()&&t.id!=person).map(|t|t.position).collect();
  (0..).map(|n|(((n+7)/8) as f64*APART,n as f64*std::f64::consts::FRAC_PI_4)).take_while(|&(ring,_)|ring<=range)
   .map(|(ring,turn)|[at[0]+ring*turn.cos(),at[1]+ring*turn.sin(),at[2]])
   .find(|spot|!inside(spot)&&taken.iter().all(|other|(other[0]-spot[0]).hypot(other[1]-spot[1])>=APART*0.9))
 }
 /// The ground the model of a prototype covers. It is read once somebody looks for room beside such a vehicle.
 fn extent(&mut self,prototype:&str)->Option<[f64;4]>{
  if !self.extents.contains_key(prototype) {
   let extent=self.root.as_ref().and_then(|root|assets::extent(root,prototype));
   self.extents.insert(prototype.to_string(),extent);
  }
  self.extents[prototype]
 }
 /// The radius of the circle around the ground a thing covers.
 fn radius(&mut self,id:u64)->f64{
  let Some((kind,prototype))=self.thing(id).map(|thing|(thing.kind,thing.prototype.clone())) else{return 0.0};
  // The model of a person is a heap of limbs until a pose puts it together.
  if kind==PERSON{return BODY;}
  self.extent(&prototype).map_or(0.0,|[left,back,right,front]|left.abs().max(right.abs()).hypot(back.abs().max(front.abs())))
 }
 /// Whether a door of a vehicle, told by its name and by what it is for, is to be open now.
 pub fn door_open(&self,vehicle:u64,name:&str,purpose:i64)->bool{
  if purpose==MAST{return self.thing(vehicle).is_some_and(|thing|thing.lights.special);}
  let Some(thing)=self.thing(vehicle).filter(|thing|!thing.ajar.is_empty()) else{return false};
  let open=|doors:&Doors|thing.ajar.get(doors).is_some_and(|ajar|self.seconds<ajar.until);
  open(&Doors::For(purpose))||!name.is_empty()&&open(&Doors::Named(name.to_lowercase()))
 }
 /// Opens the door of a vehicle a person boards or leaves by, the one for stretchers if it carries somebody, and says whether it
 /// is still on its way open. A vehicle with no such door lets everybody in at once.
 fn at_door(&mut self,person:u64,vehicle:u64)->bool{
  let carrying=self.thing(person).is_some_and(|p|p.carries.is_some())||self.washes(person,vehicle);
  let Some(prototype)=self.thing(vehicle).map(|v|v.prototype.clone()) else{return false};
  let hinged=&self.prototype(&prototype).hinged;
  let Some(purpose)=[DAT_SPECIAL,DAT_PERSON].into_iter().skip(usize::from(!carrying)).find(|&purpose|hinged.iter().any(|door|door.purpose==purpose)) else{return false};
  self.hold_open(vehicle,purpose)
 }
 /// Holds the special door of a vehicle open if it has one, and says whether that is still on its way open.
 fn open_side(&mut self,vehicle:u64)->bool{
  let prototype=self.thing(vehicle).map(|vehicle|vehicle.prototype.clone()).unwrap_or_default();
  self.prototype(&prototype).hinged.iter().any(|door|door.purpose==DAT_SPECIAL)&&self.hold_open(vehicle,DAT_SPECIAL)
 }
 /// Where the rope of a helicopter ends that somebody is on or that comes for them.
 pub fn hook_end(&self,heli:u64)->Option<[f64;3]>{
  let thing=self.thing(heli)?;
  let (person,left,down,litter)=match *thing.actions.front()?{Action::Winch{person,left,stretcher}=>(person,left,false,stretcher),Action::LetDown{engineer:Some(person),left}=>(person,left,true,false),_=>return None};
  let mut end=self.thing(person)?.position;
  end[2]+=if litter{2.0*LITTER}else{HARNESS};
  let half=FLIGHT.5/2.0;
  // The way with nobody on it: down to the hurt, or up from the engineer.
  let empty=f64::from(if down{(half-left)/half}else{(left-half)/half}).max(0.0);
  Some(std::array::from_fn(|i|end[i]+(thing.position[i]-end[i])*empty))
 }
 /// Whether a helicopter has the stretcher on its rope, and if so whether somebody lies on it.
 pub fn litter(&self,heli:u64)->Option<bool>{
  match *self.thing(heli)?.actions.front()?{Action::Winch{left,stretcher:true,..}=>Some(left<FLIGHT.5/2.0),_=>None}
 }
 /// Who hangs on the rope of a helicopter, and in which animation. Who lies on the stretcher has none, that has a model with somebody on it.
 pub fn roped(&self)->Vec<(u64,Option<&'static str>)>{
  self.things().filter_map(|heli|match *heli.actions.front()? {
   Action::Winch{person,stretcher,left} if left<FLIGHT.5/2.0=>Some((person,(!stretcher).then_some("victim_roping"))),
   Action::LetDown{engineer:Some(engineer),left} if left>FLIGHT.5/2.0=>Some((engineer,Some("engineer_roping"))),
   _=>None,
  }).collect()
 }
 /// Opens the doors of a kind for a moment longer, and says whether they are still on their way open.
 fn hold_open(&mut self,vehicle:u64,purpose:i64)->bool{
  let now=self.seconds;
  let Some(v)=self.thing_mut(vehicle) else{return false};
  let ajar=v.ajar.entry(Doors::For(purpose)).or_insert(Ajar{from:now,until:now,heard:false});
  if ajar.until<now{(ajar.from,ajar.heard)=(now,false);}
  ajar.until=ajar.until.max(now+2.0*DOOR_TIME);
  now-ajar.from<DOOR_TIME
 }
 /// Has the doors be heard that began to open or have shut since the last step.
 fn sound_doors(&mut self){
  let now=self.seconds;
  let mut moved=Vec::new();
  for thing in self.things.iter_mut().filter(|thing|!thing.gone&&!thing.ajar.is_empty()) {
   for (doors,ajar) in &mut thing.ajar{if !std::mem::replace(&mut ajar.heard,true){moved.push((thing.id,thing.prototype.clone(),thing.position,doors.clone(),0));}}
   for (doors,_) in thing.ajar.extract_if(|_,ajar|ajar.until+DOOR_TIME<=now){moved.push((thing.id,thing.prototype.clone(),thing.position,doors,1));}
  }
  for (id,prototype,at,doors,shut) in moved {
   let mut files:Vec<String>=self.prototype(&prototype).hinged.iter().filter(|door|match &doors{Doors::Named(name)=>door.name==*name,Doors::For(purpose)=>door.purpose==*purpose})
    .map(|door|&door.sounds[shut]).filter(|name|!name.is_empty()).map(|name|sample(name)).collect();
   // Both wings of a door are one sound.
   files.sort();
   files.dedup();
   // Scripts that move a door by its name play a sample of their own.
   if files.is_empty()&&shut==1&&matches!(doors,Doors::For(_)){files.push(sample(DOOR_SHUTS));}
   for file in files {
    let voice=self.play(file,Some(at),false);
    if let Some(sound)=self.sounds.get_mut(&voice){sound.follows=Some(id);}
   }
  }
 }
 fn board(&mut self,person:u64,vehicle:u64,enter:bool){
  let Some((spot,turn))=self.thing(vehicle).map(|v|(beside(v),v.rotation)) else{return};
  // One who carries a hurt person takes it along, and it lies in the vehicle from then on.
  if enter{self.put_in(person,vehicle);}
  let spot=self.free_spot(person,spot,4.0*APART).unwrap_or(spot);
  let Some(rider)=self.thing_mut(person) else{return};
  if let Some(old)=rider.inside.take(){if let Some(old)=self.thing_mut(old){old.passengers.retain(|&p|p!=person);old.transports.retain(|&p|p!=person);}}
  let Some(rider)=self.thing_mut(person) else{return};
  if enter{rider.inside=Some(vehicle);}else{rider.position=spot;rider.rotation=turn;}
  self.changes.push(Change::Moved(person));
  if enter{if let Some(vehicle)=self.thing_mut(vehicle){vehicle.passengers.push(person);}return;}
  // The dog gets out with the one it belongs to.
  let dog=self.thing(vehicle).filter(|_|self.handles_dogs(person)).and_then(|vehicle|vehicle.transports.iter().copied().find(|&one|self.rescue_dog(one)));
  if let Some(dog)=dog{self.transport(dog,None);self.link(person,dog);}
 }
 fn handles_dogs(&self,person:u64)->bool{self.thing(person).is_some_and(|person|person.commands.iter().any(|command|command.eq_ignore_ascii_case("SendDog")))}
 /// A person and whom it carries or leads.
 fn with_burden(&self,person:u64)->Vec<u64>{
  let held=self.thing(person).and_then(|p|p.carries.or(p.leads));
  [Some(person),held].into_iter().flatten().collect()
 }
 /// Where one stands at the rear door of a vehicle.
 fn behind(&mut self,vehicle:u64)->Option<[f64;3]>{
  let (at,turn,prototype)=self.thing(vehicle).filter(|v|v.kind==VEHICLE).map(|v|(v.position,v.rotation,v.prototype.clone()))?;
  let [rear,left,_,right]=self.extent(&prototype)?;
  Some(world(at,&turn,[(rear-APART) as f32,((left+right)/2.0) as f32,0.0]))
 }
 /// Whether a vehicle would decontaminate a person or whom it has with it.
 fn washes(&mut self,person:u64,vehicle:u64)->bool{
  let Some(prototype)=self.thing(vehicle).map(|v|v.prototype.clone()) else{return false};
  self.constant("VT_FIREFIGHTERS_DEKONP").map(|kind|kind.int())==Some(self.prototype(&prototype).kind)
   &&self.with_burden(person).iter().any(|&one|self.thing(one).is_some_and(|p|!p.tainted.is_empty()))
 }
 /// Takes a person and whom it has with it into the vehicle that decontaminates, if one of them needs that. It does not
 /// let go of him, and both come out again on their own.
 fn wash(&mut self,person:u64,vehicle:u64)->bool{
  if !self.washes(person,vehicle){return false;}
  for one in self.with_burden(person){self.transport(one,Some(vehicle));}
  if let Some(vehicle)=self.thing_mut(vehicle){vehicle.washing.push((person,WASHING));}
  true
 }
 /// Lets those out who are clean.
 fn rinse(&mut self,dt:f32){
  let mut clean=Vec::new();
  for vehicle in self.things.iter_mut().filter(|thing|!thing.washing.is_empty()) {
   let id=vehicle.id;
   vehicle.washing.retain_mut(|(person,left)|{*left-=dt;if *left<=0.0{clean.push((*person,id));}*left>0.0});
  }
  for (person,vehicle) in clean {
   for one in self.with_burden(person) {
    if let Some(one)=self.thing_mut(one){one.tainted.clear();}
    self.transport(one,None);
   }
   self.board(person,vehicle,false);
   if let Some(spot)=self.behind(vehicle){if let Some(person)=self.thing_mut(person){person.position=spot;}}
   self.lead(person);
  }
 }
 /// Whom a person carries or leads comes into the vehicle, and it says who that was.
 fn put_in(&mut self,person:u64,vehicle:u64)->Option<u64>{
  let other=self.unload(person).or_else(||self.let_go(person))?;
  self.transport(other,Some(vehicle));
  Some(other)
 }
 /// Whether it is the dog of a dog team.
 fn rescue_dog(&self,id:u64)->bool{
  self.thing(id).is_some_and(|thing|thing.prototype.rsplit(['/','\\']).next().is_some_and(|file|file.eq_ignore_ascii_case("rescuedog.e4p")))
 }
 /// The nearest dog that nobody has with them.
 fn stray_dog(&self,at:[f64;3])->Option<u64>{
  let mut dogs:Vec<(f64,u64)>=self.things().filter(|dog|dog.kind==PERSON&&dog.guard.is_none()&&dog.inside.is_none()&&dog.hurt.is_none()&&!dog.hidden&&self.rescue_dog(dog.id)).map(|dog|(distance(at,dog.position),dog.id)).collect();
  dogs.sort_by(|a,b|a.0.total_cmp(&b.0));
  dogs.first().map(|dog|dog.1)
 }
 /// Whom a dog finds from where it stands: the nearest one who lies hurt, with nobody of the squad beside.
 fn scented(&self,dog:u64)->Option<u64>{
  let (at,reach)=self.thing(dog).map(|dog|(dog.position,dog.scent.unwrap_or(SCENT)))?;
  let squad:Vec<[f64;3]>=self.things().filter(|one|one.kind==PERSON&&one.role==SQUAD&&one.id!=dog&&!one.hidden&&one.inside.is_none()).map(|one|one.position).collect();
  self.things().filter(|one|one.kind==PERSON&&one.role!=ANIMAL&&one.hurt.is_some()&&!one.dead&&!one.hidden&&one.inside.is_none()&&one.carrier.is_none())
   .map(|one|(distance(at,one.position),one)).filter(|(far,one)|*far<reach&&!squad.iter().any(|by|distance(*by,one.position)<2.0*APART))
   .min_by(|a,b|a.0.total_cmp(&b.0)).map(|(_,one)|one.id)
 }
 /// Has a person lead another, who is under arrest from then on unless it is a dog.
 fn link(&mut self,officer:u64,target:u64){
  let dog=self.rescue_dog(target);
  if let Some(officer)=self.thing_mut(officer){officer.leads=Some(target);officer.animation.clear();}
  if let Some(target)=self.thing_mut(target){(target.arrested,target.guard,target.animation,target.acting)=(!dog,Some(officer),if dog{""}else{ARRESTED}.into(),false);}
  self.push(target,NEW_LIST,Action::Wait(0.0));
  self.lead(officer);
 }
 /// Keeps whom a person leads behind it.
 fn lead(&mut self,officer:u64){
  let Some((target,at,turn,house))=self.thing(officer).and_then(|o|Some((o.leads?,world(o.position,&o.rotation,o.led()),o.rotation,o.house))) else{return};
  if let Some(target)=self.thing_mut(target){(target.position,target.rotation,target.house)=(at,turn,house);}
 }
 /// Has a person let go of whom it leads, who stays under arrest, and says who that was.
 fn let_go(&mut self,officer:u64)->Option<u64>{
  let target=self.things.iter_mut().find(|thing|thing.id==officer)?.leads.take()?;
  self.thing_mut(target)?.guard=None;
  self.changes.push(Change::Moved(target));
  Some(target)
 }
 /// Has a person let go of whom it leads, who is free again.
 fn free(&mut self,officer:u64){
  if let Some(target)=self.let_go(officer).and_then(|target|self.thing_mut(target)){target.arrested=false;target.animation.clear();}
 }
 /// Whether somebody carries the hurt with a second one, on a stretcher.
 fn team(&mut self,id:u64)->bool{self.thing(id).map(|c|c.prototype.clone()).is_some_and(|prototype|self.prototype(&prototype).other.is_some())}
 /// Whether somebody stands on firm ground, where it can bend down.
 fn stoops(&self,id:u64)->bool{self.thing(id).is_some_and(|thing|thing.kind==PERSON&&thing.inside.is_none()&&!thing.basket)&&self.swims(id).is_none()}
 /// What somebody does before it takes up a hurt person: it goes where that is within its grip, and a team sets the stretcher down.
 fn stoop(&mut self,id:u64,patient:u64)->Vec<Action>{
  let Some((at,turn))=self.thing(patient).filter(|patient|patient.carrier.is_none()).map(|patient|(patient.position,patient.rotation)) else{return Vec::new()};
  if !self.stoops(id){return Vec::new();}
  let team=self.team(id);
  let mut steps=vec![Action::Move{to:world(at,&turn,[if team{0.0}else{-LAID},0.0,0.0]),going:false},Action::Turn(world(at,&turn,[AHEAD,0.0,0.0]),0)];
  if team{steps.extend([Action::Animate(STRETCHER[1].0.into()),Action::Wait(STRETCHER[1].1)]);}
  steps
 }
 /// Has somebody do this before anything else it has been told.
 fn first(&mut self,id:u64,steps:impl IntoIterator<Item=Action,IntoIter:DoubleEndedIterator>){
  if let Some(thing)=self.thing_mut(id){for step in steps.into_iter().rev(){thing.actions.push_front(step);}}
 }
 /// Has a person take up a hurt one.
 fn lift(&mut self,carrier:u64,patient:u64){
  if self.thing(carrier).map_or(true,|c|c.carries.is_some())||self.thing(patient).map_or(true,|p|p.carrier.is_some()||p.inside.is_some()){return;}
  // Only a stretcher team has a second prototype, the one with a patient on the stretcher.
  let team=self.team(carrier);
  self.swap(carrier);
  if let Some(c)=self.thing_mut(carrier){c.carries=Some(patient);}
  // One who is carried is in no house until it is put down.
  if let Some(p)=self.thing_mut(patient){p.carrier=Some(carrier);p.shoulder=!team;p.house=None;}
  self.changes.push(Change::Hidden(patient));
 }
 /// What a vehicle has loaded.
 fn cargo(&self,id:u64)->Option<u64>{self.thing(id)?.cargo.filter(|&load|self.thing(load).is_some())}
 /// The prototype somebody called comes as.
 fn called(&mut self,prototype:&str)->String{
  let Some(other)=self.others.get(&prototype.to_lowercase()).cloned() else{return prototype.into()};
  if self.freeplay.random()<0.5{other}else{prototype.into()}
 }
 /// Puts a vehicle on the map with its crew on its seats.
 fn bring(&mut self,unit:&assets::UnitSpec,position:[f64;3],rotation:[f64;9])->u64{
  let id=self.next_id;
  let seats=self.prototype(&unit.prototype);
  let places=[unit.places[0].max(seats.passengers),unit.places[1].max(seats.transports)].map(Some);
  let mut vehicle=Thing::new(id,&unit.name,&unit.prototype,VEHICLE,position);
  vehicle.places=places;
  (vehicle.rotation,vehicle.home,vehicle.blue)=(rotation,Some(position),true);
  self.add(vehicle);
  for prototype in &unit.crew {
   let person=self.next_id;
   let mut rider=Thing::new(person,"Unnamed",&self.called(prototype),PERSON,position);
   rider.inside=Some(id);
   rider.skills=unit.skills.get(prototype).cloned().unwrap_or_default();
   self.add(rider);
   if let Some(vehicle)=self.thing_mut(id){vehicle.passengers.push(person);}
   if self.handles_dogs(person) {
    let dog=self.next_id;
    self.add(Thing::new(dog,"Unnamed",RESCUE_DOG,PERSON,position));
    self.transport(dog,Some(id));
   }
  }
  if let Some((prototype,places))=&unit.load {
   let load=self.next_id;
   let mut riding=Thing::new(load,"Unnamed",prototype,VEHICLE,position);
   riding.places=places.map(|count|(count>0).then_some(count));
   self.add(riding);
   self.haul(id,load);
  }
  id
 }
 // shortcut: the load is out of sight until it comes off, though it lies in the open on some trucks; show it there once the place for it is known.
 fn haul(&mut self,truck:u64,load:u64){
  if self.cargo(truck).is_some()||self.thing(truck).is_none(){return;}
  let Some(thing)=self.thing_mut(load).filter(|load|load.carrier.is_none()) else{return};
  (thing.carrier,thing.shoulder,thing.path)=(Some(truck),false,None);
  self.changes.push(Change::Hidden(load));
  if let Some(truck)=self.thing_mut(truck){(truck.cargo,truck.slid)=(Some(load),0.0);}
  self.show_load(truck);
 }
 /// Shows what comes on its truck there, or the empty bed.
 fn show_load(&mut self,truck:u64){
  let part=match self.vehicle_type(truck){BULLDOZER_TRUCK=>ON_TRUCK[0],BOAT_TRUCK=>BOAT_ON_TRUCK[0],_=>return};
  let loaded=self.cargo(truck).is_some();
  if let Some(truck)=self.thing_mut(truck){truck.children.insert(part.into(),loaded);}
  self.changes.push(Change::Child(truck));
 }
 /// Moves what a truck has loaded on its way off the bed or up onto it, and says whether it is there.
 fn slide(&mut self,truck:u64,seconds:f32,off:bool)->bool{
  if self.cargo(truck).is_none()||!RIDES.iter().any(|ride|ride.1==self.vehicle_type(truck)){return true;}
  // The ramp is a door as well.
  if self.open_side(truck){return false;}
  let Some(truck)=self.thing_mut(truck) else{return true};
  let step=f64::from(seconds)/SLIDE;
  truck.slid=(truck.slid+if off{step}else{-step}).clamp(0.0,1.0);
  truck.slid==if off{1.0}else{0.0}
 }
 /// The type of a vehicle, as its prototype has it.
 fn vehicle_type(&mut self,id:u64)->i64{
  let Some(prototype)=self.thing(id).filter(|thing|thing.kind==VEHICLE).map(|thing|thing.prototype.clone()) else{return 0};
  self.prototype(&prototype).kind
 }
 /// Whether a vehicle of a type is there with nothing loaded.
 fn empty_one(&mut self,kind:i64)->bool{
  let free:Vec<u64>=self.things().filter(|thing|thing.kind==VEHICLE&&thing.visible()).map(|thing|thing.id).filter(|&id|self.cargo(id).is_none()).collect();
  free.into_iter().any(|id|self.vehicle_type(id)==kind)
 }
 /// The landing stage round a place, and the point there that lies this share of its radius towards the water.
 fn landing_stage(&self,at:[f64;3],truck:Option<bool>,share:f64)->Option<(u32,[f64;3])>{
  let far=|landing:&&Landing|(f64::from(landing.position[0])-at[0]).hypot(f64::from(landing.position[1])-at[1]);
  let landing=self.stages().filter(|landing|truck.is_none_or(|truck|landing.truck==truck)&&far(landing)<=f64::from(landing.radius)).min_by(|a,b|far(a).total_cmp(&far(b)))?;
  Some((landing.id,self.off_landing(landing,share)))
 }
 /// Whether a place is on what stands over the water at a landing stage.
 pub fn quay(&self,at:[f64;3])->bool{
  self.water_level(at).is_some_and(|level|at[2]>level+DECK)&&self.landing_stage(at,None,0.0).is_some()
 }
 fn off_landing(&self,landing:&Landing,share:f64)->[f64;3]{
  let [x,y,z]:[f64;3]=std::array::from_fn(|i|f64::from(landing.position[i])+f64::from(landing.towards[i]*landing.radius)*share);
  // On the side of the land a quay may stand over the water; only the stage itself knows how high it is.
  let height=match self.water_level([x,y,z]).filter(|&level|self.floor_height(x,y).is_none_or(|floor|floor<level)) {
   Some(_) if share<0.0=>z,
   Some(level)=>level,
   None=>self.floor_height(x,y).unwrap_or(z),
  };
  [x,y,height]
 }
 /// Puts the boat a truck carries into the water at a landing stage, away from the bank. Gives its number.
 fn launch(&mut self,truck:u64,stage:u32)->Option<u64>{
  let load=self.cargo(truck)?;
  let landing=self.landings.iter().find(|landing|landing.id==stage)?.clone();
  let (at,out)=(self.off_landing(&landing,BERTH.0),self.off_landing(&landing,2.0));
  self.thing_mut(truck)?.cargo=None;
  self.show_load(truck);
  let boat=self.thing_mut(load)?;
  (boat.carrier,boat.position,boat.commandable)=(None,at,true);
  self.face(load,out);
  Some(load)
 }
 /// Lets everybody aboard off at the landing stage a boat lies at, the hurt as well.
 fn ashore(&mut self,boat:u64)->Vec<u64>{
  let Some((_,bank))=self.thing(boat).and_then(|boat|self.landing_stage(boat.position,None,-BERTH.1)) else{return Vec::new()};
  let aboard:Vec<u64>=self.thing(boat).map_or(Vec::new(),|boat|boat.passengers.iter().chain(&boat.transports).copied().collect());
  for &person in &aboard {
   self.board(person,boat,false);
   let spot=self.free_spot(person,bank,6.0*APART).unwrap_or(bank);
   if let Some(person)=self.thing_mut(person){person.position=spot;}
  }
  aboard
 }
 /// Where the load of a vehicle comes down: behind it, clear of both.
 fn unload_point(&self,id:u64)->Option<[f64;3]>{
  let truck=self.thing(id)?;
  let mut at=world(truck.position,&truck.rotation,[-2.0*radius(VEHICLE) as f32,0.0,0.0]);
  if let Some(z)=self.floor_height(at[0],at[1]){at[2]=z;}
  Some(at)
 }
 /// Moves what a crane lifts or has on its hook a step towards `to`, and says whether it is there.
 fn swing(&mut self,load:u64,to:[f64;3],dt:f64)->bool{
  let Some(thing)=self.thing_mut(load) else{return true};
  let way:[f64;3]=std::array::from_fn(|i|to[i]-thing.position[i]);
  let far=way.iter().map(|w|w*w).sum::<f64>().sqrt();
  let share=if far>0.0{(CRANE.2*dt/far).min(1.0)}else{1.0};
  thing.position=std::array::from_fn(|i|thing.position[i]+way[i]*share);
  // On the hook it keeps its height, on the ground it no longer does.
  thing.free=true;
  self.changes.push(Change::Moved(load));
  share>=1.0
 }
 /// Brings the hook of a crane a step nearer to a load, and says whether it is there. One without an arm lifts as it is.
 fn hook(&mut self,crane:u64,load:u64,dt:f32)->bool{
  let Some((mut over,prototype))=self.thing(load).map(|load|(load.position,load.prototype.clone())) else{return true};
  let Some((arm,holds))=self.thing(crane).map(|crane|(crane.prototype.clone(),crane.cargo==Some(load))) else{return true};
  if !self.prototype(&arm).ladder.as_ref().is_some_and(Ladder::is_crane){return true;}
  over[2]+=self.top(&prototype)+ladder::HOOK;
  let Some(crane)=self.thing_mut(crane) else{return true};
  let (at,out)=crane.boom.get_or_insert((over,0.0));
  let far=(0..3).map(|i|(over[i]-at[i]).powi(2)).sum::<f64>().sqrt();
  let share=if holds||far==0.0{1.0}else{(CRANE.2*f64::from(dt)/far).min(1.0)};
  *at=std::array::from_fn(|i|at[i]+(over[i]-at[i])*share);
  *out=(*out+dt/ARM_OUT).min(1.0);
  share>=1.0&&*out>=1.0
 }
 /// Whether one thing is within the reach of a crane.
 fn in_reach(&self,crane:u64,to:[f64;3])->bool{self.thing(crane).is_some_and(|crane|(crane.position[0]-to[0]).hypot(crane.position[1]-to[1])<=CRANE.0)}
 /// Puts down the person one carries and says who it was.
 fn unload(&mut self,carrier:u64)->Option<u64>{
  let (patient,place,turn)=self.thing_mut(carrier).and_then(|c|Some((c.carries.take()?,c.position,c.rotation)))?;
  self.swap(carrier);
  // From the shoulder it comes down in front of him, as in the animation of that.
  if let Some(p)=self.thing_mut(patient){(p.carrier,p.rotation,p.position)=(None,turn,if p.shoulder{world(place,&turn,[LAID,0.0,0.0])}else{place});}
  self.rehouse(patient);
  self.changes.push(Change::Moved(patient));
  Some(patient)
 }
 /// Gives a stretcher team the other of its two prototypes.
 fn swap(&mut self,id:u64){
  let Some(prototype)=self.thing(id).map(|t|t.prototype.clone()) else{return};
  let Some(other)=self.prototype(&prototype).other.clone() else{return};
  if let Some(thing)=self.thing_mut(id){thing.prototype=other;}
  self.changes.push(Change::Child(id));
 }
 /// Lays a hurt person into a vehicle, or with `None` takes it out of the one it lies in.
 fn transport(&mut self,patient:u64,vehicle:Option<u64>){
  if let Some(old)=self.thing_mut(patient).and_then(|p|p.inside.take()){if let Some(old)=self.thing_mut(old){old.transports.retain(|&p|p!=patient);}}
  if let Some(vehicle)=vehicle.filter(|&v|self.thing(v).is_some()) {
   if let Some(p)=self.thing_mut(patient){p.inside=Some(vehicle);}
   if let Some(v)=self.thing_mut(vehicle){v.transports.push(patient);}
   if self.endangered(vehicle).contains(&patient){self.tell("NEED_TREATMENT".into());}
  }
  self.changes.push(Change::Moved(patient));
 }
 /// Whether a person is well enough for the way to hospital, on the road and in a helicopter.
 fn fit(&self,person:u64)->Option<[bool;2]>{self.thing(person).filter(|person|person.hurt.is_some()).map(|person|OUTLIVES.map(|least|!person.dead&&person.life>=least))}
 /// Whether those who lie in a vehicle are looked after: by a doctor who sits in it, or because it is made for that.
 fn nursed(&mut self,vehicle:u64)->bool{
  let Some((prototype,service))=self.thing(vehicle).map(|thing|(thing.prototype.clone(),thing.service)) else{return false};
  service.unwrap_or_else(||self.prototype(&prototype).kind)==ITW
   ||self.riders(vehicle).into_iter().any(|rider|self.thing(rider).is_some_and(|rider|rider.commands.iter().any(|command|command.eq_ignore_ascii_case("Heal"))))
 }
 /// Those in a vehicle who would die on the way to hospital.
 fn endangered(&mut self,vehicle:u64)->Vec<u64>{
  let Some(prototype)=self.thing(vehicle).map(|thing|thing.prototype.clone()) else{return Vec::new()};
  let way=usize::from(self.prototype(&prototype).flies);
  let weak:Vec<u64>=self.patients(vehicle).into_iter().filter(|&patient|self.fit(patient).is_some_and(|fit|!fit[way])&&!self.thing(patient).is_some_and(|patient|patient.dead)).collect();
  if weak.is_empty()||self.nursed(vehicle){Vec::new()}else{weak}
 }
 /// The hurt persons that lie in a vehicle and are still in the game.
 fn patients(&self,vehicle:u64)->Vec<u64>{
  self.thing(vehicle).map_or(Vec::new(),|v|v.transports.iter().copied().filter(|&p|self.thing(p).is_some()).collect())
 }
 /// Turns a thing so that it looks at a place.
 fn face(&mut self,id:u64,to:[f64;3]){
  let Some(thing)=self.thing_mut(id) else{return};
  let (sin,cos)=(to[1]-thing.position[1]).atan2(to[0]-thing.position[0]).sin_cos();
  thing.rotation=[cos,-sin,0.0,sin,cos,0.0,0.0,0.0,1.0];
  self.changes.push(Change::Moved(id));
  self.lead(id);
 }
 /// Those who sit in a vehicle and are still in the game.
 pub fn riders(&self,vehicle:u64)->Vec<u64>{
  self.thing(vehicle).map_or(Vec::new(),|v|v.passengers.iter().copied().filter(|&p|self.thing(p).is_some()).collect())
 }
 /// Starts a sample and hands out the number scripts know it by.
 fn play(&mut self,file:String,at:Option<[f64;3]>,looped:bool)->i64{
  use rodio::Source;
  // A file that is missing or cannot be read has run out at once, so nothing waits for it.
  let length=if looped{f64::INFINITY}else{
   self.root.as_ref().and_then(|root|assets::resolve_game_ref(root,&file)).and_then(|path|{
    let length=if voices::is_film(&file){voices::film(&path)?.total_duration()}else{rodio::Decoder::try_from(fs::File::open(path).ok()?).ok()?.total_duration()};
    length.map(|length|length.as_secs_f64())
   }).unwrap_or(0.0)
  };
  self.last_sound+=1;
  if length>0.0{self.sounds.insert(self.last_sound,Sound{file,at,looped,volume:1.0,follows:None,since:self.seconds,ends:self.seconds+length});}
  self.last_sound
 }
 /// The things scripts or the player put on a number key to select them with it.
 pub fn group(&self,key:i64)->Vec<u64>{self.groups.get(&key).into_iter().flatten().copied().filter(|&id|self.thing(id).is_some()).collect()}
 pub fn gather(&mut self,key:i64,who:Vec<u64>){self.groups.insert(key,who);}
 /// How many hurt people there are to take care of.
 pub fn casualties(&self)->i64{self.count("injured persons")}
 /// What the player is shown of one that is selected.
 pub fn chosen(&mut self,id:u64)->Option<hud::Chosen>{
  let life=|thing:&Thing|if thing.dead||thing.burnt==BURNT{0.0}else if thing.hurt.is_some(){(thing.life/WHOLE) as f32}else if thing.burnt==HALF_BURNT{0.5}else{1.0};
  let (prototype,left)=self.thing(id).map(|thing|(thing.prototype.clone(),life(thing)))?;
  let (riders,patients)=(self.riders(id),self.patients(id));
  let mut list=|who:Vec<u64>|who.into_iter().filter_map(|id|{
   let (prototype,left)=self.thing(id).map(|thing|(thing.prototype.clone(),life(thing)))?;
   Some(hud::Rider{id,name:self.title(id),prototype,life:left})
  }).collect::<Vec<_>>();
  let (riders,patients)=(list(riders),list(patients));
  let thing=self.thing(id)?;
  let does=if thing.actions.is_empty(){String::new()}else if thing.doing.is_empty()&&matches!(thing.actions.front(),Some(Action::Move{..})){"MoveTo".into()}else{thing.doing.clone()};
  let tool=thing.gear().filter(|_|thing.hurt.is_none()).map_or(String::new(),|gear|gear.0.trim_start_matches("EQUIP_").replace('_',""));
  let known=|id:u64|self.fit(id).filter(|_|self.thing(id).is_some_and(|thing|thing.classified));
  let patient=match thing.actions.front(){Some(&Action::Heal{patient,..})=>self.thing(patient).map(|thing|hud::Patient{prototype:thing.prototype.clone(),life:life(thing),fit:known(patient)}),_=>None};
  Some(hud::Chosen{prototype,life:left,hurt:thing.hurt.is_some(),fit:known(id),does,tool,patient,riders,patients})
 }
 /// The vehicle somebody sits in, and the order to get out of it.
 pub fn seat(&self,person:u64)->Option<u64>{self.thing(person)?.inside.filter(|&vehicle|self.goal(vehicle).is_none())}
 pub fn get_out(&mut self,person:u64,vehicle:u64){self.push(person,NEW_LIST,Action::Board(vehicle,false));}
 /// The samples that sound now: the number of each, the sample, and where it is heard.
 pub fn sounds(&self)->impl Iterator<Item=(i64,&Sound,Option<[f64;3]>)>{
  self.sounds.iter().map(|(&id,sound)|(id,sound,sound.follows.and_then(|thing|self.thing(thing)).map(|thing|thing.position).or(sound.at)))
 }
 /// The film somebody speaks from: the number of its voice, its file, and for how many seconds it has run.
 pub fn speaker(&self)->Option<(i64,&str,f64)>{
  let sound=self.sounds.get(&self.voice).filter(|sound|voices::is_film(&sound.file))?;
  Some((self.voice,&sound.file,self.seconds-sound.since))
 }
 /// The ground as the target of a command: one thing that lies wherever the player clicked last.
 fn ground(&mut self,at:[f64;3])->u64{
  let id=self.floor.unwrap_or(self.next_id);
  if self.floor.is_none(){self.floor=Some(id);self.add(Thing::new(id,"","",FLOOR,at));}
  if let Some(floor)=self.thing_mut(id){floor.position=at;}
  self.command_pos=at;
  id
 }
 /// The things a script asks for as a list: all, or those of a name; virtual objects only among actors.
 fn list(&self,which:Option<&Value>,actors:bool)->Value{
  // A number asks for a kind, a text for a name.
  let (name,kind)=match which.map(Value::plain){Some(Value::Int(kind))=>(None,Some(kind)),other=>(other.as_ref().map(Value::to_text),None)};
  if actors&&kind==Some(PATH){return Value::List(Rc::new((0..self.paths.len() as u64).map(|path|Value::Native(Rc::from("Path"),path)).collect::<Vec<_>>().into()));}
  let spawns=self.spawned(name.as_deref()).filter(|_|actors&&(kind==Some(SPAWN)||name.is_some()));
  Value::List(Rc::new(self.things().filter(|t|(actors||t.kind&(VIRTUAL|LOOSE_FIRE)==0)&&t.kind!=FLOOR&&name.as_ref().is_none_or(|n|t.is_named(n))&&kind.is_none_or(|k|t.kind==k))
   .map(|t|handle(t.id)).chain(spawns).collect::<Vec<_>>().into()))
 }
 /// The places of this name where others appear, or all.
 fn spawned<'a>(&'a self,name:Option<&'a str>)->impl Iterator<Item=Value>+'a{
  self.spawns.iter().enumerate().filter(move |(_,spawn)|name.is_none_or(|name|spawn.0.eq_ignore_ascii_case(name))).map(|(i,_)|Value::Native(Rc::from("SpawnPoint"),i as u64))
 }
 /// Whether a script keeps the spawn point with this number of the map shut.
 pub fn rests(&self,spawn:usize)->bool{self.resting.contains(&spawn)}
 fn spawn_point(&mut self,index:usize,name:&str,args:&[Value])->Option<Value>{
  let (label,at)=self.spawns.get(index)?;
  let asked=args.first().map_or(String::new(),Value::to_text).to_lowercase();
  Some(match name {
   "IsValid"=>truth(true),
   "GetName"=>Value::text(label),
   "GetID"=>Value::Int(index as i64),
   "GetType"=>Value::Int(SPAWN),
   "HasName"=>truth(label.to_lowercase()==asked),
   "HasNamePrefix"=>truth(label.to_lowercase().starts_with(&asked)),
   "GetPosition"=>{self.handed=Some(at.map(Value::Float).to_vec());Value::vector(*at)},
   "IsEnabled"=>truth(!self.rests(index)),
   "SetEnabled"=>{if args.first().is_none_or(Value::truth){self.resting.remove(&index);}else{self.resting.insert(index);}Value::Void},
   _=>return None,
  })
 }
 /// Has a thing put water on another: until its fire is out, or with `cool` for as long as it is left to.
 fn fight(&mut self,id:u64,order:i64,target:u64,energy:f64,cool:bool){
  let (name,action)=if cool{("EActionCool",Action::Cool(target))}else{("EActionExtinguish",Action::Extinguish{target,energy})};
  self.push_asked(id,order,name,target,energy,action);
 }
 /// Queues an action the mission is asked about before it starts.
 // shortcut: water, foam and arrests are all it hears of; announce every action once a mod steers by the others.
 fn push_asked(&mut self,id:u64,order:i64,name:&'static str,target:u64,energy:f64,action:Action){
  let asks=Action::Announce{name,target,energy};
  // An insert goes to the front, so what comes second there is put in first.
  let (first,second)=if order==INSERT{(action,asks)}else{(asks,action)};
  self.push(id,order,first);
  self.push(id,if order==INSERT{INSERT}else{APPEND},second);
 }
 /// Switches the traffic lights of the map.
 fn signal(&mut self,dt:f32){
  let mut crossings=std::mem::take(&mut self.crossings);
  for (lights,areas,shows) in crossings.iter_mut().flat_map(|crossing|crossing.step(dt)) {
   for area in self.areas.iter_mut().filter(|area|areas.contains(&area.id.into())){area.terrain=if matches!(shows,signals::GREEN|signals::DARK){"Road"}else{signals::STOP}.into();}
   for &light in lights {
    if let Some(thing)=self.thing_mut(light){thing.signal=shows;self.changes.push(Change::Child(light));}
   }
  }
  self.crossings=crossings;
 }
 /// Has the waggons of the trains scripts coupled keep up with their engine.
 fn pull(&mut self){
  let trains:Vec<_>=self.things().filter(|thing|!thing.waggons.is_empty()).map(|engine|(engine.position,engine.waggons.clone())).collect();
  for (mut ahead,waggons) in trains {
   for (id,gap,turn) in waggons {
    let Some(waggon)=self.thing_mut(id) else{continue};
    let way=[ahead[0]-waggon.position[0],ahead[1]-waggon.position[1]];
    let far=way[0].hypot(way[1]);
    if far>0.0&&(far-gap).abs()>0.01 {
     for i in 0..2{waggon.position[i]=ahead[i]-way[i]/far*gap;}
     let (sin,cos)=(way[1].atan2(way[0])+turn).sin_cos();
     waggon.rotation=[cos,-sin,0.0,sin,cos,0.0,0.0,0.0,1.0];
     ahead=waggon.position;
     self.changes.push(Change::Moved(id));
    }else{ahead=waggon.position;}
   }
  }
 }
 /// The ground of the level crossings that are closed.
 pub fn shut_crossings(&self)->Vec<[[f32;2];4]>{
  let rails=|area:&&Area,at:[f64;2]|area.terrain.eq_ignore_ascii_case("RailCrossing")&&spans(area,[at[0],at[1],0.0]);
  self.rails.shut().filter_map(|at|self.areas.iter().find(|area|rails(area,at))).map(signals::ground).collect()
 }
 /// Has the trains of the map drive and closes the gates before them. Says which vehicles they ram.
 fn run_trains(&mut self,dt:f64)->Vec<u64>{
  let mut rammed=Vec::new();
  for event in self.rails.step(dt) {
   match event {
    Event::Moved(id,at,turn)=>{
     // One that scripts give something to do is theirs.
     let Some(car)=self.thing_mut(id).filter(|car|car.actions.is_empty()&&car.path.is_none()) else{continue};
     let (sin,cos)=turn.sin_cos();
     (car.position,car.rotation)=(at,[cos,-sin,0.0,sin,cos,0.0,0.0,0.0,1.0]);
     let prototype=car.prototype.clone();
     self.changes.push(Change::Moved(id));
     rammed.extend(self.run_over(&prototype,at,turn));
    },
    Event::Crossing(crossing)=>{
     let shut=crossing.shows==signals::RED;
     for &light in &crossing.lights {
      if let Some(light)=self.thing_mut(light){light.signal=crossing.shows;}
      self.changes.push(Change::Child(light));
     }
     for area in self.areas.iter_mut().filter(|area|crossing.areas.contains(&area.id.into())){area.terrain=if crossing.shows==signals::DARK{"Road"}else{signals::STOP}.into();}
     if crossing.shows==signals::YELLOW{continue;}
     for &gate in &crossing.gates {
      if let Some(gate)=self.thing_mut(gate){gate.animation=if shut{"close"}else{"open"}.into();}
      self.changes.push(Change::Child(gate));
     }
     if shut {
      let at=[crossing.middle[0],crossing.middle[1],self.thing(crossing.gates[0]).map_or(0.0,|gate|gate.position[2])];
      let bell=self.play(BELL.into(),Some(at),true);
      self.bells.insert(crossing.gates[0],bell);
     }else if let Some(bell)=self.bells.remove(&crossing.gates[0]){self.sounds.remove(&bell);}
    },
   }
  }
  rammed
 }
 fn push(&mut self,id:u64,order:i64,action:Action){
  let Some(thing)=self.thing_mut(id) else{return};
  // Nobody gets far on cut tyres.
  let mut action=if thing.flat&&matches!(action,Action::Move{..}){Action::Wait(0.0)}else{action};
  if let Action::Move{to,..}=&mut action{if let Some(front)=self.barred(id,*to){*to=front;}}
  let Some(thing)=self.thing_mut(id) else{return};
  // A move the world is carrying out ends with the list it stood in, and what is put before one has it begin anew after that.
  let held=match thing.actions.front_mut(){Some(Action::Move{going,..}) if order==INSERT=>std::mem::take(going),_=>false};
  let dropped=held||order==NEW_LIST&&thing.actions.iter().any(|action|matches!(action,Action::Move{going:true,..}));
  let roped=match thing.actions.front(){Some(&(Action::Winch{person,..}|Action::LetDown{engineer:Some(person),..})) if order==NEW_LIST=>Some(person),_=>None};
  // What was on its way off or on lies on the bed again.
  if order==NEW_LIST{thing.actions.clear();thing.slid=0.0;thing.doing.clear();}
  if order==INSERT{thing.actions.push_front(action);}else{thing.actions.push_back(action);}
  if dropped{self.changes.push(Change::Sent(id));}
  if let Some(person)=roped{self.unwinch(person);}
 }

 fn global(&mut self,name:&str,args:&[Value])->Option<Value>{
  let text=|i:usize|args.get(i).map(Value::to_text).unwrap_or_default();
  Some(match name {
   "System::GetTickCount"=>Value::Int((self.seconds*1000.0) as i64),
   "ScriptInterface::SetMission"=>{
    // The title stays that of the mission.
    let title=self.briefing.as_ref().map(|old|old.0.clone());
    self.brief("",&text(0));
    if let (Some(new),Some(title))=(&mut self.briefing,title){new.0=title;}
    Value::Void
   },
   "ScriptInterface::ShowBriefing"=>{self.recap=true;Value::Void},
   "System::Log"=>{self.log.push(format(&text(0),args.get(1..).unwrap_or(&[])));Value::Void},
   // Mods call it while the map loads and play on, so it ends nothing the player sees.
   "Process::Kill"|"System::SetEnv"=>Value::Void,
   "Game::ShowHelpText"=>{self.tell(text(0));Value::Void},
   "Game::ShowHelpTextWindow"=>{
    let key=text(0);
    self.comment(&key);
    let shown=self.strings.get(&key.to_lowercase()).cloned().unwrap_or(key).replace("\\n","\n");
    self.hint=(!shown.trim().is_empty()).then_some((shown,self.seconds));
    Value::Void
   },
   "Game::CloseHelpTextWindow"=>{self.hint=None;Value::Void},
   "Mission::PlayComment"|"Lang::PlayComment"=>{self.comment(&text(0));self.tell(text(0));Value::Void},
   "Mission::PlayHint"|"Lang::PlayHint"=>{
    self.say(&text(0));
    self.tell(text(0));Value::Void
   },
   // It takes the place of the one before, whose voice the tutorial hands over; the rest says where the window goes.
   "ScriptInterface::ShowTutorialInstruction"=>{
    let key=text(0);
    self.sounds.remove(&self.voice);
    self.to_say=self.recording(&key).into_iter().collect();
    self.voice=0;
    self.speak();
    self.instruction=Some(self.strings.get(&key.to_lowercase()).cloned().unwrap_or(key));
    Value::Int(self.voice)
   },
   "ScriptInterface::SetRadarTexture"=>{self.radar=Some(text(0));Value::Void},
   "ScriptInterface::CloseTutorialInstruction"=>{self.instruction=None;Value::Void},
   // One that runs already starts anew.
   "Mission::StartSingleTimer"|"Mission::StartIntervalTimer"=>{
    let (name_of,seconds,started)=(text(0),args.get(1).map_or(0.0,Value::float),self.seconds);
    self.timers.retain(|timer|!timer.name.eq_ignore_ascii_case(&name_of));
    self.timers.push(Timer{name:name_of,started,due:started+seconds,every:(name=="Mission::StartIntervalTimer").then_some(seconds),held:None});
    Value::Void
   },
   "Mission::StartCountDown"=>{self.countdown=Some(self.seconds+args.first().map_or(0.0,Value::float));Value::Void},
   "Mission::SetCountDownColor"=>{self.alarm=Some(std::array::from_fn(|i|args.get(i).map_or(0.0,Value::float) as f32));Value::Void},
   "Game::SetNavigatorCounter"=>{self.tally=Some(text(0)).filter(|name|!name.is_empty());Value::Void},
   "Mission::StopTimer"=>{self.timers.retain(|timer|!timer.name.eq_ignore_ascii_case(&text(0)));Value::Void},
   "Mission::TimerIsStarted"=>truth(self.timers.iter().any(|timer|timer.name.eq_ignore_ascii_case(&text(0)))),
   "Mission::AddObjective"=>{
    if !self.objectives.iter().any(|objective|objective.name==text(0)) {
     let shown=self.strings.get(&text(0).to_lowercase()).cloned().unwrap_or_else(||text(0));
     self.objectives.push(Objective{name:text(0),text:shown,done:false,reopened:text(1),accomplished:text(2)});
    }
    Value::Void
   },
   "Mission::RemoveObjective"=>{self.objectives.retain(|objective|objective.name!=text(0));Value::Void},
   "Mission::HasObjective"=>truth(self.objectives.iter().any(|objective|objective.name==text(0))),
   // One that was never set counts as done: the thirteenth mission only sets it once it is and something burns.
   "Mission::IsObjectiveAccomplished"=>truth(self.objectives.iter().find(|objective|objective.name==text(0)).is_none_or(|objective|objective.done)),
   "Mission::AllObjectivesAccomplished"=>truth(self.objectives.iter().all(|objective|objective.done)),
   "Mission::SetObjectiveAccomplished"=>{
    let done=args.get(1).is_none_or(Value::truth);
    let comment=self.objectives.iter_mut().find(|objective|objective.name==text(0)&&objective.done!=done).map(|objective|{
     objective.done=done;
     if done{objective.accomplished.clone()}else{objective.reopened.clone()}
    });
    let comment=comment.unwrap_or_default();
    self.say(&comment);
    self.tell(comment);
    Value::Void
   },
   // shortcut: how well a mission has to go for which comment is a guess by their words; watch the game for it.
   "Mission::GetDefaultCommentForEfficiency"=>{
    let reached=args.first().map_or(0.0,Value::float);
    let level=1+[0.9,0.75,0.6,0.45].iter().filter(|least|reached< **least).count();
    Value::text(&format!("SUPERV_RES0{level}{}",if self.freeplay.random()<0.5{"A"}else{"B"}))
   },
   "Mission::GetCounter"=>Value::Int(self.count(&text(0))),
   "Mission::SetCounter"|"Mission::IncCounter"=>{
    let by=args.get(1).map_or(1,Value::int)-if name=="Mission::SetCounter"{self.count(&text(0))}else{0};
    *self.counted.entry(text(0).to_lowercase()).or_insert(0)+=by;
    Value::Void
   },
   // shortcut: what the game wins and loses a mission by itself for is not known. Here nobody may lie hurt and nothing burn
   // for a win, and only the mission itself is lost for a reason. The dead stay where they are: no command takes them away.
   "Mission::IsDefaultLogicPositive"=>truth(["Burning Objects","Burning Houses","Injured Persons"].iter().all(|what|self.count(what)==0)),
   "Mission::IsDefaultLogicNegative"=>truth(false),
   "Mission::StartCutScene"=>{self.film.begin(self.seconds);Value::Void},
   "Game::SetGameSpeed"=>{if let Some(pace)=args.first(){self.film.slow(pace.float());}Value::Void},
   // Without a word the camera stays where the scene left it: the training goes on there, and mission 4 flies back by itself first.
   "Mission::EndCutScene"=>{self.film.end(args.first().is_some_and(Value::truth),args.get(1).map(Value::float),self.seconds);Value::Void},
   "Mission::ShowBlackBars"=>{self.film.draw_bars(None,args.first().map(Value::float),None,self.seconds);Value::Void},
   "Mission::HideBlackBars"=>{self.film.draw_bars(Some(0.0),args.first().map(Value::float),None,self.seconds);Value::Void},
   "Mission::CloseBlackBars"=>{self.film.draw_bars(Some(1.0),args.first().map(Value::float),Some(args.get(1).map_or(0.0,Value::float)),self.seconds);Value::Void},
   "Game::ExistsFreeBridgeInstallPoint"=>truth(self.spans.iter().any(|span|!span.done())),
   "Mission::IsCutSceneRunning"=>truth(self.film.running()),
   "Camera::StartTransition"=>{
    let n=|i:usize|args.get(i).map_or(0.0,Value::float);
    // A camera of the map and the seconds; a place for the camera, its turn and the seconds; or what to look at and from how high.
    let (to,lasts)=match args.first().and_then(Value::as_vector) {
     Some(at) if args.len()>5=>(Some(above(at,n(1),n(2),n(3))),n(5)),
     Some(at)=>(Some(View{eye:at.map(|v|v as f32),yaw:n(1) as f32,pitch:n(2) as f32}),n(4)),
     None=>(self.film.camera(&text(0)),n(1)),
    };
    self.film.fly(to.unwrap_or(self.film.view),lasts,self.seconds);
    Value::Void
   },
   "Camera::SetCameraToLocation"=>{if let Some(to)=self.film.camera(&text(0)){self.film.jump(to);}Value::Void},
   "Camera::FollowTarget"|"Camera::LookAtTarget"=>{
    if let Some((who,at))=id_of(args.first()).and_then(|who|Some((who,self.thing(who)?.position))){self.film.follow(who,at,name=="Camera::LookAtTarget");}
    Value::Void
   },
   // The camera goes as near and as far as it does, which is more than any mod asks for.
   "Camera::GetMinCamZ"=>Value::Float(150.0),
   "Camera::GetMaxCamZ"=>Value::Float(30_000.0),
   "Camera::SetMinCamZ"|"Camera::SetMaxCamZ"|"Camera::SetMinCamPitch"|"Camera::SetMaxCamPitch"=>Value::Void,
   "Game::GetGlobalEventFrequencyFactor"=>Value::Float(self.freeplay.haste()),
   "Game::ExtinguishAllFires"=>{for fire in self.things.iter_mut().flat_map(|thing|&mut thing.fires){fire.0=false;}Value::Void},
   "Game::HideObjects"=>{
    if let Some(Value::List(all))=args.first(){for id in all.borrow().iter().filter_map(|thing|id_of(Some(thing))).collect::<Vec<_>>(){self.method(id,"Hide",&[]);}}
    Value::Void
   },
   "Game::SetGlobalEventFrequencyFactor"=>{self.freeplay.hasten(args.first().map_or(1.0,Value::float));Value::Void},
   "Camera::Rotate"=>{self.film.circle(args.get(3).map_or(0.0,Value::float));Value::Void},
   "Camera::StartCamShake"=>{self.film.shake(args.first().map_or(0.0,Value::float),args.get(1).map_or(0.0,Value::float),self.seconds);Value::Void},
   "Camera::Get"=>Value::vector(self.film.view.eye.map(f64::from)),
   // The missions read the turn first and how it rolls last, the tutorial the other way round. It never rolls.
   "Camera::GetRotation"=>{let view=self.film.view;self.handed=Some([view.yaw,view.pitch,view.yaw].map(|v|Value::Float(f64::from(v))).to_vec());Value::Void},
   "Camera::GetTransition"=>{
    if let Some(view)=self.film.camera(&text(0)) {
     let turn=[view.yaw,view.pitch,0.0].map(|v|Value::Float(f64::from(v)));
     self.handed=Some([vec![Value::Void,Value::vector(view.eye.map(f64::from))],turn.to_vec()].concat());
    }
    Value::Void
   },
   "Game::DeactivateLiquid"=>{self.dry.insert(text(0).to_lowercase());self.changes.push(Change::Water);Value::Void},
   "Game::ActivateLiquid"=>{self.dry.remove(&text(0).to_lowercase());self.changes.push(Change::Water);Value::Void},
   "Game::DeactivateWaitingPoint"=>{self.closed.insert(text(0).to_lowercase());Value::Void},
   "Game::ActivateWaitingPoint"=>{self.closed.remove(&text(0).to_lowercase());Value::Void},
   "Game::DeactivateTrigger"=>{self.asleep.insert(text(0).to_lowercase());Value::Void},
   "Game::ActivateTrigger"=>{self.asleep.remove(&text(0).to_lowercase());Value::Void},
   "Game::IsInTrigger"=>truth(args.get(1).and_then(Value::as_vector).is_some_and(|at|self.trips(&text(0),at))),
   "Game::GetNumInjuredPersonNotOnTransport"=>Value::Int(self.things().filter(|thing|thing.kind==PERSON&&!thing.hidden&&thing.role!=ANIMAL&&thing.hurt.is_some()&&!thing.dead&&thing.carrier.is_none()&&!thing.seated()).count() as i64),
   "Game::IsSquadInTrigger"|"Game::IsCivilianInTrigger"|"Game::IsCivilianInVirtualObject"=>{
    let (role,kinds)=(if name=="Game::IsSquadInTrigger"{SQUAD}else{CIVILIAN},args.get(1).map_or(PERSON|VEHICLE,Value::int));
    truth(self.things().any(|thing|thing.kind&kinds!=0&&!thing.hidden&&!thing.seated()&&self.side(thing)==role&&self.trips(&text(0),thing.position)))
   },
   "Game::IsBurningObjectInVirtualObject"=>truth(self.things().any(|thing|!thing.hidden&&self.ablaze(thing).any(|at|self.trips(&text(0),at)))),
   "Game::IsMultiplayer"=>Value::Int(0),
   "Game::IsFreeplay"=>truth(self.freeplay.runs),
   "Game::IsMission"|"Game::IsCampaign"=>truth(!self.freeplay.runs),
   // shortcut: without a budget nothing is saved up; give missions one once a script counts on it.
   "Mission::GetMoneyLeft"=>Value::Int(self.freeplay.funds.as_ref().map_or(0,|funds|funds.budget)),
   "Mission::SetMoney"=>{if let Some(funds)=&mut self.freeplay.funds{funds.budget=args.first().map_or(0,Value::int);}Value::Void},
   // Without places for hours, minutes and seconds it tells how long the game has run.
   "Game::GetTime" if args.is_empty()=>Value::Float(self.seconds),
   "Game::GetTime"=>{let now=self.hour().floor();self.handed=Some([now/3600.0,now/60.0%60.0,now%60.0].map(|part|Value::Float(part.floor())).to_vec());Value::Void},
   // A script that sets the clock moves it from then on, as AUBPlus does every second.
   "Game::SetTime"=>{
    let [hours,minutes,seconds]=std::array::from_fn(|i|args.get(i).map_or(0.0,Value::float));
    (self.clock,self.pace)=(Some((hours*3600.0+minutes*60.0+seconds).rem_euclid(86400.0)),0.0);Value::Void},
   "Game::SetAmbientSoundVolumeByName"|"Game::StopAmbientSound"=>{
    let (name,loud)=(text(0),args.get(1).map_or(0.0,Value::float).clamp(0.0,1.0));
    for (_,strength) in self.ambience.iter_mut().filter(|(sound,_)|sound.name.eq_ignore_ascii_case(&name)){*strength=loud;}
    Value::Void},
   "Game::GetTimeSpeed"=>Value::Float(self.pace),
   "Game::GetGameSpeed"=>Value::Float(self.film.pace()),
   "Game::SetTimeSpeed"=>{self.pace=args.first().map_or(0.0,Value::float);Value::Void},
   // shortcut: the ground is the floor, as nothing stands on a bridge or a platform yet; tell them apart once things do.
   "Game::GetFloorHeight"|"Game::GetGroundHeight"=>Value::Float(self.floor_height(args.first().map_or(0.0,Value::float),args.get(1).map_or(0.0,Value::float)).unwrap_or(0.0)),
   // Scripts keep the number of a thing and ask for the thing later; it may be gone by then, which `IsValid` tells them.
   "Game::GetActor"=>args.first().and_then(|id|u64::try_from(id.int()).ok()).filter(|id|self.by_id.contains_key(id)).map_or(Value::Void,handle),
   "Game::AddToGroup"|"Game::RemoveFromGroup"|"Game::IsInGroup"=>{
    let (thing,group)=(id_of(args.first()).unwrap_or(0),self.groups.entry(args.get(1).map_or(0,Value::int)).or_default());
    let within=group.contains(&thing);
    match name{"Game::AddToGroup" if !within=>group.push(thing),"Game::RemoveFromGroup"=>group.retain(|&other|other!=thing),_=>{}}
    Value::Int(within as i64)
   },
   "ScriptInterface::ShowMessageTickerTextForSinglePlayer"=>{self.messages.push(text(1));Value::Void},
   // Mods pick their texts by the language of the game; the ones loaded are the German ones.
   "System::GetEnvString"=>Value::text(if text(0)=="s_language"{"de"}else{""}),
   // shortcut: an event is told like a hint and its place is dropped; keep events once there is a list to jump from.
   "Game::ShowEvent"=>{self.say(&text(0));self.tell(text(0));Value::Int(0)},
   "Game::SetEventFinished"=>Value::Void,
   name if name.starts_with("Weather::")=>self.weather.call(&name[9..],args),
   "Audio::PlaySample"=>Value::Int(self.play(text(0),None,false)),
   "Audio::PlaySample3D"=>Value::Int(self.play(text(0),args.get(1).and_then(Value::as_vector),args.get(2).is_some_and(Value::truth))),
   "Audio::PlayVideo"=>{self.cinema.push_back(text(0));Value::Void},
   "Audio::PlayTextureVideo"=>{
    // shortcut: without its sound, as those of the game are silent; play it once a mod has one that is not.
    self.screens.insert(text(0),(text(1),args.get(2).is_some_and(Value::truth),self.seconds));
    Value::Void
   },
   "Audio::StopTextureVideo"=>{self.screens.remove(&text(0));Value::Void},
   "Audio::PlaySoundtrack"=>{self.music=self.root.as_ref().and_then(|root|Music::load(root,&text(0),args.get(1).map_or(0.0,Value::float)));Value::Void},
   "Audio::SetMusicLevel"=>{if let Some(music)=&mut self.music{music.set_level(args.first().map_or(0.0,Value::float));}Value::Void},
   "Audio::StopSample"=>{self.sounds.remove(&args.first().map_or(0,Value::int));Value::Void},
   "Audio::IsPlaying"=>Value::Int(self.sounds.contains_key(&args.first().map_or(0,Value::int)) as i64),
   "Audio::UpdatePos"=>{
    if let (Some(sound),Some(at))=(self.sounds.get_mut(&args.first().map_or(0,Value::int)),args.get(1).and_then(Value::as_vector)){sound.at=Some(at);}
    Value::Void
   },
   // Scripts give the volume in hundredths.
   "Audio::SetVolume"=>{
    if let Some(sound)=self.sounds.get_mut(&args.first().map_or(0,Value::int)){sound.volume=args.get(1).map_or(100.0,Value::float)/100.0;}
    Value::Void
   },
   "Game::GetGameObjects"=>self.list(args.first(),false),
   "Game::GetActors"=>self.list(args.first(),true),
   "Game::GetGameObjectsWithPrefix"=>Value::List(Rc::new(self.things().filter(|t|t.kind&(VIRTUAL|LOOSE_FIRE|FLOOR)==0&&t.begins(&text(0))).map(|t|handle(t.id)).collect::<Vec<_>>().into())),
   "Game::GetSelectedGameObjects"=>Value::List(Rc::new(self.selected.iter().filter(|&&id|self.thing(id).is_some()).map(|&id|handle(id)).collect::<Vec<_>>().into())),
   "Game::GetNumSelectedGameObjects"=>Value::Int(self.selected.iter().filter(|&&id|self.thing(id).is_some()).count() as i64),
   _ if name.starts_with("Input::")&&name.ends_with("Pressed")=>Value::Int(self.keys.contains(&name) as i64),
   "Game::GetRealTime"=>Value::Float(self.seconds),
   "Game::SetDefaultMessageGroup"=>{self.talk.default=text(0);Value::Void},
   "Game::GetCommandPos"=>Value::vector(self.command_pos),
   "Commands::IsEnterCarPossible"=>truth(id_of(args.first()).and_then(|id|self.thing(id)).is_some_and(|thing|thing.kind==PERSON&&!thing.seated())),
   "Commands::CheckMoveConditions"=>{
    let mut to=id_of(args.get(1)).unwrap_or(0);
    // Boats keep to the water and everything on wheels off it, but for bridges.
    if let Some((id,at))=id_of(args.first()).zip(self.thing(to).filter(|to|matches!(to.kind,FLOOR|STREET)).map(|to|to.position)) {
     let kind=self.vehicle_type(id);
     let wet=self.in_water(at);
     let boat=BOATS.iter().any(|&boat|i64::from(boat)==kind);
     if self.thing(id).is_some_and(|thing|thing.kind==VEHICLE)&&self.flies(id).is_none()&&boat!=wet{to=0;}
    }
    Value::Native(Rc::from("MoveResult"),to)
   },
   "Game::HasNamePrefix"=>Value::Int(text(0).starts_with(&text(1)) as i64),
   // A key without a text stands for itself, as the game shows it.
   "Game::GetGameString"|"Lang::GetGameString"=>{
    if let Some(Value::Text(out))=args.get(1){*out.borrow_mut()=self.strings.get(&text(0).to_lowercase()).cloned().unwrap_or_else(||text(0));}
    Value::Void
   },
   "Game::CreateVehicle"|"Game::CreateObject"|"Game::CreatePerson"=>{
    let kind=match name{"Game::CreateVehicle"=>VEHICLE,"Game::CreatePerson"=>PERSON,_=>OBJECT};
    let id=self.next_id;
    let mut thing=Thing::new(id,&text(1),&text(0),kind,[0.0;3]);
    // A new vehicle of the game has its blue lights on: AUBPlus ends its set-up of each with the command that toggles them.
    thing.blue=kind==VEHICLE;
    // The wrecks of a crash are made this way and towed without a script ever parking them; the services' vehicles must not be.
    thing.parking=kind==VEHICLE&&CIVIL_CARS.contains(&self.prototype(&text(0)).kind);
    self.add(thing);
    self.changes.push(Change::Created(id));
    self.divide(id);
    handle(id)
   },
   "Game::CreateAreaLightsAroundTrigger"=>{
    let (outline,apart)=(self.triggers.iter().find(|trigger|trigger.area.name.eq_ignore_ascii_case(&text(0))).map(|trigger|trigger.area.points.clone()),args.get(2).map_or(0.0,Value::float));
    // shortcut: that the strips of light lie along the edge is a guess from their shape.
    for ([x,y],way) in outline.map_or(Vec::new(),|outline|around(&outline,apart)) {
     let (id,z)=(self.next_id,self.floor_height(x,y).unwrap_or(0.0));
     let mut light=Thing::new(id,&text(1),AREA_LIGHT,OBJECT,[x,y,z]);
     let (sin,cos)=way.sin_cos();
     light.rotation=[cos,-sin,0.0,sin,cos,0.0,0.0,0.0,1.0];
     self.add(light);
     self.changes.push(Change::Created(id));
    }
    Value::Void
   },
   "Game::RemoveGameObject"=>{
    if let Some(thing)=id_of(args.first()).and_then(|gone|self.thing_mut(gone)){
     thing.gone=true;
     let gone=thing.id;
     self.changes.push(Change::Deleted(gone));
    }
    Value::Void
   },
   // shortcut: whether there is one takes reading the prototype of every object; the target of the command is checked anyway.
   "Game::ExistsObjectWithFlagSet"|"Game::ExistsNormalObjectWithFlagSet"=>Value::Int(1),
   "Game::GetNrObjectsWithFlagSet"=>{
    let (flag,all)=(args.first().map_or(0,Value::int),self.things().map(|thing|thing.id).collect::<Vec<_>>());
    Value::Int(all.into_iter().filter(|&id|self.marked(id,flag)).count() as i64)
   },
   "Game::ExistsEmptyFGRR_RL"=>truth(self.empty_one(BULLDOZER)),
   "Game::ExistsFreeFMB"=>truth(self.empty_one(BOAT)),
   "Game::ExistsFreeTFMB"=>truth(self.empty_one(BOAT_TRUCK)),
   // shortcut: a stage counts as free whoever stands at it; look for that once two trucks want the same one.
   "Game::ExistsFreeLandingStage"=>{let truck=args.first().is_some_and(Value::truth);truth(self.stages().any(|landing|landing.truck==truck))},
   "Game::ExistsEmptyFGRR_TRL"=>truth(self.empty_one(BULLDOZER_TRUCK)),
   "Game::ExistsCarWithEnclosedPerson"=>truth(self.things().filter(|thing|thing.kind==VEHICLE&&!thing.traps.is_empty()).any(|thing|self.trapped(thing.id).is_some())),
   "Game::ExistsInstalledJumppad"|"Game::ExistsInstalledRoadblock"=>{
    let what=if name=="Game::ExistsInstalledJumppad"{HAS_CUSHION}else{HAS_ROADBLOCK};
    let all:Vec<u64>=self.things().filter(|thing|thing.kind==OBJECT&&!thing.hidden).map(|thing|thing.id).collect();
    truth(all.into_iter().any(|id|self.marked(id,what)))
   },
   "Game::FindFreePosition"|"Game::FindAvailablePosition"=>{
    let spot=id_of(args.first()).zip(args.get(1).and_then(Value::as_vector)).and_then(|(person,at)|self.free_spot(person,at,args.get(2).map_or(0.0,Value::float)));
    if let (Some(Value::List(out)),Some(spot))=(args.get(1),spot){for (slot,number) in out.borrow_mut().iter_mut().zip(spot){*slot=Value::Float(number);}}
    Value::Int(spot.is_some() as i64)
   },
   "Math::RotateVector"=>{
    if let (Some(Value::List(turn)),[x,y,z])=(args.get(3),&args.iter().take(3).map(Value::float).collect::<Vec<f64>>()[..]) {
     let turn:Vec<f64>=turn.borrow().iter().map(Value::float).collect();
     if turn.len()==9{self.handed=Some((0..3).map(|i|Value::Float(turn[3*i]*x+turn[3*i+1]*y+turn[3*i+2]*z)).collect());}
    }
    Value::Void
   },
   // shortcut: only the turn about the vertical axis is taken, which is all scripts ask for when they park vehicles; pitch and roll are ignored.
   "Math::EulerToMatrix"=>{
    let (sin,cos)=args.first().map_or(0.0,Value::float).to_radians().sin_cos();
    if let Some(Value::List(out))=args.get(3) {
     for (slot,number) in out.borrow_mut().iter_mut().zip([cos,-sin,0.0,sin,cos,0.0,0.0,0.0,1.0]){*slot=Value::Float(number);}
    }
    Value::Void
   },
   // shortcut: a * b is taken; which side the game puts first shows only with two turns about different axes.
   "Math::MultiplyMatrices"=>{
    if let (Some(Value::List(a)),Some(Value::List(b)))=(args.first(),args.get(1)) {
     let [a_,b_]=[a,b].map(|m|m.borrow().iter().map(Value::float).collect::<Vec<_>>());
     if a_.len()==9&&b_.len()==9 {
      for (i,slot) in a.borrow_mut().iter_mut().enumerate(){*slot=Value::Float((0..3).map(|k|a_[i/3*3+k]*b_[k*3+i%3]).sum());}
     }
    }
    Value::Void
   },
   // The point comes as a vector or as three numbers. The game's own scripts look at the height themselves to tell a bridge
   // from the water under it, so the height does not count here. At a landing stage it does: a quay is built over the water.
   // The switch behind a vector is taken to ask for the height after all: with `false` the helicopter of mission 8 lifts
   // people off roofs in the flood.
   "Game::IsWater"|"Game::IsSubmergible"=>{
    let at=args.first().and_then(Value::as_vector).unwrap_or_else(||std::array::from_fn(|i|args.get(i).map_or(0.0,Value::float)));
    let above=args.first().and_then(Value::as_vector).is_some()&&args.get(1).is_some_and(|switch|!switch.truth())&&self.waters().any(|water|water.covers([at[0] as f32,at[1] as f32])&&water.points.first().is_some_and(|p|at[2]>f64::from(p[2])+STEP/2.0));
    truth(if name=="Game::IsWater"{self.is_water(at)&&!above&&!self.quay(at)}else{self.dive_area(at).is_some()})
   },
   "Game::ExistsDiveArea"=>truth(self.areas.iter().any(|area|area.terrain==DIVING)),
   "Game::ExistsPickableAnimal"=>{
    let dead:Vec<u64>=self.things().filter(|thing|thing.kind==PERSON&&thing.role==ANIMAL&&thing.dead&&!thing.hidden).map(|thing|thing.id).collect();
    truth(dead.into_iter().any(|id|self.marked(id,PULLABLE)))
   },
   _ if name.strip_prefix("Game::").is_some_and(|name|exists::question(name).is_some())=>{let what=exists::question(&name[6..])?;truth(self.exists(what))},
   "Game::ExistsFreeRescueDog"=>truth(self.stray_dog([0.0;3]).is_some()),
   "Game::IsHomicideEventRunning"=>truth(!self.freeplay.murdered.is_empty()),
   "Game::ExistsDrowningPerson"=>truth(self.count("drowning")>0),
   "Game::CollectObstaclesOnVirtualObject"|"Game::CollectObstaclesOnTrigger"=>{
    if let Some(Value::List(out))=args.get(1) {
     let kinds=args.get(2).map_or(!0,Value::int);
     // What is hidden stands in nobody's way: mission 13 keeps replacements in the area it lets fall. Who sits in a vehicle
     // is in there: mission 19 looks into the vehicles itself and takes any other driver for somebody left in the tunnel.
     let found:Vec<Value>=self.things().filter(|t|!t.hidden&&!t.seated()&&t.kind&kinds&!(VIRTUAL|LOOSE_FIRE|FLOOR)!=0&&(if name.ends_with("Trigger"){self.trips(&text(0),t.position)}else{self.within(&text(0),t.position)})).map(|t|handle(t.id)).collect();
     out.borrow_mut().extend(found);
    }
    Value::Void
   },
   "Game::ExecuteCommand"=>{
    if let Some(caller)=id_of(args.get(1)){self.push(caller,INSERT,Action::Execute{command:text(0),target:id_of(args.get(2)).unwrap_or(0),child:0});}
    Value::Void
   },
   _=>return self.more_of_game(name,args).or_else(||self.window(name,args)),
  })
 }

 fn method(&mut self,id:u64,name:&str,args:&[Value])->Option<Value>{
  let text=|i:usize|args.get(i).map(Value::to_text).unwrap_or_default();
  let order=args.first().map_or(1,Value::int);
  let flag=args.first().map_or(0,Value::int);
  // The ground under a click has a type and a place, but scripts tell it from things by its not being valid.
  if name=="IsValid"{return Some(truth(self.thing(id).is_some()&&self.floor!=Some(id)));}
  // Missions go on asking where somebody is, in which car and whether arrested, after he has been driven off the map:
  // he is as he left.
  if self.thing(id).is_none() {
   let left=self.by_id.get(&id).map(|&at|&self.things[at]);
   let number=|other:Option<u64>|Some(Value::Int(other.map_or(-1,|other|other as i64)));
   match name {
    "GetPosition"=>return Some(Value::vector(left.map_or([0.0;3],|thing|thing.position))),
    "GetEnteredCarID"=>return number(left.and_then(|thing|thing.inside)),
    "GetEnteredHouseID"=>return number(left.and_then(|thing|thing.house)),
    "IsArrested"=>return Some(truth(left.is_some_and(|thing|thing.arrested))),
    _=>if name.starts_with("Get")&&name.ends_with("ID"){return number(None);},
   }
  }
  // `SetRotation` takes the nine numbers of a matrix, or a thing to stand like.
  let like=id_of(args.first()).and_then(|other|self.thing(other)).map(|other|other.rotation);
  let other=id_of(args.first());
  match (name,other) {
   ("AddPassenger",Some(person))=>{self.board(person,id,true);return Some(Value::Void);},
   ("RemovePassenger",Some(person))=>{self.board(person,id,false);return Some(Value::Void);},
   ("GetNumPassengers",_)=>return Some(Value::Int(self.riders(id).len() as i64)),
   ("GetPassengers",_)=>return Some(Value::List(Rc::new(self.riders(id).into_iter().map(handle).collect::<Vec<_>>().into()))),
   ("AddTransport",Some(person))=>{self.transport(person,Some(id));return Some(Value::Void);},
   ("RemoveTransport",Some(person))=>{self.transport(person,None);return Some(Value::Void);},
   ("GetNumTransported",_)=>return Some(Value::Int(self.patients(id).len() as i64)),
   ("GetSquadPersonsInside"|"GetNonSquadPersonsInside"|"NumSquadPersonsInside"|"NumNonSquadPersonsInside",_)=>{
    let squad=!name.contains("Non");
    let inside:Vec<Value>=self.things().filter(|t|t.kind==PERSON&&t.house==Some(id)&&(t.role==SQUAD)==squad).map(|t|handle(t.id)).collect();
    return Some(if name.starts_with("Num"){Value::Int(inside.len() as i64)}else{Value::List(Rc::new(inside.into()))});
   },
   ("HasGroundEntrance"|"IsInHouseWithGroundEntrance",_)=>{
    let house=if name=="HasGroundEntrance"{Some(id)}else{self.thing(id)?.house};
    return Some(truth(house.is_some_and(|house|self.ground_entrance(house))));
   },
   ("IsLocked",_)=>return Some(truth(self.marked(id,LOCKED))),
   // shortcut: whichever door is meant, the way in opens; tell them apart once a script opens one between rooms.
   ("OpenDoor",_) if self.thing(id)?.kind==OPEN_HOUSE=>{self.break_open(id);return Some(Value::Void);},
   ("GetTransports",_)=>return Some(Value::List(Rc::new(self.patients(id).into_iter().map(handle).collect::<Vec<_>>().into()))),
   // A stretcher team in a vehicle still carries the patient that lies there: AUBPlus tells by it which crew the hospital relieves.
   ("GetCarriedObjects",_)=>return Some(Value::List(Rc::new(self.cargo(id).map(handle).into_iter().collect::<Vec<_>>().into()))),
   ("CanBeTaken"|"CanBeDropped",_)=>{
    let to=args.first().and_then(Value::as_vector).or_else(||self.thing(other?).map(|other|other.position))?;
    return Some(truth(self.in_reach(id,to)));
   },
   // shortcut: a point on the straight way there, whatever stands on it; look for a free one once cranes get stuck.
   ("FindReachablePosition",_)=>{
    let (from,to)=(self.thing(id)?.position,self.thing(other?)?.position);
    let away=(from[0]-to[0]).hypot(from[1]-to[1]);
    let part=(0.7*CRANE.0/away.max(1.0)).min(1.0);
    self.handed=Some(vec![Value::Void,Value::vector([to[0]+(from[0]-to[0])*part,to[1]+(from[1]-to[1])*part,to[2]])]);
    return Some(truth(true));
   },
   ("CheckUnloadPossible",_)=>{
    let to=args.get(1).and_then(Value::as_vector)?;
    let load=self.cargo(id);
    return Some(truth(!self.things().any(|thing|thing.kind&(VEHICLE|OBJECT)!=0&&thing.id!=id&&Some(thing.id)!=load&&thing.visible()
     &&(thing.position[0]-to[0]).hypot(thing.position[1]-to[1])<radius(thing.kind))));
   },
   ("GetTargetPoint",_) if args.get(1).map(Value::int)==Some(UNLOAD_POINT)=>return self.unload_point(id).map(Value::vector),
   ("GetTargetPoint",_) if args.get(1).map(Value::int)==Some(BASKET_BASE)=>return self.basket_base(id).map(Value::vector),
   ("GetTargetPoint",_) if args.get(1).map(Value::int)==Some(WINDOW_PARKING)=>{
    let [x,y,z]=self.entrance(id,true,LADDER.0)?;
    return Some(Value::vector([x,y,self.floor_height(x,y).unwrap_or(z)]));
   },
   // shortcut: a house has one door scripts can ask for; number them once a script tells two of them apart.
   ("GetEntranceDoorID",_)=>{
    let prototype=self.thing(id)?.prototype.clone();
    return Some(Value::Int(i64::from(!self.prototype(&prototype).doors.is_empty())));
   },
   ("GetEnteredHouseEntrancePosition",_)=>{
    let house=self.thing(id)?.house?;
    return self.entrance(house,args.first().is_none_or(Value::truth),THRESHOLD).map(Value::vector);
   },
   ("GetEnteredCarTargetID",_)=>{
    let house=self.thing(id)?.inside.and_then(|vehicle|self.thing(vehicle)?.ladder?.house);
    return Some(Value::Int(house.map_or(-1,|house|house as i64)));
   },
   ("IsBasketEmpty",_)=>return Some(truth(self.in_basket(id).is_none())),
   ("CanUseDLKCannon",_)=>return Some(truth(self.at_cannon(id))),
   ("CanStopUseDLKCannon",_)=>{
    let raised=self.at_cannon(id)&&self.thing(id)?.inside.and_then(|ladder|self.thing(ladder)?.ladder).is_some_and(|stand|stand.house.is_none()&&stand.up>0.0);
    return Some(truth(raised||self.sprays(id)));
   },
   ("IsCannonInUse",_)=>return Some(truth(self.in_basket(id).is_some_and(|person|self.sprays(person)))),
   // The house it stands at is in reach whatever its size.
   ("CheckDLKExtinguishDistance",Some(target))=>{
    let ladder=self.thing(self.thing(id)?.inside?)?;
    return Some(truth(ladder.ladder?.house==Some(target)||distance(ladder.position,self.thing(target)?.position)<=SPOUT.2));
   },
   ("PushActionTurnBase",_)=>{self.push(id,args.first().map_or(NEW_LIST,Value::int),Action::Swing(id_of(args.get(1))?));return Some(Value::Void);},
   ("PushActionCannonExtinguish",_)=>{
    let target=id_of(args.get(1))?;
    self.fight(id,args.first().map_or(NEW_LIST,Value::int),target,args.get(2).map_or(0.0,Value::float),args.get(3).is_some_and(Value::truth));
    return Some(Value::Void);
   },
   ("PushActionStopUseCannon",_)=>{
    self.push(id,args.first().map_or(NEW_LIST,Value::int),Action::Wait(0.0));
    if let Some(ladder)=self.thing(id)?.inside{self.lower(ladder);}
    return Some(Value::Void);
   },
   ("CanLeaveDLK",_)=>return Some(truth(self.landing(id).is_some())),
   ("CanEnterHouseFromDLK",Some(house))=>return Some(truth(self.landing(id)==Some(Some(house)))),
   ("PushActionEnterHouse",_) if self.landing(id).flatten().is_some_and(|house|id_of(args.get(1))==Some(house))=>{self.push(id,args.first().map_or(NEW_LIST,Value::int),Action::Dismount(None));return Some(Value::Void);},
   ("GetBridgeInstallPoint",_)=>{
    let at:Vec<f64>=args.iter().take(3).map(Value::float).collect();
    let &[x,y,z]=at.as_slice() else{return None};
    let near=|span:&&Span|{let [along,across]=span.offset([x,y,z]);along.abs()<=f64::from(span.place.half[0])+PONTOON.3&&across.abs()<=f64::from(span.place.half[1])+PONTOON.3};
    return Some(Value::Int(self.spans.iter().filter(|span|!span.done()).find(near).map_or(-1,|span|i64::from(span.place.id))));
   },
   ("IsFGRBEmpty",_)=>return Some(truth(self.laid_by(id))),
   ("PushActionMove",_) if args.get(2).map(Value::int)==Some(SLIP)=>{
    let stage=args.get(1)?.int();
    let landing=self.landings.iter().find(|landing|i64::from(landing.id)==stage)?;
    let (to,inland)=(self.off_landing(landing,-BERTH.0),self.off_landing(landing,-3.0));
    self.push(id,args.first().map_or(NEW_LIST,Value::int),Action::Move{to,going:false});
    // It backs up to the water.
    self.push(id,APPEND,Action::Turn(inland,0));
    return Some(Value::Void);
   },
   ("PushActionMove",_) if args.get(2).map(Value::int)==Some(BANK)=>{
    let (at,place)=(self.thing(id)?.position,args.get(1)?.int());
    let span=self.spans.iter().find(|span|i64::from(span.place.id)==place)?;
    let end=(f64::from(span.place.half[0])+PONTOON.4).copysign(span.offset(at)[0]);
    let to=span.spot(end);
    self.push(id,args.first().map_or(NEW_LIST,Value::int),Action::Move{to,going:false});
    return Some(Value::Void);
   },
   ("StartPhysicsEvent",_)=>{
    self.watched.push((id,self.seconds+args.first().map_or(0.0,Value::float)*PHYSICS.0));
    return Some(Value::Void);
   },
   ("PushActionInstall",_)=>{
    let place=args.get(1).map_or(-1,Value::int);
    if let Some(span)=self.spans.iter().find(|span|i64::from(span.place.id)==place) {
     let place=span.place.id;
     self.push(id,args.first().map_or(NEW_LIST,Value::int),Action::Bridge(place));
     return Some(Value::Void);
    }
    let house=id_of(args.get(1)).filter(|&house|self.thing(house).is_some_and(|house|house.kind==OPEN_HOUSE));
    self.push(id,args.first().map_or(NEW_LIST,Value::int),Action::Install(house));
    return Some(Value::Void);
   },
   ("PushActionEnterBasket",_)=>{self.push(id,args.first().map_or(NEW_LIST,Value::int),Action::Mount(id_of(args.get(1))?));return Some(Value::Void);},
   ("PushActionBasketDown",_) if self.thing(id).is_some_and(|thing|thing.basket)=>{
    let to=args.get(1).and_then(Value::as_vector);
    self.push_asked(id,args.first().map_or(NEW_LIST,Value::int),"EActionBasketDown",0,0.0,Action::Dismount(to));
    return Some(Value::Void);
   },
   ("IsVictim",_)=>return Some(truth(self.freeplay.murdered.contains(&id))),
   // shortcut: of persons the scripts only ask this to tell a dog; read the poses once one asks for more.
   ("HasAnimation",_) if self.rescue_dog(id)=>return Some(truth(args.first()?.to_text().eq_ignore_ascii_case(BARKING))),
   ("HasAnimation",_)=>{
    let (root,prototype)=(self.root.as_ref()?,&self.thing(id)?.prototype);
    return Some(truth(assets::load_animation(root,prototype,&args.first()?.to_text()).is_ok_and(|found|found.is_some())));
   },
   ("IsCarryingObjects",_)=>return Some(truth(self.cargo(id).is_some())),
   ("HasVehicleUploaded",_)=>return Some(truth(self.cargo(id).and_then(|load|self.thing(load)).is_some_and(|load|load.kind==VEHICLE))),
   // The shovel goes down and up again within the animations that fill and empty it, so between actions it is always up.
   ("IsBucketUp",_)=>return Some(truth(true)),
   ("PushActionMoveBucket",_)=>return Some(Value::Void),
   ("PushActionDrop",_)=>{self.push(id,args.first().map_or(NEW_LIST,Value::int),Action::Shovel(None,SHOVELING));return Some(Value::Void);},
   ("PushActionPickUp",_) if self.vehicle_type(id)==BULLDOZER=>{
    if let Some(what)=id_of(args.get(1)){self.push(id,args.first().map_or(NEW_LIST,Value::int),Action::Shovel(Some(what),SHOVELING));}
    return Some(Value::Void);
   },
   ("IsCarryingAnything",_) if self.cargo(id).is_some()=>return Some(truth(true)),
   ("IsCarryingAnything"|"IsCarryingPerson",_)=>{
    let thing=self.thing(id)?;
    let (carries,inside,prototype)=(thing.carries.is_some(),thing.inside,thing.prototype.clone());
    let loaded=inside.is_some_and(|vehicle|!self.patients(vehicle).is_empty())&&self.prototype(&prototype).other.is_some();
    return Some(truth(carries||loaded));
   },
   ("Distance"|"DistanceXY",_)=>{
    let from=self.thing(id)?.position;
    let to=other.and_then(|other|self.thing(other)).map_or(std::array::from_fn(|i|args.get(i).map_or(0.0,Value::float)),|other|other.position);
    return Some(Value::Float((0..if name=="Distance"{3}else{2}).map(|i|(from[i]-to[i]).powi(2)).sum::<f64>().sqrt()));
   },
   // From edge to edge, each thing a circle around its model; less than nothing where they overlap.
   ("GetBoundingRadiusDistXYToObject",_)=>{
    let (from,to)=(self.thing(id)?.position,self.thing(other?)?.position);
    return Some(Value::Float((from[0]-to[0]).hypot(from[1]-to[1])-self.radius(id)-self.radius(other?)));
   },
   ("Explode",_)=>{
    let places=self.fire_places(id);
    let thing=self.thing_mut(id)?;
    // What holds something that explodes blows up when that is lit.
    let mut whole=true;
    for (_,(fire,_)) in thing.fires.iter_mut().zip(&places).enumerate().filter(|(number,(_,place))|place.material.explodes&&!thing.quiet.contains(number)){(fire.0,whole)=(true,false);}
    thing.blast=whole;
    return Some(Value::Void);
   },
   ("GetBurningStatus",_)=>return Some(Value::Int(self.thing(id)?.burnt)),
   // shortcut: a vehicle damaged by a script does not blow up before the next shot or fire at it; have `step` look at it once a script kills one that way.
   ("Damage",_)=>{self.thing_mut(id)?.health-=args.first().map_or(0.0,Value::float);return Some(Value::Void);},
   ("IsAnimationFinished",_)=>{
    let thing=self.thing(id)?;
    let (since,key)=(thing.posed,(thing.prototype.clone(),thing.animation().to_string()));
    if !self.lengths.contains_key(&key) {
     let length=self.root.as_ref().and_then(|root|assets::load_animation(root,&key.0,&key.1).ok().flatten()).map_or(0.0,|(_,frames)|em4_formats::v3o_mesh::duration(&frames));
     self.lengths.insert(key.clone(),length.into());
    }
    return Some(truth(self.seconds-since>=self.lengths[&key]));
   },
   ("IsDestroyed",_)=>return Some(truth(self.thing(id)?.burnt==BURNT)),
   ("Burn"|"StopBurning"|"IsBurning"|"IsBurningInside"|"IsBurningOutside"|"GetNumFireChilds"|"GetNumActiveFireChilds"|"GetFireChild",_)=>{
    let places=self.fire_places(id);
    let now=self.seconds;
    let thing=self.thing_mut(id)?;
    if name=="Burn"&&!thing.burning(){thing.effect=Some(now);}
    return Some(match name {
     "Burn"=>{for (_,(fire,place)) in thing.fires.iter_mut().zip(&places).enumerate().filter(|(number,_)|!thing.quiet.contains(number)){light(fire,&place.material);}Value::Void},
     "GetNumActiveFireChilds"=>Value::Int((0..places.len()).filter(|number|!thing.quiet.contains(number)).count() as i64),
     "StopBurning"=>{for fire in &mut thing.fires{fire.0=false;}Value::Void},
     "IsBurning"=>truth(thing.burning()),
     "IsBurningInside"|"IsBurningOutside"=>truth(thing.fires.iter().zip(&places).any(|(fire,place)|fire.0&&place.inside==(name=="IsBurningInside"))),
     // Scripts ask for a place by its name or by its number.
     "GetFireChild"=>match args.first() {
      Some(Value::Text(_))=>places.iter().position(|place|place.name.eq_ignore_ascii_case(&text(0))),
      Some(number)=>usize::try_from(number.int()).ok().filter(|&index|index<places.len()),
      None=>None,
     }.map_or(Value::Void,|index|Value::Native(Rc::from("Fire"),id*FIRES+index as u64)),
     _=>Value::Int(places.len() as i64),
    });
   },
   ("GetRotation",_)=>{self.handed=Some(self.thing(id)?.rotation.map(Value::Float).to_vec());return Some(Value::Void);},
   _=>{},
  }
  // Scripts tell by its parts what a thing is and carries. AUBPlus switches a part on and then asks whether
  // the thing has it, so a part the prototype lacks stays missing, and one switched off counts as missing too.
  if name=="IsChildEnabled"||name=="HasChild" {
   let thing=self.thing(id)?;
   let (switched,prototype)=(thing.children.get(&text(0).to_lowercase()).copied(),thing.prototype.clone());
   let has=self.prototype(&prototype).parts.iter().any(|(part,_)|part.eq_ignore_ascii_case(&text(0)));
   return Some(truth(has&&switched.unwrap_or(true)));
  }
  if name=="IsInsideVirtualObject" {
   let at=args.first()?.as_vector()?;
   return Some(truth(self.areas.iter().any(|area|u64::from(area.id)==id&&area.contains(at.map(|v|v as f32)))));
  }
  // shortcut: a thing counts as in an area once its middle is; take its box when a long vehicle has to touch one.
  if name=="IsCollidingWithVirtualObject"{return Some(truth(self.within(&text(0),self.thing(id)?.position)));}
  if name=="IsCollidingWithTrigger"{return Some(truth(self.trips(&text(0),self.thing(id)?.position)));}
  // Where a part of a thing is on the map; a part it does not have is where the thing is.
  if name=="GetChildPosition" {
   let thing=self.thing(id)?;
   let (place,turn,prototype)=(thing.position,thing.rotation,thing.prototype.clone());
   let part=self.prototype(&prototype).parts.iter().find(|(part,_)|part.eq_ignore_ascii_case(&text(0))).map_or([0.0;3],|&(_,at)|at);
   return Some(Value::vector(world(place,&turn,part)));
  }
  // Scripts know prototypes by the name in the file ("Garage 02 a"); the file's own name stands in where there is none.
  // A thing a script has put somewhere stands on the ground there.
  if name=="UpdatePlacement" {
   let (at,free)=self.thing(id).map(|thing|(thing.position,thing.free))?;
   if let (false,Some(z))=(free,self.floor_height(at[0],at[1])){self.thing_mut(id)?.position[2]=z;}
   return Some(Value::Void);
  }
  if name=="GetGender" {
   let prototype=self.thing(id)?.prototype.clone();
   return Some(Value::Int(self.prototype(&prototype).gender));
  }
  if name=="GetPrototypeName" {
   let prototype=self.thing(id)?.prototype.clone();
   if let Some(name)=self.prototype(&prototype).name.clone(){return Some(Value::text(&name));}
  }
  if name=="HasParticleEffectEnded" {
   let (prototype,started)=self.thing(id).map(|thing|(thing.prototype.clone(),thing.effect))?;
   let lasts=self.prototype(&prototype).lasts;
   return Some(truth(started.is_none_or(|started|lasts.is_some_and(|lasts|self.seconds-started>lasts))));
  }
  if name=="GetResistance" {
   let person=self.thing(id)?;
   return Some(Value::Float(self.withstood(person,flag)));
  }
  // Scripts only take a person out of somebody's arms this way.
  if name=="Carried" {
   if let Some(carrier)=self.thing(id)?.carrier.filter(|_|flag==0){self.unload(carrier);}
   return Some(Value::Void);
  }
  if name=="ExposeContamination"{self.expose(id,flag);return Some(Value::Void);}
  // Who has nobody with him rides there like anywhere else.
  if name=="CanEnterDekonP"{let both=self.with_burden(id);return Some(truth(both.len()==1||both.iter().any(|&one|self.thing(one).is_some_and(|p|!p.tainted.is_empty()))));}
  if let Some(held)=match name{"IsCarryingContaminatedPerson"=>Some(self.thing(id)?.carries),"IsLinkedWithContaminatedPerson"=>Some(self.thing(id)?.leads),_=>None} {
   return Some(truth(held.and_then(|held|self.thing(held)).is_some_and(|held|!held.tainted.is_empty())));
  }
  if name=="Hurt" {
   self.harm(id,flag,args.get(1).map_or(0.0,Value::float),1.0);
   return Some(Value::Void);
  }
  // What a vehicle carries from the start is a flag of its prototype, until a script takes it away.
  if name=="IsFlagSet"&&([TRANSPORTABLE,RECOVERABLE,SHOVELABLE,CUTTABLE,PULLABLE,TRAPPED,ACCESSIBLE,LOCKED,SHOOTABLE,FLOTSAM].contains(&flag)||CARRIED.iter().any(|carried|carried.1==flag)) {
   self.thing(id)?;
   return Some(truth(self.marked(id,flag)));
  }
  if name=="IsFlagSet"&&flag==ENCLOSING{return Some(truth(self.thing(id)?.flags.get(&flag).copied().unwrap_or_else(||self.trapped(id).is_some())));}
  if name=="HasEnclosedPerson"||name=="HasBlockedPerson"{return Some(truth(self.trapped(id).is_some()));}
  match name {
   "HasEngineerOnBoard"=>return Some(truth(self.engineer(id).is_some())),
   // The stage a vehicle is at, or the one somebody clicked on. The place on it is handed back.
   "IsInLandingStage"|"FindLandingStage"=>{
    let at=if name=="IsInLandingStage"{self.thing(id)?.position}else{args.get(1).and_then(Value::as_vector)?};
    let Some((stage,place))=self.landing_stage(at,Some(args.first().is_some_and(Value::truth)),args.get(2).map_or(0.0,Value::float)) else{return Some(Value::Int(-1))};
    self.handed=Some(vec![Value::Void,Value::vector(place)]);
    return Some(Value::Int(stage.into()));
   },
   "FindLandingStageFMB"=>{
    let found=self.landing_stage(args.first().and_then(Value::as_vector)?,None,args.get(1).map_or(0.0,Value::float));
    if let Some((_,place))=found{self.handed=Some(vec![Value::vector(place)]);}
    return Some(truth(found.is_some()));
   },
   "HasBoatUploaded"=>return Some(truth(self.cargo(id).is_some_and(|load|self.vehicle_type(load)==BOAT))),
   "PushActionEmptyBoat"=>{self.push(id,args.first().map_or(NEW_LIST,Value::int),Action::Ashore);return Some(Value::Void);},
   "HasTransportOnStretcher"=>return Some(truth(self.stretched(id).is_some())),
   "GetFollowTarget"=>return Some(match self.thing(id)?.actions.front(){Some(&Action::Fly{after:Some(target),..})=>handle(target),_=>Value::Void}),
   // One stands in shallow water: AUBPlus has a car in a pond cut open there, which nobody could do to one inside water.
   "IsInsideWater"=>{
    let (at,wet)=self.thing(id).map(|thing|(thing.position,thing.wet))?;
    return Some(truth(self.in_water(at)&&wet.unwrap_or_else(||self.areas.iter().any(|area|floods(area)&&spans(area,at)))));
   },
   "SetInsideWater"=>{self.thing_mut(id)?.wet=Some(args.first().is_some_and(Value::truth));return Some(Value::Void);},
   "IsValidEngineerDropPosition"=>return Some(truth(args.get(1).and_then(Value::as_vector).is_some_and(|at|!self.is_water(at)))),
   // The direction it hands out is the one it has, so a landing helicopter need not turn.
   "GetValidLandingAngle"=>{
    let at=args.get(1).and_then(Value::as_vector)?;
    let blocked=self.is_water(at)||self.things().any(|thing|thing.id!=id&&!thing.hidden&&matches!(thing.kind,VEHICLE|HOUSE|OPEN_HOUSE)&&thing.aloft.is_none()&&(thing.position[0]-at[0]).hypot(thing.position[1]-at[1])<LANDING);
    let slope=[[1.0,0.0],[-1.0,0.0],[0.0,1.0],[0.0,-1.0]].iter().filter_map(|way|self.floor_height(at[0]+way[0]*LANDING/2.0,at[1]+way[1]*LANDING/2.0))
     .fold((f64::MAX,f64::MIN),|(low,high),z|(low.min(z),high.max(z)));
    let turn=self.thing(id)?.rotation;
    return Some(Value::Float(if blocked||slope.1-slope.0>STEP/2.0{-1.0}else{turn[3].atan2(turn[0]).rem_euclid(std::f64::consts::TAU)}));
   },
   // It goes to a place, given as a vector or as three numbers, or along a path at the height of that.
   // shortcut: the points a script picks of a path are not looked at, it flies all of it; read them once a scene needs a part.
   "PushActionFlyTo"=>{
    let order=args.first()?.int();
    if let Some(path)=args.get(1).and_then(|to|match to.plain(){Value::Native(kind,path) if &*kind=="Path"=>Some(path),_=>None}) {
     let points=self.paths.get(path as usize)?.1.clone();
     for (i,to) in points.into_iter().enumerate(){self.push(id,if i==0{order}else{APPEND},Action::Fly{to,land:false,turn:None,pace:0.0,exact:true,after:None});}
     return Some(Value::Void);
    }
    let (to,rest)=match args.get(1)?.as_vector(){Some(to)=>(to,2),None=>([1,2,3].map(|i|args.get(i).map_or(0.0,Value::float)),4)};
    let turn=args.get(rest+1).map(Value::float).filter(|&turn|turn>=0.0);
    self.push(id,order,Action::Fly{to,land:args.get(rest).is_some_and(Value::truth),turn,pace:0.0,exact:false,after:None});
    return Some(Value::Void);
   },
   "PushActionHeliFollow"=>{
    if let Some(target)=id_of(args.get(1)){self.push(id,args.first()?.int(),Action::Fly{to:[0.0;3],land:false,turn:None,pace:0.0,exact:false,after:Some(target)});}
    return Some(Value::Void);
   },
   "PushActionLiftWithRope"|"PushActionEvacuatePerson"=>{
    let stretcher=name=="PushActionLiftWithRope";
    if let Some(person)=id_of(args.get(1)) {
     self.push_asked(id,args.first()?.int(),if stretcher{"EActionLiftWithRope"}else{"EActionEvacuatePerson"},person,0.0,Action::Winch{person,stretcher,left:FLIGHT.5});
    }
    return Some(Value::Void);
   },
   "PushActionLetDownEngineer"=>{self.push(id,args.first()?.int(),Action::LetDown{engineer:None,left:FLIGHT.5});return Some(Value::Void);},
   "PushActionUnfastenPerson"=>{self.push(id,args.first()?.int(),Action::Unfasten);return Some(Value::Void);},
   _=>{},
  }
  if name=="GetFreePassengers"||name=="GetFreeTransports" {
   let (prototype,places)=self.thing(id).map(|thing|(thing.prototype.clone(),thing.places))?;
   let (passengers,transports)={let seats=self.prototype(&prototype);(places[0].unwrap_or(seats.passengers),places[1].unwrap_or(seats.transports))};
   return Some(Value::Int(if name=="GetFreeTransports"{transports-self.patients(id).iter().filter(|&&patient|self.stretched(id)!=Some(patient)).count() as i64}else{passengers-self.riders(id).len() as i64}.max(0)));
  }
  // A sample goes with the thing it is attached to, and stays where the thing was when it is let go.
  if name=="AttachSound"||name=="UnattachSound" {
   let place=self.thing(id)?.position;
   if let Some(sound)=self.sounds.get_mut(&args.first().map_or(0,Value::int)) {
    if name=="AttachSound"{sound.follows=Some(id);}else{sound.follows=None;sound.at=Some(place);}
   }
   return Some(Value::Void);
  }
  if name=="IsParamedicTeam" {
   let prototype=self.thing(id)?.prototype.clone();
   return Some(truth(self.prototype(&prototype).other.is_some()));
  }
  if name=="IsBeingHealed"||name=="IsHealing" {
   return Some(truth(self.things().any(|t|matches!(t.actions.front(),Some(&Action::Heal{patient,..}) if patient==id))));
  }
  if name=="IsSquadInRange" {
   let (at,range)=(self.thing(id)?.position,args.first().map_or(0.0,Value::float));
   return Some(truth(self.things().any(|thing|thing.id!=id&&matches!(thing.kind,PERSON|VEHICLE)&&!thing.hidden&&!thing.seated()&&self.side(thing)==SQUAD&&(thing.position[0]-at[0]).hypot(thing.position[1]-at[1])<=range)));
  }
  if name=="IsCarWithPrefixInRange" {
   let (at,range,prefix)=(self.thing(id)?.position,args.first().map_or(0.0,Value::float),text(1));
   let far=|car:&Thing|(car.position[0]-at[0]).hypot(car.position[1]-at[1]);
   let car=self.things().filter(|car|car.kind==VEHICLE&&!car.hidden&&car.burnt!=BURNT&&car.begins(&prefix)&&far(car)<=range).min_by(|a,b|far(a).total_cmp(&far(b))).map(|car|car.id);
   self.handed=car.map(|car|vec![Value::Void,Value::Void,Value::Int(car as i64)]);
   return Some(truth(car.is_some()));
  }
  // Without a thing the question is whether it is on the screen.
  // shortcut: nothing stands in the way of what is seen; ask the walls once somebody shoots through one.
  if name=="IsInSight"&&!args.is_empty() {
   let (thing,to)=(self.thing(id)?,self.thing(id_of(args.first()).or_else(||u64::try_from(args[0].int()).ok())?)?.position);
   let turn=(to[1]-thing.position[1]).atan2(to[0]-thing.position[0])-thing.rotation[3].atan2(thing.rotation[0]);
   return Some(truth(turn.sin().atan2(turn.cos()).abs().to_degrees()<=thing.sight.unwrap_or(SIGHT)/2.0));
  }
  if name=="AddTrainWaggon" {
   let waggon=id_of(args.first())?;
   let ahead=self.thing(id)?.waggons.last().map_or(id,|&(last,..)|last);
   let (from,to)=(self.thing(waggon)?,self.thing(ahead)?.position);
   let way=[to[0]-from.position[0],to[1]-from.position[1]];
   let coupled=(waggon,way[0].hypot(way[1]),from.rotation[3].atan2(from.rotation[0])-way[1].atan2(way[0]));
   self.thing_mut(id)?.waggons.push(coupled);
   return Some(Value::Void);
  }
  if name=="SetEscapePath" {
   let path=self.paths.iter().position(|path|path.0.eq_ignore_ascii_case(&text(0)));
   self.thing_mut(id)?.escape=path;
   return Some(Value::Void);
  }
  if name=="SetObjectPath"||name=="SetStandardPath" {
   let path=match args.first().map(Value::plain) {
    Some(Value::Native(kind,path)) if &*kind=="Path"=>Some(path as usize),
    _=>self.paths.iter().position(|path|path.0.eq_ignore_ascii_case(&text(0))),
   };
   self.thing_mut(id)?.path=path.map(|path|(path,args.get(2).is_none_or(Value::truth)));
   return Some(Value::Void);
  }
  // shortcut: without a distance a guess counts as there, make it that of the game once somebody is seen to stop earlier.
  if name=="HasArrived" {
   let (at,wanted)=(self.thing(id)?.position,text(0));
   let near=args.get(1).map_or(ARRIVED,Value::float);
   let end=self.paths.iter().position(|path|path.0.eq_ignore_ascii_case(&wanted)).and_then(|path|self.right_side(path,true).pop());
   return Some(truth(end.is_some_and(|(end,right)|[end,right].iter().any(|end|(at[0]-end[0]).hypot(at[1]-end[1])<=near))));
  }
  if name=="HasObjectPath" {
   // `NULL` asks for any path.
   let (path,wanted)=(self.thing(id)?.path,text(0));
   return Some(truth(path.is_some_and(|(path,_)|wanted.is_empty()||self.paths[path].0.eq_ignore_ascii_case(&wanted))));
  }
  if name=="GetSpeed"{return Some(Value::Float(self.haste(id)/STRIDE));}
  if name=="PushActionUsePath" {
   // None at all is the speed of the path itself.
   let strides=args.get(2).filter(|_|!matches!(args.get(1),Some(Value::Native(..)))).map(Value::float).filter(|speed|*speed>0.0);
   if let Some(thing)=self.thing_mut(id){thing.strides=strides;}
   // A path is given as such with its direction, or by its name with a speed.
   let (path,forward)=match args.get(1)? {
    Value::Native(..)=>(id_of(args.get(1))? as usize,args.get(2).is_none_or(Value::truth)),
    name=>{let name=name.to_text();(self.paths.iter().position(|path|path.0.eq_ignore_ascii_case(&name))?,true)},
   };
   self.follow(id,path,forward,order);
   return Some(Value::Void);
  }
  if name=="GetEntrancePosition" {
   return self.entrance(id,args.first().is_none_or(Value::truth),args.get(1).map_or(THRESHOLD,Value::float)).map(Value::vector);
  }
  if name=="GetClosestObjectInRange" {
   let (at,range,kinds)=(self.thing(id)?.position,args.first().map_or(0.0,Value::float),args.get(1).map_or(0,Value::int));
   let nearest=self.things().filter(|t|t.id!=id&&t.kind&kinds!=0).map(|t|((t.position[0]-at[0]).hypot(t.position[1]-at[1]),t.id)).filter(|t|t.0<=range).min_by(|a,b|a.0.total_cmp(&b.0));
   return Some(handle(nearest.map_or(0,|t|t.1)));
  }
  if name=="GetObjectsInRange" {
   let (at,range,kinds)=(self.thing(id)?.position,args.first().map_or(0.0,Value::float),args.get(1).map_or(0,Value::int));
   return Some(Value::List(Rc::new(self.things().filter(|t|t.id!=id&&t.kind&kinds!=0&&(t.position[0]-at[0]).hypot(t.position[1]-at[1])<=range).map(|t|handle(t.id)).collect::<Vec<_>>().into())));
  }
  // Where it can burn has to be known by the time the smoke turns into a fire.
  if name=="SetSmoking"{self.fire_places(id);}
  if ["GetVehicleType","IsCivilCar","IsPolice","IsFirefighter","IsAmbulance","IsThw"].contains(&name) {
   let thing=self.thing(id)?;
   let (prototype,vehicle,service)=(thing.prototype.clone(),thing.kind==VEHICLE,thing.service);
   let kind=service.unwrap_or_else(||self.prototype(&prototype).kind);
   let service=match name {
    "GetVehicleType"=>return Some(Value::Int(kind)),
    "IsCivilCar"=>return Some(truth(vehicle&&CIVIL_CARS.contains(&kind))),
    "IsPolice"=>"VT_POLICE_",
    "IsFirefighter"=>"VT_FIREFIGHTERS_",
    "IsThw"=>"VT_THW_",
    _=>"VT_AMBULANCE_",
   };
   return Some(truth(vehicle&&VEHICLE_TYPES.iter().any(|&(name,number)|number==kind&&name.starts_with(service))));
  }
  // A move to a thing that names a place on it, such as where to stand to fight its fire, ends beside the thing.
  // Actions take the other thing by its number too, as in `PushActionShoot(ACTION_NEWLIST, id)`.
  let other_arg=id_of(args.get(1)).or_else(||match args.get(1).filter(|_|name.starts_with("PushAction")){Some(&Value::Int(id))=>u64::try_from(id).ok().filter(|&id|self.thing(id).is_some()),_=>None});
  // A move goes to a point or to where another thing is.
  let goal=args.get(1).and_then(Value::as_vector).or_else(||other_arg.and_then(|other|self.thing(other)).map(|other|other.position));
  let wet=name=="IsDrowning"&&self.thing(id).is_some_and(|thing|self.is_water(thing.position));
  let beside=if name=="PushActionMove"&&args.len()>2{other_arg.and_then(|other|self.reach(other))}else{None};
  // A hose is coupled at a connector of the vehicle and from just outside it, where the prototype says where they are.
  let coupling=if name=="PushActionMove"&&args.get(2).map(Value::int)==Some(REAR_DOOR) {
   other_arg.and_then(|other|self.behind(other))
  }else if name=="PushActionMove"&&args.get(2).map(Value::int)==Some(MEGAPHONE) {
   // The door may be up a stair, who stands off with the megaphone does so on the ground.
   other_arg.and_then(|other|self.entrance(other,true,HEARD)).map(|[x,y,z]|[x,y,self.floor_height(x,y).unwrap_or(z)])
  }else if name=="PushActionMove"&&args.get(2).map(Value::int)==Some(IN_RANGE) {
   other_arg.and_then(|other|self.thing(other)).zip(self.thing(id)).and_then(|(other,thing)|{
    let (from,at)=(thing.position,other.position);
    let share=(self.weapon(thing)?.reach*CLOSER/distance(from,at)).min(1.0);
    Some(std::array::from_fn(|i|at[i]+(from[i]-at[i])*share))
   })
  }else if name=="PushActionMove"&&args.get(2).map(Value::int)==Some(CONNECTOR) {
   other_arg.and_then(|other|self.thing(other)).zip(self.thing(id)).and_then(|(other,thing)|{
    let at=self.connector(other,thing.position)?;
    Some(world(other.position,&other.rotation,[at[0],at[1]+COUPLING.copysign(at[1]),0.0]))
   })
  }else{None};
  if name=="IsHydrant"{return Some(truth(self.thing(id)?.hydrant()));}
  if name=="IsHydrantInUse"{return Some(truth(self.things().any(|t|t.hose==Some(id))));}
  // A thing whose prototype has no connectors takes any number of hoses.
  if name=="IsConnectorFree" {
   let thing=self.thing(id)?;
   let (at,prototype)=(thing.position,thing.prototype.clone());
   let none=!self.prototype(&prototype).parts.iter().any(|(part,_)|part.to_ascii_lowercase().starts_with("connector"));
   return Some(truth(none||self.connector(self.thing(id)?,at).is_some()));
  }
  // The hose of this person hangs on this vehicle, and where.
  if name=="IsUsingConnector"||name=="GetUsedConnectorPosition" {
   let (thing,user)=(self.thing(id)?,id_of(args.first()).and_then(|user|self.thing(user)).filter(|user|user.hose==Some(id)));
   if let (Some(user),Some(Value::List(out)))=(user,args.get(1)) {
    let spot=user.plug.map_or(thing.position,|at|world(thing.position,&thing.rotation,at));
    for (slot,number) in out.borrow_mut().iter_mut().zip(spot){*slot=Value::Float(number);}
   }
   return Some(truth(user.is_some()));
  }
  if name=="ApplyForce" {
   if let (Some(place),Some(force))=(args.get(1).and_then(Value::as_vector),args.get(2).and_then(Value::as_vector)){self.push_at(id,place,force);}
   return Some(Value::Void);
  }
  if name=="GetPhysicsMass"{return self.mass(id).map(Value::Float);}
  if name=="IsPhysicsObjectFloating" {
   let thing=self.thing(id)?;
   return Some(truth(thing.fall.is_some()&&self.water_level(thing.position).is_some_and(|level|thing.position[2]<=level+1.0)));
  }
  if name=="GetPhysicsLinearVelocity"||name=="GetPhysicsPosition" {
   let thing=self.thing(id)?;
   let given=if name=="GetPhysicsPosition"{thing.position}else{thing.fall.as_ref().map_or([0.0;3],|fall|fall.speed)};
   if let Some(Value::List(out))=args.last(){for (slot,number) in out.borrow_mut().iter_mut().zip(given){*slot=Value::Float(number);}}
   return Some(Value::Void);
  }
  if name=="GetNumUsedConnectors"{return Some(Value::Int(self.things().filter(|t|t.hose==Some(id)).count() as i64));}
  let now=self.seconds;
  let used=name=="GetFirehoseID"&&self.thing(id)?.hydrant()&&self.things().any(|t|t.hose==Some(id));
  let thing=self.thing_mut(id)?;
  let mut change=None;
  let value=match name {
   "GetID"=>Value::Int(id as i64),
   "GetName"=>Value::text(&thing.name),
   "HasName"=>truth(thing.is_named(&text(0))),
   "HasNamePrefix"=>truth(thing.begins(&text(0))),
   "GetPrototypeName"=>Value::text(thing.prototype_name()),
   "GetPrototypeFileName"=>Value::text(&thing.prototype),
   "GetType"|"GetObjectType"=>Value::Int(thing.kind),
   "GetPosition"=>Value::vector(thing.position),
   "SetPosition"|"SetPhysicsPosition"=>{
    if let Some(position)=args.first().and_then(Value::as_vector){thing.position=position;thing.home.get_or_insert(position);if let Some(fall)=&mut thing.fall{fall.wake();}change=Some(Change::Moved(id));}
    Value::Void
   },
   "SetRotation"=>{
    // A matrix of zeros is one the script never got, from `GetRotation` on a thing that is gone.
    let given=like.or_else(||(args.len()==9).then(||std::array::from_fn(|i|args[i].float())).filter(|turn:&[f64;9]|turn.iter().any(|&n|n!=0.0)));
    if let Some(rotation)=given{thing.rotation=rotation;change=Some(Change::Moved(id));}
    Value::Void
   },
   // The game tells commands apart without regard to case: AUBPlus registers `VCmdSiren` and asks for `VcmdSiren`.
   "HasCommand"=>truth(thing.commands.iter().any(|command|command.eq_ignore_ascii_case(&text(0)))),
   "IsCommandEnabled"=>truth(!thing.disabled.contains(&text(0).to_lowercase())),
   "EnableCommand"=>{
    if args.get(1).is_some_and(Value::truth){thing.disabled.remove(&text(0).to_lowercase());}else{thing.disabled.insert(text(0).to_lowercase());}
    Value::Void
   },
   "GetBoundingRadiusXY"=>Value::Float(radius(thing.kind)),
   "IsCommandable"=>truth(thing.commandable),
   "EnableAutoTarget"=>{thing.auto=args.first().is_some_and(Value::truth);Value::Void},
   "SetCommandable"=>{
    thing.commandable=args.first().is_some_and(Value::truth);
    if thing.commandable&&!thing.yours{thing.yours=true;change=Some(Change::Child(id));}
    Value::Void
   },
   "SetPausePath"=>{
    let pause=args.first().is_some_and(Value::truth);
    if thing.paused!=pause&&thing.line().is_some() {
     if let Some(Action::Move{going,..})=thing.actions.front_mut(){if std::mem::take(going){change=Some(Change::Sent(id));}}
    }
    thing.paused=pause;
    Value::Void
   },
   "IsPathPaused"=>truth(thing.paused),
   "SetVirtualObjectTerrain"=>{
    if let Some(area)=self.areas.iter_mut().find(|area|u64::from(area.id)==id){
     // Ground that was never closed is not opened: the houses on it would no longer be in the way.
     let was=self.grounds.bars(area);
     area.terrain=text(0);
     change=(was||self.grounds.bars(area)||floods(area)).then_some(Change::Ground(id));
    }
    Value::Void
   },
   "StopMovement"=>{
    if thing.actions.iter().any(|action|matches!(action,Action::Move{going:true,..})){change=Some(Change::Sent(id));}
    // The end of a line it was on is not reached that way.
    thing.actions.retain(|action|!matches!(action,Action::Move{..}|Action::Finish(_)));
    Value::Void
   },
   "SetSightAngle"=>{thing.sight=args.first().map(Value::float);Value::Void},
   "SetPlacementNone"=>{thing.free=true;Value::Void},
   // Scripts put whoever comes down from a basket or a seat back on the ground with any of the others.
   "SetPlacement"=>{thing.free=flag==PLACEMENTS[0].1;Value::Void},
   // shortcut: persons and vehicles stay where they are, though the script is told that they fall; let them once a scene shows it.
   "EnablePhysicsSimulation"|"UnfreezePhysics" if matches!(thing.kind,PERSON|VEHICLE)=>{thing.fall.get_or_insert_with(Fall::default).held=true;Value::Void},
   "EnablePhysicsSimulation"|"UnfreezePhysics" if matches!(thing.kind,OBJECT|HOUSE|OPEN_HOUSE)=>{let fall=thing.fall.get_or_insert_with(Fall::default);fall.held=false;fall.wake();Value::Void},
   "SetCollisionMode"=>{thing.ghost=flag==THROUGH[0].1;thing.sinks=THROUGH.iter().any(|mode|mode.1==flag);if let Some(fall)=&mut thing.fall{fall.wake();}Value::Void},
   // shortcut: all that covers a house comes off together; the other two numbers may be for its walls and doors.
   "ShowCeiling"=>{thing.bare=!args.first().is_none_or(Value::truth);Value::Void},
   "DisablePhysicsSimulation"=>{thing.fall=None;Value::Void},
   "FreezePhysics"=>{if let Some(fall)=&mut thing.fall{*fall=Fall::default();fall.held=true;}Value::Void},
   "SetPhysicsStatic"=>{thing.rooted=args.first().is_none_or(Value::truth);Value::Void},
   "SetPhysicsFriction"=>{if let Some(fall)=&mut thing.fall{fall.grip=args.first().map(Value::float);}Value::Void},
   "SetPhysicsVelocity"=>{
    let speed:[f64;3]=args.first().and_then(Value::as_vector).unwrap_or_else(||std::array::from_fn(|i|args.get(i).map_or(0.0,Value::float)));
    if let Some(fall)=thing.fall.as_mut().filter(|_|speed.iter().all(|n|n.is_finite())){fall.wake();fall.speed=speed;}
    Value::Void
   },
   "IsPhysicsSimulationEnabled"=>truth(thing.fall.is_some()),
   "IsPhysicsFreezed"=>truth(thing.fall.as_ref().is_none_or(Fall::still)),
   "SetFloatage"=>{thing.floats=args.first().is_some_and(|much|much.float()>1.0);if let Some(fall)=&mut thing.fall{fall.wake();}Value::Void},
   "PushIgnoreEnergy"=>{thing.spared+=1;Value::Void},
   "PopIgnoreEnergy"=>{thing.spared=thing.spared.saturating_sub(1);Value::Void},
   "IsWaiting"=>truth(matches!(thing.actions.front(),Some(Action::Wait(_)))),
   "SetHighlighted"=>{thing.highlighted=args.first().is_some_and(Value::truth);Value::Void},
   // Missions leave out the ending of the file.
   "ChangeModel"=>{
    let file=text(0).to_string();
    thing.remade=(!file.is_empty()).then(||if file.to_lowercase().ends_with(".v3o"){file}else{format!("{file}.v3o")});
    change=Some(Change::Child(id));
    Value::Void
   },
   "SetDisableGangsterSymbol"=>{thing.unmarked=args.first().is_none_or(Value::truth);Value::Void},
   "SetParticleEffectStrength"=>{thing.faded=1.0-args.first().map_or(1.0,Value::float).clamp(0.0,1.0);Value::Void},
   "GetMaxHealth"=>Value::Float(thing.strength),
   "SetMaxHealth"=>{thing.strength=args.first().map_or(WHOLE,Value::float);Value::Void},
   "GetMaxLife"=>Value::Float(WHOLE),
   "SetNeverResort"=>{thing.steadfast=args.first().is_none_or(Value::truth);Value::Void},
   // shortcut: that this is whom water or heat drives off follows from what missions 9 and 20 do then; the word itself is unclear.
   "IsResorting"=>truth(!thing.steadfast&&thing.retreats.is_some_and(|until|until>now)),
   "ClearReceivedEnergies"=>{thing.retreats=None;Value::Void},
   "SetBloodPuddle"=>{thing.dry=!args.first().is_some_and(Value::truth);Value::Void},
   "SetSelectable"=>{thing.selectable=args.first().is_some_and(Value::truth);change=Some(Change::Child(id));Value::Void},
   "GetUserData"=>Value::Int(thing.data),
   "SetUserData"=>{thing.data=args.first().map_or(0,Value::int);Value::Void},
   "AssignCommand"=>{
    if !thing.commands.iter().any(|command|command.eq_ignore_ascii_case(&text(0))){thing.commands.insert(text(0));thing.given.push(text(0));}
    Value::Void
   },
   "RemoveCommand"=>{thing.commands.retain(|command|!command.eq_ignore_ascii_case(&text(0)));thing.given.retain(|command|!command.eq_ignore_ascii_case(&text(0)));Value::Void},
   "SetChildEnabled"=>{thing.children.insert(text(0).to_lowercase(),args.get(1).is_some_and(Value::truth));change=Some(Change::Child(id));Value::Void},
   "PlayAnimOpenDoor"|"PlayAnimCloseDoor"=>{
    let doors=if let Some(Value::Text(_))=args.first(){Doors::Named(text(0).to_lowercase())}else{Doors::For(flag)};
    if name=="PlayAnimOpenDoor" {
     let ajar=thing.ajar.entry(doors).or_insert(Ajar{from:now,until:now,heard:false});
     if ajar.until<now{(ajar.from,ajar.heard)=(now,false);}
     ajar.until=f64::INFINITY;
    } else if let Some(ajar)=thing.ajar.get_mut(&doors){ajar.until=ajar.until.min(now);}
    Value::Void
   },
   "ClearActions"=>{
    // A drive the world is carrying out ends with it.
    if thing.actions.iter().any(|action|matches!(action,Action::Move{going:true,..})){change=Some(Change::Sent(id));}
    thing.actions.clear();
    Value::Void
   },
   "SetSmoking"=>{thing.smoking=args.first().is_some_and(Value::truth).then(||thing.smoking.unwrap_or(now));Value::Void},
   "IsSmoking"=>truth(thing.smoking.is_some()),
   "SetSmokeLevelDuration"=>{thing.smoulder=args.first().map_or(SMOULDER,Value::float);Value::Void},
   "StartParticleEffect"=>{thing.effect=Some(now);Value::Void},
   "StopParticleEffect"=>{thing.effect=None;Value::Void},
   "Hide"|"Show"=>{
    let hidden=name=="Hide";
    thing.hidden=hidden;
    change=Some(Change::Hidden(id));
    for part in self.things.iter_mut().filter(|part|part.part.is_some_and(|of|of.0==id)){part.hidden=hidden;self.changes.push(Change::Hidden(part.id));}
    Value::Void
   },
   "IsHidden"=>truth(thing.hidden),
   "SetParking"=>{thing.parking=args.first().is_some_and(Value::truth);Value::Void},
   "IsParking"=>truth(thing.parking&&thing.path.is_none()),
   // shortcut: a crane needs no time to put out its feet; have it do so once vehicles play such an animation.
   "IsReady"=>truth(true),
   "SetFlag"|"ClearFlag"|"SetFlags"|"ClearFlags" if flag==HIDDEN=>{thing.hidden=name.starts_with("Set");change=Some(Change::Hidden(id));Value::Void},
   "IsFlagSet" if flag==HIDDEN=>truth(thing.hidden),
   "SetFlag"|"ClearFlag"|"SetFlags"|"ClearFlags"=>{thing.flags.insert(flag,name.starts_with("Set"));Value::Void},
   "IsFlagSet"=>truth(thing.flags.get(&flag)==Some(&true)),
   "Select"=>{if !self.selected.contains(&id){self.selected.push(id);}Value::Void},
   "Deselect"=>{self.selected.retain(|&other|other!=id);Value::Void},
   "IsSelected"=>truth(self.selected.contains(&id)),
   // AUBPlus asks every thing of a call for its role, vehicles too, and ends the call only when each answers as a
   // civilian or an animal does. What the game answers for a vehicle is not known; this lets a call end once its work is done.
   "GetRole"=>Value::Int(if thing.kind==PERSON{thing.role}else{CIVILIAN}),
   "SetRole"=>{thing.role=flag;Value::Void},
   // shortcut: nothing leaves the map yet.
   "IsInsideMap"=>truth(true),
   "IsMoving"=>truth(matches!(thing.actions.front(),Some(Action::Move{going:true,..}))),
   "GetNumActions"=>Value::Int(thing.actions.len() as i64),
   "HasAnyAction"=>truth(!thing.actions.is_empty()),
   "IsIdle"=>truth(thing.actions.is_empty()),
   "CanStopAction"=>truth(true),
   "IsCommandInRange"=>{
    let (at,to)=(thing.position,self.command_pos);
    truth((at[0]-to[0]).hypot(at[1]-to[1])<=args.first().map_or(0.0,Value::float))
   },
   "CanBeAsked"=>{let person=self.thing(id)?;truth(!person.dead&&!self.answers(person).is_empty())},
   "SetMessageGroup"=>{thing.talk=Some(text(0));Value::Void},
   "PushActionHalt"|"PushActionRedirect"=>{self.push(id,order,crowd::direction(name,args));Value::Void},
   // shortcut: how long the policeman waves is a guess.
   "PushActionSendPeople"=>{if let Some(to)=args.get(2).and_then(Value::as_vector){self.push(id,order,Action::SendOff{to,reach:args.get(1).map_or(0.0,Value::float),left:2.0});}Value::Void},
   // The game finds a way and then moves along it, which is one action here.
   "IsCurrentAction"=>truth(match thing.actions.front() {
    Some(Action::Move{..})=>text(0)=="EActionMove"||text(0)=="EActionFindPath",
    Some(Action::Wait(_))=>text(0)=="EActionWait",
    Some(&Action::Board(_,enter))=>text(0)==if enter{"EActionEnterCar"}else{"EActionLeaveCar"},
    Some(Action::Heal{..})=>text(0)=="EActionTreatPerson",
    Some(Action::Extinguish{..})=>text(0)=="EActionExtinguish",
    Some(Action::Cool(_))=>text(0)=="EActionCool",
    Some(&Action::Direct{how,..})=>text(0)==how.event(),
    Some(Action::SendOff{..})=>text(0)=="EActionSendPeople",
    Some(Action::Arrest{..})=>text(0)=="EActionArrestPerson",
    Some(Action::Shoot{..})=>text(0)=="EActionShoot",
    Some(&Action::Throw{what,..})=>text(0)==MISSILES[what].event,
    Some(Action::PutIn(_))=>text(0)=="EActionPutInCar",
    _=>false,
   }),
   "EnableBlueLights"=>{thing.blue=args.first().is_some_and(Value::truth);change=Some(Change::Child(id));Value::Void},
   "IsBlueLightEnabled"=>truth(thing.blue),
   "IsBrakeLightEnabled"=>truth(thing.lights.brake),
   "EnableHeadLights"|"EnableSpecialLights"|"EnableBrakeLights"|"EnableBreakLights"=>{
    let on=args.first().is_some_and(Value::truth);
    match name{"EnableHeadLights"=>thing.lights.head=on,"EnableSpecialLights"=>thing.lights.special=on,_=>thing.lights.brake=on}
    change=Some(Change::Child(id));Value::Void
   },
   "PushActionLightOn"=>{self.push(id,order,Action::Shine(args.get(1).is_none_or(Value::truth)));Value::Void},
   "IsSpecialLightEnabled"|"IsLightOn"|"IsSearchlightOn"=>truth(thing.lights.special),
   "EnableBlinker"=>{thing.lights.blinker=args.first().map_or(0,Value::int);change=Some(Change::Child(id));Value::Void},
   "EnableTrafficLight"=>{thing.signal=args.first().map_or(0,Value::int) as u32;change=Some(Change::Child(id));Value::Void},
   "GetBlinkerStatus"=>Value::Int(thing.lights.blinker),
   // Scripts compare this with the number of a vehicle, which is never negative.
   "GetEnteredCarID"=>Value::Int(thing.inside.map_or(-1,|vehicle|vehicle as i64)),
   "IsInDLKBasket"=>truth(thing.basket),
   "GetInstallTargetID"=>Value::Int(thing.ladder.and_then(|stand|stand.house).map_or(-1,|house|house as i64)),
   "IsInstalled"=>truth(thing.ladder.is_some_and(|stand|stand.out>=1.0)),
   "IsUplifted"=>truth(thing.ladder.is_some_and(|stand|stand.up>=1.0)),
   "IsUplifting"=>truth(matches!(thing.actions.front(),Some(Action::Basket(_)))||thing.ladder.is_some_and(|stand|stand.up>0.0&&stand.up<1.0)),
   "IsOnGround"=>truth(thing.aloft.is_none()),
   "GetHeliSound"=>Value::Int(thing.hum),
   "PushActionDeinstall"=>{self.push(id,order,Action::Deinstall);Value::Void},
   "PushActionBasketUp"|"PushActionBasketDown"=>{self.push(id,order,Action::Basket(name=="PushActionBasketUp"));Value::Void},
   "GetEquipment"=>Value::Int(thing.equipment),
   "PushActionEquipWeapon"=>{self.push(id,order,Action::Equip(if args.get(1).is_some_and(Value::truth){PISTOL}else{0}));Value::Void},
   "PushActionPrepareAim"|"PushActionAimEnd"=>{self.push(id,order,Action::Aim(name=="PushActionPrepareAim"));Value::Void},
   "PushActionThrow"|"PushActionThrowMolotov"|"PushActionThrowStone"=>{
    let what=MISSILES.iter().position(|missile|missile.call==name).unwrap_or(STONE);
    let to=args.get(1).and_then(Value::as_vector).or(goal);
    if let Some(to)=to{self.push(id,order,Action::Throw{what,to,power:args.get(2).map_or(0.0,Value::float),at:None,left:None});}
    Value::Void
   },
   "GetThrowPosition"=>{
    let (from,to)=(thing.position,args.first().and_then(Value::as_vector)?);
    let far=distance(from,to);
    if far>THROW.0{let share=THROW.0*CLOSER/far;self.handed=Some(vec![Value::vector(std::array::from_fn(|i|to[i]+(from[i]-to[i])*share))]);}
    truth(far>THROW.0)
   },
   "SetCivilsFleeRange"=>{thing.scares=args.first().map(Value::float);Value::Void},
   "SetCivilsFleeing"=>{if !args.first().is_some_and(Value::truth){thing.scares=Some(0.0);}Value::Void},
   "SetStoneThrowLifeDuration"=>{thing.stones=args.first().map(Value::float);Value::Void},
   "PushActionShoot"=>{if let Some(target)=other_arg{self.push(id,order,Action::Shoot{target,left:0.0,chases:PURSUITS});}Value::Void},
   "IsAiming"=>truth(thing.aiming),
   "GetAimTargetID"=>Value::Int(match thing.actions.front(){Some(&Action::Shoot{target,..}|&Action::Throw{at:Some(target),..})=>target as i64,_=>-1}),
   "SetPrimaryTarget"=>{thing.favours=id_of(args.first());Value::Void},
   "SetSpeed"=>{thing.speed=args.first().map(Value::float);self.changes.push(Change::Child(id));Value::Void},
   "RemoveFromRouter"=>{thing.passable=true;self.changes.push(Change::Child(id));Value::Void},
   "SetShootAtPsychologist"=>{thing.ruthless=args.first().is_none_or(Value::truth);Value::Void},
   "SetVehicleRole"=>{thing.service=Some(flag);Value::Void},
   "SetShootPower"=>{thing.shots[0]=args.first().map(Value::float);Value::Void},
   "SetShootRange"=>{thing.shots[1]=args.first().map(|range|range.float()*SHOOT_UNIT);Value::Void},
   "SetShootFrequency"=>{thing.shots[2]=args.first().map(|pause|pause.float()/1000.0);Value::Void},
   "SetEquipment"=>{thing.equip(flag);Value::Void},
   "RemoveEquipment"=>{thing.equip(0);Value::Void},
   "PlaceObjectInRightHand"=>{let model=text(0);thing.held=if model.contains(':'){model}else{format!("{MODELS}{model}")};Value::Void},
   "RemoveObjectInRightHand"=>{thing.held.clear();Value::Void},
   // Persons are looked at with every frame; anything else has to say that it shows differently now.
   "SetAnimation"=>{thing.posed=now;thing.animation=text(0);thing.acting=false;change=Some(Change::Child(id));Value::Void},
   // Without a name it ends the animation a script set: the person stands as it does when idle.
   "SetIdleAnimation"=>{
    if args.is_empty(){thing.animation.clear();thing.acting=false;}else{thing.idle=text(0);}
    Value::Void
   },
   "IsCurrentAnimation"=>truth(thing.animation().eq_ignore_ascii_case(&text(0))),
   "PushActionSwitchAnim"=>{self.push(id,order,Action::Animate(text(1)));Value::Void},
   "IsLinkedWithPerson"=>truth(thing.leads.or(thing.guard).is_some()),
   "IsArrested"=>truth(thing.arrested),
   "GetArrested"=>handle(thing.leads.unwrap_or(0)),
   // Scripts compare this with -1 for nobody.
   "GetArrestedID"=>Value::Int(thing.leads.map_or(-1,|other|other as i64)),
   // shortcut: the names of the other states are not known, scripts only ask for this one.
   "GetState"=>Value::Int(if thing.hurt.is_none()&&!thing.arrested&&thing.carrier.is_none(){NORMAL}else{-1}),
   // Missions ask for the role of a gangster they only gave the behaviour of one.
   "SetBehaviour"=>{
    thing.behaviour=flag;
    if (BEHAVIOURS..BEHAVIOURS+GANGSTERS.len() as i64).contains(&flag){thing.role=GANGSTER_ROLE;}
    Value::Void
   },
   "GetBehaviour"=>Value::Int(thing.behaviour),
   "SetFleeing"=>{
    thing.fleeing=args.first().is_some_and(Value::truth);
    if let Some(path)=thing.escape.filter(|_|thing.fleeing){thing.path=Some((path,true));}
    Value::Void
   },
   "IsFleeing"=>truth(thing.fleeing),
   "PushActionArrest"=>{
    let fight=args.get(2).is_some_and(Value::truth);
    let left=if fight{ARREST.1}else{ARREST.0};
    if let Some(target)=id_of(args.get(1)){self.push_asked(id,order,"EActionArrestPerson",target,f64::from(u8::from(fight)),Action::Arrest{target,fight,left,chases:CHASES});}
    Value::Void
   },
   "PushActionPutInCar"=>{if let Some(vehicle)=id_of(args.get(1)){self.push(id,order,Action::PutIn(vehicle));}Value::Void},
   "PushActionDogSearch"=>{self.push(id,order,Action::Search{left:0.0,found:None,from:None,places:0});Value::Void},
   "PushActionCallDog"=>{
    // Who calls without saying which dog means the nearest.
    let dog=other_arg.filter(|&dog|self.rescue_dog(dog)).or_else(||self.stray_dog(self.thing(id)?.position));
    if let Some(dog)=dog{self.push(dog,NEW_LIST,Action::Heel(id));}
    Value::Void
   },
   "IsRescueDog"=>truth(self.rescue_dog(id)),
   "SetDogPerceptionRange"=>{thing.scent=args.first().map(Value::float);Value::Void},
   "PushActionPutInBase"=>{self.push(id,order,Action::HandIn);Value::Void},
   "PushActionRelease"=>{self.push(id,order,Action::Release);Value::Void},
   "IsEquipped"=>truth(thing.equipment!=0),
   "GetParentHouseID"=>Value::Int(thing.house.map_or(-1,|house|house as i64)),
   // shortcut: every point of a thing is its middle; give doors, engine and flames their own once persons stop at them.
   "GetTargetPoint"=>Value::vector(thing.position),
   "GetCarried"=>handle(thing.carries.unwrap_or(0)),
   "IsCarried"=>truth(thing.carrier.is_some()),
   "SetClassified"=>{thing.classified=args.first().is_some_and(Value::truth);Value::Void},
   "IsClassified"=>truth(thing.classified),
   "PushActionLift"=>{
    if let Some(patient)=id_of(args.get(1)){self.push(id,order,Action::Lift(patient,false));}
    Value::Void
   },
   "PushActionLoadUp"|"PushActionLiftWithCrane"=>{
    if let Some(load)=id_of(args.get(1)){self.push(id,order,if name=="PushActionLoadUp"{Action::Haul(load)}else{Action::Hoist(load)});}
    Value::Void
   },
   "PushActionDropWithCrane"=>{if let Some(to)=goal{self.push(id,order,Action::Lower(to));}Value::Void},
   "PushActionUnload" if args.len()>1=>{self.push(id,order,Action::Launch(args[1].int() as u32));Value::Void},
   "PushActionUnloadPerson"|"PushActionUnload"=>{self.push(id,order,Action::Unload);Value::Void},
   "PushActionExtinguish"|"PushActionCool"=>{
    if let Some(target)=id_of(args.get(1)){self.fight(id,order,target,args.get(2).map_or(0.0,Value::float),name=="PushActionCool");}
    Value::Void
   },
   // shortcut: what it was doing goes on, as scripts tell it what to do before they hurt it; stop its walk once one is seen to slide.
   "Injure"=>{
    thing.fall(flag);
    // Some say with it how much life is left, others with a `bool` something that is not known.
    if let Some(&Value::Float(life))=args.get(1){thing.life=life.clamp(0.0,WHOLE);}
    change=Some(Change::Child(id));Value::Void},
   "Kill"=>{thing.fall(flag);thing.dead=true;thing.life=0.0;change=Some(Change::Child(id));Value::Void},
   // The dead are hurt as well: mission 18 asks for nothing else about guards that were shot, and mods have the dead carried and covered by it.
   "IsInjured"=>truth(thing.hurt.is_some()),
   "IsDead"=>truth(thing.dead),
   "GetInjuryReason"=>Value::Int(thing.hurt.unwrap_or(0)),
   "GetLife"=>Value::Float(thing.life),
   "SetMedicalLifeGain"=>{thing.gain=args.first().map(Value::float);Value::Void},
   "IsEngineer"=>truth(thing.kind==PERSON&&file_stem(&thing.prototype).to_lowercase().starts_with("engineer")),
   "GetPersonType"=>{
    let name=file_stem(&thing.prototype).to_lowercase();
    Value::Int(PERSON_TYPES.iter().position(|kind|name.starts_with(kind.0)).map_or(0,|kind|kind as i64+1))
   },
   "IsCeilingOpen"=>truth(thing.bare),
   "SetLife"=>{
    thing.life=args.first().map_or(0.0,Value::float).clamp(0.0,WHOLE);
    if thing.life>0.0{thing.lapsed=None;}
    Value::Void
   },
   "SetResistance"=>{thing.resistance.insert(flag,args.get(1).map_or(0.0,Value::float));Value::Void},
   "SetMaxPassengers"=>{thing.places[0]=Some(flag);Value::Void},
   "SetMaxTransports"=>{thing.places[1]=Some(flag);Value::Void},
   "SetInjuredAnimation"=>{thing.animation=LYING.into();change=Some(Change::Child(id));Value::Void},
   "Contaminate"=>{thing.tainted.insert(flag);Value::Void},
   "Decontaminate"=>{thing.tainted.remove(&flag);Value::Void},
   "IsContaminated"=>truth(if args.is_empty(){!thing.tainted.is_empty()}else{thing.tainted.contains(&flag)}),
   "SetContaminationArea"=>{thing.taints=Some((flag,args.get(1).map_or(0.0,Value::float)));Value::Void},
   "RemoveContaminationArea"=>{thing.taints=None;Value::Void},
   "GetHealth"=>Value::Float(thing.health),
   "SetHealth"=>{thing.health=args.first().map_or(0.0,Value::float);Value::Void},
   "SetInjuredLifeDrain"=>{thing.drain=args.first().map_or(0.0,Value::float).max(0.0);Value::Void},
   "GetInjuredLifeDrain"=>Value::Float(thing.drain),
   "PushActionHeal"=>{
    if let Some(patient)=id_of(args.get(1)){self.push_asked(id,order,"EActionTreatPerson",patient,0.0,Action::Heal{patient,hold:args.get(2).is_some_and(Value::truth)});}
    Value::Void
   },
   // shortcut: only objects are drawn anew, give persons and vehicles their new look once a script changes theirs in view.
   "ChangePrototype"=>{thing.prototype=text(0);change=Some(Change::Child(id));Value::Void},
   "GetEnergy" if thing.kind==VEHICLE=>Value::Float(thing.health),
   "GetMaxEnergy" if thing.kind==VEHICLE=>Value::Float(thing.strength),
   "SetMaxEnergy"=>{thing.strength=args.first().map_or(WHOLE,Value::float);thing.health=thing.strength;Value::Void},
   "GetEnergy"|"GetMaxEnergy"=>Value::Float(100.0),
   "GetEnteredHouseID"=>Value::Int(thing.house.map_or(-1,|house|house as i64)),
   "SetEnteredHouseID"=>{thing.house=args.first().and_then(|house|u64::try_from(house.int()).ok());Value::Void},
   // A hose goes by the number of what it is coupled to, at both of its ends.
   "GetFirehoseID"=>Value::Int(thing.hose.or(used.then_some(id)).map_or(0,|to|to as i64)),
   "GetHydrant"=>handle(thing.hose.unwrap_or(0)),
   // shortcut: the thing is in the hands at once; play the taking from the vehicle once somebody misses it.
   "PushActionGetEquipment"=>{
    self.push(id,order,Action::Equip(args.get(2).map_or(0,Value::int)));
    if let Some(block)=other_arg.filter(|&block|self.thing(block).is_some_and(|block|BLOCKS.0.contains(&block.prototype.as_str()))){self.push(id,APPEND,Action::Gather(block));}
    Value::Void
   },
   "PushActionUseEquipment" if thing.kind==PERSON&&(other_arg.is_none()||other_arg==Some(id))=>{
    let to=args.get(1).and_then(Value::as_vector).filter(|_|other_arg.is_none());
    self.push(id,order,Action::Lay(to));
    Value::Void
   },
   "WasStoppedByRoadblock"=>truth(thing.flat),
   "PushActionWaterOn"|"PushActionWaterOff"=>{self.push(id,order,Action::Pour(name=="PushActionWaterOn"));Value::Void},
   "IsWaterCannonActive"=>truth(thing.pours.is_some()),
   "PushActionRemoveEquipment"=>{self.push(id,order,Action::Equip(0));Value::Void},
   "HasJumppadTarget"=>truth(self.cushion_place(id).is_some()),
   "GetJumppadTarget"=>self.cushion_place(id).map_or(Value::Void,Value::vector),
   "PushActionUseEquipment"=>{if let Some(on)=other_arg{self.push(id,order,Action::Use(on,args.get(3).map_or(0.0,Value::float) as f32));}Value::Void},
   "PushActionPull"=>{if let Some(what)=other_arg{self.push(id,order,Action::Drag(Some(what)));}Value::Void},
   "PushActionStopPulling"=>{self.push(id,order,Action::Drag(None));Value::Void},
   "IsPulling"=>truth(thing.drags.is_some()),
   "SetEnclosedPerson"=>{thing.traps=text(0);Value::Void},
   "RemoveEnclosedPerson"=>{thing.traps.clear();Value::Void},
   // shortcut: one player owns everything, give things their player once there is multiplayer.
   "GetPlayerMP"=>Value::Int(0),
   "SetPlayerMP"=>Value::Void,
   "IsDecontaminating"=>truth(!thing.washing.is_empty()),
   "PushActionEnterCar"|"PushActionLeaveCar"=>{
    if let Some(vehicle)=id_of(args.get(1)){self.push(id,order,Action::Board(vehicle,name=="PushActionEnterCar"));}
    Value::Void
   },
   // Scripts use it to keep a thing where it is and as it is: the cat in the tree, the man at the pump.
   "PushActionNOP"=>{self.push(id,order,Action::Wait(f32::INFINITY));Value::Void},
   "PushActionWait"=>{self.push(id,order,Action::Wait(args.get(1).map_or(0.0,Value::float) as f32));Value::Void},
   "PushActionExecuteCommand"=>{
    let target=id_of(args.get(2)).unwrap_or(0);
    self.push(id,order,Action::Execute{command:text(1),target,child:args.get(3).map_or(0,Value::int)});
    Value::Void
   },
   "GetObjectPath"=>thing.path.map_or(Value::Void,|(path,_)|Value::Native(Rc::from("Path"),path as u64)),
   "RemoveObjectPath"=>{thing.path=None;Value::Void},
   "PushActionDeleteOwner"=>{self.push(id,order,Action::Delete);Value::Void},
   // The base is off the map. Where that names no way out it is where the thing first was.
   "PushActionReturnToBase"=>{
    let (kind,prototype,at,home)=(thing.kind,thing.prototype.clone(),thing.position,thing.home);
    let out=if kind==VEHICLE{self.gate(&prototype,true,[at[0],at[1]])}else{None};
    let to=out.map(|gate|gate.position.map(f64::from)).or(home).unwrap_or(at);
    self.push(id,order,Action::Move{to,going:false});
    self.push(id,APPEND,Action::Delete);
    Value::Void
   },
   // shortcut: it goes all at once when its time is over, fade it once objects can be drawn half seen.
   "PushActionDisappear"=>{
    self.push(id,order,Action::Wait(args.get(1).map_or(0.0,Value::float) as f32));
    self.push(id,APPEND,if args.get(3).is_some_and(Value::truth){Action::Delete}else{Action::Hide(true)});
    Value::Void
   },
   "PushActionShowHide"=>{self.push(id,order,Action::Hide(args.get(1).is_some_and(Value::truth)));Value::Void},
   // The angle in the middle turns doors and persons about the vertical; scripts leave the other two at 0.
   "PushActionRotateTarget"=>{
    if let Some(target)=other_arg{self.push(id,order,Action::Rotate{target,by:args.get(3).map_or(0.0,Value::float),left:args.get(5).map_or(0.0,Value::float) as f32});}
    Value::Void
   },
   "PushActionTurnTo"=>{if let Some(to)=goal{self.push(id,order,Action::Turn(to,other_arg.unwrap_or(0)));}Value::Void},
   // shortcut: nobody is talked round and nothing is learnt but what the mission makes of it; the seconds are guesses.
   "PushActionUse"|"PushActionNegotiate"|"PushActionAskPerson"|"PushActionScoutHouse"|"PushActionCheckVictim"|"PushActionRepair"=>{
    let (event,left)=WORK.iter().find(|work|work.0==name).map(|work|(work.1,work.2)).unwrap_or(("",0.0));
    if let Some(target)=other_arg{self.push_asked(id,order,event,target,0.0,Action::Work{name:event,target,left:args.get(2).map_or(left,Value::float) as f32});}
    Value::Void
   },
   "PushActionScoutArea"=>{self.push_asked(id,order,"EActionScout",AROUND,0.0,Action::Work{name:"EActionScout",target:AROUND,left:WORK[3].2 as f32});Value::Void},
   "PushActionDive"=>{self.push(id,order,Action::Work{name:"EActionDive",target:0,left:args.get(1).map_or(0.0,Value::float) as f32});Value::Void},
   "PushActionPickUp"=>{if let Some(what)=other_arg{self.push(id,order,Action::Fish(what));}Value::Void},
   // shortcut: the fourth number, which only the swaying wagon of mission 14 has, counts as seconds; that is a guess.
   "PushActionMoveToPoint"=>{
    let number=|at:usize,none:f64|args.get(at).map_or(none,Value::float).max(0.0);
    if let Some(aim)=other_arg{self.push(id,order,Action::Glide(Box::new(Glide{aim,end:number(2,1.0),turning:number(3,0.0),from:None,gone:0.0})));}
    Value::Void
   },
   "PushActionTag"=>{self.push(id,order,Action::Tag(text(1)));Value::Void},
   "PushActionLinkPerson"=>{if let Some(target)=other_arg{self.push(id,order,Action::Arrest{target,fight:false,left:0.0,chases:1});}Value::Void},
   // shortcut: only the squad fights, and it always wins; let gangsters win once they go for the squad by themselves.
   "PushActionFistFight"=>{
    if let Some(target)=other_arg.filter(|_|thing.role==SQUAD){self.push(id,order,Action::Arrest{target,fight:true,left:ARREST.1,chases:CHASES});}
    Value::Void
   },
   "PushActionInterruptAnim"=>{
    let parts=[Action::Animate(text(1)),Action::Wait(args.get(2).map_or(0.0,Value::float) as f32)];
    if order==INSERT{for part in parts.into_iter().rev(){self.push(id,INSERT,part);}}
    else{for (part,order) in parts.into_iter().zip([order,APPEND]){self.push(id,order,part);}}
    Value::Void
   },
   "PushActionAppear"=>{self.push(id,order,Action::Hide(false));Value::Void},
   // Everybody walks into a house by its door anyway, so this is the way over the threshold.
   "PushActionEnterHouse"|"PushActionLeaveHouse"=>{
    if let Some(to)=other_arg.and_then(|house|self.entrance(house,name=="PushActionLeaveHouse",THRESHOLD)){self.push(id,order,Action::Move{to,going:false});}
    Value::Void
   },
   "IsDrowning"=>truth(thing.hurt==Some(DROWNED)&&!thing.dead&&!thing.carried()&&wet),
   "PushActionEmitParticles"=>{let all=args.get(2).map_or(0.0,Value::float) as f32;self.push(id,order,Action::Emit(text(1),all,all));Value::Void},
   // shortcut: a hose has any length, so walking with one is walking.
   "PushActionMove"|"PushActionMoveWithHose"=>{
    if let Some(mut to)=goal.filter(|to|to.iter().all(|n|n.is_finite())) {
     if let Some(coupling)=coupling{to=coupling;}
     else if let Some(reach)=beside {
      let (x,y)=(thing.position[0]-to[0],thing.position[1]-to[1]);
      let far=x.hypot(y);
      to=if far>reach{[to[0]+x/far*reach,to[1]+y/far*reach,to[2]]}else{thing.position};
     }
     self.push(id,order,Action::Move{to,going:false});
    }
    Value::Void
   },
   _=>return self.more_of_thing(id,name,args),
  };
  if let Some(Change::Moved(id))=change{self.settle(id);self.rehouse(id);self.lead(id);}
  self.changes.extend(change);
  Some(value)
 }
}

impl Host for Stage {
 fn call(&mut self,on:Option<&Value>,name:&str,args:&[Value])->Option<Value>{
  match on {
   None=>self.global(name,args),
   Some(Value::Native(kind,id)) if &**kind=="Thing"=>self.method(*id,name,args),
   Some(Value::Native(kind,fire)) if &**kind=="Fire"=>self.fire(fire/FIRES,(fire%FIRES) as usize,name,args),
   Some(Value::Native(kind,dialog)) if &**kind=="Dialog"=>self.desk.dialogs.get_mut(*dialog as usize)?.ask(name,args),
   Some(Value::Native(kind,path)) if &**kind=="Path"=>self.path(*path as usize,name,args),
   Some(Value::Native(kind,spawn)) if &**kind=="SpawnPoint"=>self.spawn_point(*spawn as usize,name,args),
   Some(Value::List(list))=>match name {
    "GetNumObjects"|"GetNumActors"|"GetNumVehicles"|"GetNumPersons"|"GetNumPaths"|"GetNumSpawnPoints"|"GetNumOpenHouses"|"GetNumFireObjects"=>Some(Value::Int(list.borrow().len() as i64)),
    "GetNumBurningObjects"=>Some(Value::Int(list.borrow().iter().filter(|value|id_of(Some(value)).and_then(|id|self.thing(id)).is_some_and(Thing::burning)).count() as i64)),
    "GetObject"|"GetActor"|"GetVehicle"|"GetPerson"|"GetPath"|"GetSpawnPoint"|"GetOpenHouse"|"GetFireObject"=>Some(usize::try_from(args.first()?.int()).ok().and_then(|i|list.borrow().get(i).cloned()).unwrap_or(Value::Void)),
    "ContainsSquad"|"ContainsNonSquad"|"ContainsPoliceSquad"=>{
     let list=list.borrow();
     let mut things=list.iter().filter_map(|value|self.thing(id_of(Some(value))?)).filter(|thing|matches!(thing.kind,PERSON|VEHICLE));
     Some(truth(match name {
      "ContainsSquad"=>things.any(|thing|self.side(thing)==SQUAD),
      "ContainsNonSquad"=>things.any(|thing|self.side(thing)!=SQUAD),
      _=>things.any(|thing|self.side(thing)==SQUAD&&thing.prototype.to_lowercase().contains("police")),
     }))
    },
    _=>None,
   },
   Some(object @ Value::Object(_)) if name=="CommandScript"=>{
    self.named.push((object.clone(),args.get(1).map(Value::to_text).unwrap_or_default()));
    Some(Value::Void)
   },
   Some(object @ Value::Object(_)) if name=="SetCursor"=>{self.pointers.push((object.clone(),args.first().map(Value::to_text).unwrap_or_default()));Some(Value::Void)},
   Some(object @ Value::Object(_)) if name=="SetIcon"=>{self.icons.push((object.clone(),args.first().map(Value::to_text).unwrap_or_default()));Some(Value::Void)},
   Some(object @ Value::Object(_)) if name=="SetValidTargets"=>{self.targets.push((object.clone(),args.first().map_or(0,Value::int)));Some(Value::Void)},
   // What the game lights up while a command waits for its target has not been watched yet.
   Some(Value::Object(_)) if ["SetHighlightingEnabled","SetSelfClickActivation","SetActivationByLeftClick"].contains(&name)=>Some(Value::Void),
   Some(object @ Value::Object(_)) if name=="SetPriority"=>{
    self.priorities.retain(|(set,_)|!same(set,object));
    self.priorities.push((object.clone(),args.first().map_or(0,Value::int)));Some(Value::Void)},
   Some(object @ Value::Object(_)) if ["SetGroupID","SetGroupLeader","SetDeselectCaller","SetDoubleClickable","SetRestrictions","SetRestrictions2","SetPossibleEquipment","SetPossibleCallers","SetNeedsConnectedHose","SetNeedsCarWithFlagSet","SetPossibleExists","SetKeepAsCurrentCommand"].contains(&name)=>{
    let what=args.first().map_or(0,Value::int);
    let at=self.rules.iter().position(|(set,_)|same(set,object)).unwrap_or_else(||{self.rules.push((object.clone(),Rules::default()));self.rules.len()-1});
    let rules=&mut self.rules[at].1;
    match name {
     "SetGroupID"=>(rules.fetches,rules.group)=(what==GEAR_GROUP,what),
     "SetGroupLeader"=>rules.leads=what!=0,
     "SetDeselectCaller"=>rules.frees=what!=0,
     "SetDoubleClickable"=>rules.twice|=what!=0,
     "SetKeepAsCurrentCommand"=>rules.stays=what!=0,
     "SetRestrictions2"=>rules.twice|=what==HYDRANT_OR_SELF,
     "SetRestrictions"=>rules.restrictions=what,
     "SetPossibleExists"=>rules.exists=what,
     "SetPossibleEquipment"=>rules.equipment=Some(what),
     "SetPossibleCallers"=>rules.callers=Some(what),
     "SetNeedsConnectedHose"=>rules.hose=what,
     _=>rules.source=what,
    }
    Some(Value::Void)
   },
   _=>None,
  }
 }
 fn constant(&self,name:&str)->Option<Value>{
  if let Some(at)=name.strip_prefix("BEHAVIOUR_GANGSTER_").and_then(|name|GANGSTERS.iter().position(|known|*known==name)){return Some(Value::Int(BEHAVIOURS+at as i64));}
  if let Some(at)=name.strip_prefix("CGROUP_").and_then(|name|COMMAND_GROUPS.iter().position(|known|*known==name)){return Some(Value::Int(GROUPS+at as i64));}
  if let Some(bit)=restriction(name).or_else(||exists::bit(name)){return Some(Value::Int(bit));}
  if let Some(gear)=GEAR.iter().find(|gear|gear.0==name){return Some(Value::Int(gear.1));}
  if let Some(kind)=CONTAMINATIONS.iter().find(|kind|kind.0==name||kind.1==name){return Some(Value::Int(kind.2));}
  if let Some(at)=COURSES.iter().position(|course|course.0==name){return Some(Value::Int(at as i64));}
  if let Some(kind)=PERSON_TYPES.iter().position(|kind|kind.1==name){return Some(Value::Int(kind as i64+1));}
  KINDS.iter().chain(&PLACEMENTS).chain(&ORDERS).chain(&ROLES).chain(&VEHICLE_TYPES).chain(&CARRIED).chain(&BLINKERS).chain(&SIGNALS).chain(&THROUGH).chain(&[("RESTRICT2_ISHYDRANTORSELF",HYDRANT_OR_SELF),("RESTRICT2_ISHYDRANT",1),("RESTRICT2_CANBEPICKEDUP",2),("ACTOR_LIQUID",1<<21),("ACTOR_TRIGGER",1<<22),("OF_COOLABLE",0),("OF_SHOOTABLE",SHOOTABLE),("OF_FLOTSAM",FLOTSAM),("GENDER_MALE",0),("GENDER_FEMALE",1),("GENDER_CHILD",2),("Math::RANDMAX",0x7fff),("PT_NOSQUAD",0),("BEHAVIOUR_CIVILIAN_PANIC",PANIC),("MISSION_RUNNING",0),("MISSION_FAILED",FAILED),("MISSION_SUCCEEDED",SUCCEEDED),("PATH_DEFAULT",0),("INJUREREASON_DROWN",DROWNED),("TARGET_REARDOOR",REAR_DOOR),("TARGET_INSTALL_FGRB",BANK),("TARGET_MEGAPHONE_DISTANCE",MEGAPHONE),("TARGET_SHOOT",IN_RANGE),("TARGET_UNLOAD_TFMB",SLIP),("PATH_STOP",STAY),("HALT_PERSONS",1),("HALT_VEHICLES",crowd::HALT_VEHICLES),("ACTION_CONTINUE",0),("DAT_PERSON",DAT_PERSON),("DAT_SPECIAL",DAT_SPECIAL),("ACTION_SKIP",SKIP),("OF_TRANSPORTABLE",TRANSPORTABLE),("OF_RECOVERABLE",RECOVERABLE),("OF_CARRYABLE_BY_BULLDOZER",SHOVELABLE),("OF_CUTABLE",CUTTABLE),("OF_PULLABLE",PULLABLE),("OF_BLOCKED",TRAPPED),("OF_LOCKED",LOCKED),("OF_PERSON_ENCLOSED",ENCLOSING),("RANDMAX",0x7fff),("INJUREREASON_SHOT",2),("INJUREREASON_ENERGY",3),("INJUREREASON_DROWN",4),("TARGET_UNLOAD",UNLOAD_POINT),("TARGET_DLK_BASKET_BASE",BASKET_BASE),("TARGET_ENTRY_WINDOW_PARKING",WINDOW_PARKING),("OF_ACCESSIBLE",ACCESSIBLE),("OF_HIDDEN",HIDDEN),("CFN_NEEDED",COUPLED),("CFN_FAIL",UNCOUPLED),("MOVE_ABORT",0),("MOVE_TO_POSITION",1),("MOVE_INTO_HOUSE",2),("MOVE_HOUSE_TO_HOUSE",3),("MOVE_HOUSE_TO_POSITION",4),("TARGET_FREE_CONNECTOR",CONNECTOR),("EQUIP_NONE",0),("PERSONSTATE_NORMAL",NORMAL),("INJUREREASON_FIRE",FIRE),("INJUREREASON_UNKNOWN",BLAST),("OBS_HALFBURNED",HALF_BURNT),("OBS_FULLBURNED",BURNT)]).find(|(key,_)|*key==name).map(|&(_,number)|Value::Int(number))
 }
 fn handed_back(&mut self)->Option<Vec<Value>>{self.handed.take()}
 fn construct(&mut self,ty:&str,args:&[Value])->Option<Value>{
  match ty {
   "GameDialog"=>{
    self.desk.dialogs.push(desk::Dialog::default());
    Some(Value::Native(Rc::from("Dialog"),self.desk.dialogs.len() as u64-1))
   },
   // Lists of names, which a script declares before it knows which one it takes.
   "VehicleType"|"TargetPoint"|"MoveResult"|"ActorType"|"InjuryReason"=>Some(args.first().cloned().unwrap_or(Value::Int(0))),
   // All of these are the same thing seen as what it is, as in `Vehicle v(Caller);`.
   "PathList"=>Some(Value::List(Rc::new(self.paths.iter().enumerate().filter(|(_,path)|args.first().is_some_and(|name|path.0.eq_ignore_ascii_case(&name.to_text())))
    .map(|(i,_)|Value::Native(Rc::from("Path"),i as u64)).collect::<Vec<_>>().into()))),
   "SpawnPointList"=>{let name=args.first()?.to_text();Some(Value::List(Rc::new(self.spawned(Some(&name)).collect::<Vec<_>>().into())))},
   "FireObjectList"=>Some(Value::List(Rc::new(self.things().filter(|t|t.kind==LOOSE_FIRE&&args.first().is_some_and(|name|t.is_named(&name.to_text()))).map(|t|Value::Native(Rc::from("Fire"),t.id*FIRES)).collect::<Vec<_>>().into()))),
   "FireObject" if id_of(args.first()).and_then(|id|self.thing(id)).is_some_and(|thing|thing.kind==LOOSE_FIRE)=>Some(Value::Native(Rc::from("Fire"),id_of(args.first())?*FIRES)),
   "GameObject"|"Actor"|"House"|"FireObject"|"Path"|"SpawnPoint"=>Some(args.first().map_or(Value::Void,Value::plain)),
   // A thing seen as what it is not is no thing: scripts wrap all of a name as vehicles and go on with those that are valid.
   "Vehicle"|"Person"|"OpenHouse"=>{
    let kind=match ty{"Vehicle"=>VEHICLE,"Person"=>PERSON,_=>OPEN_HOUSE};
    let other=id_of(args.first()).and_then(|id|self.thing(id)).is_some_and(|thing|thing.kind!=kind);
    Some(if other{handle(0)}else{args.first().map_or(Value::Void,Value::plain)})
   },
   "GameObjectList"|"ActorList"|"VehicleList"|"PersonList"|"OpenHouseList"=>Some(match args {
    // A crew carries the name of its vehicle, so a list by name holds only what the list is of.
    [name @ Value::Text(_)] if !matches!(ty,"GameObjectList"|"ActorList")=>{
     let kind=match ty{"VehicleList"=>VEHICLE,"PersonList"=>PERSON,_=>OPEN_HOUSE};
     Value::List(Rc::new(self.things().filter(|t|t.kind==kind&&t.is_named(&name.to_text())).map(|t|handle(t.id)).collect::<Vec<_>>().into()))
    },
    [which @ (Value::Text(_)|Value::Int(_))] if ty!="PersonList"=>self.list(Some(which),ty=="ActorList"),
    // A list made of a list is that list, as in `GameObjectList near(p.GetObjectsInRange(...))`.
    [list @ Value::List(_)]=>list.clone(),
    // All vehicles of the kinds from one to another.
    [from @ Value::Int(_),to @ Value::Int(_)] if ty=="VehicleList"=>{
     let ids:Vec<(u64,String)>=self.things().filter(|t|t.kind==VEHICLE).map(|t|(t.id,t.prototype.clone())).collect();
     let kinds=from.int()..=to.int();
     Value::List(Rc::new(ids.into_iter().filter(|(_,prototype)|kinds.contains(&self.prototype(prototype).kind)).map(|(id,_)|handle(id)).collect::<Vec<_>>().into()))
    },
    [role] if ty=="PersonList"=>Value::List(Rc::new(self.things().filter(|t|t.kind==PERSON&&t.role==role.int()).map(|t|handle(t.id)).collect::<Vec<_>>().into())),
    _=>Value::List(Rc::new(Vec::new().into())),
   }),
   _=>None,
  }
 }
 fn field(&self,on:&Value,name:&str)->Option<Value>{
  let Value::Native(kind,target)=on else{return None};
  // What a mission's callback is told of an action: `Data->Owner` and `Data->Parameters[n].iValue`.
  if let Some((owner,told))=self.asked.filter(|_|kind.starts_with("Action")) {
   let told=told.get(*target as usize).copied().unwrap_or(0.0);
   return match (&**kind,name) {
    ("ActionCallback","Owner")=>Some(handle(owner)),
    ("ActionCallback","Parameters")=>Some(Value::List(Rc::new((0..5).map(|n|Value::Native(Rc::from("ActionParameter"),n)).collect::<Vec<_>>().into()))),
    ("ActionParameter","pValue")=>Some(self.written.borrow_mut().entry(*target).or_insert_with(||Value::place(Value::Float(told))).clone()),
    ("ActionParameter","iValue")=>Some(Value::Int(told as i64)),
    ("ActionParameter","bValue")=>Some(Value::Int(i64::from(told!=0.0))),
    ("ActionParameter","fValue")=>Some(Value::Float(told)),
    _=>None,
   };
  }
  if &**kind=="MissionScoring" {
   let score=self.score?;
   return Some(Value::Float(match name{"Efficiency"=>score.efficiency,"PersonResult"=>score.persons,"ThingsResult"=>score.things,_=>return None}));
  }
  if &**kind!="MoveResult"{return None;}
  // shortcut: only the ground is a place to move to; say more once houses and vehicles can be entered.
  let place=self.thing(*target).filter(|thing|thing.kind==FLOOR||thing.kind==STREET);
  match name {
   "Mode"=>Some(Value::Int(place.is_some() as i64)),
   "Target"=>Some(Value::vector(place.map_or([0.0;3],|thing|thing.position))),
   _=>None,
  }
 }
}

/// A command as its script defines it.
/// Whether two values are the same object of a script.
fn same(a:&Value,b:&Value)->bool{matches!((a,b),(Value::Object(a),Value::Object(b)) if Rc::ptr_eq(a,b))}

struct Command {
 object:Value,
 /// Whether it shows among the commands of a thing: those without a picture only mark what a thing has.
 shown:bool,
 /// The file of its picture, where there is one.
 picture:Option<PathBuf>,
 pointer:String,
 /// Whether a click runs it at once; the others ask for a target first.
 direct:bool,
 rules:Rules,
 /// The kinds of things it takes as its target, if it said so.
 targets:Option<i64>,
}

pub struct Scripts {
 interp:Interp<Stage>,
 commands:HashMap<String,Command>,
 mission:Option<Module>,
 /// The object of the mission, if its script has one; its methods are what the game calls.
 mission_object:Option<Value>,
 /// How the mission ended, once it has, and when it is next asked and its triggers are looked at.
 pub outcome:Option<Outcome>,
 /// Whether the map is one of a campaign, whose mission brings all that happens on it.
 pub campaign:bool,
 next:(f64,f64),
 /// Where what may run into others was a step ago.
 was:HashMap<u64,[f64;3]>,
 /// The traffic of the saved game that was taken up, for the window to bring back.
 pub on_road:Vec<saved::OnRoad>,
 /// What failed while scripts ran, each kind once.
 pub problems:BTreeSet<String>,
}

impl Scripts {
 pub fn new(stage:Stage)->Scripts{
  // The mission is first asked how it stands once the world has run a while: before that nobody near a source is contaminated,
  // and mission 17 would praise the player for it.
  Scripts{interp:Interp::new(stage),commands:HashMap::new(),mission:None,mission_object:None,outcome:None,campaign:false,next:(0.0,LOOKS.1),was:HashMap::new(),on_road:Vec::new(),problems:BTreeSet::new()}
 }
 /// Takes a script in and learns the commands it defines.
 pub fn add(&mut self,source:&str)->Result<Module,String>{Ok(self.install(&em4_script::parse(source).map_err(|e|e.to_string())?))}
 fn install(&mut self,script:&em4_script::Script)->Module{
  let before=self.interp.instances.len();
  let module=self.interp.load(script);
  self.problems.extend(std::mem::take(&mut self.interp.errors));
  for object in &self.interp.instances[before..] {
   let Value::Object(instance)=object else{continue};
   if instance.borrow().native_base()==Some("MissionScript"){self.mission_object=Some(object.clone());}
   if instance.borrow().native_base()!=Some("CommandScript"){continue;}
   // The game's own scripts name a command by its class, mods by what its constructor says.
   let given=self.interp.host.named.iter().find(|(named,_)|matches!(named,Value::Object(n) if Rc::ptr_eq(n,instance))).map(|(_,name)|name.clone());
   let rules=self.interp.host.rules.iter().find(|(set,_)|same(set,object)).map(|(_,rules)|rules.clone()).unwrap_or_default();
   let name=given.unwrap_or_else(||instance.borrow().class.name.clone());
   let said=|list:&[(Value,String)]|list.iter().find(|(set,_)|matches!(set,Value::Object(o) if Rc::ptr_eq(o,instance))).map(|(_,name)|name.clone());
   let icon=said(&self.interp.host.icons);
   let pointer=said(&self.interp.host.pointers).or_else(||icon.clone()).unwrap_or_else(||name.clone());
   // The game's own commands set no icon: theirs is the picture that is named like the command.
   let picture=self.interp.host.root.as_deref().and_then(|root|icon_file(root,icon.as_deref().unwrap_or(&name)));
   let command=Command{object:object.clone(),shown:picture.is_some()||icon.is_some(),picture,pointer,direct:rules.restrictions&SELF_EXECUTE!=0,rules,
    targets:self.interp.host.targets.iter().rev().find(|(set,_)|matches!(set,Value::Object(o) if Rc::ptr_eq(o,instance))).map(|&(_,kinds)|kinds)};
   self.commands.insert(name.to_lowercase(),command);
  }
  module
 }
 /// The scripts of a map: every command of the game and of the mod, the mod's first, and the
 /// script of the mission, with the things and places of the map.
 pub fn load(root:&Path,map:&Map,file:&Path)->Scripts{Scripts::load_for(root,map,file,false)}
 /// The same, where the free play may be the challenge.
 pub fn load_for(root:&Path,map:&Map,file:&Path,challenge:bool)->Scripts{
  let map_name=&*assets::map_name(file);
  let mut stage=Stage{root:Some(root.to_path_buf()),grounds:assets::Grounds::load(root),..Default::default()};
  let prototypes:Vec<&str>=map.objects.iter().map(|object|object.prototype.as_str()).collect::<BTreeSet<_>>().into_iter().collect();
  stage.meet(&prototypes);
  for object in &map.objects {
   let mut thing=Thing::new(object.id as u64,&object.name,&object.prototype,object.kind as i64,object.position.map(f64::from));
   thing.rotation=object.rotation.map(f64::from);
   thing.commands.extend(object.commands.iter().cloned());
   thing.house=object.house.map(u64::from);
   // shortcut: a vehicle of the map without commands parks; read it from the map once the field for it is known.
   thing.parking=thing.kind==VEHICLE&&thing.commands.is_empty();
   // The map gives those of the squad who are there from the start the command to walk or drive.
   thing.yours=thing.commands.iter().any(|command|command.eq_ignore_ascii_case("MoveTo"));
   if thing.yours{stage.changes.push(Change::Child(thing.id));}
   stage.add(thing);
   stage.begin(object.id as u64,&object.animation,&object.condition);
  }
  stage.ground=Some((map.width,map.height,map.heights.clone()));
  stage.spawns=map.spawn_points.iter().map(|point|(point.name.clone(),point.position.map(f64::from))).collect();
  stage.courses=map.paths.iter().map(|path|(path.course,path.speed)).collect();
  stage.besides=map.paths.iter().map(|path|path.beside.clone()).collect();
  (stage.sources,stage.talk)=(crowd::sources(map),map.talk.clone());
  stage.paths=map.paths.iter().map(|path|(path.name.clone(),path.points.iter().map(|point|point.map(f64::from)).collect())).collect();
  for object in map.objects.iter().filter(|object|object.condition.person.as_ref().is_none_or(|person|person.state==0)&&lane_of(map,object).is_none()) {
   if let Some(person)=stage.thing_mut(object.id.into()){person.talk=object.condition.talk.clone();}
   stage.set_out(object.id.into(),&object.condition.path);
  }
  (stage.areas,stage.triggers,stage.liquids)=(map.areas.clone(),map.triggers.clone(),map.liquids.clone());
  (stage.landings,stage.gates,stage.stops,stage.halts)=(map.landings.clone(),map.gates.clone(),map.stops.clone(),map.halts.clone());
  (stage.film.cameras,stage.film.view)=(map.cameras.clone(),map.view.unwrap_or_default());
  stage.weather=Weather::new(&map.sky);
  stage.scoring=map.scoring;
  stage.crossings=signals::crossings(map);
  stage.rails=Rails::new(map);
  stage.ambience=map.ambience.iter().map(|sound|(sound.clone(),1.0)).collect();
  stage.spans=map.bridge_points.iter().map(|place|Span{place:place.clone(),by:None,side:1.0,laid:0.0,pieces:0}).collect();
  // A script asks who is in a trigger by its name too, as AUBPlus does before a tram halts at its stop.
  for area in map.areas.iter().chain(map.triggers.iter().map(|trigger|&trigger.area)) {
   let centre=std::array::from_fn(|i|f64::from(area.min[i]+area.max[i])/2.0);
   stage.add(Thing::new(area.id as u64,&area.name,"",VIRTUAL,centre));
  }
  for fire in &map.fires{stage.add_fire(fire);}
  // A map may have such parts as objects already, under names of their own: the four gates of the station in the free play.
  let cell=|at:[f64;2]|at.map(|v|(v/SAME_PLACE).floor() as i64);
  let mut standing:HashMap<[i64;2],Vec<&em4_formats::e4m::Placement>>=HashMap::new();
  for object in &map.objects{standing.entry(cell([object.position[0].into(),object.position[1].into()])).or_default().push(object);}
  let there=|prototype:&str,at:[f64;3]|(-1..=1).flat_map(|x|(-1..=1).map(move |y|[x,y])).filter_map(|by|{let [x,y]=cell([at[0],at[1]]);standing.get(&[x+by[0],y+by[1]])}).flatten()
   .any(|object|distance(object.position.map(f64::from),at)<SAME_PLACE&&object.prototype.eq_ignore_ascii_case(prototype));
  for object in &map.objects{stage.divide_but(object.id as u64,there);}
  let mut scripts=Scripts::new(stage);
  let bases=[assets::base_data(root).filter(|base|base!=root),Some(root.to_path_buf())];
  for base in bases.iter().flatten() {
   for folder in [assets::language(base),"Strings"] {
    for file in files(&base.join(folder),"xml"){scripts.interp.host.strings.extend(strings(&assets::read_text(&file).unwrap_or_default()));}
   }
  }
  scripts.interp.host.labels=assets::labels(root);
  scripts.interp.host.others=assets::others(root);
  // A mod's script replaces the game's script of the same name.
  let mut commands=BTreeMap::new();
  for base in bases.iter().flatten() {
   for file in files(&base.join("Scripts/Game/Command"),"script"){
    commands.insert(file.file_name().map(|n|n.to_string_lossy().to_lowercase()).unwrap_or_default(),file);
   }
  }
  let own=assets::own_script(file);
  let (mission,campaign)=own.clone().map_or_else(||script_of(root,map_name),|own|(Some(own),false));
  scripts.campaign=campaign;
  if let Some(goals)=own.as_ref().and_then(|own|goals::Goals::read(&std::fs::read(own).ok()?)) {
   if !goals.briefing.is_empty(){scripts.interp.host.briefing=Some((file.file_stem().unwrap_or_default().to_string_lossy().into_owned(),goals.briefing));}
   if goals.budget>0{scripts.interp.host.freeplay.funds=Some(Funds::mission(goals.budget));}
  }
  if scripts.campaign {
   if let Some(mission)=assets::mission(root,map_name) {
    scripts.interp.host.brief(&mission.name,&format!("ID_{:02}",mission.index));
    // shortcut: the missions with 0 place no vehicles, so 0 is taken as no limit; watch the game for it.
    if mission.budget>0{scripts.interp.host.freeplay.funds=Some(Funds::mission(mission.budget));}
    scripts.interp.host.schooled(mission.index);
   }
  }
  let (clock,pace)=daylight::start(root,map_name,scripts.campaign||own.is_some(),map.hour);
  (scripts.interp.host.clock,scripts.interp.host.pace)=(Some(clock),pace);
  // No script of the free play puts music on, while the table has some under these two names.
  if !scripts.campaign{
   if own.is_none(){
    scripts.interp.host.freeplay.challenge=challenge;
    scripts.interp.host.freeplay(map_name);
   }
   let name=if map_name.eq_ignore_ascii_case("dfreeplay"){"freeplay_d"}else{"freeplay"};
   scripts.interp.host.music=Music::load(root,name,0.0);
  }
  let sources:Vec<_>=commands.values().chain(&mission).collect();
  let read=assets::on_all_cores(&sources,|file|assets::read(file).ok().and_then(|bytes|em4_script::source(&bytes)).map(|source|em4_script::parse(&source)));
  for (file,script) in sources.into_iter().zip(read) {
   match script.map(|script|script.map(|script|scripts.install(&script))) {
    None=>{},
    Some(Ok(module))=>if Some(file)==mission.as_ref(){scripts.mission=Some(module);},
    Some(Err(error))=>{scripts.problems.insert(format!("{}: {error}",file.display()));},
   }
  }
  scripts
 }

 pub fn stage(&mut self)->&mut Stage{&mut self.interp.host}
 pub fn commands(&self)->usize{self.commands.len()}
 /// What scripts asked the game for that it does not offer yet.
 pub fn unknown(&self)->&BTreeSet<String>{&self.interp.unknown}

 /// Lets the mission set the map up, as the game does once the map is loaded.
 pub fn start(&mut self){
  self.tell_mission("OnLoad");
  // The missions of the campaign are objects, and theirs is called so.
  if self.mission_object.is_some(){self.tell_mission("Start");}
 }
 /// Tells the mission what it waits for: timers, who is in its triggers and that the camera has arrived. Asks it whether it is over.
 fn attend(&mut self,dt:f32){
  for (name,since) in self.interp.host.ring(){self.ask_mission("OnTimer",vec![Value::text(&name),Value::Float(since)]);}
  let now=self.interp.host.seconds;
  let stage=&mut self.interp.host;
  let chased=stage.film.chased().and_then(|who|stage.thing(who)).map(|thing|thing.position);
  if stage.film.step(now,f64::from(dt),chased){self.tell_mission("OnCameraTransitionFinished");}
  let mut up=Vec::new();
  self.interp.host.watched.retain(|&(id,due)|{if due<=now{up.push(id);}due>now});
  for id in up{self.ask_mission("OnPhysicsEvent",vec![handle(id)]);}
  if self.interp.host.countdown.is_some_and(|due|due<=now) {
   self.interp.host.countdown=None;
   self.tell_mission("OnCountDownEnded");
  }
  if now>=self.next.0 {
   self.next.0=now+LOOKS.0;
   let within=self.interp.host.triggered();
   self.interp.host.swing_gates(within.iter().map(|(trigger,_)|trigger.to_lowercase()).filter(|trigger|trigger.starts_with(GATE)).collect());
   for (trigger,who) in within {
    // The one before may have switched it off.
    if !self.interp.host.asleep.contains(&trigger.to_lowercase()){self.ask_mission("OnTrigger",vec![Value::text(&trigger),handle(who)]);}
   }
  }
  if self.outcome.is_none()&&self.interp.host.freeplay.over{self.finish("ID_CHALLENGE_LOST_CONTROL");}
  if self.outcome.is_none()&&now>=self.next.1 {
   self.next.1=now+LOOKS.1;
   // Missions add who is still in the water or on a roof to the hurt each time they are asked, so what lies there now is counted afresh.
   self.interp.host.counted.retain(|what,_|!["burning","burnt","injured","dead","contaminated"].iter().any(|now|what.starts_with(now)));
   let state=self.ask_mission("GetMissionState",Vec::new()).map_or(0,|state|state.int());
   if state!=FAILED&&state!=SUCCEEDED{return;}
   let score=if state==SUCCEEDED{self.interp.host.scored()}else{None};
   self.interp.host.score=score;
   let said=if state==FAILED{self.ask_mission("GetFailReason",Vec::new())}else{score.and_then(|_|self.ask_mission("GetSuccessComment",vec![Value::Native(Rc::from("MissionScoring"),0)]))};
   let key=said.map_or(String::new(),|said|said.to_text());
   let stage=&mut self.interp.host;
   stage.to_say.clear();
   stage.hush();
   stage.say(&key);
   let reason=self.interp.host.strings.get(&key.to_lowercase()).cloned().unwrap_or(key);
   self.outcome=Some(Outcome{won:state==SUCCEEDED,reason,score});
   // The tutorial names the first mission as the next when its last timer rings, which it winds up again every time it looks.
   if self.stage().desk.teaches&&state==SUCCEEDED{self.stage().desk.next=Some(1);}
   // Some scenes show how the mission is lost, and nothing ends them.
   self.interp.host.film.end(false,None,now);
  }
 }
 /// How long the game has been played, in seconds.
 pub fn seconds(&self)->f64{self.interp.host.seconds}
 pub fn challenged(&self)->bool{self.interp.host.freeplay.challenge}
 /// Ends a challenge and tells the player why, in the text of the game under this key.
 pub fn finish(&mut self,key:&str){
  let stage=&mut self.interp.host;
  stage.freeplay.over=true;
  let reason=stage.strings.get(&key.to_lowercase()).cloned().unwrap_or_default();
  self.outcome=Some(Outcome{won:false,reason,score:None});
 }
 /// Gives a mission of the campaign the larger budget of the easy level. The city between them has what was earned.
 pub fn ease(&mut self){
  let play=&mut self.interp.host.freeplay;
  if self.campaign&&play.city.is_none(){if let Some(funds)=&mut play.funds{funds.ease();}}
 }
 /// Calls what the mission has under this name: a method of its object, or a function of its script.
 fn tell_mission(&mut self,name:&str){self.ask_mission(name,Vec::new());}
 /// The same with what the game hands the mission, and gives its answer.
 /// Tells the mission what the player clicked in the window of a mod. A switch has turned by then.
 pub fn clicked(&mut self,number:usize,window:&str,part:&str,toggles:bool){
  if let Some(dialog)=self.stage().desk.dialogs.get_mut(number).filter(|_|toggles){dialog.switch(part,!dialog.on(part));}
  self.ask_mission("OnClickedElement",vec![Value::text(window),Value::text(part)]);
 }
 /// Tells the mission what runs into what: things that fall or are driven by it, with persons, vehicles and each other,
 /// and for what falls also with the ground, which is no thing.
 fn collide(&mut self,dt:f64){
  let hears=|name:&str|self.mission_object.as_ref().is_some_and(|object|self.interp.has_method(object,name));
  let (hits,moves)=(hears("OnCollision"),hears("OnCheckMoveCollision"));
  if !hits&&!moves||dt<=0.0{return;}
  let strikes=self.interp.host.strikes();
  let speeds:HashMap<u64,[f64;3]>=strikes.iter().filter_map(|strike|{
   let (now,was)=(self.interp.host.thing(strike.who)?.position,self.was.get(&strike.who)?);
   Some((strike.who,std::array::from_fn(|i|(now[i]-was[i])/dt)))
  }).collect();
  for Strike{who,whom,driven} in strikes {
   let Some(other)=whom else{if hits{self.ask_mission("OnCollision",vec![handle(who),Value::Int(0)]);}continue};
   if driven&&moves&&self.interp.host.thing(other).is_some_and(|thing|matches!(thing.kind,PERSON|VEHICLE)){self.ask_mission("OnCheckMoveCollision",vec![handle(who),handle(other)]);}
   // Whoever was told first may have taken one of them away or let it be passed through.
   if hits&&[who,other].iter().all(|&id|self.interp.host.thing(id).is_some_and(Thing::solid)){self.ask_mission("OnCollision",vec![handle(who),handle(other)]);}
   if let Some(&speed)=speeds.get(&who).filter(|_|driven){self.interp.host.shove(other,speed);}
  }
  self.was=self.interp.host.things.iter().filter(|thing|thing.strikes()).map(|thing|(thing.id,thing.position)).collect();
 }
 fn ask_mission(&mut self,name:&str,args:Vec<Value>)->Option<Value>{
  let result=match (self.mission_object.clone(),self.mission.clone()) {
   (Some(object),_) if self.interp.has_method(&object,name)=>Some(self.interp.call(&object,name,args)),
   (_,Some(module))=>self.interp.function(&module,name,args),
   _=>None,
  };
  match result? {
   Ok(answer)=>Some(answer),
   Err(error)=>{self.problems.insert(format!("{name}: {error}"));None},
  }
 }

 /// The commands of a thing that the player can give it now, each with whether a click runs it at
 /// once: those it has switched on, that a script shows and holds possible, and that have something on the map to be aimed at.
 pub fn offers(&mut self,id:u64)->Vec<(String,bool)>{
  let Some(thing)=self.interp.host.thing(id) else{return Vec::new()};
  let has:Vec<String>=thing.commands.iter().filter(|command|!thing.disabled.contains(&command.to_lowercase())).cloned().collect();
  has.into_iter().filter_map(|name|{
   let direct=self.commands.get(&name.to_lowercase()).filter(|command|command.shown)?.direct;
   if !self.possible(id,&name)||!self.shows(id,&name){return None;}
   // What is done with a double click on oneself takes one click here, and equipment comes from the nearest vehicle that has it.
   let direct=direct||self.commands[&name.to_lowercase()].rules.fetches||self.commands[&name.to_lowercase()].rules.twice&&self.takes(id,&name,id);
   Some((name,direct))
  }).collect()
 }
 /// The commands all of these can be given, as the game shows them for several that are selected.
 pub fn shared(&mut self,ids:&[u64])->Vec<(String,bool)>{
  let Some((&last,others))=ids.split_last() else{return Vec::new()};
  let mut offers=self.offers(last);
  if others.is_empty(){return offers;}
  // Of two that take turns, such as light on and light off, each fits only some of them, which is no reason to leave out both.
  for &id in others {
   for offer in self.offers(id){if !offers.contains(&offer){offers.push(offer);}}
  }
  offers.retain(|(name,_)|ids.iter().all(|&id|self.interp.host.thing(id).is_some_and(|thing|thing.commands.contains(name)&&!thing.disabled.contains(&name.to_lowercase()))&&self.possible(id,name)));
  let rules:Vec<(i64,bool)>=offers.iter().map(|(name,_)|{let rules=&self.commands[&name.to_lowercase()].rules;(if rules.fetches{0}else{rules.group},rules.leads)}).collect();
  // Without a first one, that of who is selected last counts.
  offers.into_iter().enumerate().filter(|&(at,_)|{
   let (group,leads)=rules[at];
   group==0||leads||!rules.iter().enumerate().any(|(other,rule)|rule.0==group&&(rule.1||other<at))
  }).map(|(_,offer)|offer).collect()
 }
 /// Whether a command that is possible has its button. Those of one group share a place, such as switching a light on and
 /// off, and each says when it is the one to be there.
 fn shows(&mut self,id:u64,command:&str)->bool{
  let Some((object,what))=self.commands.get(&command.to_lowercase()).map(|command|(command.object.clone(),command.rules.exists)) else{return false};
  (!self.interp.has_method(&object,"CheckGroupVisibility")||self.interp.call(&object,"CheckGroupVisibility",vec![handle(id)]).is_ok_and(|shown|shown.truth()))&&self.interp.host.exists(what)
 }
 /// The same with what fetches equipment folded away behind a button, unless the player has that open.
 pub fn buttons(&mut self,offers:Vec<(String,bool)>)->Vec<(String,bool)>{
  let (gear,mut shown):(Vec<_>,Vec<_>)=offers.into_iter().partition(|(name,_)|self.commands.get(&name.to_lowercase()).is_some_and(|command|command.rules.fetches));
  if gear.is_empty(){self.stage().desk.gear=false;}else{
   shown.push((FETCH.into(),true));
   if self.stage().desk.gear{shown.extend(gear);}
  }
  shown
 }
 /// What the player reads of a command: the game has a name for most of its own.
 /// Whether a command stays chosen once it has got a target.
 pub fn frees(&self,command:&str)->bool{self.commands.get(&command.to_lowercase()).is_some_and(|command|command.rules.frees)}
 pub fn stays(&self,command:&str)->bool{self.commands.get(&command.to_lowercase()).is_some_and(|command|command.rules.stays)}
 pub fn title(&mut self,command:&str)->String{self.stage().strings.get(&command.to_lowercase()).cloned().unwrap_or_else(||command.to_string())}
 /// Whether any command of a thing, or the one named, takes this target.
 pub fn wants(&mut self,id:u64,command:Option<&str>,target:u64)->bool{
  let commands:Vec<String>=match command {
   Some(command)=>vec![command.to_string()],
   None=>self.interp.host.thing(id).map(|thing|thing.commands.iter().filter(|command|!thing.disabled.contains(&command.to_lowercase())).cloned().collect()).unwrap_or_default(),
  };
  // Walking somewhere takes most things as a place, and the ground beside them does as well.
  commands.iter().any(|command|!command.eq_ignore_ascii_case("MoveTo")&&self.commands.get(&command.to_lowercase()).is_some_and(|known|self.interp.has_method(&known.object,"CheckTarget"))
   &&self.possible(id,command)&&self.takes(id,command,target)&&!self.refuses("OnCheckCommand",command,id,target))
 }
 /// Whether the mission lets the player send a vehicle to a place on the map.
 pub fn lets_send(&mut self,to:[f64;3])->bool{self.ask_mission("OnCheckSendToTarget",vec![Value::vector(to)]).is_none_or(|answer|matches!(answer,Value::Void)||answer.truth())}
 /// The player went back to where his vehicles gather.
 pub fn went_home(&mut self){self.tell_mission("OnJumpToEntryPoint");}
 /// The file with the picture of a command.
 pub fn picture(&self,command:&str)->Option<PathBuf>{
  if command==FETCH{return icon_file(self.interp.host.root.as_deref()?,"get");}
  self.commands.get(&command.to_lowercase())?.picture.clone()
 }
 /// Gives a thing a command that asks for a target: another thing, or the ground at `at`.
 /// `false` if the script of the command does not take that target.
 pub fn aim(&mut self,id:u64,command:&str,target:Option<u64>,at:[f64;3])->bool{
  let Some(target)=self.fits(id,command,target,at) else{return false};
  if self.frees(command){self.interp.host.let_go.push(id);}
  self.interp.host.push(id,INSERT,Action::Execute{command:command.to_string(),target,child:0});
  self.interp.host.answer(id,command);
  true
 }
 /// What a command would be carried out on if it were aimed there, `None` if its script does not take that.
 pub fn fits(&mut self,id:u64,command:&str,target:Option<u64>,at:[f64;3])->Option<u64>{
  if !self.interp.host.obeys(id){return None;}
  let ground=self.interp.host.ground(at);
  let target=target.unwrap_or(ground);
  (self.takes(id,command,target)&&!self.refuses("OnCheckCommand",command,id,target)).then_some(target)
 }
 /// The name of the pointer of a command: what its script says, else that of its picture, else its own.
 pub fn pointer(&self,command:&str)->String{self.commands.get(&command.to_lowercase()).map_or(String::new(),|command|command.pointer.clone())}
 /// Whether the mission has a say in a command and says no.
 fn refuses(&mut self,event:&str,command:&str,id:u64,target:u64)->bool{
  let target=if target==0{Value::Void}else{handle(target)};
  self.ask_mission(event,vec![Value::text(command),handle(id),target]).is_some_and(|answer|!matches!(answer,Value::Void)&&!answer.truth())
 }
 fn takes(&mut self,id:u64,command:&str,target:u64)->bool{
  let Some((object,kinds,restrictions))=self.commands.get(&command.to_lowercase()).map(|command|(command.object.clone(),command.targets,command.rules.restrictions)) else{return false};
  if !self.interp.host.allowed(target,restrictions){return false;}
  // A street is floor to a command that names only the floor.
  let kind=self.interp.host.thing(target).map_or(0,|thing|if thing.kind==STREET{STREET|FLOOR}else{thing.kind});
  kinds.map_or(true,|kinds|kinds&kind!=0)&&(!self.interp.has_method(&object,"CheckTarget")||match self.interp.call(&object,"CheckTarget",vec![handle(id),handle(target),Value::Int(0)]) {
   Ok(takes)=>takes.truth(),
   Err(error)=>{self.problems.insert(format!("{command}: {error}"));false},
  })
 }
 /// Takes in a vehicle the player called, with its crew on its seats, and tells the mission that it is there.
 pub fn enlist(&mut self,unit:&assets::UnitSpec,position:[f64;3],rotation:[f64;9])->u64{self.send_in(unit,position,rotation,&[])}
 /// The same for one that drives on to other places. Missions ask how many those are when they hear of it.
 pub fn send_in(&mut self,unit:&assets::UnitSpec,position:[f64;3],rotation:[f64;9],way:&[[f64;3]])->u64{
  let id=self.stage().bring(unit,position,rotation);
  for &to in way{self.stage().push(id,APPEND,Action::Move{to,going:false});}
  self.ask_mission("OnSquadVehicleArrived",vec![handle(id)]);
  for person in self.interp.host.riders(id){self.ask_mission("OnSquadArrived",vec![handle(person)]);}
  // Only now, since missions count what it has to do.
  let stage=self.stage();
  if stage.triggers.iter().any(|trigger|trigger.area.name.to_lowercase().starts_with(GATE)&&trigger.area.contains(position.map(|v|v as f32))){stage.push(id,INSERT,Action::Wait(GATE_TIME));}
  id
 }
 /// Puts what came with the transport plane where the map has it unloaded, each service in its own areas. Nobody else can be
 /// called after that. This comes before the mission begins, which looks then who is there.
 pub fn unload(&mut self,freight:&Freight,names:&[String],areas:&[Area]){
  let stage=self.stage();
  stage.freeplay.funds=Some(Funds::mission(0));
  let (mut units,levels)=(freight.units.clone(),stage.freeplay.levels.clone());
  if let Some(root)=&stage.root{assets::train(&mut units,&assets::schools(root),&levels);}
  let mut there:HashMap<&str,usize>=HashMap::new();
  for name in names {
   let Some(i)=units.iter().position(|unit|unit.name==*name) else{continue};
   let (unit,vehicle)=(&units[i],freight.vehicle(i));
   let kind=if vehicle{"area_vehicle_"}else{"area_person_"};
   let own=format!("{kind}{}",unit.group.get(..3).unwrap_or_default().to_lowercase());
   let Some(area)=areas.iter().find(|area|area.name.eq_ignore_ascii_case(&own)).or_else(||areas.iter().find(|area|area.name.to_lowercase().starts_with(kind))) else{continue};
   let count=there.entry(&area.name).or_default();
   let (position,rotation)=berth(area,if vehicle{None}else{Some(*count)});
   *count+=1;
   let id=if vehicle {
    let id=stage.bring(&assets::UnitSpec{crew:Vec::new(),..unit.clone()},position,rotation);
    if let Some(parked)=stage.thing_mut(id){parked.blue=false;}
    id
   }else{
    let id=stage.next_id;
    let prototype=unit.crew.first().unwrap_or(&unit.prototype);
    let mut person=Thing::new(id,"Unnamed",&stage.called(prototype),PERSON,position);
    (person.rotation,person.skills)=(rotation,unit.skills.get(prototype).cloned().unwrap_or_default());
    stage.add(person);
    if stage.handles_dogs(id) {
     let dog=stage.next_id;
     stage.add(Thing::new(dog,"Unnamed",RESCUE_DOG,PERSON,[position[0]+DOG_BESIDE,position[1],position[2]]));
     stage.changes.push(Change::Created(dog));
    }
    id
   };
   stage.changes.push(Change::Created(id));
  }
 }
 /// What a right click means to a thing, as in the game: of its commands that take a target, the one with the
 /// highest priority that takes this one. Of equal ones the command a script gave it last comes first.
 /// Gives the thing that command and returns its name.
 // shortcut: what the game does with equal priorities is not known. A firefighter of AUBPlus with a tool in his hand has
 // the command to use it from a script, and would only look at the wreck again if his own commands came first.
 pub fn default_command(&mut self,id:u64,target:Option<u64>,at:[f64;3])->Option<String>{
  self.willing(id,target,at).into_iter().find(|name|self.aim(id,name,target,at))
 }
 /// The command `default_command` would give, without giving it.
 pub fn meant(&mut self,id:u64,target:Option<u64>,at:[f64;3])->Option<String>{
  self.willing(id,target,at).into_iter().find(|name|self.fits(id,name,target,at).is_some())
 }
 /// The commands of a thing that take a target, the first choice first.
 fn willing(&mut self,id:u64,target:Option<u64>,at:[f64;3])->Vec<String>{
  let ground=self.interp.host.ground(at);
  let Some(thing)=self.interp.host.thing(id) else{return Vec::new()};
  let given=thing.given.clone();
  let candidates:Vec<(Value,String)>=thing.commands.iter().filter(|name|!thing.disabled.contains(&name.to_lowercase())).filter_map(|name|{
   let command=self.commands.get(&name.to_lowercase()).filter(|command|!command.direct||target==Some(id))?;
   self.interp.has_method(&command.object,"CheckTarget").then(||(command.object.clone(),name.clone()))
  }).collect();
  // All of them are asked before the highest is picked: `CheckTarget` sets the priority too, by the target and the keys held.
  let mut willing=Vec::new();
  for (object,name) in candidates {
   if !self.possible(id,&name)||!self.takes(id,&name,target.unwrap_or(ground)){continue;}
   let priority=self.interp.host.priorities.iter().find(|(set,_)|same(set,&object)).map_or(0,|&(_,priority)|priority);
   willing.push((std::cmp::Reverse(priority),std::cmp::Reverse(given.iter().position(|command|command.eq_ignore_ascii_case(&name))),name));
  }
  willing.sort();
  willing.into_iter().map(|(_,_,name)|name).collect()
 }
 /// Whether the script of a command holds it possible for a thing now.
 fn possible(&mut self,id:u64,command:&str)->bool{
  let Some((object,rules))=self.commands.get(&command.to_lowercase()).map(|command|(command.object.clone(),command.rules.clone())) else{return false};
  if !self.interp.host.able(id,&rules){return false;}
  !self.interp.has_method(&object,"CheckPossible")||self.interp.call(&object,"CheckPossible",vec![handle(id)]).is_ok_and(|possible|possible.truth())
 }
 /// Has a thing carry out one of its commands on itself, before whatever else it is doing.
 pub fn order(&mut self,id:u64,command:&str){
  let target=if self.commands.get(&command.to_lowercase()).is_some_and(|command|command.rules.fetches){self.fetches(id,command)}else{Some(id)};
  let Some(target)=target.filter(|&target|!self.refuses("OnCheckCommand",command,id,target)) else{return};
  if self.frees(command){self.interp.host.let_go.push(id);}
  self.interp.host.push(id,INSERT,Action::Execute{command:command.to_string(),target,child:0});
  self.interp.host.answer(id,command);
 }

 /// The nearest vehicle a command for equipment can be aimed at.
 fn fetches(&mut self,id:u64,command:&str)->Option<u64>{
  let at=self.interp.host.thing(id)?.position;
  let mut cars:Vec<(f64,u64)>=self.interp.host.things().filter(|thing|thing.kind==VEHICLE&&thing.visible()).map(|thing|((thing.position[0]-at[0]).hypot(thing.position[1]-at[1]),thing.id)).collect();
  cars.sort_by(|a,b|a.0.total_cmp(&b.0));
  cars.into_iter().map(|car|car.1).find(|&car|self.takes(id,command,car))
 }
 /// Lets the mission look at the game, which it does with every frame.
 pub fn update(&mut self){self.tell_mission("Update");}

 /// Lets a shot that was fired at something do what it does.
 fn hit(&mut self,by:u64,target:u64,at:[f64;3],kind:i64,power:f64){
  self.ask_mission("OnHit",vec![handle(by),handle(target),Value::vector(at)]);
  let stage=&mut self.interp.host;
  if kind==PERSON {
   // The game calls it the final shot, until marksmen have learnt to hit no more than an arm or a leg.
   let last=stage.thing(by).is_some_and(|marksman|marksman.yours&&marksman.equipment==RIFLE&&!marksman.skills.contains(&3));
   if stage.harm(target,SHOT,power,1.0) {
    if let Some(mark)=stage.thing_mut(target).filter(|_|last){mark.dead=true;}
    self.ask_mission("OnPersonInjured",vec![handle(target)]);
   }
  } else if let Some(mark)=stage.thing_mut(target) {
   mark.health-=power;
   if mark.health<=0.0&&kind==VEHICLE{for fallen in stage.explode(target){self.ask_mission("OnPersonInjured",vec![handle(fallen)]);}}
  }
 }
 /// Tells the mission that a thing has done something to another.
 // shortcut: only arrests and putting somebody in a vehicle are told; tell the others once a mission steers by them.
 fn tell_done(&mut self,id:u64,target:u64,name:&str){self.tell_with(id,[target as i64 as f64,0.0,0.0,0.0],name);}
 fn tell_with(&mut self,id:u64,told:[f64;4],name:&str){
  if MERITS.contains(&name){*self.interp.host.merits.entry(id).or_default()+=1;}
  self.interp.host.asked=Some((id,told));
  self.interp.host.written.take();
  self.ask_mission("OnPostAction",vec![Value::text(name),Value::Native(Rc::from("ActionCallback"),0)]);
  self.interp.host.asked=None;
 }
 /// What was thrown comes down: a grenade blinds, a bottle burns, a stone hits whoever stands there and lies about for a while.
 fn land(&mut self,id:u64,flight:Flight){
  let Flight{what,by,to,power,tells,..}=flight;
  let stage=&mut self.interp.host;
  let near=|stage:&Stage,reach:f64|->Vec<u64>{stage.standing().filter(|person|person.id!=by&&distance(to,person.position)<=reach).map(|person|person.id).collect()};
  if what==STONE {
   let lies=power.max(stage.thing(by).and_then(|thrower|thrower.stones).unwrap_or(0.0));
   stage.push(id,NEW_LIST,Action::Wait(lies as f32));
   stage.push(id,APPEND,Action::Delete);
   if let Some(&hit)=near(stage,STONES.0).first() {
    self.ask_mission("OnHit",vec![handle(by),handle(hit),Value::vector(to)]);
    if self.interp.host.harm(hit,BLAST,STONES.1,1.0){self.ask_mission("OnPersonInjured",vec![handle(hit)]);}
   }
   if !tells{return;}
   let stage=&self.interp.host;
   let struck=stage.things().filter(|thing|thing.kind==OBJECT&&!thing.hidden&&thing.id!=id).map(|thing|(distance(to,thing.position),thing.id)).min_by(|a,b|a.0.total_cmp(&b.0)).map_or(0,|thing|thing.1);
   self.ask_mission("OnContact",vec![handle(id),handle(struck),Value::Float(to[0]),Value::Float(to[1]),Value::Float(to[2]),Value::Float(1.0)]);
   return;
  }
  let (effect,lasts,sound)=if what==GRENADE{("flashgrenade",1.0,BANG)}else{("molotov02",3.0,BLAZE)};
  let blaze=stage.next_id;
  stage.add(Thing::new(blaze,"","",OBJECT,to));
  stage.push(blaze,NEW_LIST,Action::Emit(effect.into(),lasts,lasts));
  stage.push(blaze,APPEND,Action::Delete);
  stage.push(id,NEW_LIST,Action::Delete);
  stage.play(sound.into(),Some(to),false);
  if what==GRENADE{stage.blind(to);return;}
  let lit=stage.ignite(to);
  let burnt=near(stage,BURNS.0);
  // shortcut: how strong scripts say the bottle is does not matter; use it once a throw is seen to do less.
  if let Some(lit)=lit{self.ask_mission("OnStartBurning",vec![handle(lit)]);}
  for who in burnt{if self.interp.host.harm(who,FIRE,BURNS.1,1.0){self.ask_mission("OnPersonInjured",vec![handle(who)]);}}
 }
 /// Works through the actions scripts gave to things: waits pass, commands run, owners are deleted.
 pub fn step(&mut self,dt:f32){
  self.interp.host.seconds+=f64::from(dt);
  self.interp.host.tick=f64::from(dt);
  let now=self.interp.host.seconds;
  let gone:BTreeSet<u64>=self.interp.host.things.iter().filter(|thing|thing.gone&&thing.hum!=0).map(|thing|thing.id).collect();
  self.interp.host.sounds.retain(|_,sound|sound.ends>now&&!sound.follows.is_some_and(|id|gone.contains(&id)));
  self.interp.host.speak();
  self.interp.host.sound_doors();
  self.interp.host.lay_hoses();
  self.interp.host.wail();
  self.interp.host.rumble();
  self.interp.host.bustle();
  self.interp.host.cry();
  self.interp.host.weather.step(f64::from(dt));
  self.interp.host.hear_weather();
  self.interp.host.events(f64::from(dt));
  self.interp.host.signal(dt);
  for vehicle in self.interp.host.run_trains(dt.into()) {
   let stage=&mut self.interp.host;
   // Two wagons can reach it in the same moment.
   if let Some(rammed)=stage.thing_mut(vehicle).filter(|vehicle|vehicle.burnt<BURNT) {
    rammed.health=0.0;
    for fallen in stage.explode(vehicle){self.ask_mission("OnPersonInjured",vec![handle(fallen)]);}
   }
  }
  self.interp.host.pull();
  self.interp.host.clock=Some((self.interp.host.hour()+f64::from(dt)*self.interp.host.pace).rem_euclid(86400.0));
  self.attend(dt);
  // The mission hears what fire does to things, and may say no to an explosion.
  for (event,id) in self.interp.host.spread(f64::from(dt)) {
   // What the mission is asked about is an object, and a place of the map that burns is none.
   let object=self.interp.host.thing(id).is_some_and(|thing|thing.kind!=LOOSE_FIRE);
   let refused=object&&self.ask_mission(event,vec![handle(id)]).is_some_and(|answer|!answer.truth());
   if event!="OnExplode"{continue;}
   let stage=&mut self.interp.host;
   if !refused {
    for fallen in stage.explode(id){self.ask_mission("OnPersonInjured",vec![handle(fallen)]);}
    continue;
   }
   let places=stage.fire_places(id);
   let Some(thing)=stage.thing_mut(id) else{continue};
   for ((fire,spent),_) in thing.fires.iter_mut().zip(&mut thing.spent).zip(&places).filter(|(_,place)|place.material.explodes){(*fire,*spent)=((false,0.0),0.0);}
  }
  self.interp.host.rinse(dt);
  self.interp.host.fall(f64::from(dt));
  self.collide(f64::from(dt));
  for (id,flight) in self.interp.host.soar(){self.land(id,flight);}
  let now=self.interp.host.seconds;
  for thing in self.interp.host.things.iter_mut().filter(|thing|thing.dazed.is_some_and(|until|until<=now||thing.guard.is_some()||thing.hurt.is_some())) {
   thing.dazed=None;
   if thing.animation=="getblended"{thing.animation.clear();thing.acting=false;}
  }
  self.interp.host.attack();
  self.interp.host.tend();
  for (car,mark) in self.interp.host.drive_by(){
   let (from,at,weapon)={let stage=&self.interp.host;let Some((Some(from),Some(mark)))=Some((stage.thing(car).map(|car|car.position),stage.thing(mark).map(|mark|mark.position))) else{continue};(from,mark,stage.gun(car))};
   let Some(weapon)=weapon else{continue};
   self.interp.host.play(SHOT_SOUND.into(),Some(from),false);
   self.hit(car,mark,at,PERSON,weapon.power);
  }
  self.interp.host.scatter();
  self.interp.host.stream(dt.into());
  self.interp.host.hold_up();
  for fallen in self.interp.host.sicken(f64::from(dt)){self.ask_mission("OnPersonInjured",vec![handle(fallen)]);}
  // A hurt person gets worse, also while it is treated but not while it is held, and dies if nobody brings it back in time.
  let treated:Vec<(u64,bool)>=self.interp.host.things().filter_map(|t|match t.actions.front(){Some(&Action::Heal{patient,hold})=>Some((patient,hold)),_=>None}).collect();
  let stage=&mut self.interp.host;
  let loaded:Vec<u64>=stage.things().filter(|t|t.kind==VEHICLE&&!t.transports.is_empty()).map(|t|t.id).collect();
  let mut nursed=Vec::new();
  for vehicle in loaded{if stage.nursed(vehicle){nursed.extend(stage.patients(vehicle));}}
  for thing in stage.things.iter_mut().filter(|t|t.hurt.is_some()&&!t.dead&&!t.gone&&!t.hidden) {
   if let Some((left,_))=&mut thing.lapsed {
    if treated.iter().any(|who|who.0==thing.id){continue;}
    *left-=f64::from(dt);
    if *left<=0.0{thing.dead=true;stage.changes.push(Change::Child(thing.id));}
   }else if !nursed.contains(&thing.id)&&!treated.contains(&(thing.id,true)) {
    thing.life=(thing.life-thing.drain*f64::from(dt)).max(0.0);
    if thing.life<=0.0&&thing.role!=ANIMAL{thing.lapsed=Some((REVIVABLE,0.0));}
   }
  }
  let stage=&mut self.interp.host;
  let mut died=Vec::new();
  for person in stage.things.iter().filter(|person|person.kind==PERSON&&!person.gone&&person.hurt.is_some()) {
   stage.injured.entry(person.id).or_insert(person.role);
   if person.dead&&stage.killed.insert(person.id,person.role).is_none(){died.push(person.id);}
  }
  for id in died{self.ask_mission("OnPersonKilled",vec![handle(id)]);}
  // Who is led by one that falls or is no more gets away.
  let lost:Vec<u64>=self.interp.host.things.iter().filter(|t|t.leads.is_some()&&(t.gone||t.hurt.is_some())).map(|t|t.id).collect();
  for id in lost{self.interp.host.free(id);}
  // What is set on a path and has nothing else to do follows it.
  let idle:Vec<(u64,(usize,bool))>=self.interp.host.things().filter(|t|t.actions.is_empty()&&!t.hidden&&t.hurt.is_none()&&!t.arrested&&t.guard.is_none()&&!t.seated()&&!t.carried()).filter_map(|t|Some((t.id,t.path?))).collect();
  for (id,(path,forward)) in idle{self.interp.host.follow(id,path,forward,NEW_LIST);}
  // A coupled hose whose holder aims by himself takes on the nearest thing that burns within its reach.
  let stage=&mut self.interp.host;
  let aiming:Vec<(u64,[f64;3])>=stage.things().filter(|t|t.auto&&t.hose.is_some()&&t.actions.is_empty()).map(|t|(t.id,t.position)).collect();
  for (id,at) in aiming {
   let far=|t:&Thing|(t.position[0]-at[0]).hypot(t.position[1]-at[1]);
   let Some((target,to))=stage.things().filter(|t|!t.hidden&&t.burning()&&t.kind!=LOOSE_FIRE&&far(t)<=JET.0).min_by(|a,b|far(a).total_cmp(&far(b))).map(|t|(t.id,t.position)) else{continue};
   stage.push(id,NEW_LIST,Action::Turn(to,target));
   stage.fight(id,APPEND,target,JET.1,false);
  }
  self.interp.host.drag();
  self.interp.host.puncture();
  self.interp.host.pour();
  for (id,house,enters) in std::mem::take(&mut self.interp.host.crossed){self.tell_done(id,house,if enters{"EActionEnterHouse"}else{"EActionLeaveHouse"});}
  let busy:Vec<u64>=self.interp.host.things().filter(|t|!t.actions.is_empty()).map(|t|t.id).collect();
  for id in busy {
   let mut passed=dt;
   for _ in 0..ACTIONS_PER_STEP {
    let stage=&mut self.interp.host;
    let flies=matches!(stage.thing(id).and_then(|thing|thing.actions.front()),Some(Action::Move{..}))&&stage.flies(id).is_some();
    let Some(thing)=stage.thing_mut(id) else{break};
    if thing.dazed.is_some()||thing.halts()&&matches!(thing.actions.front(),Some(Action::Move{..})){break;}
    match thing.actions.front_mut() {
     None=>break,
     Some(&mut Action::Move{to,..}) if flies=>{thing.actions[0]=Stage::hover(to);},
     Some(&mut Action::Fly{after,..})=>{
      if !stage.fly(id,passed.into()){break;}
      if let Some(thing)=stage.thing_mut(id){thing.actions.pop_front();}
      self.tell_done(id,after.unwrap_or(0),"EActionFlyTo");
      break;
     },
     // The first half of the time the rope goes down, in the second it comes up with the person.
     Some(&mut Action::Winch{person,stretcher,ref mut left})=>{
      let before=*left;
      *left-=passed;
      let (left,place)=(*left,thing.position);
      let free=!stretcher||stage.stretched(id).is_none();
      let Some(lifted)=stage.thing_mut(person).filter(|person|free&&person.inside.is_none()&&!person.carried()&&!person.dead) else{
       if let Some(thing)=stage.thing_mut(id){thing.actions.pop_front();}
       stage.unwinch(person);
       continue;
      };
      if left>0.0 {
       if left<FLIGHT.5/2.0 {
        lifted.free=true;
        for i in 0..3{lifted.position[i]+=(place[i]-lifted.position[i])*f64::from(passed/before);}
        stage.changes.push(Change::Moved(person));
       }
       stage.open_side(id);
       break;
      }
      (lifted.free,lifted.house)=(false,None);
      lifted.actions.clear();
      stage.transport(person,Some(id));
      if let Some(thing)=stage.thing_mut(id){thing.actions.pop_front();if stretcher{thing.stretcher=Some(person);}}
      self.tell_done(id,person,if stretcher{"EActionLiftWithRope"}else{"EActionEvacuatePerson"});
     },
     Some(&mut Action::LetDown{engineer,left})=>{
      let place=thing.position;
      let engineer=match engineer {
       Some(engineer)=>Some(engineer),
       None=>stage.engineer(id).inspect(|&engineer|stage.board(engineer,id,false)),
      };
      let floor=stage.floor_height(place[0],place[1]).unwrap_or(0.0).max(place[2]-FLIGHT.0);
      let left=left-passed;
      let Some(down)=engineer.and_then(|engineer|stage.thing_mut(engineer)).filter(|engineer|engineer.inside.is_none()) else{
       if let Some(thing)=stage.thing_mut(id){thing.actions.pop_front();}
       continue;
      };
      // He is down after half the time, then the rope comes up again.
      let way=f64::from(((FLIGHT.5-left)/(FLIGHT.5/2.0)).min(1.0));
      if way<1.0||down.free{(down.position,down.free)=([place[0],place[1],place[2]+(floor-place[2])*way],way<1.0);}
      let engineer=down.id;
      stage.changes.push(Change::Moved(engineer));
      stage.open_side(id);
      let Some(thing)=stage.thing_mut(id) else{continue};
      if left>0.0{thing.actions[0]=Action::LetDown{engineer:Some(engineer),left};break;}
      thing.actions.pop_front();
      self.tell_done(id,engineer,"EActionLetDownEngineer");
     },
     Some(Action::Unfasten)=>{
      thing.actions.pop_front();
      let Some(person)=stage.stretched(id) else{continue};
      stage.board(person,id,false);
      self.tell_done(id,person,"EActionUnfastenPerson");
     },
     Some(Action::Wait(left)|Action::Emit(_,left,_))=>{
      *left-=passed;
      if *left>0.0{break;}
      // The time of this step is spent; a wait that follows starts with the next one.
      passed=0.0;
      thing.actions.pop_front();
     },
     Some(&mut Action::Ride(halt,ref mut left))=>{
      *left-=passed;
      let waits=*left>0.0;
      let door=stage.boarding.contains(&halt).then(||stage.halts[halt].clone());
      if waits&&door.is_none(){break;}
      let Some(thing)=stage.thing_mut(id) else{break};
      thing.actions.pop_front();
      // Who has waited for nothing walks on.
      let Some(halt)=door else{continue};
      thing.actions=[Action::Move{to:std::array::from_fn(|i|f64::from(halt.kerb[i])+TO_DOOR*f64::from(halt.road[i]-halt.kerb[i])),going:false},Action::Delete].into();
     },
     // One that is led goes where it is led, and is not at the end of the line it was on.
     Some(Action::Move{..}|Action::Finish(_)) if thing.guard.is_some()=>{thing.actions.pop_front();},
     // Who stands in a basket gets out of it first, and a ladder is taken in before it drives.
     Some(&mut Action::Move{to,..}) if thing.basket=>{thing.actions[0]=Action::Dismount(Some(to));},
     Some(Action::Move{going:false,..}) if thing.ladder.is_some()||thing.boom.is_some()=>thing.actions.push_front(Action::Deinstall),
     Some(&mut Action::Install(house))=>{
      let stand=thing.ladder.get_or_insert_with(Stand::default);
      stand.house=house;
      stand.out=(stand.out+passed/LADDER.3).min(1.0);
      if stand.out<1.0{break;}
      thing.actions.pop_front();
      self.tell_done(id,house.unwrap_or(0),"EActionInstall");
     },
     Some(&mut Action::Aim(up))=>{
      thing.actions.pop_front();
      thing.aiming=up;
      (thing.animation,thing.acting)=(if up{AIMS}else{""}.into(),up);
     },
     Some(&mut Action::Shoot{target,left,chases})=>{
      let from=thing.position;
      let shooter=&*thing;
      let (walks,house)=(!shooter.aiming&&![RIFLE,GUN].contains(&shooter.equipment),shooter.house);
      let weapon=stage.thing(id).and_then(|shooter|stage.weapon(shooter));
      let mark=stage.is_mark(target).then(||stage.thing(target)).flatten().map(|mark|(mark.position,mark.kind,mark.house));
      let (Some(weapon),Some((at,kind,other)))=(weapon,mark) else{
       if let Some(thing)=stage.thing_mut(id){thing.actions.pop_front();if !thing.aiming&&thing.fired.is_some(){thing.animation.clear();thing.acting=false;}}
       self.tell_done(id,target,"EActionShoot");
       continue;
      };
      let far=distance(from,at);
      if far>weapon.reach {
       if !walks||chases==0||house!=other{if let Some(thing)=stage.thing_mut(id){thing.actions.pop_front();}continue;}
       if let Some(Action::Shoot{chases,..})=stage.thing_mut(id).and_then(|thing|thing.actions.front_mut()){*chases-=1;}
       let share=weapon.reach*CLOSER/far;
       stage.push(id,INSERT,Action::Move{to:std::array::from_fn(|i|at[i]+(from[i]-at[i])*share),going:false});
       continue;
      }
      let left=left-passed;
      if let Some(Action::Shoot{left:kept,..})=stage.thing_mut(id).and_then(|thing|thing.actions.front_mut()){*kept=if left>0.0{left}else{weapon.pause as f32};}
      if left>0.0{break;}
      if weapon.shoots.is_empty(){self.ask_mission("OnDummyRifleShoot",vec![handle(id),handle(target)]);}
      else {
       stage.face(id,at);
       let now=stage.seconds;
       if let Some(thing)=stage.thing_mut(id){(thing.animation,thing.acting,thing.fired)=(weapon.shoots.into(),true,Some(now));}
       stage.play(SHOT_SOUND.into(),Some(from),false);
      }
      // The walls of a house take the shots that come from outside.
      // shortcut: so do those of the open side somebody stands at; look for doors and windows once a siege needs them.
      if house!=other{break;}
      // shortcut: every other shot hits, and what the mission answers is not looked at; let some miss once a fight is seen to end too soon.
      let (target,at,kind)=self.interp.host.bystander(id,from,at).map_or((target,at,kind),|(other,at)|(other,at,PERSON));
      self.hit(id,target,at,kind,weapon.power);
      break;
     },
     Some(&mut Action::Throw{what,to,power,at,ref mut left})=>{
      let missile=&MISSILES[what];
      let Some(left)=left else {
       *left=Some(THROW.3);
       thing.equip(missile.gear);
       if missile.gear==0{thing.held=format!("{MODELS}Equipment/{}.v3o",missile.model);}
       (thing.animation,thing.acting)=(missile.swing.into(),true);
       stage.face(id,to);
       continue;
      };
      let held=*left>0.0;
      *left-=passed;
      let over=*left<=if at.is_some(){-THROW.4}else{0.0};
      if held&&*left<=0.0 {
       thing.equip(0);
       thing.held.clear();
       (thing.animation,thing.acting)=(String::new(),false);
       if over{thing.actions.pop_front();}
       let Some(flying)=stage.hurl(id,what,to,power) else{continue};
       self.tell_with(id,[0.0,0.0,0.0,flying as f64],missile.event);
       // Missions switch on by the fifth parameter that they hear what a stone hits.
       let stage=&mut self.interp.host;
       let tells=stage.wrote(4).is_some();
       if let Some(flight)=stage.thing_mut(flying).and_then(|missile|missile.flight.as_mut()){flight.tells=tells;}
      } else if over{thing.actions.pop_front();}
      if !over{break;}
     },
     Some(&mut Action::Lay(to))=>{
      thing.actions.pop_front();
      if let Some(block)=stage.unroll(id,to) {
       if let Some(thing)=stage.thing_mut(id){thing.actions.push_front(Action::Wait(BLOCKS.3 as f32));}
       self.tell_with(id,[block as f64,0.0,ROADBLOCK as f64,0.0],"EActionUseEquipment");
      }
     },
     Some(&mut Action::Gather(block))=>{thing.actions.pop_front();stage.push(block,NEW_LIST,Action::Delete);},
     Some(&mut Action::Pour(on))=>{
      thing.actions.pop_front();
      // Where it aims is found before the next step is over.
      thing.pours=on.then_some(thing.position);
     },
     Some(&mut Action::Shine(on))=>{
      thing.actions.pop_front();
      if thing.lights.special!=on {
       thing.lights.special=on;
       // It does not drive off before the mast is down.
       thing.actions.push_front(Action::Wait(MAST_TIME));
       stage.changes.push(Change::Child(id));
      }
     },
     Some(&mut Action::Launch(landing))=>{
      if !stage.slide(id,passed,true){break;}
      if let Some(truck)=stage.thing_mut(id){truck.actions.pop_front();}
      if let Some(boat)=stage.launch(id,landing){self.tell_done(id,boat,"EActionUnload");}
     },
     Some(Action::Ashore)=>{
      thing.actions.pop_front();
      for who in stage.ashore(id){self.tell_done(who,id,"EActionLeaveCar");}
     },
     Some(&mut Action::Bridge(place))=>{
      if !stage.lay(id,place,passed){break;}
      if let Some(thing)=stage.thing_mut(id){thing.actions.pop_front();}
      self.tell_done(id,u64::from(place),"EActionInstall");
     },
     Some(&mut Action::Basket(up))=>{
      let Some(stand)=thing.ladder.as_mut().filter(|stand|stand.out>=1.0&&(!up||stand.house.is_some())) else{thing.actions.pop_front();continue};
      stand.up=(stand.up+if up{passed}else{-passed}/LADDER.4).clamp(0.0,1.0);
      let (there,house)=(stand.up==if up{1.0}else{0.0},stand.house.unwrap_or(0));
      if there{thing.actions.pop_front();}
      stage.hoist_basket(id);
      if !there{break;}
      self.tell_done(id,house,if up{"EActionBasketUp"}else{"EActionBasketDown"});
     },
     Some(&mut Action::Swing(target))=>{
      let (ladder,to)=(thing.inside.filter(|_|thing.basket),stage.thing(target).map(|target|target.position));
      let done=ladder.zip(to).and_then(|(ladder,to)|{
       let vehicle=stage.thing_mut(ladder)?;
       let wanted=(to[1]-vehicle.position[1]).atan2(to[0]-vehicle.position[0]);
       let stand=vehicle.ladder.as_mut().filter(|stand|stand.out>=1.0&&stand.house.is_none())?;
       // While it lies on the vehicle the way up brings the turn with it.
       let now=stand.bearing.filter(|_|stand.up>0.0).unwrap_or(wanted);
       use std::f64::consts::PI;
       let off=(wanted-now+PI).rem_euclid(2.0*PI)-PI;
       let step=SPOUT.3*f64::from(passed);
       stand.bearing=Some(now+off.clamp(-step,step));
       stand.up=(stand.up+passed/LADDER.4).min(1.0);
       Some(stand.up>=1.0&&off.abs()<=step)
      });
      if let (Some(ladder),Some(_))=(ladder,done){stage.hoist_basket(ladder);}
      if done==Some(false){break;}
      if let Some(thing)=stage.thing_mut(id){thing.actions.pop_front();}
      if done.is_some(){self.tell_done(id,target,"EActionTurnBase");}
     },
     // With a load on the hook it stays where it is.
     Some(Action::Deinstall) if thing.boom.is_some()&&thing.cargo.is_some()=>thing.actions.clear(),
     Some(Action::Deinstall) if thing.boom.is_some()=>{
      let left=thing.boom.map_or(0.0,|(_,out)|out-passed/ARM_OUT);
      thing.boom=thing.boom.filter(|_|left>0.0).map(|(at,_)|(at,left));
      if left>0.0{break;}
      thing.actions.pop_front();
      self.tell_done(id,0,"EActionDeinstall");
     },
     Some(Action::Deinstall)=>{
      let Some(stand)=thing.ladder.as_mut() else{thing.actions.pop_front();continue};
      if stand.up>0.0{thing.actions.push_front(Action::Basket(false));continue;}
      stand.out-=passed/LADDER.3;
      if stand.out>0.0{break;}
      thing.ladder=None;
      thing.actions.pop_front();
      if let Some(person)=stage.in_basket(id){stage.dismount(person);}
      self.tell_done(id,0,"EActionDeinstall");
     },
     // The ladder may still be on its way to where one gets in.
     Some(&mut Action::Mount(ladder))=>{
      let Some(stand)=stage.thing(ladder).filter(|_|stage.in_basket(ladder).is_none()) else{if let Some(thing)=stage.thing_mut(id){thing.actions.pop_front();}continue};
      if stand.actions.iter().any(|action|matches!(action,Action::Install(_)|Action::Basket(_)|Action::Deinstall)){break;}
      if let Some(thing)=stage.thing_mut(id){thing.actions.pop_front();(thing.inside,thing.basket)=(Some(ladder),true);}
      stage.hoist_basket(ladder);
      self.tell_done(id,ladder,"EActionEnterBasket");
     },
     Some(&mut Action::Dismount(to))=>{
      let (basket,ladder)=(thing.basket,thing.inside.unwrap_or(0));
      let Some(landing)=stage.landing(id) else{
       if basket{stage.lower(ladder);break;}
       if let Some(thing)=stage.thing_mut(id){thing.actions.pop_front();}
       continue;
      };
      if let Some(thing)=stage.thing_mut(id){thing.actions.pop_front();}
      // The mission shows the house it hides meanwhile, and asks who is in the basket for that.
      self.tell_done(id,ladder,"EActionBasketDown");
      let stage=&mut self.interp.host;
      stage.dismount(id);
      if let Some(to)=to.filter(|&to|stage.house_at(to)==landing||landing.is_none()){stage.push(id,INSERT,Action::Move{to,going:false});}
     },
     // The world drives, and the list waits until it reports the arrival.
     Some(Action::Move{going,..})=>{
      // A walk ends what the person was doing on the spot.
      if !std::mem::replace(going,true){thing.animation.clear();stage.changes.push(Change::Sent(id));}
      break;
     },
     // Scripts and the player send a person to the vehicle first; from there it is in once the door is open.
     Some(&mut Action::Board(vehicle,enter))=>{
      if stage.at_door(id,vehicle){break;}
      if let Some(thing)=stage.thing_mut(id){thing.actions.pop_front();}
      if !(enter&&stage.wash(id,vehicle)){stage.board(id,vehicle,enter);}
      self.tell_done(id,vehicle,if enter{"EActionEnterCar"}else{"EActionLeaveCar"});
     },
     Some(&mut Action::Turn(to,target))=>{
      thing.actions.pop_front();
      stage.face(id,to);
      if target!=0{self.tell_with(id,[0.0,0.0,0.0,target as f64],"EActionTurnTo");}
     },
     Some(&mut Action::Rotate{target,ref mut by,ref mut left})=>{
      let turn=if *left>passed{*by*f64::from(passed / *left)}else{*by};
      (*by,*left)=(*by-turn,*left-passed);
      let done=*left<=0.0;
      if done{thing.actions.pop_front();}
      if let Some(turned)=stage.thing_mut(target) {
       let ((sin,cos),was)=(turn.to_radians().sin_cos(),turned.rotation);
       for i in 0..3{(turned.rotation[i],turned.rotation[i+3])=(cos*was[i]-sin*was[i+3],sin*was[i]+cos*was[i+3]);}
       stage.changes.push(Change::Moved(target));
      }
      if !done{break;}
     },
     Some(&mut Action::Work{name,target,ref mut left})=>{
      *left-=passed;
      let (busy,at)=(*left>0.0,thing.position);
      if !busy{thing.actions.pop_front();}
      else if thing.kind==PERSON {
       let looks=match name{crowd::ANSWERS=>"talkto","EActionDive"=>DIVING_DOWN,_=>WORK.iter().find(|work|work.1==name).map_or("",|work|work.3)};
       if !looks.is_empty()&&thing.animation!=looks{(thing.animation,thing.acting)=(looks.into(),true);}
      }
      // He who looks into a house has its cover off while he still looks, which the tutorial waits for.
      if name=="EActionScout"{if let Some(house)=stage.thing_mut(target).filter(|house|house.kind==OPEN_HOUSE){house.bare=true;}}
      if busy{break;}
      match name{crowd::ANSWERS=>stage.reply(target),"EActionUse"=>stage.used(target),"EActionNegotiate"=>stage.talked(target),"EActionCheckVictim"=>stage.examined(target),
       PLANATE=>if let Some(rubble)=stage.thing_mut(target).filter(|rubble|rubble.kind==OBJECT){rubble.hidden=true;stage.changes.push(Change::Hidden(target));},
       "EActionRepair"=>if let Some(car)=stage.thing_mut(target).filter(|car|car.kind==VEHICLE&&car.burnt==0){(car.health,car.flat)=(car.strength,false);},_=>{}}
      if name!="EActionDive"{self.tell_done(id,target,name);continue;}
      // A diver finds who sits in the wreck below him. Whom a mission has hidden there it brings up itself.
      let area=stage.dive_area(at);
      let wreck=area.and_then(|area|{
       let wrecks:Vec<u64>=stage.things().filter(|t|t.kind==VEHICLE&&!t.traps.is_empty()&&spans(&stage.areas[area],t.position)).map(|t|t.id).collect();
       wrecks.into_iter().find(|&wreck|stage.trapped(wreck).is_some())
      });
      if let Some((wreck,saved))=wreck.and_then(|wreck|Some((wreck,stage.trapped(wreck)?))) {
       stage.rescue(wreck);
       if let Some(saved)=stage.thing_mut(saved){(saved.position,saved.hidden)=(at,false);}
       stage.changes.push(Change::Moved(saved));
      }
      let area=area.map_or(0,|area|stage.areas[area].id);
      self.tell_with(id,[wreck.unwrap_or(0) as f64,0.0,f64::from(area),0.0],name);
     },
     // shortcut: what drifts about is taken aboard and gone for good; keep it as the boat's load once it can be put ashore.
     Some(&mut Action::Fish(what))=>{
      thing.actions.pop_front();
      let boat=thing.kind==VEHICLE;
      match stage.thing_mut(what) {
       None=>continue,
       Some(person) if person.kind==PERSON&&(boat||person.role!=ANIMAL)=>{
        if !boat{continue;}
        person.path=None;
        stage.transport(what,Some(id));
       },
       Some(thing)=>{(thing.hidden,thing.path)=(true,None);stage.changes.push(Change::Hidden(what));},
      }
      self.tell_done(id,what,"EActionPickUp");
     },
     Some(Action::Glide(glide))=>{
      let (at,turned,speed)=*glide.from.get_or_insert((thing.position,thing.rotation,thing.speed.unwrap_or(PACE.1)));
      glide.gone+=f64::from(passed);
      let (aim,end,turning,gone)=(glide.aim,glide.end,glide.turning,glide.gone);
      let Some((to,turn))=stage.thing(aim).map(|aim|(aim.position,aim.rotation)) else{
       if let Some(thing)=stage.thing_mut(id){thing.actions.pop_front();}
       continue;
      };
      // It gains or loses speed evenly over the way, not over the time.
      let far=distance(at,to);
      let (first,last)=((speed*PACE.0).max(1e-3),(end*PACE.0).max(1e-3));
      let gains=(last-first)/far.max(1e-9);
      let lasts=if far<=0.0{turning}else if gains.abs()<1e-6{far/first}else{(last/first).ln()/gains};
      let time=(gone/lasts.max(1e-9)).min(1.0);
      let share=if far>0.0&&time<1.0&&gains.abs()>=1e-6{first*((gains*gone).exp()-1.0)/gains/far}else{time};
      if let Some(thing)=stage.thing_mut(id) {
       thing.position=std::array::from_fn(|i|at[i]+(to[i]-at[i])*share);
       thing.rotation=if time<1.0{between(&turned,&turn,share)}else{turn};
       if time==1.0{thing.speed=Some(end);thing.actions.pop_front();}
      }
      stage.changes.push(Change::Moved(id));
      if time<1.0{break;}
      passed=(gone-lasts) as f32;
      self.tell_with(id,[end,0.0,0.0,0.0],"EActionMoveToPoint");
     },
     Some(&mut Action::Slide{by,pace})=>{
      let goes=by.signum()*by.abs().min(pace*f64::from(passed));
      thing.position[2]+=goes;
      let left=by-goes;
      if left==0.0{thing.actions.pop_front();}else{thing.actions[0]=Action::Slide{by:left,pace};}
      stage.changes.push(Change::Moved(id));
      if left!=0.0{break;}
      passed-=(by.abs()/pace) as f32;
      self.tell_done(id,0,"EActionLiftDown");
     },
     Some(Action::Tag(_))=>{
      let Some(Action::Tag(tag))=thing.actions.pop_front() else{unreachable!()};
      self.ask_mission("OnActionTag",vec![Value::text(&tag)]);
      self.tell_done(id,0,"EActionTag");
     },
     Some(&mut Action::Follow{target,near})=>{
      let (at,to)=(thing.position,stage.thing(target).filter(|other|other.inside.is_none()).map(|other|other.position));
      let Some(to)=to.filter(|to|(at[0]-to[0]).hypot(at[1]-to[1])>near) else{
       if let Some(thing)=stage.thing_mut(id){thing.actions.pop_front();}
       continue;
      };
      let far=(at[0]-to[0]).hypot(at[1]-to[1]);
      // It may be somewhere else by then, and is run after again.
      let share=near*0.5/far;
      let to=[to[0]+(at[0]-to[0])*share,to[1]+(at[1]-to[1])*share,to[2]];
      stage.push(id,INSERT,Action::Move{to,going:false});
     },
     Some(&mut Action::Arrest{target,fight,left,chases})=>{
      let (at,free,basket)=(thing.position,thing.leads.is_none()&&thing.carries.is_none(),thing.basket);
      let there=stage.thing(target).filter(|t|free&&t.hurt.is_none()&&!t.arrested&&t.inside.is_none()).map(|t|t.position);
      let there=there.filter(|_|chases>0);
      let Some(to)=there else{
       if let Some(thing)=stage.thing_mut(id){thing.actions.pop_front();}
       continue;
      };
      let far=(at[0]-to[0]).hypot(at[1]-to[1]);
      let first=left==if fight{ARREST.1}else{ARREST.0};
      // Nobody walks out of a basket: it is as near as it gets.
      if first&&far>GRASP&&!basket {
       if let Some(Action::Arrest{chases,..})=stage.thing_mut(id).and_then(|thing|thing.actions.front_mut()){*chases-=1;}
       let share=APART/far;
       stage.push(id,INSERT,Action::Move{to:[to[0]+(at[0]-to[0])*share,to[1]+(at[1]-to[1])*share,to[2]],going:false});
       continue;
      }
      if first {
       // Who is blinded puts up no fight.
       if fight&&stage.thing(target).is_some_and(|target|target.dazed.is_some()) {
        if let Some(Action::Arrest{fight,left,..})=stage.thing_mut(id).and_then(|thing|thing.actions.front_mut()){(*fight,*left)=(false,ARREST.0);}
        continue;
       }
       // Who is held stops whatever it was doing.
       if let Some(target)=stage.thing_mut(target){target.path=None;}
       stage.push(target,NEW_LIST,Action::Wait(left));
       stage.face(id,to);
       stage.face(target,at);
       let (mine,its)=ARRESTING[usize::from(fight)];
       for (who,what) in [(id,mine),(target,its)]{if let Some(thing)=stage.thing_mut(who){(thing.animation,thing.acting)=(what.into(),true);}}
      }
      let left=left-passed;
      if let Some(Action::Arrest{left:kept,..})=stage.thing_mut(id).and_then(|thing|thing.actions.front_mut()){*kept=left;}
      if left>0.0{break;}
      if let Some(thing)=stage.thing_mut(id){thing.actions.pop_front();}
      stage.link(id,target);
      self.tell_done(id,target,"EActionLinkPerson");
     },
     Some(&mut Action::PutIn(vehicle))=>{
      if stage.at_door(id,vehicle){break;}
      if let Some(thing)=stage.thing_mut(id){thing.actions.pop_front();}
      if stage.thing(vehicle).is_some()&&stage.put_in(id,vehicle).is_some(){self.tell_done(id,vehicle,"EActionPutInCar");}
     },
     Some(Action::HandIn)=>{
      let held=thing.leads;
      thing.actions.pop_front();
      if let Some(held)=held{stage.free(id);stage.push(held,NEW_LIST,Action::Delete);self.tell_done(id,held,"EActionPutInBase");}
     },
     Some(Action::Release)=>{
      thing.actions.pop_front();
      stage.free(id);
     },
     Some(&mut Action::Heel(master))=>{
      let at=thing.position;
      let there=stage.thing(master).filter(|master|master.leads.is_none()&&master.inside.is_none()&&master.hurt.is_none()).map(|master|master.position);
      let Some(there)=there else{if let Some(dog)=stage.thing_mut(id){dog.actions.pop_front();}continue};
      if distance(at,there)>2.0*APART{stage.push(id,INSERT,Action::Move{to:there,going:false});break;}
      stage.link(master,id);
     },
     Some(&mut Action::Search{ref mut left,found,from,mut places})=>{
      *left-=passed;
      if *left>0.0{break;}
      let (at,barks)=(thing.position,thing.animation==BARKING);
      let lies=found.and_then(|who|stage.thing(who)).filter(|who|who.hurt.is_some()&&!who.dead&&!who.hidden&&who.inside.is_none()&&who.carrier.is_none()).map(|who|who.position);
      let from=from.unwrap_or(at);
      let mut next=None;
      let (left,found,animation)=if let Some(lies)=lies {
       stage.face(id,lies);
       if let Some(who)=found.filter(|_|!barks){stage.noticed(who);}
       stage.play(BARK_SOUND.into(),Some(at),false);
       (BARKS,found,BARKING)
      }else if let Some(who)=stage.scented(id) {
       // It stops a step short, not on top of who lies there.
       next=stage.thing(who).map(|who|{let short=1.0-(APART/distance(at,who.position).max(APART));std::array::from_fn(|i|at[i]+(who.position[i]-at[i])*short)});
       (0.0,Some(who),"")
      }else{
       // Round after round further out, so that nothing within the reach of its nose is left out.
       places+=1;
       let out=(f64::from(places)*STRAY*ROUNDS/std::f64::consts::PI).sqrt();
       let turn=std::f64::consts::TAU*out/ROUNDS;
       next=Some([from[0]+out*turn.cos(),from[1]+out*turn.sin(),at[2]]);
       (SNIFFS,None,SNIFFING)
      };
      if let Some(dog)=stage.thing_mut(id) {
       (dog.animation,dog.acting)=(animation.into(),true);
       if let Some(search)=dog.actions.front_mut(){*search=Action::Search{left,found,from:Some(from),places};}
      }
      if let Some(to)=next{stage.push(id,INSERT,Action::Move{to,going:false});}
      break;
     },
     Some(&mut Action::Lift(patient,ready))=>{
      thing.actions.pop_front();
      if stage.held_fast(patient){continue;}
      if !ready {
       let steps=stage.stoop(id,patient);
       stage.first(id,steps.into_iter().chain([Action::Lift(patient,true)]).collect::<Vec<_>>());
       continue;
      }
      stage.lift(id,patient);
      if stage.stoops(id) {
       let (animation,seconds)=if stage.team(id){STRETCHER[0]}else{(HEAVES[0].0,HEAVES[0].2)};
       stage.first(id,[Action::Animate(animation.into()),Action::Wait(seconds),Action::Animate(String::new())]);
      }
      self.tell_done(id,patient,"EActionLiftPerson");
     },
     Some(Action::Unload) if thing.carries.is_some()=>{
      let (team,stoops)=(stage.team(id),stage.stoops(id));
      let (animation,seconds)=if team{STRETCHER[1]}else{(HEAVES[1].0,HEAVES[1].2)};
      if stoops&&stage.thing(id).is_some_and(|thing|thing.animation!=animation){stage.first(id,[Action::Animate(animation.into()),Action::Wait(seconds)]);continue;}
      let person=stage.unload(id);
      if let Some(thing)=stage.thing_mut(id){thing.actions.pop_front();}
      stage.first(id,if team&&stoops{vec![Action::Animate(STRETCHER[0].0.into()),Action::Wait(STRETCHER[0].1),Action::Animate(String::new())]}else{vec![Action::Animate(String::new())]});
      if let Some(person)=person{self.tell_done(id,person,"EActionUnloadPerson");}
     },
     Some(Action::Unload)=>{
      if !stage.slide(id,passed,true){break;}
      if let Some(truck)=stage.thing_mut(id){truck.actions.pop_front();}
      let Some(load)=stage.cargo(id) else{if let Some(person)=stage.unload(id){self.tell_done(id,person,"EActionUnloadPerson");}continue};
      let (Some(at),Some(turn))=(stage.unload_point(id),stage.thing(id).map(|truck|truck.rotation)) else{continue};
      if let Some(truck)=stage.thing_mut(id){truck.cargo=None;}
      stage.show_load(id);
      // Loading it took it out of the hands of the player.
      let drives=stage.vehicle_type(load)==BULLDOZER;
      if let Some(load)=stage.thing_mut(load){(load.carrier,load.position,load.rotation)=(None,at,turn);load.commandable|=drives;}
      stage.changes.push(Change::Moved(load));
      self.tell_done(id,load,"EActionUnload");
     },
     Some(&mut Action::Haul(load))=>{
      // A bulldozer drives up onto its truck by itself.
      let (who,id,load)=if stage.vehicle_type(id)==BULLDOZER{(id,load,id)}else{(id,id,load)};
      if stage.cargo(id)!=Some(load) {
       stage.rescue(load);
       stage.haul(id,load);
       let at=stage.thing(id).map(|truck|truck.position);
       stage.play(format!("{VEHICLE_SAMPLES}towtruck01.wav"),at,false);
       if let Some(truck)=stage.thing_mut(id){truck.slid=1.0;}
      }
      if stage.cargo(id)==Some(load)&&!stage.slide(id,passed,false){break;}
      if let Some(who)=stage.thing_mut(who){who.actions.pop_front();}
      self.tell_done(id,load,"EActionLoadUp");
     },
     Some(&mut Action::Hoist(load))=>{
      let free=stage.cargo(id).is_none_or(|had|had==load);
      let lifted=match stage.thing(load).filter(|load|free&&load.carrier.is_none()).map(|load|load.position) {
       Some(at) if stage.in_reach(id,at)=>{
        if !stage.hook(id,load,passed){break;}
        if let Some(crane)=stage.thing_mut(id){crane.cargo=Some(load);}
        let floor=stage.floor_height(at[0],at[1]).unwrap_or(0.0);
        let up=stage.swing(load,[at[0],at[1],floor+CRANE.1],f64::from(passed));
        stage.hook(id,load,0.0);
        up
       },
       _=>true,
      };
      if !lifted{break;}
      if let Some(crane)=stage.thing_mut(id){crane.actions.pop_front();}
      stage.rescue(load);
      self.tell_done(id,load,"EActionLiftWithCrane");
     },
     Some(&mut Action::Shovel(load,left))=>{
      if left==SHOVELING {
       let free=load.is_none_or(|load|stage.thing(load).is_some_and(|load|load.visible()));
       if stage.cargo(id).is_none()!=load.is_some()||!free {
        if let Some(thing)=stage.thing_mut(id){thing.actions.pop_front();}
        continue;
       }
       if let Some(thing)=stage.thing_mut(id){thing.animation=if load.is_some(){"pickup"}else{"laydown"}.into();}
      }
      let left=left-passed;
      // Halfway through the shovel is on the ground, and from then on the model shows rubble in it or none.
      if left<=SHOVELING/2.0 {
       if let Some(load)=load{stage.rescue(load);stage.haul(id,load);}
       else if let (Some(load),Some(at))=(stage.cargo(id),stage.thing(id).map(|thing|world(thing.position,&thing.rotation,[SHOVEL_AHEAD,0.0,0.0]))) {
        let floor=stage.floor_height(at[0],at[1]).unwrap_or(at[2]);
        if let Some(thing)=stage.thing_mut(id){thing.cargo=None;}
        if let Some(load)=stage.thing_mut(load){(load.carrier,load.position)=(None,[at[0],at[1],floor]);}
        stage.changes.push(Change::Moved(load));
       }
      }
      let Some(thing)=stage.thing_mut(id) else{continue};
      if left>0.0{thing.actions[0]=Action::Shovel(load,left);break;}
      thing.actions.pop_front();
      passed=-left;
      self.tell_done(id,load.unwrap_or(0),if load.is_some(){"EActionPickUp"}else{"EActionDrop"});
     },
     Some(&mut Action::Lower(to))=>{
      let floor=stage.floor_height(to[0],to[1]).unwrap_or(to[2]);
      let load=stage.cargo(id).and_then(|load|Some((load,stage.thing(load)?.position)));
      let down=match load {
       // shortcut: straight over whatever stands between, the crane too; swing it around once that is seen.
       Some((load,at)) if (at[0]-to[0]).hypot(at[1]-to[1])>1e-6=>{stage.swing(load,[to[0],to[1],at[2].max(floor+CRANE.1)],f64::from(passed));false},
       Some((load,_))=>stage.swing(load,[to[0],to[1],floor],f64::from(passed)),
       None=>true,
      };
      if let Some((load,_))=load{stage.hook(id,load,0.0);}
      if !down{break;}
      if let Some(load)=load.and_then(|(load,_)|stage.thing_mut(load)){load.free=false;}
      if let Some(crane)=stage.thing_mut(id){crane.cargo=None;crane.actions.pop_front();}
      if let Some((load,_))=load{self.tell_done(id,load,"EActionDropWithCrane");}
     },
     // shortcut: water never runs out and reaches from anywhere; ask for supply and range once hoses and vehicles fight fires.
     Some(&mut Action::Equip(what))=>{thing.actions.pop_front();thing.equip(what);self.tell_with(id,[0.0,what as f64,0.0,0.0],if what!=0{"EActionGetEquipment"}else{"EActionRemoveEquipment"});},
     // What using does depends on what is held. The way with a hose is short, so its seconds are not waited for.
     Some(Action::Use(on,left))=>{
      let on=*on;
      if thing.equipment==HOSE||thing.hose.is_some(){thing.actions[0]=Action::Hose(on);continue;}
      *left-=passed;
      let (left,used)=(*left,thing.equipment);
      let breaks=used==AXE&&stage.thing(on).is_some_and(|on|on.kind==OPEN_HOUSE)&&stage.marked(on,LOCKED);
      let Some(thing)=stage.thing_mut(id) else{break};
      // How it looks, its sample, and after how many seconds that starts again.
      let tool=match used {
       SHEARS=>Some(("usescissors","Shears01.wav",4.1)),
       CHAINSAW=>Some(("usesaw","chainsaw01.wav",6.6)),
       AXE if breaks=>Some(("useaxedoor","axe01.wav",1.0)),
       AXE=>Some(("useaxe","axe01.wav",1.0)),
       _=>None,
      };
      if left>0.0 {
       if let Some((animation,sound,every))=tool {
        let begins=thing.animation!=animation;
        if begins{(thing.animation,thing.acting)=(animation.into(),true);}
        let at=thing.position;
        if begins||(left/every).floor()!=((left+passed)/every).floor(){stage.play(format!("{TOOL_SOUNDS}{sound}"),Some(at),false);}
       }
       break;
      }
      thing.actions.pop_front();
      let freed=stage.trapped(on).unwrap_or(0);
      match used {
       SHEARS=>stage.rescue(on),
       CUSHION=>stage.lay_cushion(on),
       AXE if breaks=>stage.break_open(on),
       CHAINSAW|AXE if stage.marked(on,CUTTABLE)=>{
        stage.rescue(on);
        if let Some(cut)=stage.thing_mut(on) {
         cut.flags.insert(CUTTABLE,false);
         cut.animation="slice".into();
         let (tree,at)=(cut.prototype.to_lowercase().contains("/trees/"),cut.position);
         if tree{stage.play("mod:Audio/FX/misc/treefall01.wav".into(),Some(at),false);}
        }
        stage.changes.push(Change::Child(on));
       },
       _=>{},
      }
      self.tell_with(id,[on as f64,0.0,used as f64,freed as f64],"EActionUseEquipment");
      // Missions look at what is held when they hear of it.
      if used==CUSHION{if let Some(thing)=self.stage().thing_mut(id){thing.equip(0);}}
     },
     Some(&mut Action::Drag(what))=>{
      thing.actions.pop_front();
      let at=thing.position;
      let gap=what.and_then(|what|stage.thing(what)).map(|what|(what.position[0]-at[0]).hypot(what.position[1]-at[1]));
      if let Some(thing)=stage.thing_mut(id){thing.drags=what.zip(gap);}
      if let (Some(what),Some(_))=(what,gap){stage.rescue(what);self.tell_done(id,what,"EActionPull");}
      else{self.tell_done(id,0,"EActionStopPulling");}
     },
     Some(&mut Action::Hose(to))=>{
      thing.actions.pop_front();
      // A coupled hose comes off and stays in the hands, one that is not coupled goes on.
      let at=thing.position;
      if thing.hose.take().is_none() {
       if thing.equipment!=HOSE{continue;}
       let plug=stage.thing(to).and_then(|to|stage.connector(to,at));
       if let Some(thing)=stage.thing_mut(id){(thing.hose,thing.plug)=(Some(to),plug);thing.laid.clear();}
      }
      stage.play(format!("{TOOL_SOUNDS}hosecoupling.wav"),Some(at),false);
      self.tell_with(id,[to as f64,0.0,HOSE as f64,0.0],"EActionUseEquipment");
     },
     Some(&mut Action::Extinguish{target,energy})=>{
      thing.spray();
      let out=stage.thing_mut(target).is_none_or(|target|{
       for fire in target.fires.iter_mut().filter(|fire|fire.0) {
        fire.1-=QUENCHING*energy*f64::from(passed);
        if fire.1<=0.0{*fire=(false,0.0);}
       }
       !target.burning()
      });
      if !out{break;}
      *stage.merits.entry(id).or_default()+=1;
      if let Some(thing)=stage.thing_mut(id){thing.actions.pop_front();}
     },
     // Cooling has no end of its own; while it lasts its target takes up no heat.
     Some(Action::Cool(_))=>{thing.spray();break;},
     Some(&mut Action::Direct{how,..})=>{
      if thing.animation!=how.animation(){(thing.animation,thing.acting)=(how.animation().into(),true);}
      break;
     },
     Some(&mut Action::SendOff{to,reach,ref mut left})=>{
      *left-=passed;
      if *left>0.0{if thing.animation!="sendperson"{(thing.animation,thing.acting)=("sendperson".into(),true);}break;}
      thing.actions.pop_front();
      let from=thing.position;
      stage.send_off(from,reach,to);
      self.tell_done(id,0,"EActionSendPeople");
     },
     Some(&mut Action::Announce{name,target,energy})=>{
      thing.actions.pop_front();
      let held=thing.actions.pop_front();
      stage.asked=Some((id,[target as i64 as f64,energy,0.0,0.0]));
      stage.written.take();
      let skip=self.ask_mission("OnPreAction",vec![Value::text(name),Value::Native(Rc::from("ActionCallback"),0)]).is_some_and(|answer|answer.int()==SKIP);
      self.interp.host.asked=None;
      if let (false,Some(mut action))=(skip,held) {
       // Missions set how long the work takes: mines and doors need more than a switch.
       if let (Action::Work{left,..},Some(longer))=(&mut action,self.interp.host.wrote(2)){*left=longer as f32;}
       self.interp.host.push(id,INSERT,action);
      }
     },
     // Missions hear of its beginning only: the tutorial would wait forever once it heard of the end while the supervisor still speaks.
     Some(&mut Action::Heal{patient,hold})=>{
      let passed=if thing.skills.contains(&1){passed*FIT as f32}else{passed};
      if thing.animation!=TREATING{thing.animation=TREATING.into();}
      thing.acting=true;
      let fast=stage.held_fast(patient);
      if let Some((_,tried))=stage.thing_mut(patient).filter(|patient|!patient.dead&&!fast).and_then(|patient|patient.lapsed.as_mut()) {
       *tried+=f64::from(passed);
       if *tried<ATTEMPT{break;}
       let back=stage.freeplay.random()<REVIVES;
       if let Some(patient)=stage.thing_mut(patient){(patient.lapsed,patient.dead,patient.life)=(None,!back,if back{REVIVED}else{0.0});}
       if !back{stage.changes.push(Change::Child(patient));}
      }
      let done=match stage.thing_mut(patient).filter(|patient|patient.hurt.is_some()&&!patient.dead&&!fast) {
       None=>true,
       Some(patient)=>{
        // Nothing may be transported that no doctor has looked at, and the game's own commands set this nowhere.
        patient.classified=true;
        if !hold{patient.life=(patient.life+patient.gain.unwrap_or(HEALING)*f64::from(passed)).min(WHOLE);}
        let whole=!hold&&patient.life>=WHOLE;
        // One that is whole again waits for its transport and gets no worse.
        if whole{patient.drain=0.0;}
        whole
       },
      };
      if !done{break;}
      if let Some(thing)=stage.thing_mut(id){thing.actions.pop_front();}
     },
     Some(Action::Animate(_))=>{
      let Some(Action::Animate(name))=thing.actions.pop_front() else{unreachable!()};
      thing.animation=name;
      // What a script has a door or a gate do, it stays in: only a person goes back to standing idle.
      thing.acting=thing.kind==PERSON;
      if thing.kind!=PERSON{stage.changes.push(Change::Child(id));}
     },
     Some(&mut Action::Finish(path))=>{
      thing.actions.pop_front();
      if matches!(stage.course(path),Course::Circle|Course::Returns){continue;}
      let name=stage.paths[path].0.clone();
      let stays=self.ask_mission("OnPathFinished",vec![Value::text(&name),handle(id)]).is_some_and(|answer|answer.int()==STAY);
      let stage=&mut self.interp.host;
      let lasts=stays||stage.lasting.contains(&path);
      let Some(thing)=stage.thing_mut(id) else{break};
      if !lasts{stage.push(id,APPEND,Action::Delete);}
      else if thing.path.is_some_and(|(on,_)|on==path){thing.path=None;}
     },
     Some(Action::Delete)=>{
      // Whoever is too weak for the way dies on it, which counts from here on.
      for patient in stage.endangered(id) {
       let stage=&mut self.interp.host;
       let Some(role)=stage.thing_mut(patient).map(|patient|{patient.dead=true;patient.life=0.0;patient.role}) else{continue};
       if stage.killed.insert(patient,role).is_none(){self.ask_mission("OnPersonKilled",vec![handle(patient)]);}
      }
      let stage=&mut self.interp.host;
      let Some(thing)=stage.thing_mut(id) else{break};
      // The mission hears who leaves while they are still there to be asked about.
      if matches!(thing.kind,PERSON|VEHICLE) {
       let leaving:Vec<u64>=thing.passengers.iter().chain(&thing.transports).chain(&thing.cargo).copied().chain([id]).collect();
       for who in leaving{self.ask_mission("OnMissionLeft",vec![handle(who)]);}
      }
      let stage=&mut self.interp.host;
      let saved=stage.thing(id).map_or(0,|thing|thing.transports.iter().filter(|&&who|stage.thing(who).is_some_and(|who|who.hurt.is_some()&&!who.dead)).count());
      if let Some(funds)=&mut stage.freeplay.funds{for _ in 0..saved{funds.saved();}}
      let Some(thing)=stage.thing_mut(id) else{break};
      thing.gone=true;
      // Who sits or lies in a vehicle goes with it, and so does its load.
      let guard=thing.guard;
      let inside:Vec<u64>=thing.passengers.iter().chain(&thing.transports).chain(&thing.cargo).copied().chain(thing.waggons.iter().map(|&(waggon,..)|waggon)).collect();
      for id in inside.into_iter().chain([id]){
       if let Some(thing)=stage.thing_mut(id){thing.gone=true;}
       stage.changes.push(Change::Deleted(id));
      }
      if let Some(guard)=guard.and_then(|guard|stage.thing_mut(guard)){guard.leads=None;}
      break;
     },
     Some(&mut Action::Hide(hide))=>{
      thing.actions.pop_front();
      thing.hidden=hide;
      stage.changes.push(Change::Hidden(id));
     },
     Some(Action::Execute{..})=>{
      let Some(Action::Execute{command,target,child})=thing.actions.pop_front() else{unreachable!()};
      let Some(object)=self.commands.get(&command.to_lowercase()).map(|command|command.object.clone()) else{self.problems.insert(format!("no command {command}"));continue};
      // The steps scripts give their own commands have other numbers than the player's order.
      let told=child==0;
      if told&&self.refuses("OnPreCommand",&command,id,target){continue;}
      let aimed=target;
      let target=if target==0{Value::Void}else{handle(target)};
      if let Err(error)=self.interp.call(&object,"PushActions",vec![handle(id),target,Value::Int(child)]){self.problems.insert(format!("{command}: {error}"));}
      if told{self.refuses("OnPostCommand",&command,id,aimed);}
      if let Some(thing)=self.interp.host.thing_mut(id){thing.doing=command;}
     },
    }
   }
   // With nothing left to do a person stands idle again: the commands of AUBPlus put it in an animation for their
   // work and never take it out. What the game does there has not been observed.
   if let Some(thing)=self.interp.host.thing_mut(id).filter(|thing|thing.acting&&thing.actions.is_empty()){
    // Who took aim stays down until he is told to stop, also after a shot.
    if thing.aiming&&thing.equipment==RIFLE{thing.animation=AIMS.into();}else{thing.acting=false;thing.animation.clear();}
   }
  }
  let stage=&mut self.interp.host;
  for id in std::mem::take(&mut stage.let_go){stage.selected.retain(|&chosen|chosen!=id);}
 }
}

/// The files of a folder with this ending, by name.
pub fn files(folder:&Path,ending:&str)->Vec<std::path::PathBuf>{
 let mut found:Vec<_>=fs::read_dir(folder).into_iter().flatten().flatten().map(|e|e.path())
  .filter(|p|p.is_file()&&p.extension().is_some_and(|e|e.eq_ignore_ascii_case(ending))).collect();
 found.sort();
 found
}

/// The texts of a language file, `<string name="key">text</string>`, with their keys in small letters.
pub fn strings(xml:&str)->Vec<(String,String)>{
 let mut out=Vec::new();
 let mut rest=xml;
 while let Some(at)=rest.find("<string name=\"") {
  rest=&rest[at+14..];
  let Some((name,after))=rest.split_once('"') else{break};
  let Some((_,after))=after.split_once('>') else{break};
  let Some((text,after))=after.split_once("</string>") else{break};
  out.push((name.to_lowercase(),text.replace("&lt;","<").replace("&gt;",">").replace("&quot;","\"").replace("&amp;","&")));
  rest=after;
 }
 out
}

#[cfg(test)]
mod tests {
 use super::*;
 use em4_formats::e4p_assembly::FireEffect;

 fn place(name:&str,at:[f32;3],hottest:f64)->Place{Place{name:name.into(),at,material:Material{hottest,..Material::default()},..Place::default()}}
 fn stage()->Stage{
  let mut stage=Stage::default();
  stage.add(Thing::new(5,"spawnobject","mod:Prototypes/Objects/dummy.e4p",2,[1.0,2.0,3.0]));
  stage.add(Thing::new(6,"FzSpawn","",VIRTUAL,[100.0,200.0,0.0]));
  stage.add(Thing::new(7,"1_RTW_1","",VIRTUAL,[500.0,600.0,0.0]));
  stage.strings.extend(strings("<strings>\n<!-- a -->\n<string name=\"SPAWN1\">mod:Prototypes/Vehicles/01 Wache/1_RTW_1.e4p</string><string name=\"Q\">a &amp; b</string></strings>"));
  stage
 }
 const MISSION:&str="namespace fp { bool OnLoad() {
   GameObjectList all = Game::GetGameObjects(); ActorList actors = Game::GetActors();
   System::Log(\"%d objects, %d actors\", all.GetNumObjects(), actors.GetNumActors());
   GameObjectList gl(\"spawnobject\");
   if (gl.GetNumObjects() > 0 && gl.GetObject(0)->GetType() == ACTOR_OBJECT) {
    GameObject spawn(gl.GetObject(0));
    spawn.PushActionWait(ACTION_APPEND, 1.0f);
    spawn.PushActionExecuteCommand(ACTION_APPEND, \"SpawnAll\", &spawn, 0, false);
   }
   return true; } }";
 const COMMANDS:&str="class CLASS_SpawnAll : public CommandScript { public: CLASS_SpawnAll() : CommandScript(\"CLASS_SpawnAll\", \"SpawnAll\") {}
   void PushActions(GameObject *Caller, Actor *Target, int childID) {
    char file[256]; Game::GetGameString(\"SPAWN1\", file, 256);
    Vehicle v = Game::CreateVehicle(file, \"DummyInit\");
    v.SetPosition(Game::GetActors(\"FzSpawn\").GetActor(0)->GetPosition());
    v.AssignCommand(\"VCmdInit\");
    v.PushActionWait(ACTION_APPEND, 0.5f);
    v.PushActionExecuteCommand(ACTION_APPEND, \"VcmdInit\", &v, 0, false);
    Caller->PushActionDeleteOwner(ACTION_APPEND); } }; CLASS_SpawnAll SpawnAll;
  object VCmdInit : CommandScript {
   VCmdInit() { SetIcon(\"init\"); SetRestrictions(RESTRICT_SELFEXECUTE | RESTRICT_IDLE); }
   bool CheckPossible(GameObject *Caller) { return Caller->HasCommand(\"VCmdInit\"); }
   void PushActions(GameObject *Caller, Actor *Target, int childID) {
    Vehicle v(Caller);
    Vector home = Game::GetActors(v.GetPrototypeName()).GetActor(0)->GetPosition();
    home.z = 10; v.SetPosition(home);
    float mat[9]; float yaw = (180 * Math::atan(4000.0f / 1)) / 3.1415f; Math::EulerToMatrix(yaw, 0.f, 0.f, mat);
    v.SetRotation(mat[0], mat[1], mat[2], mat[3], mat[4], mat[5], mat[6], mat[7], mat[8]);
    if (v.HasCommand(\"vcmdinit\")) v.RemoveCommand(\"VCMDINIT\");
    if (v.IsChildEnabled(\"adi\")) v.SetChildEnabled(\"adi\", false);
    v.PushActionExecuteCommand(ACTION_NEWLIST, \"Missing\", &v, 0, false); } };";

 #[test] fn a_mission_spawns_a_vehicle_and_a_command_sets_it_up(){
  let mut scripts=Scripts::new(stage());
  scripts.add(COMMANDS).unwrap();
  scripts.mission=Some(scripts.add(MISSION).unwrap());
  assert_eq!(scripts.commands(),2);
  scripts.start();
  assert_eq!(scripts.stage().log,["1 objects, 3 actors"]);
  // The wait holds the command back.
  scripts.step(0.6);
  assert!(scripts.stage().changes.is_empty());
  scripts.step(0.6);
  assert_eq!(scripts.stage().changes,[Change::Created(8),Change::Moved(8),Change::Deleted(5)]);
  assert!(scripts.stage().thing(5).is_none());
  let vehicle=scripts.stage().thing(8).unwrap();
  assert_eq!((vehicle.name.as_str(),vehicle.prototype_name(),vehicle.kind,vehicle.position),("DummyInit","1_RTW_1",8,[100.0,200.0,0.0]));
  // The vehicle is offered the command it has, and a click on it runs the command.
  assert_eq!((scripts.offers(8),scripts.offers(5)),(vec![("VCmdInit".to_string(),true)],Vec::new()));
  scripts.stage().thing_mut(8).unwrap().commands.insert("SpawnAll".into());
  assert_eq!(scripts.offers(8).len(),1);
  scripts.stage().thing_mut(8).unwrap().commands.remove("SpawnAll");
  scripts.stage().thing_mut(8).unwrap().actions.clear();
  // The command switches off a part only if the vehicle has it.
  let prototype=scripts.stage().thing(8).unwrap().prototype.clone();
  scripts.stage().prototypes.insert(prototype,Prototype{parts:vec![("adi".into(),[0.0;3])],..Default::default()});
  scripts.order(8,"VCmdInit");
  scripts.step(0.1);
  let vehicle=scripts.stage().thing(8).unwrap();
  assert_eq!((vehicle.position,vehicle.children.get("adi"),vehicle.commands.len()),([500.0,600.0,10.0],Some(&false),0));
  // The vehicle faces up the map: its +x axis points along y.
  assert!(vehicle.rotation[0].abs()<0.001&&(vehicle.rotation[3]-1.0).abs()<0.001);
  assert_eq!(scripts.stage().changes[3..],[Change::Moved(8),Change::Moved(8),Change::Child(8)]);
  // What a command hands on without a wait runs in the same step.
  assert_eq!(scripts.problems.iter().collect::<Vec<_>>(),["no command Missing"]);
 }
 #[test] fn a_place_that_is_switched_off_takes_no_part_in_a_fire(){
  let mut stage=Stage::default();
  let material=|explodes:bool|Material{hottest:400.0,combustion:50.0,burns:10.0,explodes,..Material::default()};
  let place=|name:&str,explodes:bool|Place{name:name.into(),material:material(explodes),reach:[50.0,200.0],linked:true,..Place::default()};
  stage.prototypes.insert("pipe.e4p".into(),Prototype{fires:vec![place("Burning",false),place("Exploding",true)],..Prototype::default()});
  for id in [80,81]{stage.add(Thing::new(id,"pipe","pipe.e4p",OBJECT,[(id-80) as f64*20.0,0.0,0.0]));}
  for id in [80,81]{stage.fire_places(id);stage.fire(id,1,"SetActive",&[Value::Int(0)]);}
  stage.method(80,"Burn",&[]);
  let blown=(0..5).flat_map(|_|stage.spread(0.1)).any(|(event,_)|event=="OnExplode");
  // The fire goes over to the other pipe, and neither blows up.
  assert_eq!((blown,stage.thing(80).unwrap().fires[1].0,stage.thing(81).unwrap().fires.iter().map(|fire|fire.0).collect::<Vec<_>>()),(false,false,vec![true,false]));
  assert_eq!(stage.method(80,"GetNumActiveFireChilds",&[]).unwrap().int(),1);
  let pipes=Value::List(Rc::new(vec![handle(80),handle(81)].into()));
  assert_eq!(stage.call(Some(&pipes),"GetNumBurningObjects",&[]).unwrap().int(),2);
  // Burnt out, a place can be made new and burn once more.
  for _ in 0..12{stage.spread(1.0);}
  let state=|stage:&Stage|{let pipe=stage.thing(80).unwrap();(pipe.burning(),pipe.burnt)};
  assert_eq!(state(&stage),(false,BURNT));
  stage.fire(80,0,"Restart",&[]);
  stage.method(80,"Burn",&[]);
  assert_eq!(state(&stage),(true,0));
 }
 #[test] fn a_fire_of_the_map_itself_burns_on_to_the_next(){
  let mut stage=Stage::default();
  stage.materials=Some(HashMap::from([("oil".into(),Material{hottest:5000.0,combustion:2000.0,burns:4.0,..Material::default()})]));
  let puddle=|id,name:&str,x|FireChild{name:name.into(),id,position:[x,0.0,0.0],reach:[150.0,230.0],unlinked:false,inside:false,material:"Oil".into(),effects:vec![FireEffect{large:true,name:"blaze".into(),position:[0.0,0.0,9.0],turn:0.0}]};
  for fire in [puddle(60,"oil",0.0),puddle(61,"oil_",250.0),puddle(62,"far",900.0)]{stage.add_fire(&fire);}
  let mut scripts=Scripts::new(stage);
  let burning=|scripts:&mut Scripts|[60,61,62].map(|id|scripts.stage().thing(id).unwrap().burning());
  scripts.add("object M : MissionScript { FireObject mOil; int seen; void Start() { FireObjectList all(\"oil\"); seen = all.GetNumFireObjects(); mOil = *all.GetFireObject(0); GameObjectList things = Game::GetGameObjects(\"oil\"); seen += 100 * things.GetNumObjects(); mOil.Burn(); }
   void Look() { ActorList all(\"oil\"); FireObject one = FireObject(all.GetActor(0)); System::Log(\"%d %d %d %d\", seen, (int)(one.GetEnergy() * 100.0f), mOil.IsBurning(), Mission::GetCounter(\"Burning Objects\")); } };").unwrap();
  scripts.start();
  assert_eq!((burning(&mut scripts),scripts.stage().effects().len()),([true,false,false],1));
  for _ in 0..20{scripts.step(0.1);}
  assert_eq!(burning(&mut scripts),[true,true,false]);
  scripts.ask_mission("Look",Vec::new());
  let said=scripts.stage().log.last().cloned();
  assert!(said.as_deref().is_some_and(|line|line=="1 49 1 0"),"{said:?}");
  // It burns out and does not count as something that burnt down.
  for _ in 0..80{scripts.step(0.1);}
  assert_eq!((burning(&mut scripts),scripts.stage().count("Burnt Objects")),([false;3],0));
 }
 #[test] fn nothing_harms_whom_a_script_spares(){
  let mut stage=Stage::default();
  stage.add(Thing::new(50,"engineer","mod:Prototypes/Persons/TEC/engineer.e4p",PERSON,[0.0;3]));
  stage.prototypes.insert("mod:Prototypes/Persons/TEC/engineer.e4p".into(),Prototype{gender:1,..Prototype::default()});
  let mut ask=|name:&str|stage.method(50,name,&[Value::Int(FIRE),Value::Float(100.0)]).unwrap();
  assert_eq!((ask("GetGender").int(),ask("IsEngineer").truth(),ask("IsWaiting").truth()),(1,true,false));
  for (name,left) in [("PushIgnoreEnergy",WHOLE),("PushIgnoreEnergy",WHOLE),("PopIgnoreEnergy",WHOLE),("PopIgnoreEnergy",WHOLE-100.0)] {
   ask(name);ask("Hurt");
   assert_eq!(ask("GetHealth").float(),left);
  }
 }
 #[test] fn lights_stand_along_the_edge_of_an_area(){
  let square=[[0.0,0.0,0.0],[900.0,0.0,0.0],[900.0,400.0,0.0],[0.0,400.0,0.0]];
  let places=around(&square,400.0);
  assert_eq!((places.len(),places[1],places[3].0,places[3].1.to_degrees()),(8,([300.0,0.0],0.0),[900.0,0.0],90.0));
  assert!(around(&square,0.0).is_empty()&&around(&[],400.0).is_empty());
 }
 #[test] fn of_a_group_of_commands_only_the_one_that_fits_has_a_button(){
  let mut stage=stage();
  stage.add(Thing::new(9,"rw","",VEHICLE,[0.0;3]));
  stage.thing_mut(9).unwrap().commands.extend(["On".to_string(),"Off".to_string()]);
  let mut scripts=Scripts::new(stage);
  for (name,not) in [("On","!"),("Off","")] {
   scripts.add(&format!("object {name} : CommandScript {{ {name}() {{ SetIcon(\"lamp\"); SetGroupID(CGROUP_LIGHT); }}
    bool CheckGroupVisibility(GameObject *Caller) {{ return {not}Caller->HasCommand(\"Lit\"); }} }};")).unwrap();
  }
  assert_eq!(scripts.offers(9),[("On".to_string(),false)]);
  scripts.stage().thing_mut(9).unwrap().commands.insert("Lit".into());
  assert_eq!(scripts.offers(9),[("Off".to_string(),false)]);
 }
 #[test] fn several_that_are_selected_get_the_buttons_they_share(){
  let mut stage=stage();
  for id in [9,10]{
   stage.add(Thing::new(id,"rw","",VEHICLE,[0.0;3]));
   stage.thing_mut(id).unwrap().commands.extend(["On","Off","Horn"].map(String::from));
  }
  stage.thing_mut(9).unwrap().commands.insert("Lit".into());
  stage.thing_mut(10).unwrap().commands.insert("Crane".into());
  let mut scripts=Scripts::new(stage);
  for (name,rules,shown) in [("On","SetGroupID(CGROUP_LIGHT); SetGroupLeader(true);","!Caller->HasCommand(\"Lit\")"),("Off","SetGroupID(CGROUP_LIGHT);","Caller->HasCommand(\"Lit\")"),("Horn","","true"),("Crane","","true")] {
   scripts.add(&format!("object {name} : CommandScript {{ {name}() {{ SetIcon(\"lamp\"); {rules} }} bool CheckGroupVisibility(GameObject *Caller) {{ return {shown}; }} }};")).unwrap();
  }
  let names=|scripts:&mut Scripts,ids:&[u64]|{let mut names:Vec<String>=scripts.shared(ids).into_iter().map(|offer|offer.0).collect();names.sort();names};
  assert_eq!(names(&mut scripts,&[9]),["Horn","Off"]);
  assert_eq!(names(&mut scripts,&[10]),["Crane","Horn","On"]);
  assert_eq!(names(&mut scripts,&[10,9]),["Horn","On"]);
  scripts.stage().thing_mut(10).unwrap().commands.insert("Lit".into());
  assert_eq!(names(&mut scripts,&[10,9]),["Horn","Off"]);
  assert!(scripts.shared(&[]).is_empty());
 }
 #[test] fn scripts_put_somebody_back_on_the_ground(){
  let mut stage=stage();
  stage.add(Thing::new(9,"fm","",PERSON,[0.0;3]));
  let mut scripts=Scripts::new(stage);
  scripts.add("object Up : CommandScript { void PushActions(GameObject *Caller, Actor *Target, int childID) { Caller->SetPlacement(PLACEMENT_NONE); } };
   object Down : CommandScript { void PushActions(GameObject *Caller, Actor *Target, int childID) { Caller->SetPlacement(PLACEMENT_CUSTOM_PLACEMENT); } };").unwrap();
  for (command,free) in [("Up",true),("Down",false)] {
   scripts.order(9,command);
   scripts.step(0.1);
   assert_eq!(scripts.stage().thing(9).unwrap().free,free,"{command}");
  }
  assert!(scripts.unknown().is_empty());
 }
 #[test] fn who_got_a_command_is_no_longer_selected_if_its_script_says_so(){
  let mut stage=stage();
  stage.add(Thing::new(9,"rw","",VEHICLE,[0.0;3]));
  stage.thing_mut(9).unwrap().commands.extend(["Stay","Go"].map(String::from));
  let mut scripts=Scripts::new(stage);
  scripts.add("object Stay : CommandScript { Stay() {} }; object Go : CommandScript { Go() { SetDeselectCaller(true); } };").unwrap();
  scripts.stage().select(&[9]);
  scripts.order(9,"Stay");
  scripts.step(0.1);
  assert_eq!(scripts.stage().selected,[9]);
  scripts.order(9,"Go");
  // Its script may still ask who is selected.
  assert_eq!(scripts.stage().selected,[9]);
  scripts.step(0.1);
  assert!(scripts.stage().selected.is_empty());
 }
 #[test] fn a_command_takes_the_ground_as_its_target_and_the_world_drives(){
  let mut stage=stage();
  stage.add(Thing::new(9,"rtw","",VEHICLE,[0.0;3]));
  stage.thing_mut(9).unwrap().commands.insert("Go".into());
  let mut scripts=Scripts::new(stage);
  scripts.add("object Go : CommandScript { Go() { SetIcon(\"go\"); }
   bool CheckTarget(GameObject *Caller, Actor *Target, int childID) {
    MoveResult mr = Commands::CheckMoveConditions(Caller, Target, childID);
    return mr.Mode != MOVE_ABORT; }
   void PushActions(GameObject *Caller, Actor *Target, int childID) {
    Vector to = Game::GetCommandPos();
    MoveResult mr = Commands::CheckMoveConditions(Caller, Target, childID);
    if (mr.Mode != MOVE_ABORT) to = mr.Target;
    Caller->PushActionMove(ACTION_NEWLIST, to);
    Caller->PushActionExecuteCommand(ACTION_APPEND, \"Missing\", Caller, 0, false); } };").unwrap();
  assert_eq!(scripts.offers(9),[("Go".to_string(),false)]);
  // An object is no place to go to, the ground is.
  assert!(!scripts.aim(9,"Go",Some(5),[0.0;3]));
  assert!(scripts.aim(9,"Go",None,[300.0,400.0,5.0]));
  scripts.step(0.1);
  assert_eq!((scripts.stage().changes.clone(),scripts.stage().goal(9)),(vec![Change::Sent(9)],Some([300.0,400.0,5.0])));
  // The list waits for the world and tells it once.
  scripts.step(5.0);
  assert_eq!((scripts.stage().changes.len(),scripts.problems.len()),(1,0));
  scripts.stage().arrived(9);
  scripts.step(0.1);
  assert_eq!((scripts.stage().goal(9),scripts.problems.len()),(None,1));
  // A person boards and is counted until it leaves the game.
  let stage=scripts.stage();
  stage.add(Thing::new(20,"fm","",PERSON,[1.0;3]));
  stage.push(20,1,Action::Board(9,true));
  scripts.step(0.1);
  let stage=scripts.stage();
  assert_eq!((stage.riders(9),stage.thing(20).unwrap().inside),(vec![20],Some(9)));
  stage.board(20,9,false);
  assert_eq!((stage.riders(9),stage.thing(20).unwrap().position),(Vec::new(),[40.0,-90.0,0.0]));
  // Sent to a vehicle by the player, a person walks to its side and gets in.
  stage.enter(20,9);
  scripts.step(0.1);
  assert_eq!((scripts.stage().changes.last().copied(),scripts.stage().goal(20)),(Some(Change::Sent(20)),Some([40.0,-90.0,0.0])));
  scripts.stage().arrived(20);
  scripts.step(0.1);
  let stage=scripts.stage();
  assert_eq!(stage.riders(9),vec![20]);
  stage.thing_mut(20).unwrap().gone=true;
  assert!(stage.riders(9).is_empty());
  // A new list ends a move that is under way, and the world hears of it.
  assert!(scripts.aim(9,"Go",None,[0.0;3]));
  scripts.step(0.1);
  scripts.stage().changes.clear();
  scripts.stage().push(9,NEW_LIST,Action::Wait(1.0));
  assert_eq!((scripts.stage().changes.clone(),scripts.stage().goal(9)),(vec![Change::Sent(9)],None));
 }
 #[test] fn a_right_click_means_the_highest_command_that_takes_the_target(){
  let mut stage=stage();
  stage.add(Thing::new(9,"fm","",PERSON,[0.0;3]));
  stage.add(Thing::new(5,"rtw","p",VEHICLE,[0.0;3]));
  stage.prototypes.insert("p".into(),Prototype{parts:vec![("RETP".into(),[0.0;3])],..Default::default()});
  stage.thing_mut(5).unwrap().children.insert("retp".into(),false);
  stage.thing_mut(9).unwrap().commands.extend(["Walk","Enter","Fetch","Unloaded"].map(String::from));
  let mut scripts=Scripts::new(stage);
  let body="bool CheckTarget(GameObject *Caller, Actor *Target, int childID) { return true; } void PushActions(GameObject *Caller, Actor *Target, int childID) {} };";
  scripts.add(&format!("object Walk : CommandScript {{ Walk() {{ SetValidTargets(ACTOR_FLOOR | ACTOR_OBJECT); }} {body}
   object Enter : CommandScript {{ Enter() {{ SetValidTargets(ACTOR_VEHICLE); SetPriority(200); }} {body}
   object Fetch : CommandScript {{ Fetch() {{ SetPriority(1000); SetValidTargets(ACTOR_VEHICLE | ACTOR_PERSON); }}
    bool CheckTarget(GameObject *Caller, Actor *Target, int childID) {{ GameObject v(Target); return v.IsChildEnabled(\"RETP\"); }}
    void PushActions(GameObject *Caller, Actor *Target, int childID) {{}} }};")).unwrap();
  // The ground is no target of the two higher ones.
  assert_eq!(scripts.default_command(9,None,[10.0,0.0,0.0]).as_deref(),Some("Walk"));
  // Asking what a click would do does not do it.
  let todo=scripts.stage().thing(9).unwrap().actions.len();
  assert_eq!((scripts.meant(9,None,[10.0,0.0,0.0]).as_deref(),scripts.stage().thing(9).unwrap().actions.len()),(Some("Walk"),todo));
  assert_eq!((scripts.fits(9,"Walk",Some(5),[0.0;3]).is_some(),scripts.pointer("walk")),(false,"Walk".to_string()));
  // A vehicle is, but the part the highest one asks for is switched off until a script shows it.
  assert_eq!(scripts.default_command(9,Some(5),[0.0;3]).as_deref(),Some("Enter"));
  scripts.stage().thing_mut(5).unwrap().children.insert("retp".into(),true);
  assert_eq!(scripts.default_command(9,Some(5),[0.0;3]).as_deref(),Some("Fetch"));
  // A command a script switched off is passed over, and with none left the click means nothing.
  scripts.stage().thing_mut(9).unwrap().disabled.extend(["fetch","enter"].map(String::from));
  assert_eq!((scripts.default_command(9,Some(5),[0.0;3]),scripts.problems.len()),(None,0));
  // Of equal ones the last a script gave comes first.
  scripts.add("object Look : CommandScript { Look() { SetIcon(\"eye\"); SetCursor(\"glass\"); } bool CheckTarget(GameObject *Caller, Actor *Target, int childID) { return true; } };
   object Cut : CommandScript { bool CheckTarget(GameObject *Caller, Actor *Target, int childID) { return true; } };").unwrap();
  assert_eq!(scripts.pointer("look"),"glass");
  for command in ["Look","Cut"]{scripts.stage().method(9,"AssignCommand",&[Value::text(command)]);}
  assert_eq!(scripts.default_command(9,Some(5),[0.0;3]).as_deref(),Some("Cut"));
  scripts.stage().method(9,"RemoveCommand",&[Value::text("Look")]);
  scripts.stage().method(9,"AssignCommand",&[Value::text("Look")]);
  assert_eq!(scripts.default_command(9,Some(5),[0.0;3]).as_deref(),Some("Look"));
 }
 #[test] fn a_tow_truck_takes_a_wreck_along_and_a_crane_lifts_one(){
  let mut stage=stage();
  stage.add(Thing::new(5,"asf","",VEHICLE,[0.0;3]));
  stage.add(Thing::new(6,"kran","",VEHICLE,[0.0,900.0,0.0]));
  stage.add(Thing::new(7,"wreck","w",OBJECT,[500.0,0.0,0.0]));
  stage.prototypes.insert("w".into(),Prototype{flags:TRANSPORTABLE|RECOVERABLE,..Default::default()});
  let mut scripts=Scripts::new(stage);
  scripts.add("object T : CommandScript { void PushActions(GameObject *Caller, Actor *Target, int childID) { GameObject w(Target); Vehicle v(Caller);
    if (childID == 0) Caller->PushActionLoadUp(ACTION_NEWLIST, Target);
    if (childID == 1) Caller->PushActionUnload(ACTION_NEWLIST);
    if (childID == 2) Caller->PushActionLiftWithCrane(ACTION_NEWLIST, Target);
    if (childID == 3) Caller->PushActionDropWithCrane(ACTION_NEWLIST, Vector(200.0f, 800.0f, 0.0f));
    if (childID == 4) { Vector Pos(0.0f, 0.0f, 0.0f); v.FindReachablePosition(&w, Pos); Caller->SetPosition(Pos); }
    if (childID == 9) Caller->SetUserData(Caller->GetCarriedObjects().GetNumObjects() + 10 * Caller->IsCarryingAnything() + 100 * w.IsFlagSet(OF_RECOVERABLE)
     + 1000 * v.CanBeTaken(&w) + 10000 * v.CheckUnloadPossible(&w, Caller->GetTargetPoint(&w, TARGET_UNLOAD))); } };").unwrap();
  let run=|scripts:&mut Scripts,who:u64,child:i64,seconds:usize|{
   scripts.stage().push(who,NEW_LIST,Action::Execute{command:"T".into(),target:7,child});
   for _ in 0..seconds*10{scripts.step(0.1);}
   let stage=scripts.stage();
   (stage.thing(7).unwrap().position.map(f64::round),stage.thing(7).unwrap().visible(),stage.thing(who).unwrap().data)
  };
  assert_eq!(run(&mut scripts,5,9,1),([500.0,0.0,0.0],true,11100));
  // On the bed it is out of sight and comes off behind the truck, where nothing else fits then.
  assert!(!run(&mut scripts,5,0,1).1);
  assert_eq!(run(&mut scripts,5,9,1).2,11111);
  assert_eq!(run(&mut scripts,5,1,1),([-300.0,0.0,0.0],true,11111));
  assert_eq!(run(&mut scripts,5,9,1).2,1100);
  // That is too far for the crane.
  assert_eq!((run(&mut scripts,6,9,1).2,run(&mut scripts,6,2,1).0),(10100,[-300.0,0.0,0.0]));
  // Out of its reach it is told where to go, and that is on its side of the load.
  run(&mut scripts,6,4,1);
  let crane=scripts.stage().thing_mut(6).unwrap();
  assert_eq!(crane.position.map(f64::round),[-145.0,465.0,0.0]);
  crane.position=[0.0,900.0,0.0];
  scripts.stage().thing_mut(7).unwrap().position=[100.0,600.0,0.0];
  // It goes up, over and down again, and is off the hook then.
  assert_eq!(run(&mut scripts,6,2,3).0,[100.0,600.0,150.0]);
  assert_eq!(run(&mut scripts,6,9,1).2,11111);
  assert_eq!(run(&mut scripts,6,3,1).0[2],150.0);
  assert_eq!(run(&mut scripts,6,3,6),([200.0,800.0,0.0],true,11111));
  assert_eq!(run(&mut scripts,6,9,1).2,11100);
  assert_eq!(scripts.problems.len(),0);
 }
 #[test] fn a_crane_puts_its_arm_out_and_takes_it_in_to_drive(){
  let part=|name:&str,position:[f32;3]|e4p_assembly::Attachment{name:name.into(),position,..Default::default()};
  let arm=Ladder::new(&[part("base",[-95.0,0.0,63.0]),part("arm",[-99.0,0.0,111.0]),part("arm2",[-78.0,0.0,105.0]),part("arm3",[-110.0,0.0,105.0]),part("arm4",[-78.0,0.0,112.0]),part("hook",[158.0,0.0,53.0])]);
  let mut stage=stage();
  stage.prototypes.insert("crane.e4p".into(),Prototype{ladder:arm,..Default::default()});
  stage.tops.insert("w".into(),20.0);
  stage.add(Thing::new(6,"kran","crane.e4p",VEHICLE,[0.0;3]));
  stage.add(Thing::new(7,"wreck","w",OBJECT,[400.0,0.0,0.0]));
  let mut scripts=Scripts::new(stage);
  let run=|scripts:&mut Scripts,seconds:usize|{for _ in 0..seconds*10{scripts.step(0.1);}scripts.stage().thing(7).unwrap().position.map(f64::round)};
  let hook=|scripts:&mut Scripts|scripts.stage().ladder(6).map(|(ladder,pose)|ladder.basket(pose).map(f64::round)).unwrap();
  let drive=Action::Move{to:[-500.0,0.0,0.0],going:false};
  scripts.stage().push(6,NEW_LIST,Action::Hoist(7));
  // Nothing leaves the ground before the arm is there.
  assert_eq!(scripts.stage().braced(6),0.0);
  assert_eq!((run(&mut scripts,5),scripts.stage().cargo(6),scripts.stage().stands(6),scripts.stage().braced(6)),([400.0,0.0,0.0],None,true,1.0));
  assert_eq!((run(&mut scripts,4),scripts.stage().cargo(6)),([400.0,0.0,150.0],Some(7)));
  let at=hook(&mut scripts);
  assert!((at[0]-400.0).abs()<5.0&&(at[2]-208.0).abs()<5.0,"{at:?}");
  // With the load on its hook it does not drive.
  scripts.stage().push(6,NEW_LIST,drive.clone());
  assert_eq!((run(&mut scripts,8),scripts.stage().thing(6).unwrap().position,scripts.stage().thing(6).unwrap().actions.len()),([400.0,0.0,150.0],[0.0;3],0));
  scripts.stage().push(6,NEW_LIST,Action::Lower([0.0,400.0,0.0]));
  assert_eq!((run(&mut scripts,12),scripts.stage().cargo(6),scripts.stage().stands(6)),([0.0,400.0,0.0],None,true));
  // Without one it takes the arm in first.
  scripts.stage().push(6,NEW_LIST,drive);
  assert_eq!((run(&mut scripts,5),scripts.stage().stands(6)),([0.0,400.0,0.0],true));
  assert_eq!((run(&mut scripts,2),scripts.stage().stands(6),scripts.stage().braced(6)),([0.0,400.0,0.0],false,0.0));
  assert_eq!(hook(&mut scripts),[158.0,0.0,53.0]);
 }
 #[test] fn a_bulldozer_comes_on_its_truck_and_carries_rubble_away(){
  let mut stage=stage();
  stage.prototypes.insert("dozer.e4p".into(),Prototype{kind:BULLDOZER,..Default::default()});
  stage.prototypes.insert("truck.e4p".into(),Prototype{kind:BULLDOZER_TRUCK,hinged:vec![Hinged{name:String::new(),purpose:DAT_SPECIAL,sounds:Default::default()}],..Default::default()});
  stage.prototypes.insert("heap".into(),Prototype{flags:SHOVELABLE,..Default::default()});
  stage.add(Thing::new(7,"heap","heap",OBJECT,[900.0,0.0,0.0]));
  stage.add(Thing::new(8,"hurt","",PERSON,[900.0,0.0,0.0]));
  stage.begin(7,"none",&Condition{traps:"hurt".into(),flags:SHOVELABLE as u32,..Condition::default()});
  let mut scripts=Scripts::new(stage);
  let unit=assets::UnitSpec{name:"TRL".into(),prototype:"truck.e4p".into(),load:Some(("dozer.e4p".into(),[0,0])),..Default::default()};
  let truck=scripts.enlist(&unit,[0.0;3],[1.0,0.0,0.0,0.0,1.0,0.0,0.0,0.0,1.0]);
  let dozer=scripts.stage().cargo(truck).unwrap();
  let says=|scripts:&mut Scripts,who:u64,what:&str|scripts.stage().method(who,what,&[]).unwrap().truth();
  let shown=|scripts:&mut Scripts|scripts.stage().thing(truck).unwrap().children["rl"];
  assert!(says(&mut scripts,truck,"HasVehicleUploaded")&&shown(&mut scripts)&&!scripts.stage().thing(dozer).unwrap().visible());
  scripts.stage().method(truck,"PushActionUnload",&[Value::Int(NEW_LIST)]);
  // It takes its time on the ramp, and lies on the bed again if the truck is told something else.
  let slid=|scripts:&mut Scripts|(scripts.stage().thing(truck).unwrap().slid()*10.0).round();
  for _ in 0..8{scripts.step(0.1);}
  assert!(slid(&mut scripts)==0.0&&scripts.stage().door_open(truck,"",DAT_SPECIAL));
  for _ in 0..22{scripts.step(0.1);}
  assert!(says(&mut scripts,truck,"HasVehicleUploaded")&&(4.0..=6.0).contains(&slid(&mut scripts)));
  scripts.stage().method(truck,"PushActionUnload",&[Value::Int(NEW_LIST)]);
  assert_eq!(slid(&mut scripts),0.0);
  for _ in 0..41{scripts.step(0.1);}
  assert!(!says(&mut scripts,truck,"HasVehicleUploaded")&&!shown(&mut scripts)&&scripts.stage().empty_one(BULLDOZER)&&scripts.stage().thing(dozer).unwrap().visible());
  // What it takes in frees who lay under it, and it lies elsewhere afterwards.
  scripts.stage().method(dozer,"PushActionPickUp",&[Value::Int(NEW_LIST),handle(7)]);
  for _ in 0..40{scripts.step(0.1);}
  assert!(says(&mut scripts,dozer,"IsCarryingObjects")&&!says(&mut scripts,7,"HasEnclosedPerson")&&!scripts.stage().thing(7).unwrap().visible());
  assert_eq!(scripts.stage().thing(dozer).unwrap().animation(),"pickup");
  scripts.stage().thing_mut(dozer).unwrap().position=[0.0,500.0,0.0];
  scripts.stage().method(dozer,"PushActionDrop",&[Value::Int(NEW_LIST)]);
  for _ in 0..40{scripts.step(0.1);}
  let heap=scripts.stage().thing(7).unwrap();
  assert_eq!((heap.position,heap.visible()),([200.0,500.0,0.0],true));
  // It drives back onto the truck, whichever of the two is told to load.
  scripts.stage().method(dozer,"PushActionLoadUp",&[Value::Int(NEW_LIST),handle(truck)]);
  scripts.step(0.1);
  assert!(slid(&mut scripts)==10.0&&!scripts.stage().thing(dozer).unwrap().visible());
  for _ in 0..52{scripts.step(0.1);}
  assert!(slid(&mut scripts)==0.0&&scripts.stage().thing(dozer).unwrap().actions.is_empty());
  assert_eq!((scripts.stage().cargo(truck),scripts.problems.len()),(Some(dozer),0));
 }
 #[test] fn a_key_that_is_held_changes_what_commands_mean(){
  let mut stage=stage();
  stage.add(Thing::new(9,"fm","",PERSON,[0.0;3]));
  stage.thing_mut(9).unwrap().commands.extend(["Walk","Run","Call"].map(String::from));
  stage.selected=vec![9];
  let mut scripts=Scripts::new(stage);
  let push="void PushActions(GameObject *Caller, Actor *Target, int childID) {} };";
  scripts.add(&format!("object Walk : CommandScript {{ Walk() {{ SetPriority(100); }} bool CheckTarget(GameObject *Caller, Actor *Target, int childID) {{ return true; }} {push}
   object Run : CommandScript {{ bool CheckTarget(GameObject *Caller, Actor *Target, int childID) {{ SetPriority(50); if (Input::LShiftPressed()) SetPriority(200); return true; }} {push}
   object Call : CommandScript {{ Call() {{ SetIcon(\"call\"); }} bool CheckPossible(GameObject *Caller) {{ return Input::LCtrlPressed() && Game::GetNumSelectedGameObjects() < 2; }} {push}")).unwrap();
  let mut with=|keys:&[&'static str]|{scripts.stage().keys=keys.to_vec();(scripts.default_command(9,None,[0.0;3]),scripts.offers(9).len())};
  assert_eq!(with(&[]),(Some("Walk".into()),0));
  assert_eq!(with(&["Input::LShiftPressed"]),(Some("Run".into()),0));
  assert_eq!(with(&["Input::LCtrlPressed"]),(Some("Walk".into()),1));
  assert_eq!(scripts.problems.len(),0);
 }
 #[test] fn a_person_works_on_an_object_with_what_it_holds(){
  let mut stage=stage();
  stage.prototypes.insert("civil".into(),Prototype{role:CIVILIAN,..Default::default()});
  stage.prototypes.insert("gull".into(),Prototype{role:ANIMAL,flies:true,..Default::default()});
  stage.add(Thing::new(90,"gull","gull",PERSON,[0.0,0.0,800.0]));
  assert!(stage.thing(90).is_some_and(|gull|gull.free&&gull.stance()==Some(("flying","flying"))));
  stage.add(Thing::new(11,"fm","",PERSON,[0.0;3]));
  stage.add(Thing::new(12,"oil","mod:OEL2.e4p",OBJECT,[0.0,50.0,0.0]));
  stage.add(Thing::new(13,"bus","",VEHICLE,[0.0;3]));
  let mut scripts=Scripts::new(stage);
  scripts.add("object Bind : CommandScript {
    void PushActions(GameObject *Caller, Actor *Target, int childID) {
     Person p(Caller); GameObject oil(Target);
     if (childID == 1) { oil.ChangePrototype(\"mod:OEL2b.e4p\"); p.RemoveEquipment(); p.SetUserData(p.GetUserData() + 1000 * (p.GetEquipment() == EQUIP_NONE)); return; }
     oil.SetChildEnabled(\"gsg\", true);
     oil.SetPlacementNone();
     Person witness = Game::CreatePerson(\"civil\", \"w\");
     Vehicle bus(&Game::GetActor(13));
     p.SetEquipment(EQUIP_JACKHAMMER);
     p.SetUserData((p.GetArrestedID() == -1) + 10 * (oil.HasChild(\"gsg\") == false) + 100 * (p.GetEquipment() != EQUIP_NONE)
      + 10000 * (witness.GetRole() == ROLE_CIVILIAN) + 100000 * (bus.GetRole() == ROLE_CIVILIAN));
     p.PushActionTurnTo(ACTION_NEWLIST, &oil);
     p.PushActionEmitParticles(ACTION_APPEND, \"cardust01\", 10.0f);
     p.PushActionExecuteCommand(ACTION_APPEND, \"Bind\", &oil, 1, false); } };").unwrap();
  scripts.stage().push(11,INSERT,Action::Execute{command:"Bind".into(),target:12,child:0});
  scripts.step(0.1);
  // Nobody is arrested, the oil has no part it lacks, and the witness is what its prototype says.
  let stage=scripts.stage();
  let worker=stage.thing(11).unwrap();
  assert_eq!((worker.data,worker.rotation[3].round(),stage.thing(12).unwrap().prototype.as_str(),stage.thing(12).unwrap().free),(110111,1.0,"mod:OEL2.e4p",true));
  // The particles take their ten seconds and show where the worker stands; then the oil is bound and the hands are empty.
  scripts.step(0.5);
  assert!(scripts.stage().effects().iter().any(|effect|(effect.0,effect.1)==(11<<16|0xffff,"cardust01")&&effect.4>0.0&&effect.4<1.0));
  scripts.step(10.0);
  assert!(scripts.stage().effects().is_empty());
  assert!(scripts.problems.is_empty());
  let stage=scripts.stage();
  assert_eq!((stage.thing(11).unwrap().data,stage.thing(12).unwrap().prototype.as_str()),(111111,"mod:OEL2b.e4p"));
 }
 #[test] fn waggons_keep_up_with_their_engine_and_leave_with_it(){
  let mut stage=stage();
  for (id,name,kind,x) in [(60,"engine",VEHICLE,0.0),(61,"waggon",OBJECT,-100.0),(62,"waggon",OBJECT,-250.0)]{stage.add(Thing::new(id,name,"",kind,[x,0.0,0.0]));}
  let mut scripts=Scripts::new(stage);
  scripts.add("object Couple : CommandScript { void PushActions(GameObject *Caller, Actor *Target, int childID) {
    GameObjectList e = Game::GetGameObjects(\"engine\"); GameObjectList l = Game::GetGameObjects(\"waggon\"); Vehicle engine(e.GetObject(0));
    GameObject first = l.GetObject(0); engine.AddTrainWaggon(&first); engine.AddTrainWaggon(l.GetObject(1)); } };").unwrap();
  scripts.stage().push(5,INSERT,Action::Execute{command:"Couple".into(),target:5,child:0});
  scripts.step(0.1);
  scripts.stage().thing_mut(60).unwrap().position=[500.0,0.0,0.0];
  scripts.step(0.1);
  let at=|scripts:&mut Scripts,id|scripts.stage().thing(id).map(|thing|thing.position.map(f64::round));
  assert_eq!([61,62].map(|id|at(&mut scripts,id)),[Some([400.0,0.0,0.0]),Some([250.0,0.0,0.0])]);
  scripts.stage().push(60,NEW_LIST,Action::Delete);
  scripts.step(0.1);
  assert_eq!([60,61,62].map(|id|at(&mut scripts,id)),[None;3]);
 }
 #[test] fn a_gate_stands_as_the_map_has_it(){
  let mut stage=stage();
  stage.changes.clear();
  stage.begin(5,"wind",&Condition::default());
  assert_eq!((stage.thing(5).unwrap().animation(),stage.changes.len()),("",0));
  stage.begin(5,"Opened",&Condition::default());
  assert_eq!((stage.thing(5).unwrap().animation(),stage.changes.clone()),("Opened",vec![Change::Child(5)]));
 }
 #[test] fn a_gate_stays_in_the_animation_a_script_gave_it_and_the_world_hears_of_it(){
  let mut scripts=Scripts::new(stage());
  scripts.add("object Gate : CommandScript {
    void PushActions(GameObject *Caller, Actor *Target, int childID) {
     if (childID == 1) { Caller->SetAnimation(\"closed\"); return; }
     Caller->PushActionSwitchAnim(ACTION_NEWLIST, \"open\");
     Caller->PushActionWait(ACTION_APPEND, 2.0f);
     Caller->PushActionSwitchAnim(ACTION_APPEND, \"opened\"); } };").unwrap();
  scripts.stage().push(5,INSERT,Action::Execute{command:"Gate".into(),target:5,child:0});
  scripts.step(0.1);
  let stage=scripts.stage();
  assert_eq!((stage.thing(5).unwrap().animation(),stage.changes.clone()),("open",vec![Change::Child(5)]));
  scripts.step(2.0);
  scripts.step(1.0);
  let stage=scripts.stage();
  assert_eq!((stage.thing(5).unwrap().animation(),stage.changes.len()),("opened",2));
  scripts.stage().push(5,INSERT,Action::Execute{command:"Gate".into(),target:5,child:1});
  scripts.step(0.1);
  let stage=scripts.stage();
  assert_eq!((stage.thing(5).unwrap().animation(),stage.changes.len()),("closed",3));
 }
 #[test] fn the_parts_of_an_object_that_are_objects_of_their_own_come_with_it_and_follow_it(){
  let mut stage=stage();
  stage.prototypes.insert("house.e4p".into(),Prototype{own:vec![("roof1".into(),"roof.e4p".into(),[10.0,0.0,50.0],[-1.0,0.0,0.0,0.0,-1.0,0.0,0.0,0.0,1.0],true)],..Prototype::default()});
  let mut scripts=Scripts::new(stage);
  scripts.add("object House : CommandScript {
    void PushActions(GameObject *Caller, Actor *Target, int childID) {
     GameObject house = Game::CreateObject(\"house.e4p\", \"house\");
     house.SetPosition(Vector(100, 200, 0));
     house.SetRotation(0.f, -1.f, 0.f, 1.f, 0.f, 0.f, 0.f, 0.f, 1.f);
     GameObjectList roofs = Game::GetGameObjectsWithPrefix(\"roof\");
     Caller->SetUserData(roofs.GetNumObjects());
     if (childID == 1) Game::RemoveGameObject(roofs.GetObject(0)); } };").unwrap();
  scripts.stage().push(5,INSERT,Action::Execute{command:"House".into(),target:5,child:0});
  scripts.step(0.1);
  let stage=scripts.stage();
  let (house,roof)=(stage.things().find(|thing|thing.name=="house").unwrap(),stage.things().find(|thing|thing.name=="roof1").unwrap());
  assert_eq!((house.apart(),roof.prototype.as_str(),roof.position,roof.rotation),(true,"roof.e4p",[100.0,210.0,50.0],[0.0,1.0,0.0,-1.0,0.0,0.0,0.0,0.0,1.0]));
  assert_eq!((stage.thing(5).unwrap().data,roof.covers()),(1,Some(house.id)));
  let (first,whole)=(roof.id,house.id);
  assert!(stage.changes.contains(&Change::Created(first))&&stage.changes.contains(&Change::Moved(first)));
  stage.method(whole,"ShowCeiling",&[Value::Int(0)]);
  stage.method(whole,"Hide",&[]);
  assert!(stage.entered().contains(&whole)&&stage.thing(first).unwrap().hidden);
  scripts.stage().push(5,INSERT,Action::Execute{command:"House".into(),target:5,child:1});
  scripts.step(0.1);
  let stage=scripts.stage();
  assert_eq!((stage.thing(5).unwrap().data,stage.things().filter(|thing|thing.name=="roof1").count(),stage.thing(first).is_none()),(2,1,true));
  assert!(stage.changes.contains(&Change::Deleted(first)));
 }
 #[test] fn a_person_stands_in_the_animation_a_script_asks_for(){
  let mut stage=stage();
  stage.add(Thing::new(11,"fm","",PERSON,[0.0;3]));
  let mut scripts=Scripts::new(stage);
  scripts.add("object Work : CommandScript {
    void PushActions(GameObject *Caller, Actor *Target, int childID) {
     Person p(Caller);
     if (childID == 1) { p.SetUserData(p.GetUserData() + p.IsCurrentAnimation(\"usejackhammer\") + 10 * p.IsCurrentAnimation(\"sit02\")); return; }
     if (childID == 2) { p.PushActionSwitchAnim(ACTION_NEWLIST, \"usesaw\"); p.PushActionWait(ACTION_APPEND, 1.0f); return; }
     p.SetIdleAnimation(\"idleequipped\");
     p.SetAnimation(\"sit02\");
     p.SetUserData(100 * p.IsCurrentAnimation(\"SIT02\"));
     p.PushActionSwitchAnim(ACTION_NEWLIST, \"usejackhammer\");
     p.PushActionWait(ACTION_APPEND, 2.0f);
     p.PushActionExecuteCommand(ACTION_APPEND, \"Work\", Caller, 1, false);
     p.PushActionMove(ACTION_APPEND, Vector(100.0f, 0.0f, 0.0f)); } };").unwrap();
  scripts.stage().push(11,INSERT,Action::Execute{command:"Work".into(),target:11,child:0});
  scripts.step(0.1);
  assert_eq!(scripts.stage().thing(11).unwrap().animation(),"usejackhammer");
  // The work is seen while the wait lasts; the walk after it ends it, and the person is back in its idle pose.
  scripts.step(2.0);
  let worker=scripts.stage().thing(11).unwrap();
  assert_eq!((worker.data,worker.animation()),(101,"idleequipped"));
  // An animation an action began is over when the last action is.
  scripts.stage().arrived(11);
  scripts.stage().push(11,INSERT,Action::Execute{command:"Work".into(),target:11,child:2});
  scripts.step(0.1);
  assert_eq!(scripts.stage().thing(11).unwrap().animation(),"usesaw");
  scripts.step(1.0);
  assert_eq!(scripts.stage().thing(11).unwrap().animation(),"idleequipped");
  assert_eq!(scripts.problems,BTreeSet::new());
 }
 #[test] fn who_gets_no_help_dies_and_can_be_brought_back_for_a_while(){
  let world=|seed:u64|{
   let mut stage=stage();
   for id in [11,12]{stage.add(Thing::new(id,"x","",PERSON,[0.0;3]));}
   stage.freeplay.seed=seed;
   let victim=stage.thing_mut(12).unwrap();
   victim.fall(SHOT);
   (victim.life,victim.drain)=(10.0,5.0);
   Scripts::new(stage)
  };
  let state=|scripts:&mut Scripts|{let (dead,life)=scripts.stage().thing(12).map(|victim|(victim.dead,victim.life)).unwrap();(scripts.stage().method(12,"IsInjured",&[]).unwrap().truth(),dead,life>0.0,scripts.stage().killed.len())};
  let mut left=world(1);
  left.step(2.0);
  assert_eq!(state(&mut left),(true,false,false,0));
  left.step(REVIVABLE as f32+0.1);
  assert_eq!(state(&mut left),(true,true,false,1));
  // A doctor who comes in time brings some back and then treats them, and gives the others up.
  let mut ends:Vec<_>=(1..20).map(|n|{
   let mut scripts=world(n<<40);
   scripts.step(2.0);
   scripts.stage().push(11,NEW_LIST,Action::Heal{patient:12,hold:false});
   for _ in 0..12{scripts.step(1.0);}
   (state(&mut scripts),scripts.stage().thing(11).unwrap().actions.is_empty())
  }).collect();
  ends.sort();
  ends.dedup();
  assert_eq!(ends,[((true,false,true,0),false),((true,true,false,1),true)]);
 }
 #[test] fn a_hurt_person_gets_worse_until_it_is_treated(){
  let mut stage=stage();
  stage.add(Thing::new(11,"medic","",PERSON,[0.0;3]));
  stage.add(Thing::new(12,"victim","",PERSON,[0.0;3]));
  let mut scripts=Scripts::new(stage);
  scripts.add("object Hurt : CommandScript {
    void PushActions(GameObject *Caller, Actor *Target, int childID) {
     Person p(Caller); Person t(Target);
     if (childID == 0) { t.Injure(INJUREREASON_UNKNOWN, false); t.SetLife(500.0f); t.SetInjuredLifeDrain(5.0f); }
     if (childID == 1) p.PushActionHeal(ACTION_NEWLIST, &t);
     if (childID == 2) { t.SetLife(100.0f); t.SetInjuredLifeDrain(5.0f); p.PushActionHeal(ACTION_NEWLIST, &t, true); }
     if (childID == 3) p.SetUserData(p.IsInjured() + 10 * p.IsBeingHealed() + 100 * p.IsDead() + 1000 * (p.GetLife() < 101.0f)
      + 10000 * (p.GetInjuryReason() == INJUREREASON_UNKNOWN) + 100000 * t.IsCurrentAction(\"EActionTreatPerson\")); } };").unwrap();
  let order=|scripts:&mut Scripts,caller,target,child|{scripts.stage().push(caller,INSERT,Action::Execute{command:"Hurt".into(),target,child});scripts.step(0.1);};
  order(&mut scripts,11,12,0);
  scripts.step(2.0);
  let victim=scripts.stage().thing(12).unwrap();
  assert_eq!((victim.life,victim.health,victim.animation(),victim.classified),(490.0,0.0,LYING,false));
  // With the medic at work the life comes back faster than it goes; whole again, the victim stays down but loses no more.
  order(&mut scripts,11,12,1);
  assert_eq!(scripts.stage().thing(11).unwrap().animation(),TREATING);
  for _ in 0..110{scripts.step(1.0);}
  let stage=scripts.stage();
  let (medic,victim)=(stage.thing(11).unwrap(),stage.thing(12).unwrap());
  assert_eq!((victim.life,victim.drain,victim.hurt.is_some(),victim.animation(),medic.animation()),(WHOLE,0.0,true,LYING,""));
  assert!(victim.classified);
  // One who only holds the victim keeps it as it is, for as long as it stays.
  order(&mut scripts,11,12,2);
  scripts.step(10.0);
  order(&mut scripts,12,11,3);
  let victim=scripts.stage().thing(12).unwrap();
  assert_eq!((victim.life,victim.data),(100.0,111011));
  assert_eq!(scripts.problems,BTreeSet::new());
 }
 #[test] fn materials_say_what_they_do_in_a_fire(){
  let found=materials("<Materials>\n <material name=\"Bush Hedge small\" combustion=\"750.00\" maxtemp=\"200.00\" burntime=\"480.00\" chargetime=\"70.00\" cooling=\"5.00\" heatres=\"3.00\" force=\"9.00\" forceradius=\"12.00\" explode=\"1\" />\n <material name=\"Car\" maxtemp=\"15000.00\" />\n</Materials>");
  assert_eq!((found["bush hedge small"],found["car"],found.len()),(Material{hottest:200.0,charge:70.0,combustion:750.0,cooling:5.0,resistance:3.0,burns:480.0,explodes:true,force:9.0,radius:12.0},Material{hottest:15000.0,..Material::default()},2));
 }
 #[test] fn a_thing_follows_a_path_to_its_end_and_is_gone(){
  let mut stage=stage();
  stage.paths=vec![("Lane".into(),vec![[0.0;3]]),("Home".into(),vec![[0.0,0.0,0.0],[100.0,0.0,0.0],[100.0,80.0,0.0]]),("home".into(),Vec::new())];
  stage.add(Thing::new(41,"man","",PERSON,[40.0,30.0,0.0]));
  let mut scripts=Scripts::new(stage);
  scripts.add("object Walk : CommandScript {
    void PushActions(GameObject *Caller, Actor *Target, int childID) {
     PathList none(\"nowhere\"); PathList home(\"home\");
     Vector close = home.GetPath(0)->GetNearestPoint(Caller->GetPosition());
     int before = Caller->HasObjectPath(NULL);
     Caller->SetObjectPath(\"HOME\", 1.7f, true);
     Path way = Caller->GetObjectPath();
     Path first(home.GetPath(0));
     int has = Caller->HasObjectPath(NULL) + 10 * Caller->HasObjectPath(\"lane\");
     Caller->RemoveObjectPath();
     Caller->SetUserData(none.GetNumPaths() + 10 * home.GetNumPaths() + 100 * before + 1000 * has + 100000 * Caller->HasObjectPath(NULL)
      + 1000000 * (int)close.x + 100000000 * (int)first.GetPoint(2).y);
     Caller->PushActionUsePath(ACTION_NEWLIST, &way, childID == 0, 1.7f); } };").unwrap();
  scripts.stage().push(41,INSERT,Action::Execute{command:"Walk".into(),target:0,child:0});
  scripts.step(0.1);
  // Two paths are called home, the man stands 30 beside the first stretch of the first, 40 along it.
  assert_eq!(scripts.stage().thing(41).unwrap().data,8040001020);
  let mut walked=Vec::new();
  for _ in 0..5{scripts.step(0.1);walked.extend(scripts.stage().goal(41));scripts.stage().arrived(41);}
  assert_eq!((walked,scripts.stage().thing(41).is_none()),(vec![[100.0,0.0,0.0],[100.0,80.0,0.0]],true));
  // Against its direction the path leads back to its first point.
  let mut man=Thing::new(42,"man","",PERSON,[40.0,30.0,0.0]);
  man.actions.push_back(Action::Execute{command:"Walk".into(),target:0,child:1});
  scripts.stage().add(man);
  scripts.step(0.1);
  assert_eq!(scripts.stage().goal(42),Some([0.0;3]));
  // Set on a path with nothing else to do, a thing follows it by itself.
  let mut tram=Thing::new(43,"tram","",VEHICLE,[100.0,10.0,0.0]);
  tram.path=Some((1,true));
  scripts.stage().add(tram);
  scripts.step(0.1);
  assert_eq!(scripts.stage().goal(43),Some([100.0,80.0,0.0]));
 }
 #[test] fn scripts_ask_for_areas_waters_and_names_in_any_case(){
  let square=|from:f32,to:f32,z:f32|vec![[from,from,z],[to,from,z],[to,to,z],[from,to,z]];
  let mut stage=stage();
  stage.ground=Some((3,3,vec![32512-160;9]));
  stage.areas=vec![Area{name:"Festplatz".into(),id:70,min:[0.0,0.0,-50.0],max:[100.0,100.0,50.0],terrain:String::new(),points:square(0.0,100.0,0.0)}];
  stage.liquids=[(0.0,-5.0),(300.0,-20.0)].map(|(from,level)|Liquid{name:String::new(),id:1,points:square(from,from+50.0,level),half_width:None,material:String::new()}).to_vec();
  for (id,name,kind,x,z) in [(50,"Baum",OBJECT,50.0,0.0),(51,"baum",OPEN_HOUSE,50.0,90.0),(52,"Mann",PERSON,60.0,0.0),(70,"Festplatz",VIRTUAL,50.0,0.0)]{stage.add(Thing::new(id,name,"",kind,[x,50.0,z]));}
  let mut spare=Thing::new(53,"Ersatz","",PERSON,[60.0,60.0,0.0]);
  spare.hidden=true;
  stage.add(spare);
  let mut scripts=Scripts::new(stage);
  let ask=|scripts:&mut Scripts,code:&str|{
   scripts.mission=Some(scripts.add(&format!("int Result; bool OnLoad() {{ {code} return true; }}")).unwrap());
   scripts.start();
   let result=scripts.stage().thing(50).unwrap().data;
   result
  };
  let put="GameObjectList put(\"baum\"); put.GetObject(0)->SetUserData";
  // Both things of the name are found, whatever its letters; a list of open houses has only the house.
  assert_eq!(ask(&mut scripts,&format!("GameObjectList all(\"BAUM\"); OpenHouseList o(\"BAUM\"); {put}(all.GetNumObjects() * 10 + o.GetNumOpenHouses());")),21);
  // The tree, the man and the thing every test stage has near the origin are in the area; the house is above it and the replacement hidden.
  assert_eq!(ask(&mut scripts,&format!("GameObjectList a; GameObjectList b; Game::CollectObstaclesOnVirtualObject(\"festplatz\", a); Game::CollectObstaclesOnVirtualObject(\"Festplatz\", b, ACTOR_PERSON); {put}(a.GetNumObjects() * 10 + b.GetNumObjects());")),31);
  assert_eq!(ask(&mut scripts,&format!("ActorList v(\"Festplatz\"); Vector in(10, 10, 0); Vector out(110, 10, 0); {put}(v.GetActor(0)->IsInsideVirtualObject(in) * 10 + v.GetActor(0)->IsInsideVirtualObject(out));")),10);
  // The ground is at -10: the first water lies over it, the second under it.
  assert_eq!(ask(&mut scripts,&format!("Vector wet(20, 20, 0); {put}(Game::IsWater(wet, false) * 10 + Game::IsWater(320, 320, 0));")),10);
  // Where the water is deep one is in it, but not on a bridge over it; in shallow water only if a script says so.
  let mut inside=|terrain:&str,at:[f64;3],before:&str|{
   let stage=scripts.stage();
   stage.areas[0].terrain=terrain.into();
   stage.thing_mut(50).unwrap().position=at;
   ask(&mut scripts,&format!("GameObjectList me(\"baum\"); {before} {put}(me.GetObject(0)->IsInsideWater() ? 1 : 0);"))
  };
  assert_eq!([inside("Deep Water",[20.0,20.0,-5.0],""),inside("Deep Water",[20.0,20.0,100.0],""),inside("Shallow Water",[20.0,20.0,-5.0],""),
   inside("Shallow Water",[20.0,20.0,-5.0],"me.GetObject(0)->SetInsideWater(true);")],[1,0,0,1]);
  // On a roof over the water one is in it by default, and is not where a script asks for the height.
  assert_eq!(ask(&mut scripts,&format!("Vector roof(20, 20, 300); {put}(Game::IsWater(roof) * 10 + Game::IsWater(roof, false));")),10);
  scripts.stage().paths=vec![("Way 1".into(),vec![[7.0,0.0,0.0]]),("road".into(),Vec::new())];
  assert_eq!(ask(&mut scripts,&format!("ActorList all(ACTOR_PATH); Path way(all.GetActor(0)); {put}(all.GetNumActors() * 100 + way.HasNamePrefix(\"way\") * 10 + way.GetStartPosition().x);")),217);
  assert_eq!(ask(&mut scripts,&format!("ActorList all(ACTOR_VIRTUAL); {put}(all.GetNumActors());")),3);
 }
 #[test] fn scripts_switch_traffic_lights_and_close_what_cars_wait_at(){
  let mut stage=stage();
  stage.areas=vec![Area{name:"stop".into(),id:70,min:[0.0;3],max:[100.0,50.0,50.0],terrain:"Road".into(),points:Vec::new()}];
  stage.add(Thing::new(70,"stop","",VIRTUAL,[50.0,25.0,0.0]));
  let mut scripts=Scripts::new(stage);
  scripts.add("object Red : CommandScript { void PushActions(GameObject *Caller, Actor *Target, int childID) {
    Caller->EnableTrafficLight(TLT_RED); ActorList a(\"stop\"); a.GetActor(0)->SetVirtualObjectTerrain(\"TLRed\"); } };").unwrap();
  scripts.stage().push(5,INSERT,Action::Execute{command:"Red".into(),target:5,child:0});
  assert_eq!(signals::closed(&scripts.stage().areas[0]),None);
  scripts.step(0.1);
  assert_eq!(scripts.stage().thing(5).unwrap().signal,signals::RED);
  assert_eq!(signals::closed(&scripts.stage().areas[0]),Some([[0.0,0.0],[100.0,0.0],[100.0,50.0],[0.0,50.0]]));
 }
 #[test] fn scripts_switch_the_lights_of_a_vehicle(){
  let mut scripts=Scripts::new(stage());
  scripts.add("object Lights : CommandScript { void PushActions(GameObject *Caller, Actor *Target, int childID) {
    Caller->EnableHeadLights(true); Caller->EnableSpecialLights(true); Caller->EnableBlinker(BLT_BOTH);
    if (Caller->GetBlinkerStatus() == BLT_BOTH && Caller->IsSpecialLightEnabled()) Caller->EnableBlinker(BLT_LEFT); } };").unwrap();
  scripts.stage().push(5,INSERT,Action::Execute{command:"Lights".into(),target:5,child:0});
  scripts.step(0.1);
  assert_eq!(scripts.stage().thing(5).unwrap().lights,Lights{head:true,special:true,brake:false,blinker:BLINKS_LEFT});
 }
 #[test] fn scripts_turn_the_sounds_of_the_surroundings_down_and_off(){
  let mut stage=stage();
  stage.ambience=["rain","Thunder","river"].map(|name|(Ambience{name:name.into(),file:String::new(),points:Vec::new()},1.0)).to_vec();
  let mut scripts=Scripts::new(stage);
  scripts.add("object Quiet : CommandScript { void PushActions(GameObject *Caller, Actor *Target, int childID) {
    Game::SetAmbientSoundVolumeByName(\"thunder\", 0.25f); Game::StopAmbientSound(\"rain\"); } };").unwrap();
  scripts.stage().push(5,INSERT,Action::Execute{command:"Quiet".into(),target:5,child:0});
  scripts.step(0.1);
  assert_eq!(scripts.stage().ambience.iter().map(|(sound,loud)|(sound.name.as_str(),*loud)).collect::<Vec<_>>(),[("rain",0.0),("Thunder",0.25),("river",1.0)]);
 }
 #[test] fn scripts_read_the_time_of_day_and_set_it(){
  let mut scripts=Scripts::new(stage());
  scripts.add("object Clock : CommandScript {
    void PushActions(GameObject *Caller, Actor *Target, int childID) {
     int h, m, s;
     Game::GetTime(h, m, s);
     int noon = h;
     Game::SetTime(22, 30, 5);
     Game::GetTime(h, m, s);
     Caller->SetUserData(noon + 100 * h + 10000 * m + 1000000 * s + 10000000 * (h / 5)); } };").unwrap();
  scripts.stage().push(5,INSERT,Action::Execute{command:"Clock".into(),target:5,child:0});
  scripts.step(0.1);
  assert_eq!(scripts.stage().thing(5).unwrap().data,45302212);
  scripts.stage().pace=5400.0;
  for _ in 0..10{scripts.step(0.1);}
  assert_eq!(scripts.stage().hour().round(),5.0);
 }
 #[test] fn a_house_that_can_be_entered_knows_who_stands_in_it_and_whether_it_opens_to_the_ground(){
  let mut stage=stage();
  stage.prototypes.insert("flat.e4p".into(),Prototype{doors:vec![[0.0;3]],..Prototype::default()});
  stage.ground=Some((2,2,vec![32512;4]));
  for (id,name,prototype,z) in [(40,"ground","flat.e4p",10.0),(41,"upstairs","flat.e4p",300.0),(42,"shed","shed.e4p",0.0)]{stage.add(Thing::new(id,name,prototype,OPEN_HOUSE,[0.0,0.0,z]));}
  for (id,role,house) in [(50,CIVILIAN,40),(51,CIVILIAN,40),(52,SQUAD,40),(53,CIVILIAN,41)] {
   let mut person=Thing::new(id,"Unnamed","",PERSON,[0.0;3]);
   (person.role,person.house)=(role,Some(house));
   stage.add(person);
  }
  let mut scripts=Scripts::new(stage);
  scripts.add("object Count : CommandScript {
    void PushActions(GameObject *Caller, Actor *Target, int childID) {
     GameObjectList houses = Game::GetGameObjects(TYPE_OPEN_HOUSE);
     OpenHouse ground(houses.GetObject(0)); OpenHouse upstairs(houses.GetObject(1)); OpenHouse shed(houses.GetObject(2)); OpenHouse none(Caller);
     PersonList in = ground.GetNonSquadPersonsInside();
     Person first(in.GetPerson(0)); Person last(Game::GetActor(53));
     int found = houses.GetNumObjects() + 10 * in.GetNumPersons() + 100 * ground.GetSquadPersonsInside().GetNumPersons() + 1000 * ground.NumNonSquadPersonsInside()
      + 10000 * ground.HasGroundEntrance() + 100000 * upstairs.HasGroundEntrance() + 1000000 * shed.HasGroundEntrance() + 10000000 * none.IsValid()
      + 100000000 * first.IsInHouseWithGroundEntrance() + 1000000000 * last.IsInHouseWithGroundEntrance();
     if (first.GetEnteredHouseID() == ground.GetID()) first.SetEnteredHouseID(-1);
     Caller->SetUserData(found + 5 * ground.NumNonSquadPersonsInside() + 3 * (first.GetEnteredHouseID() == -1)); } };").unwrap();
  scripts.stage().push(5,INSERT,Action::Execute{command:"Count".into(),target:5,child:0});
  scripts.step(0.1);
  assert_eq!(scripts.stage().thing(5).unwrap().data,100012123+5+3);
  scripts.stage().lift(52,51);
  assert_eq!(scripts.stage().thing(51).unwrap().house,None);
 }
 #[test] fn one_without_a_stretcher_carries_a_hurt_person_over_the_shoulder(){
  let mut stage=stage();
  stage.prototypes.insert("team.e4p".into(),Prototype{other:Some("teaminjured.e4p".into()),..Prototype::default()});
  for (id,prototype) in [(60,"man.e4p"),(61,"team.e4p"),(62,""),(63,"")]{stage.add(Thing::new(id,"Unnamed",prototype,PERSON,[0.0;3]));}
  stage.lift(60,62);
  stage.lift(61,63);
  let carried=|stage:&Stage,id|stage.thing(id).map(|thing|(thing.carried(),thing.shouldered()));
  assert_eq!((carried(&stage,62),carried(&stage,63)),(Some((true,Some(60))),Some((true,None))));
  stage.unload(60);
  stage.unload(61);
  assert_eq!((carried(&stage,62),stage.thing(62).unwrap().position,stage.thing(63).unwrap().position),(Some((false,None)),[45.0,0.0,0.0],[0.0;3]));
  // He goes to where the hurt person's feet are, turns to it and takes his time. Put down again it lies as it did.
  let turned=[0.0,-1.0,0.0,1.0,0.0,0.0,0.0,0.0,1.0];
  stage.place(62,[500.0,0.0,0.0],turned);
  let mut scripts=Scripts::new(stage);
  let told=|scripts:&mut Scripts,action|{
   scripts.stage().push(60,NEW_LIST,action);
   let mut seen=Vec::new();
   for _ in 0..80 {
    scripts.step(0.1);
    let stage=scripts.stage();
    if let Some(to)=stage.goal(60){assert_eq!(to.map(f64::round),[500.0,-45.0,0.0]);stage.place(60,to,turned);stage.arrived(60);}
    let man=stage.thing(60).unwrap();
    if seen.last().is_none_or(|last:&(String,bool)|*last!=(man.animation().to_string(),man.carries.is_some())){seen.push((man.animation().to_string(),man.carries.is_some()));}
   }
   seen
  };
  let seen=|steps:&[(&str,bool)]|steps.iter().map(|&(name,carries)|(name.to_string(),carries)).collect::<Vec<_>>();
  assert_eq!(told(&mut scripts,Action::Lift(62,false)),seen(&[("",false),("getinjuredup",true),("",true)]));
  assert_eq!(told(&mut scripts,Action::Unload),seen(&[("putinjuredup",true),("",false)]));
  let patient=scripts.stage().thing(62).unwrap();
  assert_eq!((patient.position.map(f64::round),patient.rotation.map(f64::round)),([500.0,0.0,0.0],turned));
 }
 #[test] fn a_person_withstands_fire_as_its_prototype_says(){
  let mut stage=stage();
  stage.prototypes.insert("fireman.e4p".into(),Prototype{resistance:vec![0.0,3000.0],..Prototype::default()});
  stage.add(Thing::new(11,"fm","fireman.e4p",PERSON,[0.0;3]));
  stage.add(Thing::new(12,"shopper","",PERSON,[0.0;3]));
  let mut scripts=Scripts::new(stage);
  scripts.add("object Smoke : CommandScript {
    void PushActions(GameObject *Caller, Actor *Target, int childID) {
     Person p(Caller);
     p.SetUserData((p.GetResistance(INJUREREASON_FIRE) > 100) + 10 * (p.GetResistance(INJUREREASON_SHOT) > 100)); } };").unwrap();
  for id in [11,12]{scripts.stage().push(id,INSERT,Action::Execute{command:"Smoke".into(),target:id,child:0});}
  scripts.step(0.1);
  assert_eq!((scripts.stage().thing(11).unwrap().data,scripts.stage().thing(12).unwrap().data),(1,0));
 }
 #[test] fn a_light_mast_is_put_away_before_the_vehicle_drives_off(){
  let mut scripts=Scripts::new(stage());
  scripts.stage().add(Thing::new(80,"rw","",VEHICLE,[0.0;3]));
  let state=|scripts:&mut Scripts|{let stage=scripts.stage();(stage.method(80,"IsLightOn",&[]).unwrap().truth(),stage.door_open(80,"spotlight",MAST),stage.goal(80).is_some())};
  scripts.stage().method(80,"PushActionLightOn",&[Value::Int(NEW_LIST),Value::Int(1)]);
  scripts.step(0.1);
  assert_eq!(state(&mut scripts),(true,true,false));
  scripts.step(1.0);
  scripts.stage().push(80,NEW_LIST,Action::Move{to:[500.0,0.0,0.0],going:false});
  scripts.stage().method(80,"PushActionLightOn",&[Value::Int(INSERT),Value::Int(0)]);
  scripts.step(0.1);
  assert_eq!(state(&mut scripts),(false,false,false));
  scripts.step(1.0);
  scripts.step(0.1);
  assert_eq!(state(&mut scripts),(false,false,true));
 }
 #[test] fn the_squad_stops_at_a_locked_door_until_an_axe_opens_it(){
  let mut stage=stage();
  stage.prototypes.insert("flat.e4p".into(),Prototype{flags:LOCKED,doors:vec![[40.0,0.0,0.0]],floor:Floor::new(vec![[[-50.0,-50.0,0.0],[50.0,-50.0,0.0],[-50.0,50.0,0.0]]]),..Prototype::default()});
  stage.add(Thing::new(40,"Unnamed","flat.e4p",OPEN_HOUSE,[1000.0,0.0,10.0]));
  let (inside,front)=([990.0,-10.0,12.0],[1090.0,0.0,10.0]);
  for (id,role,at) in [(50,SQUAD,[2000.0,0.0,10.0]),(51,CIVILIAN,[2000.0,0.0,10.0]),(52,SQUAD,inside)] {
   stage.add(Thing::new(id,"Unnamed","",PERSON,[0.0;3]));
   stage.thing_mut(id).unwrap().role=role;
   stage.place(id,at,[1.0,0.0,0.0,0.0,1.0,0.0,0.0,0.0,1.0]);
  }
  let send=|stage:&mut Stage,id:u64|{stage.push(id,NEW_LIST,Action::Move{to:inside,going:false});stage.goal(id)};
  // Who is in there already moves about freely.
  assert_eq!([50,51,52].map(|id|send(&mut stage,id)),[Some(front),Some(inside),Some(inside)]);
  let locked=|stage:&mut Stage|stage.method(40,"IsLocked",&[]).unwrap().truth();
  assert!(locked(&mut stage));
  let mut scripts=Scripts::new(stage);
  let stage=scripts.stage();
  stage.thing_mut(50).unwrap().equip(AXE);
  stage.push(50,NEW_LIST,Action::Use(40,2.0));
  scripts.step(1.0);
  assert_eq!(scripts.stage().thing(50).unwrap().animation(),"useaxedoor");
  assert!(locked(scripts.stage()));
  let opens=|scripts:&mut Scripts|{let stage=scripts.stage();([50,51,52].map(|id|stage.lets_through(40,id)),stage.door_open(40,"",0))};
  assert_eq!(opens(&mut scripts),([false,true,true],false));
  scripts.step(1.5);
  assert!(!locked(scripts.stage()));
  assert_eq!(opens(&mut scripts),([true;3],true));
  assert_eq!(send(scripts.stage(),50),Some(inside));
 }
 #[test] fn a_person_is_in_the_house_on_whose_floor_it_stands_and_leaves_it_by_its_door(){
  let mut stage=stage();
  // The floor is one triangle, half of a square, with the door that leads outside on its edge.
  stage.prototypes.insert("flat.e4p".into(),Prototype{doors:vec![[40.0,0.0,0.0]],floor:Floor::new(vec![[[-50.0,-50.0,0.0],[50.0,-50.0,0.0],[-50.0,50.0,0.0]]]),..Prototype::default()});
  for (id,z) in [(40,10.0),(41,300.0)]{stage.add(Thing::new(id,"Unnamed","flat.e4p",OPEN_HOUSE,[1000.0,0.0,z]));}
  // The flat upstairs is turned a quarter, so its floor covers another half.
  let (straight,turned)=([1.0,0.0,0.0,0.0,1.0,0.0,0.0,0.0,1.0],[0.0,-1.0,0.0,1.0,0.0,0.0,0.0,0.0,1.0]);
  stage.thing_mut(41).unwrap().rotation=turned;
  for (id,role) in [(50,SQUAD),(51,SQUAD),(52,CIVILIAN)] {
   stage.add(Thing::new(id,"Unnamed","",PERSON,[0.0;3]));
   stage.thing_mut(id).unwrap().role=role;
  }
  let (downstairs,upstairs)=([990.0,-10.0,12.0],[1030.0,0.0,305.0]);
  let mut houses=Vec::new();
  for at in [downstairs,upstairs,[1030.0,0.0,12.0],[990.0,-10.0,150.0]]{stage.place(50,at,straight);houses.push(stage.thing(50).unwrap().house);}
  assert_eq!(houses,[Some(40),Some(41),None,None]);
  assert!(stage.entered().is_empty());
  stage.place(50,downstairs,straight);
  assert_eq!(stage.entered(),BTreeSet::from([40]));
  assert_eq!((stage.doors(downstairs,[2000.0,0.0,0.0]),stage.doors(downstairs,upstairs),stage.doors(downstairs,[980.0,-20.0,12.0])),
   (vec![[1040.0,0.0,10.0]],vec![[1040.0,0.0,10.0],[1000.0,40.0,300.0]],Vec::new()));
  // Poison in there gets to who stands outside only once the door is broken open, and round the corner it is as far as through the door.
  stage.add(Thing::new(60,"barrel","",OBJECT,[1030.0,-45.0,12.0]));
  stage.thing_mut(60).unwrap().position=downstairs;
  stage.thing_mut(60).unwrap().taints=Some((6,100.0));
  for (id,x) in [(51,1060.0),(52,1100.0)]{stage.place(id,[x,0.0,10.0],straight);}
  let ill=|stage:&mut Stage|{stage.sicken(0.0);[51,52].map(|id|!stage.thing(id).unwrap().tainted.is_empty())};
  assert_eq!(ill(&mut stage),[false,false]);
  stage.break_open(40);
  assert_eq!(ill(&mut stage),[true,false]);
  stage.thing_mut(60).unwrap().taints=None;
  // The door is in the wall towards +x, which on the flat that is turned looks to +y.
  let mut entrance=|house:u64,args:&[Value]|stage.method(house,"GetEntrancePosition",args).and_then(|place|place.as_vector());
  assert_eq!((entrance(40,&[Value::Int(1)]),entrance(40,&[Value::Int(0),Value::Float(20.0)]),entrance(41,&[Value::Int(1),Value::Float(100.0)])),
   (Some([1090.0,0.0,10.0]),Some([1020.0,0.0,10.0]),Some([1000.0,140.0,300.0])));
  // Who is carried out is in no house, and who is put down in one is in it.
  stage.place(52,downstairs,straight);
  stage.lift(51,52);
  assert_eq!(stage.thing(52).unwrap().house,None);
  stage.place(51,[upstairs[0]-f64::from(BURDEN_AHEAD),upstairs[1],upstairs[2]],straight);
  assert_eq!((stage.unload(51),stage.thing(52).unwrap().house),(Some(52),Some(41)));
 }
 #[test] fn a_place_that_burns_shows_its_large_fire_and_below_half_its_heat_the_small_one(){
  let mut stage=stage();
  stage.prototypes.insert("shed.e4p".into(),Prototype{fires:vec![place("FireObject",[0.0;3],400.0),place("Other",[0.0;3],400.0)],
   effects:vec![vec![(false,"smoke".into(),[10.0,0.0,5.0],0.0),(true,"blaze".into(),[10.0,0.0,5.0],90.0)],vec![(false,"embers".into(),[0.0;3],0.0)]],..Prototype::default()});
  stage.add(Thing::new(61,"shed","shed.e4p",OBJECT,[100.0,200.0,0.0]));
  let quarter=[0.0,-1.0,0.0,1.0,0.0,0.0,0.0,0.0,1.0];
  let shed=stage.thing_mut(61).unwrap();
  (shed.rotation,shed.fires)=(quarter,vec![(true,400.0),(false,0.0)]);
  let shown=stage.effects();
  assert_eq!(shown.iter().map(|effect|(effect.0,effect.1,effect.2)).collect::<Vec<_>>(),vec![(61<<16|1,"blaze",[100.0,210.0,5.0])]);
  assert!(shown[0].3.iter().zip([-1.0,0.0,0.0,0.0,-1.0,0.0,0.0,0.0,1.0]).all(|(is,wanted)|(is-wanted).abs()<1e-9));
  stage.thing_mut(61).unwrap().fires=vec![(true,150.0),(true,400.0)];
  assert_eq!(stage.effects(),vec![(61<<16,"smoke",[100.0,210.0,5.0],quarter,0.0),(61<<16|1<<8,"embers",[100.0,200.0,0.0],quarter,0.0)]);
  // The effects of a fire run from when the object caught it, so that the smoke it starts with shows then.
  stage.seconds=40.0;
  assert_eq!(stage.effects()[0].4,40.0);
  let shed=stage.thing_mut(61).unwrap();
  shed.fires=vec![(false,0.0);2];
  stage.method(61,"Burn",&[]);
  stage.seconds=43.0;
  assert_eq!(stage.effects()[0].4,3.0);
  stage.thing_mut(61).unwrap().fires=vec![(false,0.0);2];
  assert!(stage.effects().is_empty());
  // What a script makes of a prototype of particles shows its emitter where it stands, until it is gone.
  stage.prototypes.insert("mist.e4p".into(),Prototype{particle:Some("useextinguish".into()),..Prototype::default()});
  stage.add(Thing::new(62,"part","mist.e4p",OBJECT,[1.0,2.0,3.0]));
  stage.thing_mut(62).unwrap().rotation=quarter;
  assert_eq!(stage.effects(),vec![(62<<16,"useextinguish",[1.0,2.0,3.0],quarter,0.0)]);
  stage.thing_mut(62).unwrap().hidden=true;
  assert!(stage.effects().is_empty());
 }
 #[test] fn a_fire_gets_hotter_and_sets_what_is_linked_and_in_its_reach_on_fire(){
  let mut stage=stage();
  let bush=|linked:bool|Prototype{fires:vec![Place{name:"FireObject".into(),material:Material{hottest:200.0,charge:40.0,combustion:750.0,cooling:5.0,..Material::default()},
   reach:[50.0,200.0],linked,..Place::default()}],..Prototype::default()};
  stage.prototypes.insert("bush.e4p".into(),bush(true));
  stage.prototypes.insert("stone.e4p".into(),bush(false));
  for (id,prototype,x) in [(71,"bush.e4p",0.0),(72,"bush.e4p",100.0),(73,"bush.e4p",260.0),(74,"stone.e4p",-100.0)]{stage.add(Thing::new(id,"bush",prototype,OBJECT,[x,0.0,0.0]));}
  stage.method(71,"Burn",&[]);
  let burning=|stage:&Stage|[71,72,73,74].map(|id|stage.thing(id).unwrap().burning());
  // It starts cold and is half as hot as it gets after half its time.
  assert_eq!(stage.thing(71).unwrap().fires,vec![(true,0.0)]);
  let mut caught=Vec::new();
  for _ in 0..20{caught.extend(stage.spread(1.0).into_iter().map(|(_,id)|id));}
  assert_eq!((stage.thing(71).unwrap().fires[0].1,burning(&stage),caught.len()),(100.0,[true,false,false,false],0));
  for _ in 20..27{caught.extend(stage.spread(1.0).into_iter().map(|(_,id)|id));}
  assert_eq!((burning(&stage),&caught[..]),([true,true,false,false],&[72][..]));
  // The second hands it on to one the first does not reach, and what is not linked stays cold.
  for _ in 27..80{caught.extend(stage.spread(1.0).into_iter().map(|(_,id)|id));}
  assert_eq!((burning(&stage),caught,stage.thing(71).unwrap().fires[0].1),([true,true,true,false],vec![72,73],200.0));
  // A fire that is fought gets hotter all the same, and what is cooled takes up no heat.
  for (id,kind,at) in [(75,OBJECT,[0.0,5000.0,0.0]),(76,OBJECT,[100.0,5000.0,0.0]),(77,PERSON,[0.0,5900.0,0.0])]{stage.add(Thing::new(id,"bush",if kind==OBJECT{"bush.e4p"}else{"man.e4p"},kind,at));}
  stage.method(75,"Burn",&[]);
  stage.thing_mut(77).unwrap().actions.push_back(Action::Extinguish{target:75,energy:0.0});
  for _ in 0..10{stage.spread(1.0);}
  assert_eq!(stage.thing(75).unwrap().fires[0].1,50.0);
  stage.thing_mut(77).unwrap().actions[0]=Action::Cool(76);
  for _ in 0..60{stage.spread(1.0);}
  assert_eq!((stage.thing(75).unwrap().fires[0].1,stage.thing(76).unwrap().burning()),(200.0,false));
  stage.thing_mut(77).unwrap().actions.clear();
  for _ in 0..10{stage.spread(1.0);}
  assert!(stage.thing(76).unwrap().burning());
 }
 #[test] fn a_script_can_put_out_every_fire_and_hide_a_list_of_things(){
  let mut stage=stage();
  for (id,name) in [(81,"ding1"),(82,"ding2"),(83,"shed")]{
   let mut thing=Thing::new(id,name,"",OBJECT,[0.0;3]);
   thing.fires=vec![(true,100.0)];
   stage.add(thing);
  }
  stage.global("Game::ExtinguishAllFires",&[]);
  let all=stage.global("Game::GetGameObjectsWithPrefix",&[Value::text("ding")]).unwrap();
  stage.global("Game::HideObjects",&[all]);
  assert_eq!([81,82,83].map(|id|{let thing=stage.thing(id).unwrap();(thing.burning(),thing.hidden)}),[(false,true),(false,true),(false,false)]);
 }
 #[test] fn a_fire_burns_out_and_leaves_what_is_burnt_and_an_explosion_can_be_refused(){
  let mut scripts=Scripts::new(stage());
  scripts.mission=Some(scripts.add("int Stopped = 0; bool OnExplode(GameObject *o) { return !o->HasName(\"safe\"); }
   bool OnStopBurning(GameObject *o) { GameObject t(o); t.SetUserData(t.GetUserData() + 1); return true; }").unwrap());
  let shed=|burns:f64,explodes:bool|Prototype{fires:["FireObject","Other"].map(|name|Place{name:name.into(),material:Material{hottest:200.0,combustion:50.0,burns,explodes,..Material::default()},reach:[50.0,200.0],linked:true,..Place::default()}).to_vec(),..Prototype::default()};
  for (path,burns,explodes) in [("shed.e4p",10.0,false),("gas.e4p",1.0,true)]{scripts.stage().prototypes.insert(path.into(),shed(burns,explodes));}
  for (id,name,prototype,x) in [(81,"shed","shed.e4p",0.0),(82,"gas","gas.e4p",5000.0),(83,"safe","gas.e4p",9000.0),(84,"near","shed.e4p",5100.0)]{scripts.stage().add(Thing::new(id,name,prototype,OBJECT,[x,0.0,0.0]));}
  let at=|scripts:&mut Scripts,id:u64|{let thing=scripts.stage().thing(id).unwrap();(thing.burning(),thing.burnt(),thing.data)};
  for id in [81,82,83]{scripts.stage().method(id,"Burn",&[]);}
  scripts.step(0.5);
  // The bottle is a wreck at once and still burns for its second; where the mission said no, nothing happened.
  assert_eq!([82,83].map(|id|at(&mut scripts,id)),[(true,BURNT,0),(false,0,0)]);
  for _ in 0..3{scripts.step(0.5);}
  // It set the shed beside it on fire and went out, of which the mission heard once.
  assert_eq!([82,84].map(|id|at(&mut scripts,id)),[(false,BURNT,1),(true,0,0)]);
  for _ in 0..7{scripts.step(0.5);}
  assert_eq!(at(&mut scripts,81),(true,HALF_BURNT,0));
  for _ in 0..12{scripts.step(0.5);}
  assert_eq!(at(&mut scripts,81),(false,BURNT,1));
  assert_eq!(scripts.stage().method(81,"GetBurningStatus",&[]).unwrap().int(),BURNT);
  // What is burnt out takes no fire from its neighbour.
  scripts.stage().add(Thing::new(85,"late","shed.e4p",OBJECT,[50.0,0.0,0.0]));
  scripts.stage().method(85,"Burn",&[]);
  for _ in 0..8{scripts.step(0.5);}
  assert_eq!(at(&mut scripts,81),(false,BURNT,1));
  assert_eq!(scripts.problems,BTreeSet::new());
 }
 /// A stage with a fire and a gas bottle, and a mission that counts on each person how often it heard of its injury.
 fn danger()->Scripts{
  let mut stage=stage();
  let spot=|material:Material|Prototype{fires:vec![Place{name:"FireObject".into(),material,reach:[50.0,250.0],linked:material.explodes,..Place::default()}],..Prototype::default()};
  stage.prototypes.insert("fire.e4p".into(),spot(Material{hottest:1870.0,combustion:9e9,..Material::default()}));
  stage.prototypes.insert("gas.e4p".into(),spot(Material{combustion:9e9,burns:0.1,explodes:true,force:12000.0,radius:1000.0,..Material::default()}));
  stage.prototypes.insert("civilian.e4p".into(),Prototype{made:Material{resistance:290.0,..Material::default()},..Prototype::default()});
  stage.prototypes.insert("fireman.e4p".into(),Prototype{made:Material{resistance:1500.0,..Material::default()},resistance:vec![0.0,3000.0],..Prototype::default()});
  let mut scripts=Scripts::new(stage);
  scripts.mission=Some(scripts.add("bool OnExplode(GameObject *o) { return !o->HasName(\"safe\"); }
   void OnPersonInjured(Person *p) { Person t(p); t.SetUserData(t.GetUserData() + 1 + 10 * (t.GetInjuryReason() == INJUREREASON_FIRE)); }").unwrap());
  scripts
 }
 #[test] fn who_came_by_plane_stands_in_the_areas_of_his_service(){
  let area=|name:&str,x:f32|Area{name:name.into(),id:1,min:[x,0.0,0.0],max:[x+120.0,240.0,9.0],terrain:String::new(),points:vec![[x,0.0,5.0],[x+120.0,0.0,5.0],[x+120.0,240.0,5.0],[x,240.0,5.0]]};
  let areas=[area("area_vehicle_amb",0.0),area("area_person_amb",500.0),area("area_person_pol",1000.0)];
  let unit=|name:&str,group:&str,crew:&[&str]|assets::UnitSpec{name:name.into(),group:group.into(),prototype:format!("{name}.e4p"),crew:crew.iter().map(|one|one.to_string()).collect(),price:50,..Default::default()};
  let freight=Freight::new(vec![unit("RTW","Ambulance",&["driver.e4p"])],vec![unit("DOCTOR","Ambulance",&["DOCTOR.e4p"]),unit("SCOUT","Police",&["SCOUT.e4p"])],1000);
  let mut scripts=Scripts::new(Stage::default());
  scripts.unload(&freight,&["RTW","DOCTOR","DOCTOR","SCOUT","NOBODY"].map(String::from),&areas);
  let there:Vec<(String,[f64;3],bool)>=scripts.stage().things().map(|thing|(thing.prototype.clone(),thing.position.map(f64::round),thing.inside.is_some())).collect();
  // The vehicle comes without a crew, and they look along the longer side.
  assert_eq!(there,[("RTW.e4p".into(),[60.0,120.0,5.0],false),("DOCTOR.e4p".into(),[520.0,30.0,5.0],false),("DOCTOR.e4p".into(),[520.0,90.0,5.0],false),("SCOUT.e4p".into(),[1020.0,30.0,5.0],false)]);
  assert!(scripts.stage().things().all(|thing|(thing.rotation[3]-1.0).abs()<1e-6));
  assert_eq!(scripts.stage().changes.iter().filter(|change|matches!(change,Change::Created(_))).count(),4);
  assert_eq!(scripts.stage().freeplay.funds.as_ref().unwrap().budget,0);
 }
 #[test] fn what_the_editor_planned_happens_in_its_time(){
  let mut stage=stage();
  for (id,name) in [(80,"Zeuge"),(81,"Bote")]{let mut man=Thing::new(id,name,"",PERSON,[500.0,f64::from(id as u32),0.0]);man.role=CIVILIAN;stage.add(man);}
  stage.add(Thing::new(82,"Tank","",OBJECT,[900.0,0.0,0.0]));
  stage.prototypes.insert("barn".into(),Prototype{fires:vec![Place{material:Material{hottest:900.0,burns:900.0,..Default::default()},..Default::default()}],effects:vec![Vec::new()],..Default::default()});
  stage.add(Thing::new(83,"Scheune","barn",OBJECT,[1900.0,0.0,0.0]));
  let plan="// Written by the editor of openEM4. Delete this line before you change anything, or the editor overwrites it.
// goals: fires deaths=0
// event: 2 injure Zeuge
// event: 3 appear Bote
// event: 4 explode Tank
// event: 5 burn Scheune
// event: 6 hint Achtung, der \"Tank\" ist leer.
";
  let mut scripts=Scripts::new(stage);
  scripts.mission=Some(scripts.add(&goals::Goals::read(plan.as_bytes()).unwrap().script()).unwrap());
  scripts.start();
  let mut state=|until:f64|{
   while scripts.stage().seconds<until{scripts.step(0.25);}
   let stage=scripts.stage();
   let [witness,runner,tank,barn]=[80,81,82,83].map(|id|stage.thing(id).unwrap());
   ((witness.hurt.is_some(),!runner.hidden,tank.burnt!=0,barn.burning()),stage.messages.last().cloned(),scripts.outcome.is_some())
  };
  assert_eq!(state(1.0),((false,false,false,false),None,false));
  assert_eq!(state(3.5).0,(true,true,false,false));
  assert_eq!(state(5.5).0,(true,true,true,true));
  let (_,told,over)=state(7.0);
  assert!(told.unwrap().contains("Achtung, der 'Tank' ist leer.")&&!over);
  // There is nothing left that could happen, so it is won with the last fire.
  scripts.stage().thing_mut(83).unwrap().fires[0].0=false;
  for _ in 0..40{scripts.step(0.25);}
  assert!(scripts.outcome.as_ref().is_some_and(|outcome|outcome.won));
 }
 #[test] fn a_mission_is_told_what_happens_and_says_when_it_is_over(){
  let mut stage=stage();
  stage.strings.extend(strings("<s><string name=\"FIRES\">Alle löschen!</string><string name=\"TOO_MANY\">Zu viele!</string><string name=\"WELL_DONE\">Gut!</string></s>"));
  let gate=Area{name:"gate".into(),id:90,min:[0.0,0.0,-10.0],max:[50.0,50.0,10.0],terrain:String::new(),points:vec![[0.0,0.0,0.0],[50.0,0.0,0.0],[50.0,50.0,0.0],[0.0,50.0,0.0]]};
  // The others are for vehicles, for the crews and for those of another name.
  for (name,by,only) in [("gate",4,""),("ramp",2,""),("camp",32,""),("shop",12,"customer")]{stage.triggers.push(Trigger{area:Area{name:name.into(),..gate.clone()},by,name:only.into()});}
  stage.paths.push(("way".into(),vec![[0.0;3],[100.0,0.0,0.0]]));
  for (id,x) in [(80,20.0),(81,300.0)]{let mut man=Thing::new(id,"man","",PERSON,[x,20.0,0.0]);man.role=CIVILIAN;stage.add(man);}
  let mut scripts=Scripts::new(stage);
  scripts.mission=Some(scripts.add("object M01 : MissionScript {
    int rings, ends, here; bool lost;
    M01() : rings(0), ends(0), here(0), lost(false) {}
    void Start() { Mission::StartSingleTimer(\"once\", 1.0f); Mission::StartIntervalTimer(\"often\", 0.5f); Mission::AddObjective(\"FIRES\", \"AGAIN\", \"WELL_DONE\"); Mission::StartCountDown(2.0f); Mission::SetCountDownColor(1.0f, 0.0f, 0.0f);
     Mission::SetCounter(\"Not in car\", 3); Mission::SetCounter(\"Not in car\", 2); Game::SetNavigatorCounter(\"Not in car\"); }
    void OnTimer(const char *Name, float Time) {
     switch (Name) { case \"once\": rings += 10; Mission::SetObjectiveAccomplished(\"FIRES\", true); break; case \"often\": rings++; if (rings == 13) Mission::StopTimer(\"often\"); break; } }
    void OnTrigger(const char *Name, Actor *Who) { here++; Game::DeactivateTrigger(Name); }
    void OnCountDownEnded() { ends++; }
    int OnPathFinished(const char *Name, GameObject *Who) { ends += 10; return Who->GetID() == 81 ? PATH_STOP : PATH_DEFAULT; }
    MissionState GetMissionState() {
     System::Log(\"%d %d %d %d\", rings, here, ends, Mission::IsObjectiveAccomplished(\"FIRES\") + 10 * Mission::IsObjectiveAccomplished(\"NEVER_SET\"));
     if (Mission::GetCounter(\"Civil deaths\") > 0) return MISSION_FAILED;
     return MISSION_RUNNING; }
    const char* GetFailReason() { return \"TOO_MANY\"; } };").unwrap());
  scripts.start();
  let shown=scripts.stage();
  assert_eq!((shown.objectives[0].text.as_str(),shown.objectives[0].done,shown.countdown()),("Alle löschen!",false,Some(2.0)));
  assert_eq!((shown.alarm,shown.tally()),(Some([1.0,0.0,0.0]),Some(("Not in car",2))));
  for id in [80,81]{scripts.stage().follow(id,0,true,NEW_LIST);}
  for _ in 0..24 {
   scripts.step(0.25);
   for id in [80,81]{scripts.stage().arrived(id);}
  }
  // The second timer rings three times before it is stopped, and one of the two who came to the end of the way is gone.
  assert_eq!(scripts.stage().log.last().unwrap(),"13 1 21 11");
  let left=scripts.stage();
  assert_eq!((left.thing(80).is_some(),left.thing(81).is_some(),&left.messages[..]),(false,true,&["Gut!".to_string()][..]));
  assert_eq!(scripts.outcome,None);
  scripts.stage().method(81,"Kill",&[]);
  for _ in 0..5{scripts.step(0.25);}
  assert_eq!(scripts.outcome,Some(Outcome{won:false,reason:"Zu viele!".into(),score:None}));
  assert_eq!(scripts.problems.len(),0,"{:?}",scripts.problems);
 }
 #[test] fn a_long_vehicle_is_in_a_trigger_with_its_front_and_its_side(){
  let mut stage=stage();
  let area=Area{name:"station21".into(),id:90,min:[0.0,0.0,-10.0],max:[40.0,200.0,10.0],terrain:String::new(),points:vec![[0.0,0.0,0.0],[40.0,0.0,0.0],[40.0,200.0,0.0],[0.0,200.0,0.0]]};
  stage.triggers.push(Trigger{area,by:2,name:String::new()});
  stage.extents.insert("tram.e4p".into(),Some([-500.0,-50.0,500.0,50.0]));
  // The second runs beside the area and only its side is in it, the others are too far to the side or behind.
  for (id,at) in [(80,[-480.0,100.0,0.0]),(81,[-300.0,-10.0,0.0]),(82,[-300.0,-60.0,0.0]),(83,[-520.0,100.0,0.0])]{stage.add(Thing::new(id,"tram_2","tram.e4p",VEHICLE,at));}
  let mut inside:Vec<u64>=stage.triggered().into_iter().map(|(_,who)|who).collect();
  inside.sort();
  assert_eq!(inside,[80,81]);
 }
 #[test] fn what_a_mission_adds_to_the_hurt_holds_until_it_is_asked_again(){
  let mut stage=stage();
  for (id,x) in [(80,0.0),(81,50.0)]{stage.add(Thing::new(id,"man","",PERSON,[x,0.0,0.0]));stage.method(id,"Injure",&[]);}
  stage.method(81,"Hide",&[]);
  let mut scripts=Scripts::new(stage);
  scripts.mission=Some(scripts.add("object M01 : MissionScript { M01() {} MissionState GetMissionState() {
    Mission::IncCounter(\"Injured Persons\", 2); Mission::IncCounter(\"Asked\");
    System::Log(\"%d %d\", Mission::GetCounter(\"injured persons\"), Mission::GetCounter(\"Asked\"));
    return MISSION_RUNNING; } };").unwrap());
  scripts.start();
  for _ in 0..8{scripts.step(0.5);}
  // The hidden one is not counted, and the two from the water are not added on top of those added before.
  let log=&scripts.stage().log;
  assert!(log.len()>2&&log.iter().enumerate().all(|(at,line)|*line==format!("3 {}",at+1)),"{log:?}");
 }
 #[test] fn whoever_is_too_weak_for_the_way_to_hospital_dies_on_it(){
  // How much life is left, who drives along, and whether the person is alive at the end.
  let leaves=|life:f64,commands:&[&str]|{
   let mut stage=stage();
   stage.add(Thing::new(80,"man","",PERSON,[0.0;3]));
   stage.method(80,"Injure",&[Value::Int(1),Value::Float(life)]);
   stage.add(Thing::new(81,"rtw","",VEHICLE,[0.0;3]));
   let mut rider=Thing::new(82,"rider","",PERSON,[0.0;3]);
   rider.commands=commands.iter().map(|command|command.to_string()).collect();
   stage.add(rider);
   stage.transport(80,Some(81));
   stage.board(82,81,true);
   let warned=!stage.messages.is_empty();
   stage.push(81,NEW_LIST,Action::Delete);
   let mut scripts=Scripts::new(stage);
   scripts.step(0.1);
   (warned,scripts.stage().killed.contains_key(&80))
  };
  assert_eq!(leaves(OUTLIVES[0]-1.0,&["Lift"]),(true,true));
  assert_eq!(leaves(OUTLIVES[0]+1.0,&["Lift"]),(false,false));
  assert!(!leaves(1.0,&["heal"]).1);
 }
 #[test] fn a_map_is_won_and_lost_by_the_goals_of_the_editor(){
  let play=|words:&str,change:&dyn Fn(&mut Stage)|{
   let mut stage=stage();
   for (id,role) in [(80,GANGSTER),(81,CIVILIAN),(82,CIVILIAN)]{let mut one=Thing::new(id,"one","",PERSON,[0.0;3]);one.role=role;stage.add(one);}
   stage.method(81,"Injure",&[]);
   let script=goals::Goals::read(goals::Goals::default().script().replace("goals: fires injured deaths=4 minutes=0",&format!("goals: {words}")).as_bytes()).unwrap().script();
   let mut scripts=Scripts::new(stage);
   scripts.mission=Some(scripts.add(&script).unwrap());
   scripts.start();
   for _ in 0..8{scripts.step(0.5);}
   let open=scripts.outcome.is_none();
   change(scripts.stage());
   for _ in 0..140{scripts.step(0.5);}
   assert!(scripts.interp.unknown.is_empty(),"{:?}",scripts.interp.unknown);
   (open,scripts.stage().objectives.len(),scripts.outcome.as_ref().map(|outcome|(outcome.won,outcome.reason.clone())))
  };
  let caught=|stage:&mut Stage|stage.thing_mut(80).unwrap().arrested=true;
  assert_eq!(play("gangsters deaths=0 minutes=0",&caught),(true,1,Some((true,String::new()))));
  assert_eq!(play("gangsters injured deaths=0 minutes=0",&caught),(true,2,None));
  assert_eq!(play("injured deaths=0 minutes=1",&caught),(true,1,Some((false,"Die Zeit ist abgelaufen.".into()))));
  assert_eq!(play("gangsters deaths=1 minutes=0",&|stage|{stage.method(82,"Kill",&[]);}).2,Some((false,"TOO_MANY_DIED".into())));
  // What is reached from the start counts at once.
  assert_eq!(play("fires contaminated deaths=0 minutes=0",&|_|{}),(false,2,Some((true,String::new()))));
 }
 #[test] fn a_mission_hears_what_a_diver_finds_and_what_others_do(){
  let mut stage=stage();
  stage.areas.push(Area{name:"lake".into(),id:90,min:[0.0,0.0,-10.0],max:[50.0,50.0,10.0],terrain:DIVING.into(),points:vec![[0.0,0.0,0.0],[50.0,0.0,0.0],[50.0,50.0,0.0],[0.0,50.0,0.0]]});
  for (id,kind,x) in [(80,PERSON,20.0),(81,PERSON,900.0),(82,OBJECT,900.0),(83,PERSON,30.0),(84,VEHICLE,30.0)]{stage.add(Thing::new(id,if id==83{"driver"}else{"thing"},"",kind,[x,20.0,-5.0]));}
  let sunk=Condition{flags:TRAPPED as u32,burnt:1,person:Some(e4m::Health{state:1,health:0.0,life:600.0,reason:3}),..Condition::default()};
  stage.begin(83,"",&sunk);
  stage.begin(84,"none",&Condition{traps:"driver".into(),..Condition::default()});
  let mut scripts=Scripts::new(stage);
  scripts.mission=Some(scripts.add("object M : MissionScript { ActionCallbackResult OnPostAction(const char *a, ActionCallback *d) {
    System::Log(\"%s %d %d\", a, d->Owner->GetID(), d->Parameters[0].iValue); return ACTION_CONTINUE; }
   void OnActionTag(const char *t, GameObject *o) { System::Log(\"tag %s\", t); } };").unwrap());
  let stage=scripts.stage();
  assert!(stage.dive_area([20.0,20.0,0.0]).is_some()&&stage.dive_area([900.0,20.0,0.0]).is_none());
  stage.method(80,"PushActionDive",&[Value::Int(NEW_LIST),Value::Float(1.0)]);
  stage.method(81,"PushActionPickUp",&[Value::Int(NEW_LIST),handle(82)]);
  stage.method(81,"PushActionTag",&[Value::Int(APPEND),Value::text("done")]);
  stage.method(81,"PushActionNegotiate",&[Value::Int(APPEND),handle(80)]);
  for _ in 0..20{scripts.step(0.5);}
  let log=scripts.stage().log.join("|");
  for said in ["EActionDive 80 84","tag done","EActionNegotiate 81 80"]{assert!(log.contains(said),"{said}: {log}");}
  assert!(scripts.stage().thing(82).unwrap().hidden);
  // The driver of the sunken car is with the diver.
  assert!(scripts.stage().trapped(84).is_none());
  assert_eq!(scripts.stage().thing(83).unwrap().position,[20.0,20.0,-5.0]);
 }
 #[test] fn a_plane_slows_down_from_mark_to_mark_and_turns_with_them(){
  let mut stage=stage();
  for (id,at) in [(80,0.0),(81,1600.0),(82,1600.0)]{stage.add(Thing::new(id,"plane","",OBJECT,[at,0.0,0.0]));}
  stage.thing_mut(81).unwrap().rotation=[0.0,-1.0,0.0,1.0,0.0,0.0,0.0,0.0,1.0];
  let mut scripts=Scripts::new(stage);
  scripts.mission=Some(scripts.add("object M : MissionScript {
   ActionCallbackResult OnPostAction(const char *a, ActionCallback *d) { System::Log(\"%s %.0f\", a, d->Parameters[0].fValue); } };").unwrap());
  let stage=scripts.stage();
  stage.method(80,"SetSpeed",&[Value::Float(30.0)]);
  stage.method(80,"PushActionMoveToPoint",&[Value::Int(NEW_LIST),handle(81),Value::Float(10.0)]);
  stage.method(80,"PushActionMoveToPoint",&[Value::Int(APPEND),handle(82),Value::Float(2.0),Value::Float(3.0)]);
  let now=|scripts:&mut Scripts|{let plane=scripts.stage().thing(80).unwrap();(plane.position[0].round(),(plane.rotation[0]*100.0).round())};
  // From 600 units a second down to 200 it takes 4.4 seconds, the slower the nearer it gets.
  for _ in 0..5{scripts.step(0.5);}
  assert_eq!(now(&mut scripts),(1115.0,40.0));
  for _ in 0..5{scripts.step(0.5);}
  assert_eq!(now(&mut scripts).0,1600.0);
  assert!(now(&mut scripts).1<50.0);
  for _ in 0..6{scripts.step(0.5);}
  assert_eq!((now(&mut scripts),scripts.stage().log.clone()),((1600.0,100.0),vec!["EActionMoveToPoint 10".to_string(),"EActionMoveToPoint 2".to_string()]));
 }
 #[test] fn a_road_block_stops_who_flees_and_is_taken_up_again(){
  let mut stage=stage();
  stage.add(Thing::new(70,"officer","",PERSON,[0.0;3]));
  stage.add(Thing::new(71,"getaway","",VEHICLE,[200.0,-300.0,0.0]));
  let mut own=Thing::new(72,"own","",VEHICLE,[300.0,-300.0,0.0]);
  own.yours=true;
  stage.add(own);
  stage.thing_mut(70).unwrap().equip(ROADBLOCK);
  stage.method(70,"PushActionUseEquipment",&[Value::Int(NEW_LIST),Value::vector([600.0,0.0,0.0]),Value::Float(3.0)]);
  let mut scripts=Scripts::new(stage);
  scripts.step(0.1);
  let block=scripts.stage().things().find(|thing|thing.name=="roadblock").map(|thing|(thing.id,thing.prototype.clone())).unwrap();
  assert_eq!((block.1.as_str(),scripts.stage().thing(70).unwrap().equipment),(BLOCKS.0[0],0));
  for id in [71,72]{scripts.stage().push(id,NEW_LIST,Action::Move{to:[200.0,900.0,0.0],going:false});}
  let cross=|scripts:&mut Scripts,y:f64|{
   for id in [71,72]{let x=scripts.stage().thing(id).unwrap().position[0];scripts.stage().place(id,[x,y,0.0],[0.0,-1.0,0.0,1.0,0.0,0.0,0.0,0.0,1.0]);}
   scripts.step(0.1);
   [71,72].map(|id|scripts.stage().method(id,"WasStoppedByRoadblock",&[]).unwrap().truth())
  };
  // It holds nobody up while it still rolls out.
  assert_eq!((cross(&mut scripts,0.0),cross(&mut scripts,-200.0)),([false;2],[false;2]));
  scripts.step(3.0);
  assert_eq!(cross(&mut scripts,-200.0),[false;2]);
  assert_eq!(scripts.stage().spikes(100.0).len(),6);
  assert_eq!(cross(&mut scripts,10.0),[true;2]);
  scripts.stage().push(71,NEW_LIST,Action::Move{to:[200.0,900.0,0.0],going:false});
  scripts.step(0.1);
  assert!(scripts.stage().goal(71).is_none()&&scripts.stage().goal(72).is_none());
  // An engineer gets the player's going again.
  assert!(scripts.stage().thing(72).unwrap().health<scripts.stage().thing(72).unwrap().strength);
  let order=scripts.stage().constant("ACTION_NEWLIST").unwrap();
  scripts.stage().method(70,"PushActionRepair",&[order,handle(72)]);
  for _ in 0..12{scripts.step(1.0);}
  assert!(!scripts.stage().thing(72).unwrap().flat);
  let has=scripts.stage().constant("OF_HAS_ROADBLOCK").unwrap();
  assert!(scripts.stage().method(block.0,"IsFlagSet",&[has]).unwrap().truth());
  scripts.stage().method(70,"PushActionGetEquipment",&[Value::Int(NEW_LIST),handle(block.0),Value::Int(ROADBLOCK)]);
  for _ in 0..3{scripts.step(0.1);}
  assert!(scripts.stage().thing(block.0).is_none()&&scripts.stage().thing(70).unwrap().equipment==ROADBLOCK);
 }
 #[test] fn the_water_cannon_drives_rioters_back(){
  let mut stage=stage();
  stage.add(Thing::new(70,"waw","",VEHICLE,[0.0;3]));
  for (id,x,role) in [(71,300.0,GANGSTER_ROLE),(72,100.0,CIVILIAN),(73,2000.0,GANGSTER_ROLE)] {
   let mut person=Thing::new(id,"","",PERSON,[x,0.0,0.0]);
   person.role=role;
   stage.add(person);
  }
  stage.method(70,"PushActionWaterOn",&[Value::Int(NEW_LIST)]);
  let mut scripts=Scripts::new(stage);
  for _ in 0..2{scripts.step(0.1);}
  let stage=scripts.stage();
  assert!(stage.method(70,"IsWaterCannonActive",&[]).unwrap().truth());
  assert_eq!(stage.jets(),[(70,[0.0;3],[300.0,0.0,0.0],true)]);
  assert_eq!([71,72,73].map(|id|stage.goal(id).map(|to|to[0].round())),[Some(880.0),None,None]);
  // Once nobody is in reach it sprays straight ahead.
  stage.place(71,[880.0,0.0,0.0],[1.0,0.0,0.0,0.0,1.0,0.0,0.0,0.0,1.0]);
  scripts.step(0.1);
  assert_eq!(scripts.stage().jets()[0].2.map(f64::round),[480.0,0.0,0.0]);
  scripts.stage().method(70,"PushActionWaterOff",&[Value::Int(NEW_LIST)]);
  for _ in 0..2{scripts.step(0.1);}
  assert!(scripts.stage().jets().is_empty());
 }
 #[test] fn a_gate_is_open_while_somebody_is_in_the_trigger_of_its_name(){
  let mut stage=stage();
  let area=Area{name:"gate_Fir".into(),id:90,min:[0.0,0.0,-10.0],max:[500.0,500.0,10.0],terrain:String::new(),points:vec![[0.0,0.0,0.0],[500.0,0.0,0.0],[500.0,500.0,0.0],[0.0,500.0,0.0]]};
  stage.triggers.push(Trigger{area,by:16,name:String::new()});
  stage.prototypes.insert("rw.e4p".into(),Prototype{kind:5,..Default::default()});
  for (id,name) in [(70,"gate_fir"),(71,"gate_pol")]{stage.add(Thing::new(id,name,"gate.e4p",OBJECT,[250.0,500.0,0.0]));}
  let mut scripts=Scripts::new(stage);
  let shown=|scripts:&mut Scripts|{scripts.step(0.6);[70,71].map(|id|scripts.stage().thing(id).unwrap().animation().to_string())};
  assert_eq!(shown(&mut scripts),["",""]);
  let unit=assets::UnitSpec{name:"RW".into(),prototype:"rw.e4p".into(),..Default::default()};
  let id=scripts.send_in(&unit,[250.0,250.0,0.0],[1.0,0.0,0.0,0.0,1.0,0.0,0.0,0.0,1.0],&[[250.0,900.0,0.0]]);
  assert_eq!(shown(&mut scripts),["open",""]);
  // It waits for the gate before it drives.
  assert!(matches!(scripts.stage().thing(id).unwrap().actions.front(),Some(Action::Wait(_))));
  scripts.stage().changes.clear();
  shown(&mut scripts);
  assert!(!scripts.stage().changes.contains(&Change::Child(70)));
  scripts.stage().thing_mut(id).unwrap().position=[250.0,900.0,0.0];
  assert_eq!(shown(&mut scripts),["close",""]);
 }
 #[test] fn called_vehicles_come_in_by_their_gate_and_go_home_by_another(){
  let mut scripts=Scripts::new(Stage::default());
  let gate=|leaves:bool,medium:Medium,x:f32,kind:u32|Gate{leaves,medium,position:[x,0.0,0.0],towards:[0.0,1.0,0.0],reach:1400.0,kind};
  let stage=scripts.stage();
  stage.gates=vec![gate(false,Medium::Land,0.0,EVERYONE),gate(false,Medium::Land,100.0,6),gate(false,Medium::Air,200.0,EVERYONE),gate(true,Medium::Land,300.0,EVERYONE),gate(true,Medium::Land,9000.0,EVERYONE)];
  for (name,kind) in [("ladder.e4p",6),("car.e4p",15),("heli.e4p",16)]{stage.prototypes.insert(name.into(),Prototype{kind,..Default::default()});}
  let mut x=|name:&str,leaves:bool,near:f64|stage.gate(name,leaves,[near,0.0]).map(|gate|gate.position[0]);
  assert_eq!([x("ladder.e4p",false,0.0),x("car.e4p",false,150.0),x("heli.e4p",false,0.0),x("heli.e4p",true,0.0)],[Some(100.0),Some(0.0),Some(200.0),None]);
  assert_eq!([x("ladder.e4p",true,0.0),x("ladder.e4p",true,8000.0)],[Some(300.0),Some(9000.0)]);
  assert_eq!(gate(false,Medium::Land,5.0,6).gathers(),[5.0,1400.0]);
  let unit=assets::UnitSpec{name:"DLK".into(),prototype:"ladder.e4p".into(),..Default::default()};
  let id=scripts.send_in(&unit,[100.0,0.0,0.0],[1.0,0.0,0.0,0.0,1.0,0.0,0.0,0.0,1.0],&[[100.0,1400.0,0.0]]);
  assert_eq!(scripts.stage().goal(id),Some([100.0,1400.0,0.0]));
  scripts.stage().method(id,"PushActionReturnToBase",&[Value::Int(NEW_LIST)]);
  assert_eq!(scripts.stage().goal(id),Some([300.0,0.0,0.0]));
 }
 #[test] fn a_boat_is_let_into_the_water_and_brings_people_ashore(){
  let mut stage=stage();
  stage.prototypes.insert("tfmb.e4p".into(),Prototype{kind:BOAT_TRUCK,..Prototype::default()});
  stage.prototypes.insert("fmb.e4p".into(),Prototype{kind:BOAT,..Prototype::default()});
  // The bank runs along x at 0, the water is where y is above it.
  stage.landings=vec![Landing{name:"pier".into(),id:900,truck:true,towards:[0.0,1.0,0.0],position:[1000.0,0.0,0.0],radius:300.0}];
  let unit=assets::UnitSpec{name:"TFMB".into(),prototype:"tfmb.e4p".into(),load:Some(("fmb.e4p".into(),[4,4])),..Default::default()};
  let mut scripts=Scripts::new(stage);
  let truck=scripts.enlist(&unit,[0.0,-500.0,0.0],[1.0,0.0,0.0,0.0,1.0,0.0,0.0,0.0,1.0]);
  let stage=scripts.stage();
  let ask=|stage:&mut Stage,id:u64,name:&str,args:&[Value]|stage.method(id,name,args).unwrap();
  assert!(ask(stage,truck,"HasBoatUploaded",&[]).truth());
  let shown=|stage:&Stage|["fmb","fmb1","fmb2"].map(|part|stage.thing(truck).unwrap().children[part]);
  assert_eq!(shown(stage),[true,false,false]);
  assert_eq!(ask(stage,truck,"FindLandingStage",&[Value::Int(1),Value::vector([1000.0,200.0,0.0]),Value::Float(-0.7)]).int(),900);
  assert_eq!(ask(stage,truck,"FindLandingStage",&[Value::Int(0),Value::vector([1000.0,200.0,0.0]),Value::Float(-0.7)]).int(),-1);
  let slip=stage.constant("TARGET_UNLOAD_TFMB").unwrap();
  stage.method(truck,"PushActionMove",&[Value::Int(NEW_LIST),Value::Int(900),slip]);
  stage.method(truck,"PushActionUnload",&[Value::Int(APPEND),Value::Int(900)]);
  scripts.step(0.1);
  let stage=scripts.stage();
  let to=stage.goal(truck).unwrap();
  assert_eq!(to.map(f64::round),[1000.0,-210.0,0.0]);
  stage.place(truck,to,[1.0,0.0,0.0,0.0,1.0,0.0,0.0,0.0,1.0]);
  assert!(stage.arrived(truck));
  for _ in 0..42{scripts.step(0.1);}
  let stage=scripts.stage();
  let boat=stage.things().find(|thing|thing.prototype=="fmb.e4p").map(|thing|(thing.id,thing.position.map(f64::round),thing.visible(),thing.rotation[3].round())).unwrap();
  assert_eq!((boat.1,boat.2,boat.3,ask(stage,truck,"HasBoatUploaded",&[]).truth()),([1000.0,210.0,0.0],true,1.0,false));
  assert_eq!(shown(stage),[false;3]);
  // It does not go where the land is, nor does its truck go where the water is.
  stage.liquids=vec![Liquid{name:String::new(),id:1,points:vec![[0.0,0.0,0.0],[2000.0,0.0,0.0],[2000.0,2000.0,0.0],[0.0,2000.0,0.0]],half_width:None,material:String::new()}];
  stage.ground=Some((3,3,vec![32512-160;9]));
  for (at,may) in [([1000.0,900.0,0.0],[true,false]),([1000.0,-900.0,0.0],[false,true])] {
   let ground=stage.ground(at);
   let goes=[boat.0,truck].map(|id|{let result=stage.global("Commands::CheckMoveConditions",&[handle(id),handle(ground)]).unwrap();stage.field(&result,"Mode").unwrap().truth()});
   assert_eq!(goes,may);
  }
  // A mission can take the stage out of use and let the water come only later, both by their names.
  stage.liquids[0].name="flood".into();
  let there=|stage:&mut Stage|(stage.global("Game::ExistsFreeLandingStage",&[Value::Int(1)]).unwrap().truth(),stage.is_water([1000.0,900.0,0.0]));
  for (call,name) in [("Game::DeactivateWaitingPoint","PIER"),("Game::DeactivateLiquid","Flood")]{stage.global(call,&[Value::text(name)]);}
  assert_eq!((there(stage),stage.changes.contains(&Change::Water)),((false,false),true));
  for (call,name) in [("Game::ActivateWaitingPoint","pier"),("Game::ActivateLiquid","flood")]{stage.global(call,&[Value::text(name)]);}
  assert_eq!(there(stage),(true,true));
  // Where a quay stands over the water a click on it means the land, beside the stage the water under a bridge.
  let wet=|stage:&mut Stage,at:[f64;3]|stage.global("Game::IsWater",&[Value::vector(at)]).unwrap().truth();
  assert!(!wet(stage,[1000.0,100.0,150.0])&&wet(stage,[1000.0,100.0,0.0])&&wet(stage,[1000.0,900.0,150.0]));
  (stage.ground,stage.liquids)=(None,Vec::new());
  // Whom it picked up goes ashore on the bank.
  let boat=boat.0;
  stage.add(Thing::new(80,"swimmer","",PERSON,[1000.0,900.0,0.0]));
  stage.transport(80,Some(boat));
  stage.method(boat,"PushActionEmptyBoat",&[Value::Int(NEW_LIST)]);
  scripts.step(0.1);
  let stage=scripts.stage();
  assert!(!stage.thing(80).unwrap().seated()&&stage.thing(80).unwrap().position[1]<0.0);
  // The truck takes it up again.
  stage.method(truck,"PushActionLoadUp",&[Value::Int(NEW_LIST),handle(boat)]);
  scripts.step(0.1);
  assert!(scripts.stage().method(truck,"HasBoatUploaded",&[]).unwrap().truth());
 }
 #[test] fn civilians_run_from_who_shows_a_weapon(){
  let mut stage=stage();
  stage.add(Thing::new(80,"robber","",PERSON,[0.0;3]));
  stage.add(Thing::new(81,"woman","",PERSON,[100.0,0.0,0.0]));
  stage.add(Thing::new(82,"man","",PERSON,[900.0,0.0,0.0]));
  let mut scripts=Scripts::new(stage);
  let stage=scripts.stage();
  for (id,role) in [(80,GANGSTER_ROLE),(81,CIVILIAN),(82,CIVILIAN)]{stage.thing_mut(id).unwrap().role=role;}
  stage.scatter();
  assert!(stage.goal(81).is_none());
  stage.thing_mut(80).unwrap().equip(PISTOL);
  stage.method(80,"SetCivilsFleeRange",&[Value::Float(0.0)]);
  stage.scatter();
  assert!(stage.goal(81).is_none());
  stage.method(80,"SetCivilsFleeRange",&[Value::Float(200.0)]);
  scripts.step(0.1);
  let stage=scripts.stage();
  assert_eq!([81,82].map(|id|stage.goal(id)),[Some([300.0,0.0,0.0]),None]);
  assert!(stage.thing(81).unwrap().flees());
  // Far enough away she stops and is as before.
  stage.place(81,[300.0,0.0,0.0],[1.0,0.0,0.0,0.0,1.0,0.0,0.0,0.0,1.0]);
  assert!(stage.arrived(81));
  scripts.step(0.1);
  let stage=scripts.stage();
  assert!(stage.goal(81).is_none()&&!stage.thing(81).unwrap().flees());
 }
 #[test] fn stones_bottles_and_grenades_are_thrown(){
  let mut stage=stage();
  stage.prototypes.insert("cop.e4p".into(),Prototype{role:SQUAD,..Prototype::default()});
  stage.prototypes.insert("shed.e4p".into(),Prototype{fires:vec![Place{material:Material{hottest:200.0,charge:0.0,..Material::default()},..Place::default()}],..Prototype::default()});
  stage.add(Thing::new(80,"looter","",PERSON,[0.0;3]));
  stage.add(Thing::new(81,"cop","cop.e4p",PERSON,[0.0,400.0,0.0]));
  stage.add(Thing::new(82,"window","",OBJECT,[500.0,0.0,0.0]));
  stage.add(Thing::new(83,"shed","shed.e4p",OBJECT,[0.0,-600.0,0.0]));
  let mut scripts=Scripts::new(stage);
  scripts.mission=Some(scripts.add("object M : MissionScript {
   ActionCallbackResult OnPreAction(const char *a, ActionCallback *d) { if (a == \"EActionUse\") { float *time = reinterpret_cast<float*>(d->Parameters[2].pValue); *time = 8.0f; } return ACTION_CONTINUE; }
   ActionCallbackResult OnPostAction(const char *a, ActionCallback *d) { System::Log(\"%s\", a);
    if (a == \"EActionThrowStone\") { char *activate = reinterpret_cast<char*>(d->Parameters[4].pValue); *activate = (char)1; } return ACTION_CONTINUE; }
   void OnContact(GameObject *a, GameObject *b, float x, float y, float z, float force) { System::Log(\"%s hits %s\", a->GetName(), b->GetName()); }
   void OnStartBurning(GameObject *o) { System::Log(\"%s burns\", o->GetName()); } };").unwrap());
  let to=|x:f64,y:f64|Value::vector([x,y,0.0]);
  let run=|scripts:&mut Scripts,seconds:usize|for _ in 0..seconds*10{scripts.step(0.1);};
  // A stone flies to the window, lies about for its seconds and is gone.
  scripts.stage().method(80,"PushActionThrowStone",&[Value::Int(NEW_LIST),to(500.0,0.0),Value::Float(3.0)]);
  run(&mut scripts,1);
  let flying=|scripts:&mut Scripts|scripts.stage().things().filter(|thing|thing.name=="demonstr_brick01").map(|thing|thing.position[2]>70.0).collect::<Vec<_>>();
  assert_eq!(flying(&mut scripts),[true]);
  run(&mut scripts,2);
  assert_eq!(flying(&mut scripts),[false]);
  run(&mut scripts,3);
  assert_eq!((flying(&mut scripts),scripts.stage().thing(80).unwrap().held()),(vec![],None));
  // A bottle lights what stands there.
  scripts.stage().method(80,"PushActionThrowMolotov",&[Value::Int(NEW_LIST),to(0.0,-580.0),Value::Float(500.0)]);
  run(&mut scripts,2);
  assert!(scripts.stage().thing(83).unwrap().burning());
  assert_eq!(scripts.stage().log,["EActionThrowStone","demonstr_brick01 hits window","EActionThrowMolotov","shed burns"]);
  // A grenade stops the looter for a while, but not the police.
  scripts.stage().thing_mut(83).unwrap().fires[0]=(false,0.0);
  for id in [80,81]{scripts.stage().method(id,"PushActionMove",&[Value::Int(NEW_LIST),to(900.0,900.0)]);}
  scripts.step(0.1);
  scripts.stage().blind([0.0,200.0,0.0]);
  assert_eq!([80,81].map(|id|scripts.stage().goal(id).is_some()),[false,true]);
  run(&mut scripts,9);
  assert!(scripts.stage().goal(80).is_some()&&scripts.stage().thing(80).unwrap().animation().is_empty());
  // Ten seconds of work make a vehicle whole again, but not one that burnt out.
  for (id,burnt,order) in [(90,0,NEW_LIST),(91,BURNT,APPEND)] {
   scripts.stage().add(Thing::new(id,"car","",VEHICLE,[0.0;3]));
   let car=scripts.stage().thing_mut(id).unwrap();
   (car.health,car.burnt)=(300.0,burnt);
   scripts.stage().method(81,"PushActionRepair",&[Value::Int(order),handle(id)]);
  }
  run(&mut scripts,9);
  assert_eq!(scripts.stage().thing(90).unwrap().health,300.0);
  run(&mut scripts,14);
  assert_eq!([90,91].map(|id|scripts.stage().thing(id).unwrap().health),[WHOLE,300.0]);
  assert!(scripts.stage().log.iter().any(|line|line=="EActionRepair"));
  // Who throws by himself does so at the squad, and scripts see at whom.
  let throws=scripts.stage().constant("BEHAVIOUR_GANGSTER_THROWSTONES").unwrap();
  scripts.stage().thing_mut(80).unwrap().role=GANGSTER_ROLE;
  for id in [80,81]{scripts.stage().method(id,"ClearActions",&[]);}
  scripts.stage().method(80,"SetBehaviour",&[throws]);
  scripts.step(0.1);
  assert_eq!(scripts.stage().method(80,"GetAimTargetID",&[]).unwrap().int(),81);
  run(&mut scripts,4);
  assert_eq!(scripts.stage().thing(81).unwrap().health,WHOLE-STONES.1);
  // The mission says how long a switch takes.
  scripts.stage().method(81,"PushActionUse",&[Value::Int(NEW_LIST),handle(82)]);
  run(&mut scripts,7);
  assert!(!scripts.stage().log.iter().any(|line|line=="EActionUse"));
  run(&mut scripts,2);
  assert!(scripts.stage().log.iter().any(|line|line=="EActionUse"));
  assert_eq!(scripts.problems,BTreeSet::new());
 }
 #[test] fn gangsters_shoot_out_of_a_getaway_car_unless_a_script_forbids_it(){
  let mut scripts=Scripts::new(Stage::default());
  let stage=scripts.stage();
  stage.add(Thing::new(70,"cop","mod:Prototypes/Persons/Police/policeman01.e4p",PERSON,[400.0,0.0,0.0]));
  stage.add(Thing::new(71,"car","",VEHICLE,[0.0;3]));
  stage.add(Thing::new(72,"driver","",PERSON,[0.0;3]));
  stage.thing_mut(70).unwrap().role=SQUAD;
  stage.thing_mut(72).unwrap().role=GANGSTER_ROLE;
  stage.board(72,71,true);
  stage.method(71,"SetVehicleRole",&[Value::Int(GETAWAY)]);
  stage.method(71,"SetAutoShoot",&[truth(false)]);
  stage.method(71,"AddRifleToGetawayCar",&[]);
  scripts.step(0.1);
  assert!(scripts.stage().thing(70).unwrap().hurt.is_none());
  scripts.stage().method(71,"SetAutoShoot",&[truth(true)]);
  scripts.step(0.1);
  assert!(scripts.stage().thing(70).unwrap().hurt.is_some());
 }
 #[test] fn a_doctor_sees_to_who_lies_hurt_beside_him_unasked(){
  let mut stage=Stage::default();
  stage.add(Thing::new(1,"","mod:Prototypes/Persons/Ambulance/doctor01.e4p",PERSON,[0.0;3]));
  stage.add(Thing::new(2,"","",PERSON,[300.0,0.0,0.0]));
  stage.add(Thing::new(3,"","",PERSON,[2000.0,0.0,0.0]));
  stage.thing_mut(1).unwrap().role=SQUAD;
  for id in [2,3]{let hurt=stage.thing_mut(id).unwrap();(hurt.hurt,hurt.life)=(Some(1),500.0);}
  stage.method(1,"SetAutoHealDistance",&[Value::Float(0.0)]);
  stage.tend();
  assert!(stage.thing(1).unwrap().actions.is_empty());
  stage.method(1,"SetAutoHealDistance",&[Value::Float(500.0)]);
  stage.tend();
  assert!(matches!(stage.thing(1).unwrap().actions.back(),Some(Action::Heal{patient:2,..})));
 }
 #[test] fn taxis_and_the_getaway_car_are_no_squad(){
  assert_eq!([0,14,19,24,25,26,29,102].map(serves),[false,true,false,true,false,false,false,true]);
 }
 #[test] fn a_convoy_halts_on_its_line_and_comes_under_fire(){
  let mut stage=stage();
  stage.paths.push(("p_convoy".into(),vec![[0.0;3],[100.0,0.0,0.0],[200.0,0.0,0.0],[300.0,0.0,0.0]]));
  stage.add(Thing::new(80,"convoy1","",VEHICLE,[0.0;3]));
  let mut gunner=Thing::new(81,"mgs1","",PERSON,[1000.0,0.0,0.0]);
  gunner.rotation=[-1.0,0.0,0.0,0.0,-1.0,0.0,0.0,0.0,1.0];
  stage.add(gunner);
  let mut scripts=Scripts::new(stage);
  scripts.mission=Some(scripts.add("object M : MissionScript {
    bool OnDummyRifleShoot(GameObject *s, GameObject *t) { System::Log(\"%s fires at %s\", s->GetName(), t->GetName()); return true; }
    ActionCallbackResult OnPostAction(const char *Action, ActionCallback *Data) { System::Log(\"%s %d\", Action, Data->Parameters[0].iValue); return ACTION_CONTINUE; } };").unwrap());
  scripts.add("object Look : CommandScript { void PushActions(GameObject *Caller, Actor *Target, int childID) {
    Person p(Caller); int id = -1;
    bool near = p.IsCarWithPrefixInRange(500.0f, \"convoy\", id);
    System::Log(\"%d %d\", near, id);
    near = p.IsCarWithPrefixInRange(1500.0f, \"convoy\", id);
    System::Log(\"%d %d %d\", near, id, p.IsInSight(id));
    if (near) p.PushActionShoot(ACTION_NEWLIST, id); } };").unwrap();
  let on=[Value::Int(1)];
  let stage=scripts.stage();
  stage.method(80,"SetMaxEnergy",&[Value::Float(300.0)]);
  stage.method(80,"SetObjectPath",&[Value::text("p_convoy")]);
  stage.method(80,"SetPausePath",&on);
  scripts.step(0.1);
  assert_eq!((scripts.stage().goal(80),scripts.stage().thing(80).unwrap().way().len()),(None,3));
  scripts.stage().method(80,"SetPausePath",&[Value::Int(0)]);
  scripts.step(0.1);
  // It goes on from where it halts, and halting it on the way tells the world to stop it.
  let stage=scripts.stage();
  assert!(stage.goal(80)==Some([100.0,0.0,0.0])&&stage.arrived(80));
  stage.follow(81,0,true,NEW_LIST);
  stage.method(81,"StopMovement",&[]);
  assert!(stage.thing(81).unwrap().actions.is_empty());
  scripts.step(0.1);
  let stage=scripts.stage();
  stage.changes.clear();
  stage.method(80,"SetPausePath",&on);
  assert_eq!((stage.goal(80),&stage.changes[..]),(None,&[Change::Sent(80)][..]));
  assert!(!stage.arrived(80)&&stage.thing(80).unwrap().passes());
  // A gun of the map fires as the mission shows it, and a truck takes as much as the mission gave it.
  stage.method(81,"SetEquipment",&[Value::Int(GUN)]);
  scripts.order(81,"Look");
  for _ in 0..2{scripts.step(0.1);}
  assert_eq!(scripts.stage().log,["0 -1","1 80 1","mgs1 fires at convoy1"]);
  assert_eq!([("GetEnergy"),("GetMaxEnergy")].map(|ask|scripts.stage().method(80,ask,&[]).unwrap().float()),[100.0,300.0]);
  for _ in 0..20{scripts.step(0.1);}
  assert!(scripts.stage().method(80,"IsDestroyed",&[]).unwrap().truth());
  // Who looks for mines names nothing he works on, and one with his back to a thing does not see it.
  let stage=scripts.stage();
  stage.log.clear();
  stage.thing_mut(81).unwrap().rotation=[1.0,0.0,0.0,0.0,1.0,0.0,0.0,0.0,1.0];
  assert!(!stage.method(81,"IsInSight",&[handle(80)]).unwrap().truth());
  stage.method(81,"PushActionScoutArea",&[Value::Int(NEW_LIST)]);
  for _ in 0..60{scripts.step(0.1);}
  assert_eq!(scripts.stage().log,["EActionScout -2"]);
  assert_eq!(scripts.problems.len(),0,"{:?}",scripts.problems);
 }
 #[test] fn a_civilian_in_the_line_of_fire_takes_the_shot_and_one_runs_after_another(){
  let mut stage=stage();
  let person=|id,role,at|{let mut one=Thing::new(id,"p","",PERSON,at);one.role=role;one};
  for one in [person(80,SQUAD,[0.0;3]),person(81,GANGSTER_ROLE,[300.0,0.0,0.0]),person(82,CIVILIAN,[200.0,40.0,0.0]),person(83,CIVILIAN,[400.0,0.0,0.0])]{stage.add(one);}
  let shot=|stage:&Stage,by|stage.bystander(by,[0.0;3],[300.0,0.0,0.0]).map(|hit|hit.0);
  // Neither who stands beside the line nor who stands behind the one that is meant.
  assert_eq!(shot(&stage,80),None);
  stage.thing_mut(82).unwrap().position=[200.0,10.0,0.0];
  assert_eq!((shot(&stage,80),shot(&stage,81)),(Some(82),None));
  let mut scripts=Scripts::new(stage);
  let other=Value::Native(Rc::from("GameObject"),81);
  scripts.stage().method(80,"PushActionMoveFollow",&[Value::Int(NEW_LIST),other,Value::Float(20.0),Value::Float(50.0)]);
  scripts.step(0.1);
  assert_eq!(scripts.stage().goal(80),Some([275.0,0.0,0.0]));
  // By the time it is there the other one is elsewhere.
  let stage=scripts.stage();
  stage.thing_mut(81).unwrap().position=[300.0,500.0,0.0];
  stage.place(80,[275.0,0.0,0.0],[1.0,0.0,0.0,0.0,1.0,0.0,0.0,0.0,1.0]);
  stage.arrived(80);
  scripts.step(0.1);
  assert!(scripts.stage().goal(80).is_some_and(|to|(to[1]-475.0).abs()<1.0));
  let stage=scripts.stage();
  stage.place(80,[300.0,460.0,0.0],[1.0,0.0,0.0,0.0,1.0,0.0,0.0,0.0,1.0]);
  stage.arrived(80);
  scripts.step(0.1);
  assert!(scripts.stage().thing(80).unwrap().actions.is_empty());
 }
 #[test] fn gunmen_shoot_whom_they_reach_and_police_shoot_back(){
  let mut stage=stage();
  let officer=|id,at|{let mut man=Thing::new(id,"officer","",PERSON,at);man.role=SQUAD;man};
  stage.add(Thing::new(80,"gunman","",PERSON,[0.0;3]));
  stage.add(officer(81,[300.0,0.0,0.0]));
  stage.add(officer(82,[5000.0,0.0,0.0]));
  stage.add(Thing::new(83,"dealer","",PERSON,[5200.0,0.0,0.0]));
  let mut scripts=Scripts::new(stage);
  scripts.mission=Some(scripts.add("object M : MissionScript { bool OnHit(GameObject *s, GameObject *h, Vector *at) { System::Log(\"%s hits %s\", s->GetName(), h->GetName()); return true; } };").unwrap());
  let gangster=scripts.stage().constant("BEHAVIOUR_GANGSTER_ATTACKSQUAD").unwrap();
  let stage=scripts.stage();
  stage.method(80,"SetBehaviour",&[gangster]);
  stage.method(80,"SetShootPower",&[Value::Float(500.0)]);
  stage.method(80,"SetShootFrequency",&[Value::Float(2000.0)]);
  // Who talks to them is spared, unless they were told otherwise.
  let mut talker=Thing::new(84,"talker","mod:Prototypes/Persons/Police/profiler.e4p",PERSON,[100.0,0.0,0.0]);
  talker.role=SQUAD;
  stage.add(talker);
  for (ruthless,aim) in [(false,81),(true,84)] {
   stage.method(80,"SetShootAtPsychologist",&[truth(ruthless)]);
   stage.attack();
   assert_eq!(stage.method(80,"GetAimTargetID",&[]).unwrap().int(),aim);
   stage.thing_mut(80).unwrap().actions.clear();
  }
  stage.thing_mut(84).unwrap().hidden=true;
  scripts.step(0.1);
  assert_eq!(scripts.stage().method(80,"GetAimTargetID",&[]).unwrap().int(),81);
  for _ in 0..30{scripts.step(0.1);}
  let stage=scripts.stage();
  assert_eq!(stage.log,["gunman hits officer","gunman hits officer"]);
  assert_eq!(stage.thing(81).unwrap().hurt,Some(SHOT));
  // The other one is out of reach, walls take what comes from outside, and nobody shoots without a weapon.
  assert_eq!(stage.method(80,"GetAimTargetID",&[]).unwrap().int(),-1);
  let man=Value::Native(Rc::from("Person"),83);
  stage.method(82,"PushActionShoot",&[Value::Int(NEW_LIST),man.clone()]);
  scripts.step(0.1);
  let stage=scripts.stage();
  assert!(stage.thing(82).unwrap().actions.is_empty()&&stage.log.len()==2);
  stage.method(82,"PushActionEquipWeapon",&[Value::Int(NEW_LIST),Value::Int(1)]);
  stage.method(82,"PushActionShoot",&[Value::Int(APPEND),man]);
  scripts.stage().thing_mut(83).unwrap().house=Some(40);
  for _ in 0..80{scripts.step(0.1);}
  let stage=scripts.stage();
  assert!(stage.log.len()==2&&stage.thing(82).unwrap().fired.is_some());
  stage.thing_mut(83).unwrap().house=None;
  for _ in 0..80{scripts.step(0.1);}
  let dealer=scripts.stage().thing(83).unwrap();
  assert!(dealer.hurt==Some(SHOT)&&scripts.stage().log.len()==7);
  // Who flees runs, and takes the path a script gave it for that.
  let stage=scripts.stage();
  stage.paths.push(("away".into(),vec![[0.0;3],[900.0,0.0,0.0]]));
  stage.method(80,"SetEscapePath",&[Value::text("away")]);
  assert!(stage.goal(80).is_none()&&stage.thing(80).unwrap().stance()==Some(("idlegun","walkgun")));
  stage.method(80,"SetFleeing",&[Value::Int(1)]);
  scripts.step(0.1);
  let stage=scripts.stage();
  assert!(stage.goal(80).is_some()&&stage.thing(80).unwrap().stance()==Some(("idlegun","rungun")));
 }
 #[test] fn a_mission_hears_who_comes_dies_and_leaves(){
  let mut stage=stage();
  stage.prototypes.insert("medic.e4p".into(),Prototype{role:SQUAD,..Prototype::default()});
  stage.add(Thing::new(80,"dealer","",PERSON,[0.0;3]));
  stage.add(Thing::new(81,"man","",PERSON,[50.0,0.0,0.0]));
  let mut tow=Thing::new(82,"tow","",VEHICLE,[90.0,0.0,0.0]);
  tow.cargo=Some(83);
  stage.add(tow);
  stage.add(Thing::new(83,"wreck","",VEHICLE,[90.0,0.0,0.0]));
  let mut scripts=Scripts::new(stage);
  scripts.mission=Some(scripts.add("object M : MissionScript { void OnSquadArrived(Person *p) { System::Log(\"comes %d\", p->GetRole()); }
   void OnPersonKilled(Person *p) { System::Log(\"dies %s\", p->GetName()); }
   void OnMissionLeft(GameObject *o) { Person p(o); System::Log(\"leaves %s %d\", o->GetName(), p.GetRole() == ROLE_GANGSTER); } };").unwrap());
  let turn=[1.0,0.0,0.0,0.0,1.0,0.0,0.0,0.0,1.0];
  scripts.enlist(&assets::UnitSpec{name:"RTW".into(),prototype:"rtw.e4p".into(),crew:vec!["medic.e4p".into()],places:[1,0],..Default::default()},[50.0,60.0,0.0],turn);
  let gangster=scripts.stage().constant("BEHAVIOUR_GANGSTER_ATTACKSQUAD").unwrap();
  let stage=scripts.stage();
  stage.method(80,"SetBehaviour",&[gangster]);
  stage.method(81,"Kill",&[]);
  for id in [80,82]{stage.method(id,"PushActionDeleteOwner",&[Value::Int(NEW_LIST)]);}
  for _ in 0..4{scripts.step(0.5);}
  let mut log=scripts.stage().log.clone();log.sort();
  assert_eq!(log,["comes 2","dies man","leaves dealer 1","leaves tow 0","leaves wreck 0"]);
  // Who was driven away stays arrested and in the car he left in.
  let stage=scripts.stage();
  let at=stage.by_id[&80];
  (stage.things[at].arrested,stage.things[at].inside)=(true,Some(82));
  let mut ask=|name:&str|stage.method(80,name,&[]).unwrap().int();
  assert_eq!((ask("IsValid"),ask("IsArrested"),ask("GetEnteredCarID"),ask("GetEnteredHouseID")),(0,1,82,-1));
 }
 #[test] fn a_roof_hides_who_is_inside_until_the_house_is_entered(){
  let mut stage=stage();
  stage.ground=Some((65,65,vec![32512;65*65]));
  let floor=Floor::new(vec![[[-50.0,-50.0,0.0],[50.0,-50.0,0.0],[-50.0,50.0,0.0]],[[50.0,50.0,0.0],[50.0,-50.0,0.0],[-50.0,50.0,0.0]]]);
  stage.prototypes.insert("shop.e4p".into(),Prototype{flags:ACCESSIBLE,doors:vec![[50.0,0.0,0.0]],floor,..Prototype::default()});
  stage.add(Thing::new(40,"shop","shop.e4p",OPEN_HOUSE,[1000.0,0.0,0.0]));
  for (id,x) in [(80,1000.0),(81,1500.0)]{stage.add(Thing::new(id,"man","",PERSON,[x,0.0,0.0]));}
  let wall=|stage:&mut Stage|stage.house_under([2000.0,0.0,50.0],[-1.0,0.0,0.0],true).map(|hit|hit.1);
  assert_eq!((stage.roofed(80),stage.roofed(81),wall(&mut stage)),(true,false,Some(40)));
  stage.method(40,"ShowCeiling",&[Value::Int(0)]);
  assert_eq!((stage.roofed(80),wall(&mut stage)),(false,None));
 }
 #[test] fn a_ladder_takes_a_person_up_to_a_window_and_down_again(){
  let mut stage=stage();
  stage.ground=Some((65,65,vec![32512;65*65]));
  let floor=||Floor::new(vec![[[-50.0,-50.0,0.0],[50.0,-50.0,0.0],[-50.0,50.0,0.0]],[[50.0,50.0,0.0],[50.0,-50.0,0.0],[-50.0,50.0,0.0]]]);
  stage.prototypes.insert("flat.e4p".into(),Prototype{flags:ACCESSIBLE,doors:vec![[50.0,0.0,0.0]],floor:floor(),..Prototype::default()});
  stage.prototypes.insert("dlk.e4p".into(),Prototype{kind:6,..Prototype::default()});
  stage.add(Thing::new(40,"flat","flat.e4p",OPEN_HOUSE,[1000.0,0.0,400.0]));
  stage.add(Thing::new(60,"dlk","dlk.e4p",VEHICLE,[1400.0,0.0,0.0]));
  stage.add(Thing::new(80,"man","",PERSON,[1500.0,0.0,0.0]));
  let ground=stage.ground([0.0;3]);
  assert!(!stage.method(ground,"IsValid",&[]).unwrap().truth()&&stage.method(40,"IsValid",&[]).unwrap().truth());
  // The click meets the wall of the flat, not the ground behind it.
  assert_eq!(stage.house_under([2000.0,0.0,450.0],[-1.0,0.0,0.0],false).map(|hit|hit.1),Some(40));
  assert!(stage.house_under([2000.0,0.0,700.0],[-1.0,0.0,0.0],false).is_none());
  assert!(stage.house_under([2000.0,0.0,450.0],[-1.0,0.0,0.0],true).is_none());
  let parking=stage.constant("TARGET_ENTRY_WINDOW_PARKING").unwrap();
  assert_eq!(stage.method(40,"GetTargetPoint",&[handle(60),parking]).and_then(|at|at.as_vector()),Some([1050.0+LADDER.0,0.0,0.0]));
  let mut scripts=Scripts::new(stage);
  scripts.mission=Some(scripts.add("object M : MissionScript {
   ActionCallbackResult OnPreAction(const char *a, ActionCallback *d) { Person p(d->Owner); System::Log(\"before %s %d\", a, p.GetEnteredCarID()); }
   ActionCallbackResult OnPostAction(const char *a, ActionCallback *d) { System::Log(\"%s\", a); } };").unwrap());
  let state=|scripts:&mut Scripts|{
   let mut ask=|id:u64,name:&str,args:&[Value]|scripts.stage().method(id,name,args).unwrap().truth();
   (ask(60,"IsInstalled",&[]),ask(60,"IsUplifted",&[]),ask(60,"IsBasketEmpty",&[]),ask(80,"IsInDLKBasket",&[]),ask(80,"CanLeaveDLK",&[]),ask(80,"CanEnterHouseFromDLK",&[handle(40)]))
  };
  let pass=|scripts:&mut Scripts,seconds:f32|for _ in 0..(seconds*2.0) as usize{scripts.step(0.5);};
  let new=Value::Int(NEW_LIST);
  // The basket does not go up without the supports, and nobody gets in before those are out.
  scripts.stage().method(60,"PushActionBasketUp",&[new.clone()]);
  scripts.stage().method(60,"PushActionInstall",&[Value::Int(APPEND),handle(40)]);
  scripts.stage().method(80,"PushActionEnterBasket",&[new.clone(),handle(60)]);
  pass(&mut scripts,2.0);
  assert_eq!(state(&mut scripts),(false,false,true,false,false,false));
  pass(&mut scripts,LADDER.3);
  assert_eq!(state(&mut scripts),(true,false,false,true,true,false));
  assert!(!scripts.stage().thing(80).unwrap().seated()&&scripts.stage().riders(60).is_empty());
  scripts.stage().method(60,"PushActionBasketUp",&[new.clone()]);
  pass(&mut scripts,1.0);
  assert_eq!(state(&mut scripts),(true,false,false,true,false,false));
  pass(&mut scripts,LADDER.4);
  assert_eq!(state(&mut scripts),(true,true,false,true,true,true));
  assert_eq!(scripts.stage().method(80,"GetEnteredCarTargetID",&[]).map(|house|house.int()),Some(40));
  scripts.stage().method(80,"PushActionBasketDown",&[new.clone(),Value::vector([980.0,10.0,400.0])]);
  pass(&mut scripts,1.0);
  let man=scripts.stage().thing(80).unwrap();
  assert_eq!((man.house,man.free,man.basket,man.position),(Some(40),false,false,[1000.0,0.0,400.0]));
  assert!(matches!(man.actions.front(),Some(Action::Move{to,..}) if to[0]==980.0));
  scripts.stage().arrived(80);
  // The only way out of there is the ladder. Told to drive it comes down first, with whoever is in it and whom he leads.
  scripts.stage().send(80,[1500.0,0.0,0.0]);
  assert!(scripts.stage().thing(80).unwrap().actions.is_empty());
  scripts.stage().method(80,"PushActionEnterBasket",&[new.clone(),handle(60)]);
  pass(&mut scripts,0.5);
  scripts.stage().add(Thing::new(81,"guest","",PERSON,[1000.0,20.0,400.0]));
  scripts.stage().method(80,"PushActionLinkPerson",&[new,handle(81)]);
  pass(&mut scripts,1.0);
  scripts.stage().send(60,[3000.0,0.0,0.0]);
  pass(&mut scripts,LADDER.3+LADDER.4+2.0);
  let stage=scripts.stage();
  assert_eq!((stage.stands(60),stage.thing(80).unwrap().position,stage.thing(80).unwrap().house),(false,[1400.0+LADDER.1,0.0,0.0],None));
  assert_eq!((stage.thing(81).unwrap().guard(),stage.thing(81).unwrap().position[2]),(Some(80),0.0));
  assert!(matches!(stage.thing(60).unwrap().actions.front(),Some(Action::Move{going:true,..})));
  assert_eq!(stage.log,["EActionInstall","EActionEnterBasket","EActionBasketUp","before EActionBasketDown 60","EActionBasketDown","EActionEnterHouse",
   "EActionEnterBasket","EActionLinkPerson","EActionBasketDown","EActionDeinstall"]);
 }
 #[test] fn a_mission_shows_a_scene(){
  let mut stage=stage();
  stage.film.cameras=vec![("cs1".into(),View{eye:[500.0,0.0,900.0],yaw:90.0,pitch:45.0})];
  stage.film.view=View{eye:[0.0,0.0,1000.0],yaw:0.0,pitch:50.0};
  let mut scripts=Scripts::new(stage);
  scripts.mission=Some(scripts.add(r#"
   object M01 : MissionScript {
    Vector mOld; float mYaw, mPitch, mRoll; int mAt;
    void Start() {
     mAt = 1; mOld = Camera::Get(); Camera::GetRotation(mYaw, mPitch, mRoll);
     Mission::StartCutScene(); Mission::ShowBlackBars(); Camera::StartTransition("cs1", 2.f);
    }
    void OnCameraTransitionFinished() {
     ++mAt;
     if (mAt == 2) {
      Vector pos; float yaw, pitch, roll;
      Camera::GetTransition("cs1", pos, yaw, pitch, roll);
      Camera::StartTransition(Vector(0, 0, 0), pos.z, yaw, pitch, roll, 1.f);
     }
     if (mAt == 3) Camera::StartTransition(mOld, mYaw, mPitch, mRoll, 3.f);
     if (mAt == 4) { Mission::HideBlackBars(); Mission::EndCutScene(); }
    }
   };"#).unwrap());
  scripts.start();
  let mut at=|seconds:usize|{for _ in 0..seconds*4{scripts.step(0.25);}let film=&scripts.stage().film;(film.view.eye.map(f32::round),film.view.yaw.round(),film.running())};
  assert_eq!(at(2),([500.0,0.0,900.0],90.0,true));
  assert_eq!(at(1),([0.0,-900.0,900.0],90.0,true));
  assert_eq!(at(3),([0.0,0.0,1000.0],0.0,false));
  assert!(!scripts.stage().film.steers()&&scripts.problems.is_empty(),"{:?}",scripts.problems);
 }
 #[test] fn a_fire_alarm_hears_the_fire_in_its_area_and_a_door_swings(){
  let mut stage=stage();
  let place=Place{material:Material{hottest:200.0,..Material::default()},..Place::default()};
  stage.prototypes.insert("shed.e4p".into(),Prototype{fires:vec![place],..Prototype::default()});
  for (id,at) in [(41,[100.0,100.0,0.0]),(42,[900.0,100.0,0.0])]{stage.add(Thing::new(id,"shed","shed.e4p",OBJECT,at));}
  let area=Area{name:"BMA_1".into(),id:90,terrain:String::new(),min:[0.0,0.0,-10.0],max:[200.0,200.0,100.0],points:vec![[0.0,0.0,0.0],[200.0,0.0,0.0],[200.0,200.0,0.0],[0.0,200.0,0.0]]};
  stage.triggers.push(Trigger{area,by:0,name:String::new()});
  let rings=|stage:&mut Stage|stage.global("Game::IsBurningObjectInVirtualObject",&[Value::text("bma_1")]).unwrap().truth();
  stage.method(42,"Burn",&[]);
  assert!(!rings(&mut stage));
  stage.method(41,"Burn",&[]);
  assert!(rings(&mut stage));
  assert!(!stage.global("Game::IsFreeplay",&[]).unwrap().truth()&&stage.global("Game::IsMission",&[]).unwrap().truth());
  stage.method(41,"PushActionRotateTarget",&[Value::Int(NEW_LIST),handle(41),Value::Int(0),Value::Int(90),Value::Int(0),Value::Float(1.0)]);
  let mut scripts=Scripts::new(stage);
  scripts.add("object Quench : CommandScript { Quench() { SetKeepAsCurrentCommand(true); } }; object Go : CommandScript { Go() {} };").unwrap();
  assert!(scripts.stays("quench")&&!scripts.stays("Go"));
  let ahead=|scripts:&mut Scripts|{let turn=scripts.stage().thing(41).unwrap().rotation;turn[3].atan2(turn[0]).to_degrees().round()};
  scripts.step(0.5);
  assert_eq!(ahead(&mut scripts),45.0);
  for _ in 0..4{scripts.step(0.5);}
  assert_eq!((ahead(&mut scripts),scripts.stage().thing(41).unwrap().actions.len()),(90.0,0));
 }
 #[test] fn the_cannon_of_a_ladder_fights_a_fire_in_the_open(){
  let mut stage=stage();
  stage.ground=Some((65,65,vec![32512;65*65]));
  stage.prototypes.insert("dlk.e4p".into(),Prototype{kind:6,..Prototype::default()});
  stage.prototypes.insert("shed.e4p".into(),Prototype{fires:vec![Place{material:Material{hottest:200.0,..Material::default()},inside:true,..Place::default()},Place{material:Material{hottest:200.0,..Material::default()},..Place::default()}],..Prototype::default()});
  stage.add(Thing::new(60,"dlk","dlk.e4p",VEHICLE,[0.0;3]));
  stage.add(Thing::new(80,"man","",PERSON,[190.0,0.0,0.0]));
  for (id,at) in [(41,[0.0,700.0,0.0]),(42,[0.0,-700.0,0.0]),(43,[1500.0,0.0,0.0])]{stage.add(Thing::new(id,"shed","shed.e4p",OBJECT,at));stage.method(id,"Burn",&[]);}
  stage.thing_mut(42).unwrap().fires[0].0=false;
  let mut scripts=Scripts::new(stage);
  let pass=|scripts:&mut Scripts,seconds:f32|for _ in 0..(seconds*4.0) as usize{scripts.step(0.25);};
  let ask=|scripts:&mut Scripts,id:u64,name:&str,args:&[Value]|scripts.stage().method(id,name,args).unwrap().truth();
  let new=Value::Int(NEW_LIST);
  assert_eq!([41,42].map(|id|["IsBurningInside","IsBurningOutside"].map(|name|ask(&mut scripts,id,name,&[]))),[[true,true],[false,true]]);
  let rules=Rules{equipment:Some(QUENCHERS),..Rules::default()};
  scripts.stage().method(60,"PushActionInstall",&[new.clone(),handle(60)]);
  scripts.stage().method(80,"PushActionEnterBasket",&[new.clone(),handle(60)]);
  assert!(!ask(&mut scripts,80,"CanUseDLKCannon",&[])&&!scripts.stage().able(80,&rules));
  pass(&mut scripts,LADDER.3+1.0);
  assert!(ask(&mut scripts,80,"CanUseDLKCannon",&[])&&!ask(&mut scripts,80,"CanStopUseDLKCannon",&[])&&scripts.stage().able(80,&rules));
  assert_eq!([41,43].map(|id|ask(&mut scripts,80,"CheckDLKExtinguishDistance",&[handle(id)])),[true,false]);
  let fight=|scripts:&mut Scripts,target:u64|{
   scripts.stage().method(80,"PushActionTurnBase",&[Value::Int(NEW_LIST),handle(target)]);
   scripts.stage().method(80,"PushActionCannonExtinguish",&[Value::Int(APPEND),handle(target),Value::Float(25.0),Value::Int(0)]);
  };
  fight(&mut scripts,41);
  pass(&mut scripts,LADDER.4+0.5);
  assert!(ask(&mut scripts,60,"IsCannonInUse",&[])&&ask(&mut scripts,60,"IsUplifted",&[])&&!ask(&mut scripts,80,"CanLeaveDLK",&[]));
  // The water comes from the ladder, not from the man in its basket.
  assert_eq!(scripts.stage().jets().iter().map(|jet|(jet.0,jet.3)).collect::<Vec<_>>(),[(60,true)]);
  pass(&mut scripts,10.0);
  assert!(!ask(&mut scripts,41,"IsBurning",&[])&&!ask(&mut scripts,60,"IsCannonInUse",&[])&&ask(&mut scripts,80,"CanStopUseDLKCannon",&[]));
  // It turns to the next fire at the pace it has.
  fight(&mut scripts,42);
  pass(&mut scripts,1.0);
  assert!(scripts.stage().jets().is_empty());
  pass(&mut scripts,20.0);
  assert!(!ask(&mut scripts,42,"IsBurning",&[]));
  scripts.stage().method(80,"PushActionStopUseCannon",&[new]);
  pass(&mut scripts,LADDER.4+0.5);
  assert!(ask(&mut scripts,80,"CanLeaveDLK",&[])&&!ask(&mut scripts,60,"IsUplifted",&[]));
  // Sent away while the ladder is up he has it brought down first.
  fight(&mut scripts,43);
  pass(&mut scripts,LADDER.4+1.0);
  scripts.stage().send(80,[600.0,0.0,0.0]);
  pass(&mut scripts,LADDER.4+1.0);
  assert!(!scripts.stage().thing(80).unwrap().basket);
 }
 #[test] fn a_helicopter_climbs_over_what_is_in_its_way(){
  let mut stage=stage();
  stage.ground=Some((65,65,vec![32512;65*65]));
  stage.prototypes.insert("fgrt.e4p".into(),Prototype{kind:102,..Prototype::default()});
  stage.add(Thing::new(60,"fgrt","fgrt.e4p",VEHICLE,[-1500.0,0.0,0.0]));
  // A tower on the way, and one beside it.
  stage.extents.insert("tower.e4p".into(),Some([-200.0,-100.0,200.0,100.0]));
  stage.tops.insert("tower.e4p".into(),1200.0);
  for (id,y) in [(70,0.0),(71,900.0)]{stage.add(Thing::new(id,"tower","tower.e4p",HOUSE,[0.0,y,0.0]));}
  assert_eq!(stage.in_flight([-600.0,0.0,0.0],[2000.0,0.0,0.0]),[(300.0,1200.0)]);
  let mut scripts=Scripts::new(stage);
  scripts.stage().push(60,NEW_LIST,Stage::hover([1500.0,0.0,0.0]));
  let mut over=f64::MAX;
  for _ in 0..600 {
   scripts.step(0.1);
   let [x,_,z]=scripts.stage().thing(60).unwrap().position;
   if x.abs()<=300.0{over=over.min(z);}
  }
  assert!((1275.0..1360.0).contains(&over),"{over}");
  // Behind it, it comes down to its usual height again.
  let [x,_,z]=scripts.stage().thing(60).unwrap().position;
  assert_eq!([x,z],[1500.0,FLIGHT.0]);
 }
 #[test] fn a_helicopter_takes_people_off_a_roof_and_brings_them_down(){
  let mut stage=stage();
  stage.ground=Some((65,65,vec![32512;65*65]));
  stage.prototypes.insert("fgrt.e4p".into(),Prototype{kind:102,passengers:1,transports:1,..Prototype::default()});
  stage.add(Thing::new(60,"fgrt","fgrt.e4p",VEHICLE,[-1000.0,0.0,10.0]));
  for (id,name,x) in [(80,"engineer",-1000.0),(81,"hurt",1000.0),(82,"guest",1040.0)]{stage.add(Thing::new(id,name,"",PERSON,[x,0.0,if id==80{0.0}else{300.0}]));}
  stage.thing_mut(80).unwrap().commands.insert("repair".into());
  stage.thing_mut(81).unwrap().hurt=Some(1);
  stage.thing_mut(81).unwrap().life=1000.0;
  let mut scripts=Scripts::new(stage);
  scripts.mission=Some(scripts.add("object M : MissionScript {
   ActionCallbackResult OnPreAction(const char *a, ActionCallback *d) { System::Log(\"before %s %d\", a, d->Parameters[0].iValue); }
   ActionCallbackResult OnPostAction(const char *a, ActionCallback *d) { System::Log(\"%s\", a); } };").unwrap());
  let ask=|scripts:&mut Scripts,name:&str,args:&[Value]|scripts.stage().method(60,name,args).unwrap();
  let pass=|scripts:&mut Scripts,seconds:f32|for _ in 0..(seconds*10.0) as usize{scripts.step(0.1);};
  let (new,then)=(Value::Int(NEW_LIST),Value::Int(APPEND));
  assert!(ask(&mut scripts,"IsOnGround",&[]).truth()&&!ask(&mut scripts,"HasEngineerOnBoard",&[]).truth());
  scripts.stage().board(80,60,true);
  assert!(ask(&mut scripts,"HasEngineerOnBoard",&[]).truth());
  let roof=Value::vector([1000.0,0.0,300.0]);
  ask(&mut scripts,"PushActionFlyTo",&[new.clone(),roof,Value::Int(0),Value::Float(-1.0)]);
  ask(&mut scripts,"PushActionLiftWithRope",&[then.clone(),handle(81)]);
  // The rotor runs up on the ground, then it rises before it goes far.
  pass(&mut scripts,RUN_UP as f32-1.0);
  let heli=scripts.stage().thing(60).unwrap();
  assert!(heli.position[2]<20.0&&heli.spin()>0.5&&heli.spin()<0.8,"{:?} {}",heli.position,heli.spin());
  pass(&mut scripts,2.0);
  let place=scripts.stage().thing(60).unwrap().position;
  assert!(place[0]< -800.0&&place[2]>60.0&&!ask(&mut scripts,"IsOnGround",&[]).truth());
  pass(&mut scripts,20.0);
  let stage=scripts.stage();
  assert_eq!((stage.thing(60).unwrap().position,stage.patients(60)),([1000.0,0.0,300.0+FLIGHT.0],vec![81]));
  assert!(ask(&mut scripts,"HasTransportOnStretcher",&[]).truth());
  // The stretcher takes no seat. New orders let go of who is on the rope.
  assert_eq!(ask(&mut scripts,"GetFreeTransports",&[]).int(),1);
  ask(&mut scripts,"PushActionEvacuatePerson",&[new.clone(),handle(82)]);
  pass(&mut scripts,FLIGHT.5-1.0);
  assert!(scripts.stage().thing(82).unwrap().position[2]>400.0);
  assert_eq!(scripts.stage().hook_end(60).unwrap()[2],scripts.stage().thing(82).unwrap().position[2]+HARNESS);
  ask(&mut scripts,"PushActionEvacuatePerson",&[new.clone(),handle(82)]);
  assert!(!scripts.stage().thing(82).unwrap().free);
  pass(&mut scripts,FLIGHT.5+0.5);
  assert_eq!((scripts.stage().patients(60),ask(&mut scripts,"GetFreeTransports",&[]).int()),(vec![81,82],0));
  // Beside the houses and vehicles there is room to land.
  let field=Value::vector([-500.0,400.0,0.0]);
  let turn=ask(&mut scripts,"GetValidLandingAngle",&[Value::Void,field.clone()]);
  assert!(turn.float()>=0.0);
  scripts.stage().add(Thing::new(61,"car","",VEHICLE,[-400.0,900.0,0.0]));
  assert_eq!(ask(&mut scripts,"GetValidLandingAngle",&[Value::Void,Value::vector([-400.0,800.0,0.0])]).float(),-1.0);
  ask(&mut scripts,"PushActionFlyTo",&[new.clone(),field,Value::Int(1),turn]);
  ask(&mut scripts,"PushActionUnfastenPerson",&[then]);
  pass(&mut scripts,25.0);
  let heli=scripts.stage().thing(60).unwrap();
  assert_eq!((heli.position,heli.free,heli.aloft,heli.spin()),([-500.0,400.0,10.0],false,None,0.0));
  assert!(!ask(&mut scripts,"HasTransportOnStretcher",&[]).truth()&&!scripts.stage().thing(81).unwrap().seated());
  assert_eq!(scripts.stage().patients(60),[82]);
  // Sent like any vehicle it flies, and the engineer goes down where it hovers.
  scripts.stage().send(60,[500.0,400.0,0.0]);
  ask(&mut scripts,"PushActionLetDownEngineer",&[Value::Int(APPEND)]);
  assert!(scripts.stage().hook_end(60).is_none());
  while !matches!(scripts.stage().thing(60).unwrap().actions.front(),Some(Action::LetDown{..})){pass(&mut scripts,0.1);}
  // He is seen on his way down, and the rope is back up before the helicopter is done.
  let height=|scripts:&mut Scripts|(scripts.stage().thing(80).unwrap().position[2],scripts.stage().hook_end(60).unwrap()[2]);
  pass(&mut scripts,2.0);
  let on=height(&mut scripts);
  assert!(!scripts.stage().thing(80).unwrap().seated()&&on.0>400.0&&on.0<600.0&&on.1==on.0+HARNESS,"{on:?}");
  assert_eq!((scripts.stage().roped(),scripts.stage().litter(60)),(vec![(80,Some("engineer_roping"))],None));
  pass(&mut scripts,4.0);
  let off=height(&mut scripts);
  assert!(off.0==0.0&&off.1>400.0&&off.1<600.0&&scripts.stage().roped().is_empty(),"{off:?}");
  pass(&mut scripts,30.0);
  let man=scripts.stage().thing(80).unwrap();
  assert_eq!((man.position,man.seated()),([500.0,400.0,0.0],false));
  assert_eq!(scripts.stage().log,["EActionFlyTo","before EActionLiftWithRope 81","EActionLiftWithRope","before EActionEvacuatePerson 82","before EActionEvacuatePerson 82",
   "EActionEvacuatePerson","EActionFlyTo","EActionUnfastenPerson","EActionFlyTo","EActionLetDownEngineer"]);
 }
 #[test] fn a_marksman_stays_in_his_aim_until_he_is_told_to_stop(){
  let mut stage=Stage::default();
  for id in [5,6]{stage.add(Thing::new(id,"p","p.e4p",PERSON,[id as f64*100.0,0.0,0.0]));}
  stage.thing_mut(5).unwrap().equip(RIFLE);
  stage.method(6,"Injure",&[Value::Int(1),Value::Float(250.0)]);
  assert_eq!(stage.thing(6).unwrap().life,250.0);
  stage.method(5,"PushActionPrepareAim",&[Value::Int(NEW_LIST)]);
  let mut scripts=Scripts::new(stage);
  for _ in 0..3{scripts.step(0.1);}
  assert_eq!(scripts.stage().thing(5).unwrap().animation(),AIMS);
  scripts.stage().method(5,"PushActionAimEnd",&[Value::Int(NEW_LIST)]);
  for _ in 0..3{scripts.step(0.1);}
  assert_eq!(scripts.stage().thing(5).unwrap().animation(),"");
 }
 #[test] fn a_changed_model_is_found_without_its_ending(){
  let mut stage=Stage::default();
  stage.add(Thing::new(5,"wbreak","window.e4p",OBJECT,[0.0;3]));
  for name in ["mod:Models/broken","mod:Models/broken.V3O"] {
   stage.changes.clear();
   stage.method(5,"ChangeModel",&[Value::text(name)]);
   assert_eq!((stage.thing(5).unwrap().remade.as_ref().unwrap().to_lowercase(),stage.changes.as_slice()),("mod:models/broken.v3o".into(),[Change::Child(5)].as_slice()));
  }
 }
 #[test] fn who_is_trapped_at_the_start_comes_free_by_shears_or_by_dragging(){
  let mut stage=stage();
  stage.prototypes.insert("shed.e4p".into(),Prototype{fires:vec![Place{id:7,material:Material{hottest:400.0,..Material::default()},..Place::default()},Place{id:8,..Place::default()}],..Prototype::default()});
  for (id,name,prototype,kind,x) in [(50,"car","",VEHICLE,0.0),(51,"plank","",OBJECT,1000.0),(52,"driver","",PERSON,0.0),(53,"Hurt","",PERSON,1000.0),(54,"fireman","",PERSON,60.0),(55,"medic","",PERSON,1040.0),(56,"shed","shed.e4p",OBJECT,5000.0)] {
   stage.add(Thing::new(id,name,prototype,kind,[x,0.0,0.0]));
  }
  let hurt=Condition{flags:TRAPPED as u32,burnt:1,person:Some(e4m::Health{state:1,health:0.0,life:600.0,reason:3}),..Condition::default()};
  for id in [52,53]{stage.begin(id,"layingwounded02",&hurt);}
  stage.begin(50,"none",&Condition{traps:"driver".into(),..Condition::default()});
  stage.begin(51,"none",&Condition{traps:"hurt".into(),flags:PULLABLE as u32,..Condition::default()});
  stage.begin(56,"none",&Condition{burning:vec![7],..Condition::default()});
  assert_eq!((stage.thing(52).unwrap().animation(),stage.count("Injured Persons"),stage.count("Burning Objects"),stage.thing(56).unwrap().fires.clone()),("layingwounded02",2,1,vec![(true,400.0),(false,0.0)]));
  // A hurt sheep does not keep a mission from being won.
  let left=|stage:&mut Stage|stage.call(None,"Game::GetNumInjuredPersonNotOnTransport",&[]).unwrap().int();
  assert_eq!(left(&mut stage),2);
  let role=std::mem::replace(&mut stage.thing_mut(53).unwrap().role,ANIMAL);
  assert_eq!(left(&mut stage),1);
  stage.thing_mut(53).unwrap().role=role;
  let mut scripts=Scripts::new(stage);
  let says=|scripts:&mut Scripts,id:u64,what:&str|scripts.stage().method(id,what,&[]).unwrap().truth();
  assert!(says(&mut scripts,50,"HasEnclosedPerson")&&says(&mut scripts,51,"HasBlockedPerson"));
  let enclosing=|scripts:&mut Scripts|{let flag=scripts.stage().constant("OF_PERSON_ENCLOSED").unwrap();[50,55].map(|id|scripts.stage().method(id,"IsFlagSet",&[flag.clone()]).unwrap().truth())};
  assert_eq!(enclosing(&mut scripts),[true,false]);
  // Nobody can treat or lift one who is trapped.
  scripts.stage().push(55,NEW_LIST,Action::Heal{patient:53,hold:false});
  scripts.stage().push(55,APPEND,Action::Lift(53,false));
  scripts.step(0.5);
  let still=scripts.stage();
  assert_eq!((still.thing(53).unwrap().life,still.thing(55).unwrap().carries),(599.0,None));
  scripts.stage().method(54,"SetEquipment",&[Value::Int(SHEARS)]);
  scripts.stage().push(54,NEW_LIST,Action::Use(50,1.0));
  scripts.stage().push(55,NEW_LIST,Action::Drag(Some(51)));
  scripts.step(0.5);
  assert!(says(&mut scripts,50,"HasEnclosedPerson")&&!says(&mut scripts,51,"HasBlockedPerson")&&says(&mut scripts,55,"IsPulling"));
  scripts.step(0.6);
  assert!(!says(&mut scripts,50,"HasEnclosedPerson")&&enclosing(&mut scripts)==[false;2]);
  // What is dragged keeps its distance once the rope is tight.
  scripts.stage().thing_mut(55).unwrap().position[0]=1200.0;
  scripts.stage().push(55,NEW_LIST,Action::Heal{patient:53,hold:false});
  scripts.step(0.5);
  assert_eq!(scripts.stage().thing(51).unwrap().position,[1160.0,0.0,0.0]);
  assert!(scripts.stage().thing(53).unwrap().life>600.0);
  scripts.stage().push(55,NEW_LIST,Action::Drag(None));
  scripts.step(0.1);
  assert!(!says(&mut scripts,55,"IsPulling"));
 }
 #[test] fn a_command_is_held_to_the_conditions_it_declares(){
  let mut stage=stage();
  stage.prototypes.insert("shed.e4p".into(),Prototype{fires:vec![Place::default()],..Prototype::default()});
  for (id,prototype,kind) in [(70,"",PERSON),(71,"shed.e4p",OBJECT),(72,"",OBJECT),(73,"",VEHICLE)]{stage.add(Thing::new(id,"x",prototype,kind,[0.0;3]));}
  let mut scripts=Scripts::new(stage);
  let push="void PushActions(GameObject *Caller, Actor *Target, int childID) {}";
  scripts.add(&format!("object Extinguish : CommandScript {{ Extinguish() {{ SetRestrictions(RESTRICT_BURNING); SetPossibleEquipment(EQUIP_FIREHOSE | EQUIP_FIRE_EXTINGUISHER); SetNeedsConnectedHose(CFN_NEEDED); }} {push} }};
   object Cool : CommandScript {{ Cool() {{ SetRestrictions(RESTRICT_COOLABLE | RESTRICT_NOTBURNING); SetPossibleCallers(ACTOR_PERSON); }} {push} }};
   object GetShears : CommandScript {{ GetShears() {{ SetRestrictions(RESTRICT_HASSHEARS | RESTRICT_NOTDESTROYED); SetNeedsCarWithFlagSet(OF_HAS_SHEARS); }} {push} }};
   object Lift : CommandScript {{ Lift() {{ SetPossibleEquipment(EQUIP_NONE); }} {push} }};")).unwrap();
  let can=|scripts:&mut Scripts,who:u64|["Extinguish","Cool","GetShears","Lift"].map(|command|scripts.possible(who,command));
  assert_eq!(can(&mut scripts,70),[false,true,false,true]);
  // A vehicle holds nothing, so what one would have to hold does not stop it.
  assert_eq!(can(&mut scripts,73),[true,false,false,true]);
  let stage=scripts.stage();
  stage.method(73,"SetFlag",&[stage.constant("OF_HAS_SHEARS").unwrap()]);
  stage.thing_mut(70).unwrap().equipment=HOSE;
  assert_eq!(can(&mut scripts,70),[false,true,true,false]);
  scripts.stage().thing_mut(70).unwrap().hose=Some(73);
  assert!(scripts.possible(70,"Extinguish"));
  let takes=|scripts:&mut Scripts|[("Extinguish",71),("Cool",71),("Cool",72),("GetShears",73),("GetShears",72)].map(|(command,target)|scripts.takes(70,command,target));
  assert_eq!(takes(&mut scripts),[false,true,false,true,false]);
  scripts.stage().thing_mut(71).unwrap().fires=vec![(true,400.0)];
  assert_eq!(takes(&mut scripts),[true,false,false,true,false]);
 }
 #[test] fn a_won_mission_is_scored_by_the_table_of_its_map(){
  let mut stage=stage();
  stage.scoring=Some(Scoring{rows:[[0,4,20],[0,2,40],[0,0,0],[0,2,10],[1,3,10],[1,3,10],[1000,3000,10]]});
  stage.freeplay.funds=Some(Funds::mission(3000));
  stage.freeplay.funds.as_mut().unwrap().budget=1000;
  stage.strings.insert("superv_m01_res02".into(),"Gut gemacht!".into());
  for (id,kind) in [(80,PERSON),(81,VEHICLE),(82,OBJECT)]{stage.add(Thing::new(id,"","",kind,[0.0;3]));}
  stage.injured.insert(80,CIVILIAN);
  for id in [81,82]{stage.thing_mut(id).unwrap().burnt=BURNT;}
  let mut scripts=Scripts::new(stage);
  scripts.mission=Some(scripts.add("object Missions : MissionScript { int GetMissionState() { return MISSION_SUCCEEDED; }
    const char* GetSuccessComment(Mission::MissionScoring *scoring) {
     if (scoring->Efficiency >= 0.9f) return \"NEVER\";
     if (scoring->ThingsResult == 0.75f && scoring->PersonResult > 0.9f) return \"SUPERV_M01_RES02\";
     return Mission::GetDefaultCommentForEfficiency(scoring->Efficiency); } };").unwrap());
  scripts.start();
  scripts.step(1.5);
  // One of up to four hurt costs 5 of 20, one of two vehicles 5 of 10, half the money 5 of 10.
  let outcome=scripts.outcome.clone().unwrap();
  let score=outcome.score.unwrap();
  assert_eq!((outcome.won,outcome.reason.as_str(),(score.efficiency*100.0).round(),score.budget,score.time,score.spent),(true,"Gut gemacht!",85.0,0.5,1.0,2000));
  let say=|scripts:&mut Scripts,reached:f64|scripts.stage().call(None,"Mission::GetDefaultCommentForEfficiency",&[Value::Float(reached)]).unwrap().to_text();
  assert!(say(&mut scripts,0.95).starts_with("SUPERV_RES01")&&say(&mut scripts,0.1).starts_with("SUPERV_RES05"));
 }
 #[test] fn a_dog_team_finds_who_lies_hurt(){
  let mut stage=stage();
  stage.prototypes.insert("leader.e4p".into(),Prototype{role:SQUAD,commands:vec!["SendDog".into(),"CallDog".into()],..Default::default()});
  stage.add(Thing::new(80,"victim","",PERSON,[900.0,0.0,0.0]));
  stage.thing_mut(80).unwrap().fall(0);
  let mut scripts=Scripts::new(stage);
  let van=assets::UnitSpec{name:"RHF".into(),prototype:"rhf.e4p".into(),crew:vec!["leader.e4p".into()],places:[1,1],..Default::default()};
  let car=scripts.enlist(&van,[0.0;3],[1.0,0.0,0.0,0.0,1.0,0.0,0.0,0.0,1.0]);
  let leader=scripts.stage().riders(car)[0];
  let dog=scripts.stage().thing(car).unwrap().transports[0];
  let ask=|scripts:&mut Scripts,name:&str|scripts.stage().method(leader,name,&[]).unwrap().int();
  assert!(scripts.stage().stray_dog([0.0;3]).is_none());
  // The dog gets out with the leader and is no prisoner.
  scripts.stage().method(leader,"PushActionLeaveCar",&[Value::Int(NEW_LIST),handle(car)]);
  for _ in 0..30{scripts.step(0.1);}
  assert_eq!((ask(&mut scripts,"GetArrestedID"),scripts.stage().thing(dog).unwrap().arrested),(dog as i64,false));
  // Whoever is sent somewhere is there at once.
  let run=|scripts:&mut Scripts|for _ in 0..100{
   scripts.step(0.1);
   if let Some(to)=scripts.stage().goal(dog){scripts.stage().thing_mut(dog).unwrap().position=to;scripts.stage().arrived(dog);}
  };
  scripts.stage().method(leader,"PushActionRelease",&[Value::Int(NEW_LIST)]);
  scripts.stage().method(dog,"PushActionDogSearch",&[Value::Int(NEW_LIST)]);
  run(&mut scripts);
  let found=scripts.stage().thing(dog).unwrap();
  assert_eq!((distance(found.position,[900.0,0.0,0.0]).round(),found.animation()),(APART,BARKING));
  assert_eq!(scripts.stage().messages.len(),1);
  // Called back it comes and is led again.
  scripts.stage().method(leader,"PushActionCallDog",&[Value::Int(NEW_LIST),handle(leader)]);
  run(&mut scripts);
  assert_eq!((ask(&mut scripts,"GetArrestedID"),scripts.stage().thing(dog).unwrap().animation()),(dog as i64,""));
 }
 #[test] fn a_called_vehicle_brings_its_crew(){
  let mut stage=stage();
  stage.prototypes.insert("medic.e4p".into(),Prototype{role:SQUAD,commands:vec!["Heal".into()],..Prototype::default()});
  let mut scripts=Scripts::new(stage);
  scripts.mission=Some(scripts.add("object M : MissionScript { void OnSquadVehicleArrived(Vehicle *v) { System::Log(\"%s brings %d\", v->GetName(), v->GetPassengers().GetNumPersons()); } };").unwrap());
  let turn=[0.0,-1.0,0.0,1.0,0.0,0.0,0.0,0.0,1.0];
  let unit=assets::UnitSpec{name:"RTW".into(),prototype:"rtw.e4p".into(),crew:vec!["medic.e4p".into();2],places:[2,1],..Default::default()};
  let id=scripts.enlist(&unit,[50.0,60.0,0.0],turn);
  assert_eq!(scripts.stage().method(id,"GetFreeTransports",&[]).unwrap().int(),1);
  assert_eq!(scripts.stage().log.last().unwrap(),"RTW brings 2");
  let crew=scripts.stage().riders(id);
  // The player clicks on whom he wants out, in the window that shows the seats.
  assert_eq!(scripts.stage().chosen(id).unwrap().riders.iter().map(|rider|(rider.id,rider.life)).collect::<Vec<_>>(),[(crew[0],1.0),(crew[1],1.0)]);
  assert_eq!(scripts.stage().seat(crew[1]),Some(id));
  scripts.stage().get_out(crew[1],id);
  for _ in 0..4{scripts.step(1.0);}
  let stage=scripts.stage();
  assert_eq!((stage.riders(id),stage.thing(id).unwrap().rotation),(vec![crew[0]],turn));
  let out=stage.thing(crew[1]).unwrap();
  assert!(!out.seated()&&out.position!=[50.0,60.0,0.0]&&out.commands.contains("Heal")&&stage.side(out)==SQUAD);
 }
 #[test] fn contamination_reaches_the_unprotected_and_wears_them_down(){
  let mut scripts=danger();
  let stage=scripts.stage();
  stage.prototypes.insert("suit.e4p".into(),Prototype{resistance:vec![0.0,3000.0,0.0,0.0,0.0,1e5,1e5,1e5],..Prototype::default()});
  stage.add(Thing::new(60,"barrel","",OBJECT,[0.0;3]));
  for (id,prototype,x) in [(62,"civilian.e4p",200.0),(63,"suit.e4p",20.0),(64,"civilian.e4p",400.0),(65,"civilian.e4p",800.0),(66,"suit.e4p",800.0)]{stage.add(Thing::new(id,"p",prototype,PERSON,[x,0.0,0.0]));}
  let (atomic,chemical)=(stage.constant("CONTAMINATION_ATOMIC").unwrap(),stage.constant("CONTAMINATION_CHEMICAL").unwrap());
  stage.method(60,"SetContaminationArea",&[chemical.clone(),Value::Float(300.0)]);
  // Nor does it reach who has walls round him.
  stage.add(Thing::new(68,"p","civilian.e4p",PERSON,[100.0,0.0,0.0]));
  stage.thing_mut(68).unwrap().house=Some(40);
  // Without a suit it goes over by the hands of who carries, and `Contaminate` asks for no suit.
  stage.method(66,"Contaminate",std::slice::from_ref(&atomic));
  stage.lift(65,66);
  scripts.step(1.0);
  let sick=|scripts:&mut Scripts,with:&[Value]|[62,63,64,65,66].map(|id|scripts.stage().method(id,"IsContaminated",with).unwrap().truth());
  assert_eq!(sick(&mut scripts,&[]),[true,false,false,true,true]);
  assert_eq!(sick(&mut scripts,std::slice::from_ref(&atomic)),[false,false,false,true,true]);
  assert_eq!([62,63,64,68].map(|id|scripts.stage().thing(id).unwrap().health),[WHOLE-SICKENING,WHOLE,WHOLE,WHOLE]);
  assert!(scripts.stage().method(65,"IsCarryingContaminatedPerson",&[]).unwrap().truth());
  let stage=scripts.stage();
  stage.method(66,"Carried",&[Value::Int(0),Value::Int(0),handle(65)]);
  assert_eq!((stage.thing(65).unwrap().carries,stage.thing(66).unwrap().carried()),(None,false));
  stage.method(60,"RemoveContaminationArea",&[]);
  stage.method(65,"Decontaminate",&[atomic.clone()]);
  stage.method(66,"Decontaminate",&[atomic]);
  for _ in 0..200{scripts.step(1.0);}
  // Nobody saw to the first, so it fell, and the mission heard of it once.
  let person=scripts.stage().thing(62).unwrap();
  assert_eq!((person.hurt.map(Value::Int).map(|reason|reason.int()),person.data),(Some(chemical.int()),1));
  assert_eq!(sick(&mut scripts,&[]),[true,false,false,false,false]);
  assert_eq!(scripts.stage().method(60,"GetClosestObjectInRange",&[Value::Float(500.0),Value::Int(PERSON)]).and_then(|found|id_of(Some(&found))),Some(63));
  // In the vehicle for it both get clean, and come out as they went in.
  let stage=scripts.stage();
  stage.prototypes.insert("dekonp.e4p".into(),Prototype{kind:5,..Prototype::default()});
  stage.extents.insert("dekonp.e4p".into(),Some([-200.0,-40.0,200.0,40.0]));
  stage.add(Thing::new(67,"dekon","dekonp.e4p",VEHICLE,[2000.0,0.0,0.0]));
  stage.thing_mut(67).unwrap().places=[Some(3),Some(2)];
  stage.method(64,"Contaminate",std::slice::from_ref(&chemical));
  stage.lift(63,64);
  assert!(stage.method(63,"CanEnterDekonP",&[]).unwrap().truth());
  stage.push(63,NEW_LIST,Action::Board(67,true));
  for _ in 0..2{scripts.step(1.0);}
  let stage=scripts.stage();
  assert_eq!((stage.thing(63).unwrap().seated(),stage.thing(64).unwrap().seated(),stage.method(67,"GetFreeTransports",&[]).unwrap().int()),(true,true,0));
  for _ in 0..WASHING as usize{scripts.step(1.0);}
  let stage=scripts.stage();
  assert_eq!((stage.thing(63).unwrap().seated(),stage.thing(64).unwrap().seated(),stage.thing(64).unwrap().tainted.len(),stage.thing(63).unwrap().carries),(false,false,0,Some(64)));
  assert_eq!(stage.thing(63).unwrap().position,[1800.0-APART,0.0,0.0]);
  assert!(!stage.method(63,"CanEnterDekonP",&[]).unwrap().truth());
 }
 #[test] fn a_bridge_layer_puts_pontoons_from_bank_to_bank(){
  let mut scripts=Scripts::new(stage());
  let stage=scripts.stage();
  stage.prototypes.insert("fgrb.e4p".into(),Prototype{kind:BRIDGE_LAYER,..Prototype::default()});
  stage.spans=vec![Span{place:BridgePoint{id:900,half:[300.0,82.0,100.0],position:[1000.0,0.0,-20.0],rotation:[1.0,0.0,0.0,0.0,1.0,0.0,0.0,0.0,1.0]},by:None,side:1.0,laid:0.0,pieces:0}];
  stage.add(Thing::new(80,"bridge","fgrb.e4p",VEHICLE,[0.0;3]));
  let mut ask=|name:&str,args:&[Value]|stage.method(80,name,args).unwrap();
  let point=|x:f64,y:f64|[x,y,0.0].map(Value::Float);
  assert_eq!((ask("GetBridgeInstallPoint",&point(1000.0,500.0)).int(),ask("GetBridgeInstallPoint",&point(1300.0,0.0)).int()),(-1,900));
  ask("PushActionMove",&[Value::Int(NEW_LIST),Value::Int(900),Value::Int(BANK)]);
  assert_eq!(stage.goal(80).map(|to|to[0]),Some(700.0-PONTOON.4));
  assert!(stage.can_bridge(80));
  stage.method(80,"PushActionInstall",&[Value::Int(NEW_LIST),Value::Int(900)]);
  let known=stage.things().count();
  scripts.step(1.0);
  // Called away, it goes on where it stopped, whatever side it comes back from.
  let stage=scripts.stage();
  stage.thing_mut(80).unwrap().actions.clear();
  stage.thing_mut(80).unwrap().position=[2000.0,0.0,0.0];
  assert!(stage.can_bridge(80));
  stage.method(80,"PushActionInstall",&[Value::Int(NEW_LIST),Value::Int(900)]);
  for _ in 0..3{scripts.step(1.0);}
  let stage=scripts.stage();
  let laid:Vec<f64>=stage.things().skip(known).map(|piece|piece.position[0]).collect();
  assert_eq!(laid,[800.0,1000.0,1200.0]);
  assert!(stage.spans[0].done()&&!stage.can_bridge(80)&&stage.method(80,"IsFGRBEmpty",&[]).unwrap().truth());
  assert_eq!(stage.method(80,"GetBridgeInstallPoint",&point(1300.0,0.0)).unwrap().int(),-1);
 }
 #[test] fn what_is_let_go_falls_to_the_ground_or_onto_the_water(){
  let mut scripts=Scripts::new(stage());
  let stage=scripts.stage();
  let rim=|x:f32,y:f32|[x,y,-50.0];
  stage.liquids=vec![Liquid{name:"river".into(),id:0,points:vec![rim(0.0,0.0),rim(100.0,0.0),rim(100.0,100.0),rim(0.0,100.0)],half_width:None,material:String::new()}];
  stage.ground=Some((2,2,vec![32512-1600;4]));
  for (id,z) in [(81,300.0),(82,300.0),(83,-200.0)] {
   stage.add(Thing::new(id,"piece","",OBJECT,[20.0,20.0,z]));
   stage.method(id,"EnablePhysicsSimulation",&[]);
  }
  stage.method(82,"SetFloatage",&[Value::Float(100.0)]);
  for _ in 0..60{scripts.step(0.1);}
  let stage=scripts.stage();
  assert_eq!([81,82,83].map(|id|stage.thing(id).unwrap().position[2]),[-100.0,-50.0,-200.0]);
  // The wall of an upper storey comes down by the height it begins at, stays where it is while frozen, and then goes through the ground.
  stage.shapes.insert("wall.e4p".into(),Shape::new([[-20.0,-20.0,150.0],[20.0,20.0,250.0]],RigidBody::default()));
  stage.add(Thing::new(84,"wall","wall.e4p",OBJECT,[20.0,20.0,-100.0]));
  for call in ["EnablePhysicsSimulation","FreezePhysics"]{stage.method(84,call,&[]);}
  scripts.step(0.1);
  assert_eq!(scripts.stage().thing(84).unwrap().position[2],-100.0);
  scripts.stage().method(84,"UnfreezePhysics",&[]);
  for _ in 0..60{scripts.step(0.1);}
  assert_eq!(scripts.stage().thing(84).unwrap().position[2],-250.0);
  let none=scripts.stage().constant("PHYSIC_COLLISION_NONE").unwrap();
  scripts.stage().method(84,"SetCollisionMode",&[none]);
  for _ in 0..60{scripts.step(0.1);}
  assert_eq!(scripts.stage().thing(84).unwrap().position[2],-250.0-ABYSS);
 }
 #[test] fn a_mission_hears_what_runs_into_what(){
  let mut scripts=Scripts::new(stage());
  scripts.mission=Some(scripts.add("object M01 : MissionScript { int hits; int asked; int ground; M01() { hits = 0; asked = 0; ground = 0; }
   void OnCollision(GameObject *a, GameObject *b) { if (!b) { ground++; return; } if (a->GetID() == 80 && b->GetID() == 81) { hits++; b->EnablePhysicsSimulation(); } if (b->GetID() == 83) b->SetPosition(9000, 0, 0); }
   MoveCollCheck OnCheckMoveCollision(GameObject *a, Actor *b) { asked++; Person p(b); p.Kill(); p.SetCollisionMode(PHYSIC_COLLISION_NONE); return 0; }
   int Hits() { return hits; } int Asked() { return asked; } int Ground() { return ground; } };").unwrap());
  let stage=scripts.stage();
  stage.ground=Some((65,65,vec![32512;65*65]));
  for name in ["waggon.e4p","crate.e4p"]{stage.shapes.insert(name.into(),Shape::new([[-20.0,-20.0,0.0],[20.0,20.0,40.0]],RigidBody::default()));}
  stage.add(Thing::new(80,"waggon","waggon.e4p",OBJECT,[-100.0,0.0,0.0]));
  stage.add(Thing::new(81,"crate","crate.e4p",OBJECT,[0.0;3]));
  stage.add(Thing::new(82,"p","p.e4p",PERSON,[-15.0,25.0,0.0]));
  stage.add(Thing::new(84,"crate","crate.e4p",OBJECT,[0.0,300.0,0.0]));
  let count=|scripts:&mut Scripts,name:&str|scripts.ask_mission(name,Vec::new()).unwrap().int();
  // What only stands there strikes nothing.
  scripts.step(0.1);
  assert_eq!(["Hits","Asked","Ground"].map(|name|count(&mut scripts,name)),[0,0,0]);
  scripts.stage().thing_mut(80).unwrap().actions.push_back(Action::Move{to:[500.0,0.0,0.0],going:true});
  for x in [-90.0,-50.0,-30.0]{scripts.stage().thing_mut(80).unwrap().position[0]=x;scripts.step(0.1);}
  assert_eq!(["Hits","Asked"].map(|name|count(&mut scripts,name)),[1,1]);
  let stage=scripts.stage();
  assert!(stage.thing(82).unwrap().dead&&stage.thing(81).unwrap().fall.as_ref().is_some_and(|fall|fall.speed[0]>100.0));
  for _ in 0..20{scripts.step(0.1);}
  assert!(count(&mut scripts,"Ground")>0&&scripts.stage().thing(84).unwrap().position==[0.0,300.0,0.0]);
 }
 #[test] fn civilians_back_off_from_heat_and_others_stay(){
  let mut scripts=danger();
  let stage=scripts.stage();
  stage.add(Thing::new(60,"fire","fire.e4p",OBJECT,[0.0;3]));
  for (id,role) in [(61,CIVILIAN),(62,CIVILIAN),(63,2)]{let mut person=Thing::new(id,"p","civilian.e4p",PERSON,[40.0,0.0,0.0]);person.role=role;stage.add(person);}
  stage.method(62,"SetNeverResort",&[Value::Int(1)]);
  stage.method(61,"SetMaxHealth",&[Value::Float(2400.0)]);
  assert_eq!([61,62].map(|id|stage.method(id,"GetMaxHealth",&[]).map(|most|most.float())),[Some(2400.0),Some(WHOLE)]);
  stage.method(60,"Burn",&[]);
  scripts.step(1.0);
  let stage=scripts.stage();
  assert_eq!([61,62,63].map(|id|stage.method(id,"IsResorting",&[]).unwrap().truth()),[true,false,false]);
  let reach=stage.prototypes["fire.e4p"].fires[0].reach[1];
  assert!(stage.goal(61).is_some_and(|to|to[0]>reach)&&stage.goal(62).is_none()&&stage.goal(63).is_none());
 }
 #[test] fn heat_hurts_those_who_bear_less_and_they_drop_what_they_do(){
  let mut scripts=danger();
  let stage=scripts.stage();
  stage.add(Thing::new(60,"fire","fire.e4p",OBJECT,[0.0;3]));
  stage.add(Thing::new(61,"car","",VEHICLE,[60.0,0.0,0.0]));
  for (id,prototype,x) in [(62,"civilian.e4p",40.0),(63,"fireman.e4p",40.0),(64,"civilian.e4p",240.0),(65,"civilian.e4p",40.0),(66,"civilian.e4p",40.0),(67,"civilian.e4p",60.0)]{stage.add(Thing::new(id,"p",prototype,PERSON,[x,0.0,0.0]));}
  stage.thing_mut(65).unwrap().inside=Some(61);
  stage.method(66,"SetResistance",&[Value::Int(FIRE),Value::Float(9999.0)]);
  stage.lift(62,67);
  stage.method(60,"Burn",&[]);
  stage.send(62,[900.0,0.0,0.0]);
  scripts.step(1.0);
  // Everybody still stands, but the civilian in the heat has lost health.
  let state=|scripts:&mut Scripts,id:u64|{let person=scripts.stage().thing(id).unwrap();(person.hurt,person.health,person.data)};
  assert_eq!(state(&mut scripts,62),(None,WHOLE-710.0,0));
  scripts.stage().changes.clear();
  for _ in 0..37{scripts.step(1.0);}
  assert_eq!((state(&mut scripts,62),scripts.stage().thing(62).unwrap().animation()),((Some(FIRE),0.0,11),LYING));
  // The walk is over, the burden is down, and the player has nobody to send any more.
  assert!(scripts.stage().changes.iter().any(|change|matches!(change,Change::Sent(62))));
  scripts.stage().send(62,[900.0,0.0,0.0]);
  assert_eq!((scripts.stage().goal(62),scripts.stage().thing(62).unwrap().carries,scripts.stage().thing(67).unwrap().carried()),(None,None,false));
  // A fireman bears it, one far off feels less than it bears, a vehicle shields, and so does what a script gave.
  for id in [63,64,65,66]{assert_eq!(state(&mut scripts,id),(None,WHOLE,0),"{id}");}
  scripts.stage().method(64,"Hurt",&[Value::Int(BLAST),Value::Float(400.0)]);
  assert_eq!(state(&mut scripts,64),(None,600.0,0));
  assert_eq!(scripts.problems,BTreeSet::new());
 }
 #[test] fn a_blast_hurts_by_how_near_one_stands_and_not_at_all_when_refused(){
  let mut scripts=danger();
  let stage=scripts.stage();
  for (id,name,x) in [(70,"gas",0.0),(71,"safe",9000.0)]{stage.add(Thing::new(id,name,"gas.e4p",OBJECT,[x,0.0,0.0]));}
  for (id,prototype,x) in [(72,"civilian.e4p",30.0),(73,"fireman.e4p",30.0),(74,"civilian.e4p",500.0),(75,"civilian.e4p",1001.0),(76,"civilian.e4p",9030.0)]{stage.add(Thing::new(id,"p",prototype,PERSON,[x,0.0,0.0]));}
  stage.prototypes.insert("van.e4p".into(),Prototype{made:Material{force:3500.0,radius:700.0,..Material::default()},..Prototype::default()});
  stage.add(Thing::new(77,"van","van.e4p",VEHICLE,[20000.0,0.0,0.0]));
  stage.add(Thing::new(78,"p","civilian.e4p",PERSON,[20200.0,0.0,0.0]));
  // The walls of a house keep it from who is inside.
  stage.add(Thing::new(79,"p","civilian.e4p",PERSON,[30.0,0.0,0.0]));
  stage.thing_mut(79).unwrap().house=Some(40);
  for id in [70,71,77]{stage.method(id,"Explode",&[]);}
  scripts.step(0.1);
  assert_eq!(scripts.stage().thing(79).unwrap().health,WHOLE);
  let found=[72,73,74,75,76,78].map(|id|{let person=scripts.stage().thing(id).unwrap();(person.hurt,person.health.round(),person.data)});
  assert_eq!(found,[(Some(BLAST),0.0,1),(Some(BLAST),0.0,1),(None,WHOLE-900.0,0),(None,WHOLE,0),(None,WHOLE,0),(None,464.0,0)]);
  assert_eq!(scripts.problems,BTreeSet::new());
 }
 #[test] fn an_effect_that_ends_is_over_after_its_time_and_scripts_stop_and_start_it(){
  let mut scripts=Scripts::new(stage());
  scripts.stage().prototypes.insert("bang.e4p".into(),Prototype{particle:Some("explosion".into()),lasts:Some(2.0),..Prototype::default()});
  scripts.stage().prototypes.insert("mist.e4p".into(),Prototype{particle:Some("fog".into()),..Prototype::default()});
  scripts.add("object Effect : CommandScript {
    void PushActions(GameObject *Caller, Actor *Target, int childID) {
     GameObject g(Caller);
     if (childID == 1) g.StopParticleEffect();
     if (childID == 2) g.StartParticleEffect();
     g.SetUserData(g.HasParticleEffectEnded()); } };").unwrap();
  scripts.step(5.0);
  // What comes into the world starts its effect then, not with the game.
  scripts.stage().add(Thing::new(70,"bang","bang.e4p",OBJECT,[0.0;3]));
  scripts.stage().add(Thing::new(71,"mist","mist.e4p",OBJECT,[0.0;3]));
  let told=|scripts:&mut Scripts,id:u64,child:i64,seconds:f32|{
   scripts.stage().push(id,NEW_LIST,Action::Execute{command:"Effect".into(),target:id,child});
   scripts.step(seconds);
   (scripts.stage().thing(id).unwrap().data,scripts.stage().effects().iter().find(|effect|effect.0==id<<16).map(|effect|effect.4.round()))
  };
  assert_eq!(told(&mut scripts,70,0,1.0),(0,Some(1.0)));
  // After its two seconds it is over, though it still stands there; one that goes on is never over.
  assert_eq!(told(&mut scripts,70,0,2.0).0,1);
  assert_eq!(told(&mut scripts,71,0,100.0),(0,Some(103.0)));
  // Started again it runs from the beginning, and stopped it shows nothing.
  assert_eq!(told(&mut scripts,70,2,1.0),(0,Some(0.0)));
  assert_eq!(told(&mut scripts,71,1,1.0),(1,None));
 }
 #[test] fn the_player_reads_the_name_of_the_prototype(){
  let mut stage=stage();
  stage.prototypes.insert("hlf.e4p".into(),Prototype{name:Some("FW 01 HLF 01".into()),..Prototype::default()});
  for (id,prototype) in [(71,"hlf.e4p"),(72,"")]{stage.add(Thing::new(id,"DummyInit",prototype,VEHICLE,[0.0;3]));}
  assert_eq!([71,72,73].map(|id|stage.title(id)),["FW 01 HLF 01","DummyInit",""]);
  stage.labels.insert("hlf.e4p".into(),"Löschfahrzeug".into());
  assert_eq!(stage.title(71),"Löschfahrzeug");
 }
 #[test] fn a_person_holds_the_model_of_its_equipment_or_the_one_a_script_puts_in_its_hand(){
  let mut stage=stage();
  stage.add(Thing::new(53,"man","",PERSON,[0.0;3]));
  let mut held=|method:&str,arg:&str|{
   let value=stage.constant(arg).unwrap_or_else(||Value::text(arg));
   stage.method(53,method,&[value]);
   let man=stage.thing(53).unwrap();
   (man.held().unwrap_or_default(),man.stance().map_or("",|stance|stance.0))
  };
  let base=|file:&str|format!("mod:Models/Objects/Equipment/{file}.v3o");
  assert_eq!(held("SetEquipment","EQUIP_SHEARS"),(base("jawsoflife"),"idleequipped2"));
  // Mods put their own tool in the hand before or after they say what it is held like.
  assert_eq!(held("PlaceObjectInRightHand","Equipment/Glasmaster.v3o"),(base("Glasmaster"),"idleequipped2"));
  assert_eq!(held("SetEquipment","EQUIP_BOTTLE"),(base("Glasmaster"),"idleequipped"));
  assert_eq!(held("RemoveObjectInRightHand",""),(base("bottle"),"idleequipped"));
  assert_eq!(held("PlaceObjectInRightHand","mod:Models/Vehicles/cutter.V3O").0,"mod:Models/Vehicles/cutter.V3O");
  assert_eq!(held("SetEquipment","EQUIP_NONE"),(String::new(),""));
  // The numbers are bits of their own, so that a script can add them up.
  assert_eq!(GEAR.iter().fold(0,|sum,gear|sum|gear.1).count_ones() as usize,GEAR.len());
 }
 #[test] fn a_hose_is_taken_coupled_and_used(){
  let mut stage=stage();
  stage.prototypes.insert("bin.e4p".into(),Prototype{fires:vec![place("FireObject",[0.0,90.0,0.0],400.0)],..Prototype::default()});
  stage.prototypes.insert("engine.e4p".into(),Prototype{parts:vec![("connector0".into(),[-160.0,45.0,40.0]),("connector1".into(),[160.0,-45.0,40.0])],..Prototype::default()});
  stage.add(Thing::new(51,"engine","engine.e4p",VEHICLE,[0.0,0.0,0.0]));
  stage.add(Thing::new(52,"bin","bin.e4p",OBJECT,[1000.0,0.0,0.0]));
  stage.add(Thing::new(53,"man","",PERSON,[500.0,0.0,0.0]));
  let mut scripts=Scripts::new(stage);
  scripts.add("object Hose : CommandScript {
    void PushActions(GameObject *Caller, Actor *Target, int childID) {
     Person p(Caller); GameObject bin(Target);
     if (childID == 0) {
      Vehicle v(Game::GetActor(51));
      p.PushActionGetEquipment(ACTION_NEWLIST, &v, EQUIP_FIREHOSE);
      p.PushActionMove(ACTION_APPEND, &v, TARGET_FREE_CONNECTOR);
      p.PushActionUseEquipment(ACTION_APPEND, &v, 6, 1.0f);
      p.PushActionExecuteCommand(ACTION_APPEND, \"Hose\", Target, 1, false); }
     if (childID == 1) {
      Vehicle v(p.GetHydrant());
      p.SetUserData((p.GetEquipment() == EQUIP_FIREHOSE) + 10 * (p.GetFirehoseID() != 0) + 100 * v.GetNumUsedConnectors() + 1000 * v.IsConnectorFree() + v.GetID() * 10000);
      bin.Burn();
      p.PushActionMove(ACTION_APPEND, Target, TARGET_EXTINGUISH_PERSON);
      p.PushActionExtinguish(ACTION_APPEND, Target, 20.0f);
      p.PushActionExecuteCommand(ACTION_APPEND, \"Hose\", Target, 2, false); }
     if (childID == 2) { p.SetUserData(p.GetUserData() + 1000000 * bin.IsBurning()); p.PushActionUseEquipment(ACTION_APPEND, Target, 0, 10.0f); } } };").unwrap();
  scripts.stage().push(53,INSERT,Action::Execute{command:"Hose".into(),target:52,child:0});
  scripts.step(0.1);
  // He stops just outside the connector that is nearer to him, and the hose runs from that connector.
  assert_eq!(scripts.stage().goal(53),Some([160.0,-80.0,0.0]));
  scripts.stage().arrived(53);
  scripts.step(0.1);
  assert_eq!((scripts.stage().thing(53).unwrap().data,scripts.stage().thing(53).unwrap().hose()),(511111,Some(51)));
  assert_eq!(scripts.stage().hoses(),vec![([160.0,-45.0,40.0],[500.0,0.0,0.0])]);
  // The bin burns 90 off its middle, so he stands 120 from it.
  assert_eq!(scripts.stage().goal(53),Some([880.0,0.0,0.0]));
  scripts.stage().arrived(53);
  scripts.step(0.1);
  assert!(scripts.stage().thing(53).unwrap().actions.front().is_some_and(|action|matches!(action,Action::Extinguish{..})));
  // 400 degrees at 20 a second.
  for _ in 0..210{scripts.step(0.1);}
  let man=scripts.stage().thing(53).unwrap();
  // The hose is off the connector and still in his hands.
  assert_eq!((man.data,man.hose(),man.equipment,man.actions.len()),(511111,None,16,0));
 }
 #[test] fn each_connector_takes_one_hose_and_a_hydrant_says_whether_it_has_one(){
  let mut stage=stage();
  stage.prototypes.insert("mod:Vehicles/engine.e4p".into(),Prototype{parts:vec![("connector0".into(),[-160.0,45.0,40.0]),("connector1".into(),[160.0,-45.0,40.0])],..Prototype::default()});
  stage.add(Thing::new(51,"engine","mod:Vehicles/engine.e4p",VEHICLE,[0.0,0.0,0.0]));
  stage.add(Thing::new(52,"water","mod:Street/Hydrant01.e4p",OBJECT,[1000.0,0.0,0.0]));
  stage.add(Thing::new(56,"sign","mod:Street/hydrant_sign.e4p",OBJECT,[1000.0,0.0,0.0]));
  for id in 53..56{stage.add(Thing::new(id,"man","",PERSON,[500.0,0.0,0.0]));}
  let mut scripts=Scripts::new(stage);
  scripts.add("object H : CommandScript { void PushActions(GameObject *Caller, Actor *Target, int childID) {
    GameObject h(Target); Vehicle v(Game::GetActor(51)); Vector at; GameObject sign(Game::GetActor(56));
    if (childID == 0) { Caller->SetEquipment(EQUIP_FIREHOSE); Caller->PushActionUseEquipment(ACTION_NEWLIST, Target, 0, 1.0f); }
    if (childID == 1) Caller->SetUserData(h.IsHydrant() + 10 * h.IsHydrantInUse() + 100 * v.IsConnectorFree() + 1000 * v.IsUsingConnector(Caller)
     + 10000 * (h.GetFirehoseID() == Caller->GetFirehoseID()) + 100000 * sign.IsHydrant());
    if (childID == 2) { v.GetUsedConnectorPosition(Caller, at); Caller->SetUserData(at.x); }
    if (childID == 3) { Caller->SetFlag(OF_HIDDEN); Caller->SetUserData(Caller->IsHidden()); } } };").unwrap();
  let mut run=|who:u64,target:u64,child:i64|{
   scripts.stage().push(who,NEW_LIST,Action::Execute{command:"H".into(),target,child});
   scripts.step(0.1);
   scripts.stage().thing(who).unwrap().data
  };
  assert_eq!(run(53,52,1),10101);
  run(53,52,0);
  assert_eq!((run(53,52,1),run(54,52,1)),(10111,111));
  run(54,51,0);
  assert_eq!((run(54,51,1),run(54,51,2)),(1110,160));
  run(55,51,0);
  assert_eq!((run(55,51,1),run(55,51,2)),(1010,-160));
  // Whoever holds the end of a hose out of sight keeps it.
  assert_eq!(run(55,51,3),1);
  let mut ends=scripts.stage().hoses();
  assert_eq!(ends.len(),3);
  // It lies where it was carried, and is taken up on the way back.
  let mut walk=|x:f64,y:f64|{
   scripts.stage().place(55,[x,y,0.0],[1.0,0.0,0.0,0.0,1.0,0.0,0.0,0.0,1.0]);
   scripts.step(0.1);
   scripts.stage().hoses()
  };
  for i in 1..=5{walk(500.0,f64::from(i)*100.0);}
  ends=walk(600.0,500.0);
  assert!(ends.len()==9&&ends.contains(&([500.0,0.0,0.0],[500.0,100.0,0.0])),"{ends:?}");
  for i in (0..=4).rev(){walk(500.0,f64::from(i)*100.0);}
  assert_eq!(walk(500.0,0.0).len(),3);
  assert_eq!(scripts.problems.len(),0);
 }
 #[test] fn a_script_asks_how_high_the_ground_lies_and_puts_a_thing_on_it(){
  let mut stage=stage();
  // Three by three points, the ground 10 high everywhere.
  stage.ground=Some((3,3,vec![32512+160;9]));
  let mut scripts=Scripts::new(stage);
  scripts.add("object Drop : CommandScript { void PushActions(GameObject *Caller, Actor *Target, int childID) {
   Caller->SetPosition(Vector(5, 5, 1000));
   Caller->UpdatePlacement();
   Caller->SetUserData(Game::GetFloorHeight(5, 5) * 10 + Caller->GetPosition().z); } };").unwrap();
  scripts.stage().push(5,INSERT,Action::Execute{command:"Drop".into(),target:5,child:0});
  scripts.step(0.1);
  assert_eq!(scripts.stage().thing(5).unwrap().data,110);
 }
 #[test] fn a_car_of_the_traffic_is_a_vehicle_scripts_find_until_it_leaves(){
  let mut stage=stage();
  let (first,second)=(stage.drive_in("CivilCar3","golf.e4p",[10.0,20.0,0.0]),stage.drive_in("CivilCar7","golf.e4p",[0.0;3]));
  let mut scripts=Scripts::new(stage);
  scripts.add("object Count : CommandScript { void PushActions(GameObject *Caller, Actor *Target, int childID) {
   GameObjectList cars = Game::GetGameObjectsWithPrefix(\"CivilCar\");
   Vehicle v(cars.GetObject(0));
   Caller->SetUserData(cars.GetNumObjects() * 100 + (v.IsValid() && v.GetVehicleType() == VT_NOSQUAD ? 1 : 0)); } };").unwrap();
  scripts.stage().push(5,INSERT,Action::Execute{command:"Count".into(),target:5,child:0});
  scripts.step(0.1);
  assert_eq!(scripts.stage().thing(5).unwrap().data,201);
  // The one that left is gone for good, the other is still found by its number.
  scripts.stage().drive_out(first);
  scripts.stage().push(5,INSERT,Action::Execute{command:"Count".into(),target:5,child:0});
  scripts.step(0.1);
  assert_eq!((scripts.stage().thing(5).unwrap().data,scripts.stage().thing(first).is_none(),scripts.stage().thing(second).map(|t|t.name.clone())),(101,true,Some("CivilCar7".into())));
 }
 #[test] fn a_crashed_car_smokes_until_somebody_stops_it_or_it_burns(){
  let mut stage=stage();
  let fire=Place{material:Material{hottest:200.0,charge:40.0,combustion:750.0,..Material::default()},..Place::default()};
  stage.prototypes.insert("car.e4p".into(),Prototype{fires:vec![fire],..Prototype::default()});
  stage.prototypes.insert("ladder.e4p".into(),Prototype{kind:6,..Prototype::default()});
  for (id,prototype,kind) in [(81,"car.e4p",VEHICLE),(82,"car.e4p",VEHICLE),(83,"ladder.e4p",VEHICLE),(84,"car.e4p",OBJECT)]{stage.add(Thing::new(id,"car",prototype,kind,[0.0;3]));}
  // Only a vehicle nobody of the services drives is a civil car.
  assert_eq!([81,83,84].map(|id|stage.method(id,"IsCivilCar",&[]).unwrap().truth()),[true,false,false]);
  assert_eq!(["IsFirefighter","IsPolice","IsAmbulance"].map(|name|stage.method(83,name,&[]).unwrap().truth()),[true,false,false]);
  for id in [81,82] {
   stage.method(id,"SetSmokeLevelDuration",&[Value::Float(10.0)]);
   stage.method(id,"SetSmoking",&[Value::Int(1)]);
  }
  assert_eq!(stage.effects().iter().map(|effect|(effect.1,effect.2)).collect::<Vec<_>>(),vec![("SmokeAccidentCar",[50.0,0.0,40.0]);2]);
  stage.seconds=5.0;
  stage.method(82,"SetSmoking",&[Value::Int(0)]);
  assert!(stage.spread(1.0).is_empty()&&stage.method(81,"IsSmoking",&[]).unwrap().truth());
  // Water stops it as well: a second makes up for ten.
  stage.add(Thing::new(85,"car","car.e4p",VEHICLE,[0.0;3]));
  stage.add(Thing::new(86,"fireman","",PERSON,[0.0;3]));
  let car=stage.thing_mut(85).unwrap();
  (car.smoking,car.smoulder)=(Some(0.0),10.0);
  stage.thing_mut(86).unwrap().actions.push_back(Action::Cool(85));
  stage.spread(0.1);
  assert_eq!(stage.thing(85).unwrap().smoking,Some(1.0));
  stage.spread(0.5);
  assert_eq!(stage.thing(85).unwrap().smoking,None);
  // Without a place that burns it blows up, and shows that for a while.
  stage.prototypes.insert("whole.e4p".into(),Prototype{explosion:Some("bang".into()),..Prototype::default()});
  let mut whole=Thing::new(87,"car","whole.e4p",VEHICLE,[7.0,0.0,0.0]);
  (whole.smoking,whole.smoulder)=(Some(0.0),1.0);
  stage.add(whole);
  assert!(stage.spread(0.1).contains(&("OnExplode",87)));
  stage.explode(87);
  let bangs=|stage:&Stage|stage.effects().iter().filter(|effect|effect.1=="bang").map(|effect|effect.2).collect::<Vec<_>>();
  assert_eq!((stage.thing(87).unwrap().burnt,bangs(&stage)),(BURNT,vec![[7.0,0.0,0.0]]));
  stage.seconds+=EXPLOSION;
  assert!(bangs(&stage).is_empty());
  stage.seconds-=EXPLOSION;
  stage.seconds=10.0;
  assert_eq!(stage.spread(1.0),vec![("OnStartBurning",81)]);
  assert_eq!([81,82].map(|id|(stage.thing(id).unwrap().burning(),stage.thing(id).unwrap().smoking)),[(true,None),(false,None)]);
  // The wreck a script makes stands parked, so it can be towed, until it drives along a path; an engine is never parked by itself.
  let new=["car.e4p","ladder.e4p"].map(|prototype|id_of(stage.call(None,"Game::CreateVehicle",&[Value::text(prototype),Value::text("new")]).as_ref()).unwrap());
  let parked=|stage:&mut Stage|new.map(|id|stage.method(id,"IsParking",&[]).unwrap().truth());
  assert_eq!(parked(&mut stage),[true,false]);
  stage.thing_mut(new[0]).unwrap().path=Some((0,true));
  assert_eq!(parked(&mut stage),[false,false]);
  // What it was doing and what it holds goes when scripts say so.
  stage.method(81,"PushActionWait",&[Value::Int(APPEND),Value::Float(9.0)]);
  stage.method(81,"ClearActions",&[]);
  assert!(stage.thing(81).unwrap().actions.is_empty());
 }
 #[test] fn a_person_is_arrested_led_away_and_put_into_a_car(){
  let mut stage=stage();
  stage.prototypes.insert("stw.e4p".into(),Prototype{passengers:2,transports:1,..Prototype::default()});
  stage.add(Thing::new(11,"pp","",PERSON,[0.0;3]));
  stage.add(Thing::new(12,"thief","",PERSON,[500.0,0.0,0.0]));
  stage.add(Thing::new(13,"stw","stw.e4p",VEHICLE,[900.0,0.0,0.0]));
  let mut scripts=Scripts::new(stage);
  scripts.mission=Some(scripts.add("namespace fp {
    ActionCallbackResult OnPreAction(const char *Action, ActionCallback *Data) {
     if (Action == \"EActionArrestPerson\" && Data->Parameters[1].bValue) Data->Owner->SetUserData(1);
     return ACTION_CONTINUE; }
    ActionCallbackResult OnPostAction(const char *Action, ActionCallback *Data) {
     Data->Owner->SetUserData(Data->Owner->GetUserData() + 10 * (Action == \"EActionLinkPerson\" && Data->Parameters[0].iValue == 12) + 100 * (Action == \"EActionPutInCar\"));
     return ACTION_CONTINUE; } }
   object Police : CommandScript { void PushActions(GameObject *Caller, Actor *Target, int childID) {
     Person p(Caller); Person t(&Game::GetActor(12)); Vehicle v(Target);
     if (childID == 0) p.PushActionArrest(ACTION_NEWLIST, &t, true);
     if (childID == 1) p.SetUserData(p.IsLinkedWithPerson() + 10 * (p.GetArrestedID() == 12) + 100 * p.GetArrested().IsArrested() + 1000 * (p.GetArrested().GetState() == PERSONSTATE_NORMAL)
      + 10000 * (p.GetState() == PERSONSTATE_NORMAL));
     if (childID == 2) p.PushActionPutInCar(ACTION_NEWLIST, &v);
     if (childID == 3) p.SetUserData(p.IsLinkedWithPerson() + 10 * (p.GetArrestedID() == -1) + 100 * v.GetNumTransported() + 1000 * v.GetTransports().GetPerson(0).IsArrested());
     if (childID == 4) p.PushActionRelease(ACTION_NEWLIST); } };").unwrap());
  let order=|scripts:&mut Scripts,child|{scripts.stage().push(11,INSERT,Action::Execute{command:"Police".into(),target:13,child});scripts.step(0.1);};
  let data=|scripts:&mut Scripts|scripts.stage().thing(11).unwrap().data;
  // The thief is too far away to be held, so the officer goes there first.
  order(&mut scripts,0);
  assert_eq!((scripts.stage().goal(11),data(&mut scripts)),(Some([460.0,0.0,0.0]),1));
  scripts.stage().place(11,[460.0,0.0,0.0],[1.0,0.0,0.0,0.0,1.0,0.0,0.0,0.0,1.0]);
  scripts.stage().arrived(11);
  for _ in 0..40{scripts.step(0.1);}
  assert!(!scripts.stage().thing(12).unwrap().arrested);
  for _ in 0..15{scripts.step(0.1);}
  assert_eq!((scripts.stage().thing(12).unwrap().guard(),data(&mut scripts)),(Some(11),11));
  order(&mut scripts,1);
  assert_eq!(data(&mut scripts),10111);
  // It goes where the officer goes, and may not go by itself.
  scripts.stage().place(11,[800.0,0.0,0.0],[1.0,0.0,0.0,0.0,1.0,0.0,0.0,0.0,1.0]);
  scripts.stage().send(12,[0.0;3]);
  scripts.step(0.1);
  assert_eq!((scripts.stage().thing(12).unwrap().position,scripts.stage().goal(12)),([755.0,0.0,0.0],None));
  // Nor does it leave by the line it was on.
  scripts.stage().paths.push(("flight".into(),vec![[0.0;3],[9.0,0.0,0.0]]));
  scripts.stage().follow(12,0,true,NEW_LIST);
  for _ in 0..5{scripts.step(0.1);}
  assert!(scripts.stage().thing(12).is_some_and(|thief|thief.actions.is_empty()));
  order(&mut scripts,2);
  order(&mut scripts,3);
  assert_eq!((data(&mut scripts),scripts.stage().thing(12).unwrap().seated()),(1110,true));
  // One that is let go is free.
  scripts.stage().transport(12,None);
  scripts.stage().link(11,12);
  order(&mut scripts,4);
  let thief=scripts.stage().thing(12).unwrap();
  assert_eq!((thief.arrested,thief.guard(),thief.animation()),(false,None,""));
  // So is one whose guard falls.
  scripts.stage().link(11,12);
  scripts.stage().thing_mut(11).unwrap().fall(FIRE);
  scripts.step(0.1);
  assert_eq!((scripts.stage().thing(12).unwrap().arrested,scripts.stage().thing(11).unwrap().leads),(false,None));
  assert_eq!(scripts.problems,BTreeSet::new());
 }
 #[test] fn a_vehicle_carries_what_the_flags_of_its_prototype_say(){
  let mut stage=stage();
  stage.prototypes.insert("engine.e4p".into(),Prototype{flags:0x810000,..Prototype::default()});
  stage.add(Thing::new(71,"engine","engine.e4p",VEHICLE,[0.0;3]));
  let mut scripts=Scripts::new(stage);
  scripts.add("object Carry : CommandScript {
    void PushActions(GameObject *Caller, Actor *Target, int childID) {
     Caller->SetUserData(Caller->IsFlagSet(OF_HAS_FIRE_EXTINGUISHER) + 10 * Caller->IsFlagSet(OF_HAS_FIREAXE) + 100 * Caller->IsFlagSet(OF_HAS_HOSE)); } };").unwrap();
  scripts.stage().push(71,INSERT,Action::Execute{command:"Carry".into(),target:71,child:0});
  scripts.step(0.1);
  assert_eq!(scripts.stage().thing(71).unwrap().data,11);
  // Who takes the extinguisher leaves the axe, and may bring it back.
  let has=|stage:&mut Stage|{let flags=["OF_HAS_FIRE_EXTINGUISHER","OF_HAS_FIREAXE"].map(|name|stage.constant(name).unwrap());flags.map(|flag|stage.method(71,"IsFlagSet",&[flag]).unwrap().truth())};
  let extinguisher=scripts.stage().constant("OF_HAS_FIRE_EXTINGUISHER").unwrap();
  scripts.stage().method(71,"ClearFlag",&[extinguisher.clone()]);
  assert_eq!(has(scripts.stage()),[false,true]);
  scripts.stage().method(71,"SetFlag",&[extinguisher]);
  assert_eq!(has(scripts.stage()),[true,true]);
 }
 #[test] fn a_tow_truck_takes_what_is_parked_or_transportable_and_leaves_where_it_came_in(){
  let mut stage=stage();
  stage.prototypes.insert("wreck.e4p".into(),Prototype{flags:0xa90,..Prototype::default()});
  stage.prototypes.insert("truck.e4p".into(),Prototype{kind:6,..Prototype::default()});
  stage.add(Thing::new(71,"wreck","wreck.e4p",OBJECT,[0.0;3]));
  let mut scripts=Scripts::new(stage);
  scripts.add("object Tow : CommandScript {
    void PushActions(GameObject *Caller, Actor *Target, int childID) {
     Vehicle v = Game::CreateVehicle(\"truck.e4p\", \"truck\");
     v.SetPosition(Vector(100, 0, 0));
     v.SetPosition(Vector(500, 0, 0));
     Caller->SetUserData((Caller->IsFlagSet(OF_TRANSPORTABLE) && Caller->IsFlagSet(OF_CUTABLE)) + 10 * v.IsParking());
     v.SetParking(true);
     Caller->SetUserData(Caller->GetUserData() + 100 * v.IsParking() + 1000 * v.GetID());
     v.PushActionReturnToBase(ACTION_NEWLIST); } };").unwrap();
  scripts.stage().push(71,INSERT,Action::Execute{command:"Tow".into(),target:71,child:0});
  scripts.step(0.1);
  let data=scripts.stage().thing(71).unwrap().data;
  let truck=(data/1000) as u64;
  assert_eq!(data%1000,101);
  scripts.step(0.1);
  assert_eq!(scripts.stage().goal(truck),Some([100.0,0.0,0.0]));
  scripts.stage().arrived(truck);
  scripts.step(0.1);
  assert!(scripts.stage().thing(truck).is_none());
 }
 #[test] fn the_mission_is_asked_before_water_goes_on_a_thing_and_can_have_it_left_out(){
  let mut stage=stage();
  stage.add(Thing::new(9,"fm","",PERSON,[0.0;3]));
  let mut scripts=Scripts::new(stage);
  scripts.mission=Some(scripts.add("namespace fp {
    ActionCallbackResult OnPreAction(const char *Action, ActionCallback *Data) {
     GameObject g(Data->Owner);
     switch (Action) {
      case \"EActionCool\":
       g.SetUserData(g.GetUserData() + Data->Parameters[0].iValue);
       break;
      case \"EActionExtinguish\":
       g.SetUserData(g.GetUserData() + 100 * (int) Data->Parameters[1].fValue);
       return ACTION_SKIP;
     }
     return ACTION_CONTINUE; } }
   object Foam : CommandScript { void PushActions(GameObject *Caller, Actor *Target, int childID) {
     if (childID == 1) { Caller->SetUserData(Caller->IsCurrentAction(\"EActionCool\")); return; }
     Caller->PushActionExtinguish(ACTION_NEWLIST, Target, 7.0f);
     Caller->PushActionCool(ACTION_APPEND, Target); } };").unwrap());
  scripts.stage().push(9,INSERT,Action::Execute{command:"Foam".into(),target:5,child:0});
  scripts.step(0.1);
  // The fire fight was left out, the cooling stays until something else is ordered.
  let fm=scripts.stage().thing(9).unwrap();
  assert_eq!((fm.data,fm.actions.front()),(705,Some(&Action::Cool(5))));
  assert_eq!(scripts.stage().jets().into_iter().map(|jet|(jet.1,jet.2,jet.3)).collect::<Vec<_>>(),[([0.0;3],[1.0,2.0,3.0],false)]);
  scripts.stage().push(5,INSERT,Action::Execute{command:"Foam".into(),target:9,child:1});
  scripts.step(0.1);
  assert_eq!(scripts.stage().thing(5).unwrap().data,0);
  scripts.stage().push(9,INSERT,Action::Execute{command:"Foam".into(),target:9,child:1});
  scripts.step(0.1);
  assert_eq!(scripts.stage().thing(9).unwrap().data,1);
 }
 #[test] fn a_script_turns_a_vector_the_way_a_thing_is_turned(){
  let mut stage=stage();
  let mut car=Thing::new(61,"car","",VEHICLE,[0.0;3]);
  car.rotation=[0.0,-1.0,0.0,1.0,0.0,0.0,0.0,0.0,1.0];
  stage.add(car);
  let mut scripts=Scripts::new(stage);
  scripts.add("object Turn : CommandScript {
    void PushActions(GameObject *Caller, Actor *Target, int childID) {
     float r[9]; float x = 10; float y = 2; float z = 3;
     Caller->GetRotation(r[0], r[1], r[2], r[3], r[4], r[5], r[6], r[7], r[8]);
     Math::RotateVector(x, y, z, r);
     Caller->SetUserData(x * 10000 + y * 100 + z); } };").unwrap();
  scripts.stage().push(61,INSERT,Action::Execute{command:"Turn".into(),target:61,child:0});
  scripts.step(0.1);
  // A quarter turn to the left: what pointed along x points along y.
  assert_eq!(scripts.stage().thing(61).unwrap().data,-2*10000+10*100+3);
 }
 #[test] fn a_hose_that_aims_by_itself_fights_what_burns_near_it(){
  let mut stage=stage();
  stage.prototypes.insert("bin.e4p".into(),Prototype{fires:vec![place("FireObject",[0.0;3],400.0)],..Prototype::default()});
  stage.add(Thing::new(51,"engine","",VEHICLE,[0.0,0.0,0.0]));
  for (id,x) in [(52,1000.0),(54,1300.0),(55,3000.0)]{stage.add(Thing::new(id,"bin","bin.e4p",OBJECT,[x,0.0,0.0]));}
  let mut man=Thing::new(53,"man","",PERSON,[900.0,0.0,0.0]);
  (man.equipment,man.hose)=(HOSE,Some(51));
  stage.add(man);
  let mut scripts=Scripts::new(stage);
  scripts.add("object Aim : CommandScript {
    void PushActions(GameObject *Caller, Actor *Target, int childID) {
     for (int id = 52; id < 56; id++) { if (id != 53) { GameObject bin(Game::GetActor(id)); bin.Burn(); } }
     Caller->EnableAutoTarget(childID == 0); } };").unwrap();
  let burning=|scripts:&mut Scripts|[52,54,55].map(|id|scripts.stage().thing(id).unwrap().burning());
  scripts.stage().push(53,INSERT,Action::Execute{command:"Aim".into(),target:53,child:1});
  for _ in 0..10{scripts.step(0.1);}
  assert_eq!(burning(&mut scripts),[true;3]);
  scripts.stage().push(53,INSERT,Action::Execute{command:"Aim".into(),target:53,child:0});
  for _ in 0..2{scripts.step(0.1);}
  assert_eq!((scripts.stage().hoses(),scripts.stage().jets().into_iter().map(|jet|(jet.1,jet.2,jet.3)).collect::<Vec<_>>()),(vec![([0.0;3],[900.0,0.0,0.0])],vec![([900.0,0.0,0.0],[1000.0,0.0,0.0],true)]));
  // Two bins of 400 degrees at 20 a second, the third is out of reach.
  for _ in 0..420{scripts.step(0.1);}
  assert_eq!(burning(&mut scripts),[false,false,true]);
  assert!(scripts.stage().thing(53).unwrap().actions.is_empty());
 }
 #[test] fn fires_and_those_at_work_are_heard(){
  let mut stage=stage();
  stage.prototypes.insert("bin.e4p".into(),Prototype{fires:vec![place("FireObject",[0.0;3],200.0)],..Prototype::default()});
  // Two bins side by side sound as one fire, the third is one of its own.
  for (id,x) in [(52,100.0),(54,300.0),(55,3100.0)] {
   stage.add(Thing::new(id,"bin","bin.e4p",OBJECT,[x,0.0,0.0]));
   stage.thing_mut(id).unwrap().fires=vec![(true,200.0)];
  }
  stage.add(Thing::new(53,"man","",PERSON,[50.0,0.0,0.0]));
  stage.add(Thing::new(56,"ladder","",VEHICLE,[900.0,0.0,0.0]));
  let mut scripts=Scripts::new(stage);
  let heard=|scripts:&mut Scripts|{
   scripts.step(0.01);
   let mut all:Vec<(i64,String,f64)>=scripts.stage().sounds().map(|(id,sound,at)|(id,sound.file.rsplit('/').next().unwrap().to_string(),at.unwrap()[0])).collect();
   all.sort_by(|a,b|a.1.cmp(&b.1));
   all
  };
  let named=|all:&[(i64,String,f64)]|all.iter().map(|(_,name,x)|(name.clone(),*x)).collect::<Vec<_>>();
  let fires=heard(&mut scripts);
  assert_eq!(named(&fires),[("Fire01.wav".to_string(),100.0),("Fire01.wav".to_string(),3100.0)]);
  scripts.stage().push(53,NEW_LIST,Action::Extinguish{target:52,energy:1.0});
  scripts.stage().push(56,NEW_LIST,Action::Install(None));
  scripts.step(0.01);
  let all=heard(&mut scripts);
  assert_eq!(named(&all),[("Basket01.wav".to_string(),900.0),("Fire01.wav".to_string(),100.0),("Fire01.wav".to_string(),3100.0),("fireextinguisher02.wav".to_string(),50.0)]);
  // They sound on as they are and do not begin anew.
  assert_eq!(heard(&mut scripts),all);
  assert_eq!([all[1].0,all[2].0],[fires[0].0,fires[1].0]);
  // So does who fights, and the vehicle that washes somebody.
  scripts.stage().push(53,NEW_LIST,Action::Arrest{target:52,fight:true,left:ARREST.1-1.0,chases:1});
  scripts.stage().thing_mut(56).unwrap().actions.clear();
  scripts.stage().thing_mut(56).unwrap().washing.push((99,WASHING));
  scripts.step(0.01);
  assert_eq!(named(&heard(&mut scripts)),[("Fire01.wav".to_string(),100.0),("Fire01.wav".to_string(),3100.0),("decontaminate.wav".to_string(),900.0),("fistfight01.wav".to_string(),50.0)]);
  scripts.stage().thing_mut(56).unwrap().washing.clear();
  for id in [52,54]{scripts.stage().thing_mut(id).unwrap().fires=vec![(false,0.0)];}
  for id in [53,56]{scripts.stage().thing_mut(id).unwrap().actions.clear();}
  scripts.step(0.01);
  assert_eq!(named(&heard(&mut scripts)),[("Fire01.wav".to_string(),3100.0)]);
 }
 #[test] fn a_fire_burns_until_it_is_put_out(){
  let mut stage=stage();
  stage.prototypes.insert("bag.e4p".into(),Prototype{fires:vec![place("FireObject",[10.0,0.0,5.0],200.0),place("engine",[0.0;3],600.0)],..Prototype::default()});
  let mut bag=Thing::new(31,"bag","bag.e4p",OBJECT,[100.0,200.0,0.0]);
  bag.rotation=[0.0,-1.0,0.0,1.0,0.0,0.0,0.0,0.0,1.0];
  stage.add(bag);
  stage.add(Thing::new(32,"man","",PERSON,[0.0;3]));
  let mut scripts=Scripts::new(stage);
  scripts.add("object Fire : CommandScript {
    void PushActions(GameObject *Caller, Actor *Target, int childID) {
     GameObject bag(Target);
     if (childID == 0) {
      int cold = bag.IsBurning() + Mission::GetCounter(\"Burning Objects\");
      FireObject engine = bag.GetFireChild(\"engine\");
      engine.Burn();
      bag.GetFireChild(0).SetTemperature(50);
      Vector at = bag.GetFireChild(0).GetPosition();
      Caller->SetUserData(cold + 10 * bag.IsBurning() + 100 * bag.GetNumFireChilds() + 1000 * bag.GetFireChild(0).IsBurning() + 10000 * Mission::GetCounter(\"Burning Objects\")
       + 100000 * (int)(engine.GetTemperature() / 100) + 1000000 * (int)at.y);
     }
     if (childID == 1) { bag.Burn(); Caller->PushActionExtinguish(ACTION_NEWLIST, Target, 12.5f); }
     if (childID == 2) { bag.Burn(); bag.GetFireChild(0).Stop(); Caller->SetUserData(bag.IsBurning() + 10 * (int)Caller->DistanceXY(&bag)); bag.StopBurning();
      Caller->SetAnimation(\"useextinguis\"); Caller->SetIdleAnimation(); } } };").unwrap();
  let order=|scripts:&mut Scripts,child|{scripts.stage().push(32,INSERT,Action::Execute{command:"Fire".into(),target:31,child});scripts.step(0.1);};
  order(&mut scripts,0);
  // Only the engine burns, as hot as its material gets, and the first place sits a quarter turn off the bag's middle.
  assert_eq!(scripts.stage().thing(32).unwrap().data,210610210);
  assert_eq!(scripts.stage().flames(),vec![[100.0,200.0,0.0]]);
  order(&mut scripts,1);
  // The first place was warm and keeps its 50 degrees, the engine has 600: at 12.5 a second it is out after 48 seconds.
  assert_eq!(scripts.stage().flames().len(),2);
  for _ in 0..50{scripts.step(0.1);}
  assert_eq!(scripts.stage().flames(),vec![[100.0,200.0,0.0]]);
  for _ in 0..200{scripts.step(0.1);}
  assert!(scripts.stage().thing(31).unwrap().burning()&&!scripts.stage().thing(32).unwrap().actions.is_empty());
  for _ in 0..250{scripts.step(0.1);}
  assert!(scripts.stage().thing(32).unwrap().actions.is_empty()&&scripts.stage().flames().is_empty());
  order(&mut scripts,2);
  // One place stopped leaves the other burning; the man stands 223 from the bag.
  assert_eq!((scripts.stage().thing(32).unwrap().data,scripts.stage().thing(31).unwrap().burning()),(2231,false));
  assert_eq!(scripts.stage().thing(32).unwrap().animation(),"");
 }
 #[test] fn a_hospital_takes_a_vehicle_with_all_in_it(){
  let mut stage=stage();
  stage.add(Thing::new(21,"rtw","",VEHICLE,[300.0,400.0,0.0]));
  stage.add(Thing::new(22,"rtw","",PERSON,[0.0;3]));
  stage.add(Thing::new(23,"victim","",PERSON,[0.0;3]));
  stage.add(Thing::new(24,"rtw","",PERSON,[0.0;3]));
  let mut scripts=Scripts::new(stage);
  scripts.add("object Hospital : CommandScript {
    void PushActions(GameObject *Caller, Actor *Target, int childID) {
     Vehicle v(Caller); Person p(Target); Vehicle no(Target);
     if (childID == 0) {
      v.AddPassenger(&p); v.AddTransport(&Game::GetActor(23));
      float r[9]; float first;
      v.SetRotation(0.f, -1.f, 0.f, 1.f, 0.f, 0.f, 0.f, 0.f, 1.f);
      v.GetRotation(first, r[1], r[2], r[3], r[4], r[5], r[6], r[7], r[8]);
      PersonList crew(\"rtw\"); VehicleList cars(\"rtw\"); Vector way(0, 30, 40);
      v.SetUserData(no.IsValid() + 10 * crew.GetNumPersons() + 100 * cars.GetNumVehicles() + 1000 * (int)v.Distance(0, 0, 0) + 1000000 * (int)(r[3] - r[1] + first)
       + 10000000 * (int)(way.GetNormal().z * 10));
      v.PushActionShowHide(ACTION_NEWLIST, true);
     }
     if (childID == 1) v.PushActionDeleteOwner(ACTION_NEWLIST); } };").unwrap();
  let order=|scripts:&mut Scripts,child|{scripts.stage().push(21,INSERT,Action::Execute{command:"Hospital".into(),target:22,child});scripts.step(0.1);};
  order(&mut scripts,0);
  // A person is no vehicle, the crew of two and the vehicle share a name, and the turn comes back through the arguments.
  let rtw=scripts.stage().thing(21).unwrap();
  assert_eq!((rtw.data,rtw.hidden),(82500120,true));
  // Who sits or lies in it goes with the vehicle; one who only shares its name stays.
  order(&mut scripts,1);
  let stage=scripts.stage();
  assert_eq!([21,22,23,24].map(|id|stage.thing(id).is_some()),[false,false,false,true]);
 }
 #[test] fn a_stretcher_team_carries_a_hurt_person_into_a_vehicle(){
  let mut stage=stage();
  stage.prototypes.insert("team.e4p".into(),Prototype{other:Some("teaminjured.e4p".into()),..Prototype::default()});
  stage.prototypes.insert("teaminjured.e4p".into(),Prototype{other:Some("team.e4p".into()),..Prototype::default()});
  stage.prototypes.insert("rtw.e4p".into(),Prototype{passengers:2,transports:1,..Prototype::default()});
  stage.add(Thing::new(11,"team","team.e4p",PERSON,[300.0,0.0,0.0]));
  stage.add(Thing::new(12,"victim","",PERSON,[0.0;3]));
  stage.add(Thing::new(13,"rtw","rtw.e4p",VEHICLE,[900.0,0.0,0.0]));
  let mut scripts=Scripts::new(stage);
  scripts.add("object Carry : CommandScript {
    void PushActions(GameObject *Caller, Actor *Target, int childID) {
     Person p(Caller); Person t(Target); Vehicle v(Target);
     if (childID == 0) { t.Injure(INJUREREASON_UNKNOWN, false); t.SetClassified(true); p.PushActionLift(ACTION_NEWLIST, &t); }
     if (childID == 1) p.SetUserData(p.IsParamedicTeam() + 10 * p.IsCarryingPerson() + 100 * (p.GetCarried().GetID() == 12) + 1000 * p.GetCarried().IsCarried()
      + 10000 * p.GetCarried().IsClassified());
     if (childID == 2) p.PushActionEnterCar(ACTION_NEWLIST, &v);
     if (childID == 3) p.SetUserData(p.IsCarryingPerson() + 10 * v.GetNumTransported() + 100 * v.GetFreeTransports() + 1000 * (v.GetTransports().GetPerson(0).GetID() == 12)
      + 10000 * (v.GetTransports().GetPerson(0).GetEnteredCarID() == 13));
     if (childID == 4) { v.RemoveTransport(&t); t.SetPosition(p.GetPosition()); p.PushActionLift(ACTION_NEWLIST, &t); p.PushActionUnloadPerson(ACTION_APPEND); } };").unwrap();
  let order=|scripts:&mut Scripts,caller,target,child|{scripts.stage().push(caller,INSERT,Action::Execute{command:"Carry".into(),target,child});scripts.step(0.1);};
  order(&mut scripts,11,12,0);
  let lifts=|scripts:&mut Scripts|for _ in 0..60 {
   let stage=scripts.stage();
   if let Some(to)=stage.goal(11){stage.place(11,to,[1.0,0.0,0.0,0.0,1.0,0.0,0.0,0.0,1.0]);stage.arrived(11);}
   scripts.step(0.1);
  };
  lifts(&mut scripts);
  order(&mut scripts,11,12,1);
  let stage=scripts.stage();
  let (team,victim)=(stage.thing(11).unwrap(),stage.thing(12).unwrap());
  assert_eq!((team.data,team.prototype.as_str(),victim.carried()),(11111,"teaminjured.e4p",true));
  // In the vehicle the patient lies on a place of its own and the team is the empty one again, though it still counts as carrying.
  order(&mut scripts,11,13,2);
  order(&mut scripts,11,13,3);
  let stage=scripts.stage();
  let (team,victim)=(stage.thing(11).unwrap(),stage.thing(12).unwrap());
  assert_eq!((team.data,team.prototype.as_str(),team.seated(),victim.carried(),victim.seated()),(11011,"team.e4p",true,false,true));
  // Taken out and put down, it lies where the team stands.
  scripts.stage().board(11,13,false);
  let place=scripts.stage().thing(11).unwrap().position;
  scripts.stage().push(11,INSERT,Action::Execute{command:"Carry".into(),target:12,child:4});
  scripts.step(0.1);
  lifts(&mut scripts);
  scripts.stage().push(11,INSERT,Action::Execute{command:"Carry".into(),target:13,child:3});
  scripts.step(0.1);
  let stage=scripts.stage();
  let (team,victim)=(stage.thing(11).unwrap(),stage.thing(12).unwrap());
  assert_eq!((team.data,team.prototype.as_str(),victim.carried(),victim.seated(),victim.position),(100,"team.e4p",false,false,place));
  // Scripts give a vehicle more places than its prototype has.
  let free=|scripts:&mut Scripts|["GetFreePassengers","GetFreeTransports"].map(|name|scripts.stage().method(13,name,&[]).unwrap().int());
  assert_eq!(free(&mut scripts),[2,1]);
  scripts.stage().method(13,"SetMaxPassengers",&[Value::Int(5)]);
  scripts.stage().method(13,"SetMaxTransports",&[Value::Int(0)]);
  assert_eq!(free(&mut scripts),[5,0]);
  assert_eq!(scripts.problems,BTreeSet::new());
 }
 #[test] fn a_script_selects_marks_and_finds_what_is_near(){
  let mut stage=stage();
  stage.add(Thing::new(8,"desk","",VEHICLE,[0.0;3]));
  stage.add(Thing::new(9,"rtw","",VEHICLE,[300.0,400.0,0.0]));
  let mut walker=Thing::new(10,"Unnamed","",PERSON,[0.0,90.0,0.0]);
  walker.role=CIVILIAN;
  stage.add(walker);
  stage.add(Thing::new(11,"crew","",PERSON,[9000.0,0.0,0.0]));
  let mut scripts=Scripts::new(stage);
  scripts.add("object Shift : CommandScript {
    void PushActions(GameObject *Caller, Actor *Target, int childID) {
     if (childID == 1) { Caller->Deselect(); Game::RemoveFromGroup(Caller, 5); return; }
     Game::AddToGroup(Caller, 5);
     Caller->Select();
     Caller->SetFlag(OF_HIDDEN);
     GameObjectList near(Caller->GetObjectsInRange(500, ACTOR_VEHICLE | ACTOR_PERSON));
     PersonList civil(ROLE_CIVILIAN);
     Person first(civil.GetPerson(0));
     GameObject gone(&Game::GetActor(77));
     if (gone.IsValid()) return;
     Mission::PlayHint(\"Notruf\");
     Caller->SetUserData(near.GetNumObjects() + 10 * civil.GetNumPersons() + 100 * Caller->IsFlagSet(OF_HIDDEN) + 1000 * Caller->IsFlagSet(OF_LOCKED)
      + 10000 * Game::IsInGroup(Caller, 5) + 100000 * (Game::GetActor(first.GetID()).GetRole() == ROLE_CIVILIAN)); } };").unwrap();
  let mut order=|child|{scripts.stage().push(8,INSERT,Action::Execute{command:"Shift".into(),target:0,child});scripts.step(0.1);
   let stage=scripts.stage();(stage.thing(8).unwrap().data,stage.selected.clone(),stage.group(5),stage.messages.clone(),scripts.problems.len())};
  // The ambulance and the walker are within reach, the crew is not; the walker is the one civilian.
  assert_eq!(order(0),(110112,vec![8],vec![8],vec!["Notruf".to_string()],0));
  assert_eq!(order(1),(110112,vec![],vec![],vec!["Notruf".to_string()],0));
 }
 #[test] fn a_mission_is_briefed_from_the_texts(){
  let mut stage=stage();
  stage.strings.extend([("mission01".into(),"Kirche".into()),("id_01".into(),"Einsturz!\\n \\nEin Kran. \\n".into())]);
  stage.brief("MISSION02","ID_02");
  assert_eq!(stage.briefing,None);
  stage.brief("MISSION01","ID_01");
  assert_eq!(stage.briefing,Some(("Kirche".into(),"Einsturz!\n\nEin Kran.".into())));
  // The last mission has a second part with a text of its own, which the player is shown under the same title.
  stage.strings.insert("id_01b".into(),"Flutwelle!".into());
  stage.call(None,"ScriptInterface::ShowBriefing",&[]);
  stage.call(None,"ScriptInterface::SetMission",&[Value::text("ID_01b")]);
  assert_eq!((stage.recap,stage.briefing.clone()),(true,Some(("Kirche".into(),"Flutwelle!".into()))));
 }
 #[test] fn a_map_the_campaign_lists_is_a_mission_whatever_its_script_is_called(){
  let root=std::env::temp_dir().join(format!("openem4-listed-{}",std::process::id()));
  let missions=root.join("Scripts/Game/Mission");
  std::fs::create_dir_all(&missions).unwrap();
  std::fs::create_dir_all(root.join("Specs")).unwrap();
  for name in ["d01","freeplay"]{std::fs::write(missions.join(format!("{name}.script")),"object Plain : MissionScript { Plain() {} };").unwrap();}
  std::fs::write(root.join("Specs/campaign.xml"),"<campaign><mission name=\"X\" index=\"23\" order=\"20\" map=\"mod:Maps/d01.e4m\" script=\"mod:Scripts/Game/Mission/d01.script\"/></campaign>").unwrap();
  let campaign=["d01","freeplay","none"].map(|map|{let (script,campaign)=script_of(&root,map);(campaign,script.is_some())});
  std::fs::remove_dir_all(&root).ok();
  assert_eq!(campaign,[(true,true),(false,true),(false,false)]);
 }
 #[test] fn hints_are_spoken_one_after_the_other_and_instructions_at_once(){
  let root=std::env::temp_dir().join(format!("openem4-hints-{}",std::process::id()));
  let mut wave=Vec::new();
  for part in [&b"RIFF"[..],&16036u32.to_le_bytes(),b"WAVEfmt ",&16u32.to_le_bytes(),&[1,0,1,0],&8000u32.to_le_bytes(),&16000u32.to_le_bytes(),&[2,0,16,0],b"data",&16000u32.to_le_bytes(),&[0;16000]]{wave.extend_from_slice(part);}
  for (folder,name) in [(VOICES[0],"H_A"),(VOICES[0],"H_B"),(VOICES[2],"TUT")]{fs::create_dir_all(root.join(folder)).unwrap();fs::write(root.join(folder).join(format!("{name}.wav")),&wave).unwrap();}
  let mut stage=stage();
  stage.root=Some(root.clone());
  stage.strings.insert("tut".into(),"Do this".into());
  let mut scripts=Scripts::new(stage);
  scripts.add("object Talk : CommandScript {
    void PushActions(GameObject *Caller, Actor *Target, int childID) {
     if (childID == 0) { Mission::PlayHint(\"H_A\"); Mission::PlayHint(\"H_B\"); Mission::PlayHint(\"H_NONE\"); }
     if (childID == 1) Caller->SetUserData(Audio::IsPlaying(ScriptInterface::ShowTutorialInstruction(\"TUT\", -1)));
     if (childID == 2) ScriptInterface::CloseTutorialInstruction(); } };").unwrap();
  let mut order=|child:i64,dt:f32|{scripts.stage().push(5,INSERT,Action::Execute{command:"Talk".into(),target:0,child});scripts.step(dt);
   let stage=scripts.stage();(stage.sounds().map(|(_,sound,_)|sound.file.rsplit('/').next().unwrap().to_string()).collect::<Vec<_>>(),stage.instruction.clone())};
  assert_eq!(order(0,0.1),(vec!["H_A.wav".to_string()],None));
  assert_eq!(order(9,1.1),(vec!["H_B.wav".to_string()],None));
  assert_eq!(order(1,0.1),(vec!["TUT.wav".to_string()],Some("Do this".to_string())));
  assert_eq!(order(2,1.1),(vec![],None));
  assert_eq!((scripts.stage().messages.len(),scripts.stage().thing(5).unwrap().data,scripts.problems.len()),(3,1,0));
  fs::remove_dir_all(&root).unwrap();
 }
 #[test] fn the_supervisor_speaks_from_his_films_when_the_one_before_is_done(){
  let root=std::env::temp_dir().join(format!("openem4-films-{}",std::process::id()));
  // Silence: frames of 36 ms, 64 kbit/s and 32 kHz, 28 of them for a second.
  let frame=[&[0xff,0xfd,0x48,0xc0][..],&[0;284]].concat();
  let film=(0..28).flat_map(|_|[&[0,0,1,0xc0,1,33,0x0f][..],&frame].concat()).collect::<Vec<u8>>();
  fs::create_dir_all(root.join("Lang/de/Supervisor")).unwrap();
  for name in ["OBJ_A","OBJ_B"]{fs::write(root.join(format!("Lang/de/Supervisor/{name}.mpg")),&film).unwrap();}
  let mut stage=stage();
  stage.root=Some(root.clone());
  let mut scripts=Scripts::new(stage);
  let mut now=|names:&[&str],dt:f32|{
   for name in names{scripts.stage().global("Mission::PlayComment",&[Value::text(name)]);}
   scripts.step(dt);
   let stage=scripts.stage();
   (stage.sounds().map(|(_,sound,_)|sound.file.rsplit('/').next().unwrap().to_string()).collect::<Vec<_>>().join(" "),stage.global("Mission::IsCommentPlaying",&[]).unwrap().truth())
  };
  assert_eq!(now(&["OBJ_A","OBJ_B"],0.1),("OBJ_A.mpg".into(),true));
  assert_eq!(now(&[],0.8),("OBJ_A.mpg".into(),true));
  assert_eq!(now(&[],0.2),("OBJ_B.mpg".into(),true));
  assert_eq!(now(&[],1.1),(String::new(),false));
  // One that has no film takes the time to read it.
  assert_eq!((now(&["OBJ_C"],1.9).1,now(&[],0.2).1),(true,false));
  fs::remove_dir_all(&root).unwrap();
 }
 #[test] fn a_film_runs_on_a_texture_until_it_is_stopped(){
  let mut stage=stage();
  let screen=Value::text("mod:screen.dds");
  stage.global("Audio::PlayTextureVideo",&[screen.clone(),Value::text("base:clip.mpg"),Value::Int(1)]);
  assert_eq!(stage.screens["mod:screen.dds"],("base:clip.mpg".into(),true,0.0));
  stage.global("Audio::StopTextureVideo",&[screen]);
  assert!(stage.screens.is_empty());
 }
 #[test] fn sirens_wail_on_the_way_and_who_falls_cries(){
  let root=std::env::temp_dir().join(format!("openem4-cry-{}",std::process::id()));
  for folder in ["Specs","Audio/FX/Vehicles","Audio/FX/voices/man/0","Lang/de/Audio/FX/voices/man/2"]{fs::create_dir_all(root.join(folder)).unwrap();}
  let mut wave=Vec::new();
  for part in [&b"RIFF"[..],&16036u32.to_le_bytes(),b"WAVEfmt ",&16u32.to_le_bytes(),&[1,0,1,0],&8000u32.to_le_bytes(),&16000u32.to_le_bytes(),&[2,0,16,0],b"data",&16000u32.to_le_bytes(),&[0;16000]]{wave.extend_from_slice(part);}
  for file in ["Audio/FX/Vehicles/caterpillar02.wav","Audio/FX/voices/man/0/collapse01.wav","Audio/FX/voices/man/0/injured01.wav","Lang/de/Audio/FX/voices/man/2/yes.wav"]{fs::write(root.join(file),&wave).unwrap();}
  fs::write(root.join("Specs/audioscreams.xml"),"<reason name=\"collapse\"><sample file=\"collapse01.wav\"/></reason><reason name=\"injured\"><sample file=\"injured01.wav\"/></reason>").unwrap();
  fs::write(root.join("Specs/audiocommands.xml"),"<command name=\"MoveTo\"><sample file=\"yes.wav\"/></command>").unwrap();
  let mut stage=stage();
  stage.root=Some(root.clone());
  stage.prototypes.insert("rtw".into(),Prototype{siren:voices::siren(1),..Default::default()});
  stage.prototypes.insert("medic".into(),Prototype{voice:voices::folder(0,2),..Default::default()});
  stage.add(Thing::new(80,"rtw","rtw",VEHICLE,[0.0;3]));
  stage.add(Thing::new(81,"medic","medic",PERSON,[500.0,0.0,0.0]));
  let mut scripts=Scripts::new(stage);
  let heard=|scripts:&mut Scripts|{scripts.step(0.1);scripts.stage().sounds().map(|(_,sound,at)|(sound.file.rsplit('/').next().unwrap().to_string(),at.map(|at|at[0]))).collect::<Vec<_>>()};
  assert!(heard(&mut scripts).is_empty());
  // The medic takes the order in his own voice and cries in the first one, as there is no cry in his.
  scripts.stage().send(81,[900.0,0.0,0.0]);
  assert_eq!(heard(&mut scripts),[("yes.wav".to_string(),None)]);
  scripts.step(1.0);
  let stage=scripts.stage();
  stage.harm(81,FIRE,5000.0,1.0);
  stage.thing_mut(80).unwrap().blue=true;
  stage.push(80,NEW_LIST,Action::Move{to:[9000.0,0.0,0.0],going:false});
  let mut both=heard(&mut scripts);
  both.sort_by(|a,b|a.0.cmp(&b.0));
  assert_eq!(both,[("Emsiren02.wav".to_string(),Some(0.0)),("collapse01.wav".to_string(),Some(500.0))]);
  // It wails too when something else moves it. Without the blue lights it is quiet again, and the medic moans now and then.
  scripts.step(1.0);
  scripts.stage().thing_mut(80).unwrap().actions.clear();
  assert!(heard(&mut scripts).is_empty());
  scripts.stage().place(80,[50.0,0.0,0.0],[1.0,0.0,0.0,0.0,1.0,0.0,0.0,0.0,1.0]);
  assert_eq!(heard(&mut scripts).len(),1);
  scripts.stage().thing_mut(80).unwrap().blue=false;
  assert!(heard(&mut scripts).is_empty());
  // The bulldozer is heard while it moves, and a car is not.
  scripts.stage().prototypes.insert("dozer".into(),Prototype{kind:BULLDOZER,..Default::default()});
  scripts.stage().add(Thing::new(82,"dozer","dozer",VEHICLE,[0.0;3]));
  assert!(heard(&mut scripts).is_empty());
  for id in [80,82]{scripts.stage().place(id,[90.0,0.0,0.0],[1.0,0.0,0.0,0.0,1.0,0.0,0.0,0.0,1.0]);}
  assert_eq!(heard(&mut scripts),[("caterpillar02.wav".to_string(),Some(90.0))]);
  scripts.step(1.5);
  assert!(heard(&mut scripts).is_empty());
  let moans=(0..60).filter(|_|{scripts.step(1.0);scripts.stage().sounds().count()>0}).count();
  assert!((2..=5).contains(&moans),"{moans}");
  fs::remove_dir_all(root).unwrap();
 }
 #[test] fn what_is_put_before_a_walk_holds_it_up_and_no_more(){
  let mut stage=stage();
  stage.add(Thing::new(90,"walker","walker",PERSON,[0.0;3]));
  let mut scripts=Scripts::new(stage);
  let sent=|scripts:&mut Scripts|std::mem::take(&mut scripts.stage().changes).contains(&Change::Sent(90));
  scripts.stage().push(90,NEW_LIST,Action::Move{to:[500.0,0.0,0.0],going:false});
  scripts.step(0.1);
  assert!(sent(&mut scripts)&&scripts.stage().goal(90).is_some());
  scripts.stage().push(90,INSERT,Action::Wait(1.0));
  // The world hears that it stops, and may well say in the meantime that it is there.
  assert!(sent(&mut scripts)&&scripts.stage().goal(90).is_none()&&!scripts.stage().arrived(90));
  scripts.step(0.5);
  assert!(!sent(&mut scripts));
  for _ in 0..3{scripts.step(0.3);}
  assert!(sent(&mut scripts)&&scripts.stage().goal(90).is_some()&&scripts.stage().arrived(90));
 }
 #[test] fn a_script_plays_samples_and_knows_while_they_sound(){
  // One second of silence as a wave file, in a folder that stands for the game.
  let root=std::env::temp_dir().join(format!("openem4-sound-{}",std::process::id()));
  fs::create_dir_all(root.join("Audio")).unwrap();
  let mut wave=Vec::new();
  for part in [&b"RIFF"[..],&16036u32.to_le_bytes(),b"WAVEfmt ",&16u32.to_le_bytes(),&[1,0,1,0],&8000u32.to_le_bytes(),&16000u32.to_le_bytes(),&[2,0,16,0],b"data",&16000u32.to_le_bytes(),&[0;16000]]{wave.extend_from_slice(part);}
  fs::write(root.join("Audio/gong.wav"),wave).unwrap();
  let mut stage=stage();
  stage.root=Some(root.clone());
  stage.add(Thing::new(5,"rtw","",VEHICLE,[100.0,200.0,0.0]));
  let mut scripts=Scripts::new(stage);
  scripts.add("int gong; int siren; int none;
   object Sound : CommandScript {
    void PushActions(GameObject *Caller, Actor *Target, int childID) {
     if (childID == 1) { Audio::StopSample(siren); Caller->SetUserData(Audio::IsPlaying(gong) + 2 * Audio::IsPlaying(siren) + 4 * Audio::IsPlaying(none)); return; }
     gong = Audio::PlaySample(\"mod:Audio/gong.wav\");
     none = Audio::PlaySample3D(\"mod:Audio/none.wav\", Caller->GetPosition());
     siren = Audio::PlaySample3D(\"mod:Audio/gong.wav\", Caller->GetPosition(), true);
     Audio::SetVolume(siren, 50);
     Caller->AttachSound(siren);
     Caller->SetUserData(Audio::IsPlaying(gong) + 2 * Audio::IsPlaying(siren) + 4 * Audio::IsPlaying(none)); } };
   object Doing : CommandScript {
    void PushActions(GameObject *Caller, Actor *Target, int childID) {
     Caller->SetUserData(Caller->GetNumActions() + 10 * Caller->IsMoving() + 20 * Caller->IsCurrentAction(\"EActionFindPath\") + 40 * Caller->IsCurrentAction(\"EActionWait\")); } };").unwrap();
  let order=|scripts:&mut Scripts,child|{scripts.stage().push(5,INSERT,Action::Execute{command:"Sound".into(),target:0,child});scripts.step(0.5);scripts.stage().thing(5).unwrap().data};
  // The gong and the siren sound, the file that is not there does not; the siren is where the vehicle is now.
  assert_eq!(order(&mut scripts,0),3);
  scripts.stage().place(5,[300.0,400.0,0.0],[1.0,0.0,0.0,0.0,1.0,0.0,0.0,0.0,1.0]);
  let heard:Vec<_>=scripts.stage().sounds().map(|(_,sound,at)|(sound.file.clone(),sound.looped,sound.volume,at)).collect();
  assert_eq!(heard,vec![("mod:Audio/gong.wav".to_string(),false,1.0,None),("mod:Audio/gong.wav".to_string(),true,0.5,Some([300.0,400.0,0.0]))]);
  // After its second the gong has run out, and the script stops the siren.
  scripts.step(1.0);
  assert_eq!((scripts.stage().sounds().count(),order(&mut scripts,1),scripts.stage().sounds().count(),scripts.problems.len()),(1,0,0,0));
  fs::remove_dir_all(root).unwrap();
  // A script that keeps a siren going asks whether its vehicle still drives: one that does has a move as its turn.
  let doing=|scripts:&mut Scripts|{scripts.interp.call(&scripts.commands["doing"].object.clone(),"PushActions",vec![handle(5),Value::Void,Value::Int(0)]).unwrap();scripts.stage().thing(5).unwrap().data};
  assert_eq!(doing(&mut scripts),0);
  scripts.stage().send(5,[900.0,0.0,0.0]);
  scripts.stage().push(5,APPEND,Action::Wait(1.0));
  assert_eq!(doing(&mut scripts),22);
  scripts.step(0.1);
  assert_eq!(doing(&mut scripts),32);
  scripts.stage().arrived(5);
  assert_eq!(doing(&mut scripts),41);
 }
 #[test] fn doors_open_for_those_who_board_and_for_scripts(){
  let mut stage=stage();
  stage.add(Thing::new(5,"rtw","p",VEHICLE,[0.0;3]));
  for id in [9,10]{stage.add(Thing::new(id,"fm","",PERSON,[0.0;3]));}
  stage.prototypes.insert("p".into(),Prototype{hinged:[("",DAT_PERSON),("g_1",0)].map(|(name,purpose)|Hinged{name:name.into(),purpose,sounds:Default::default()}).into(),..Default::default()});
  stage.push(9,APPEND,Action::Board(5,true));
  let mut scripts=Scripts::new(stage);
  let state=|scripts:&mut Scripts|{let stage=scripts.stage();(stage.riders(5),stage.door_open(5,"",DAT_PERSON),stage.door_open(5,"G_1",0))};
  // Nobody is in before the door is open; it shuts behind the last one.
  scripts.step(0.5);
  assert_eq!(state(&mut scripts),(vec![],true,false));
  scripts.step(0.5);
  scripts.step(0.5);
  assert_eq!(state(&mut scripts),(vec![9],true,false));
  // The next one finds it open.
  scripts.stage().push(10,APPEND,Action::Board(5,true));
  scripts.step(0.5);
  assert_eq!(state(&mut scripts),(vec![9,10],true,false));
  for _ in 0..5{scripts.step(0.5);}
  assert_eq!(state(&mut scripts),(vec![9,10],false,false));
  // What a script opens stays open until a script shuts it.
  scripts.add("object Open : CommandScript { void PushActions(GameObject *Caller, Actor *Target, int childID) {
    Vehicle v(Caller); v.PlayAnimOpenDoor(\"g_1\", 1.0f, NULL); v.PlayAnimOpenDoor(DAT_PERSON, 1.0f, NULL); } };
   object Shut : CommandScript { void PushActions(GameObject *Caller, Actor *Target, int childID) {
    Vehicle v(Caller); v.PlayAnimCloseDoor(\"G_1\", 1.0f, NULL); } };").unwrap();
  scripts.order(5,"Open");
  for _ in 0..9{scripts.step(0.5);}
  assert_eq!(state(&mut scripts),(vec![9,10],true,true));
  scripts.order(5,"Shut");
  scripts.step(0.5);
  assert_eq!((state(&mut scripts),scripts.problems.len()),((vec![9,10],true,false),0));
 }
 #[test] fn doors_are_heard_as_their_prototype_says_and_shut_with_a_slam_where_it_says_nothing(){
  // A tenth of a second of silence stands for every sample.
  let root=std::env::temp_dir().join(format!("openem4-doors-{}",std::process::id()));
  let folder=root.join("Audio/FX/Vehicles");
  fs::create_dir_all(&folder).unwrap();
  let mut wave=Vec::new();
  for part in [&b"RIFF"[..],&1636u32.to_le_bytes(),b"WAVEfmt ",&16u32.to_le_bytes(),&[1,0,1,0],&8000u32.to_le_bytes(),&16000u32.to_le_bytes(),&[2,0,16,0],b"data",&1600u32.to_le_bytes(),&[0;1600]]{wave.extend_from_slice(part);}
  for name in ["CarDoorClose","tuer_auf","tuer_zu"]{fs::write(folder.join(format!("{name}.wav")),&wave).unwrap();}
  let mut stage=stage();
  stage.root=Some(root.clone());
  let door=|name:&str,purpose,open:&str,shut:&str|Hinged{name:name.into(),purpose,sounds:[open.into(),shut.into()]};
  stage.prototypes.insert("plain".into(),Prototype{hinged:vec![door("",DAT_PERSON,"","")],..Default::default()});
  // The two wings name the same sample, one of them with its folder.
  stage.prototypes.insert("loud".into(),Prototype{hinged:vec![door("",DAT_PERSON,"tuer_auf","tuer_zu"),door("",DAT_PERSON,"mod:Audio/FX/Vehicles/tuer_auf","tuer_zu"),door("g_1",0,"","")],..Default::default()});
  for (id,prototype) in [(5,"plain"),(6,"loud")]{stage.add(Thing::new(id,prototype,prototype,VEHICLE,[id as f64,0.0,0.0]));}
  for (id,vehicle) in [(9,5),(10,6)]{stage.add(Thing::new(id,"fm","",PERSON,[0.0;3]));stage.push(id,APPEND,Action::Board(vehicle,true));}
  let mut scripts=Scripts::new(stage);
  let mut heard=Vec::new();
  let mut listen=|scripts:&mut Scripts,steps|{
   for _ in 0..steps{scripts.step(0.25);heard.extend(scripts.stage().sounds().map(|(_,sound,at)|(sound.file.rsplit('/').next().unwrap().to_string(),at.unwrap()[0])));}
   heard.sort_by(|a,b|a.partial_cmp(b).unwrap());
   std::mem::take(&mut heard)
  };
  assert_eq!(listen(&mut scripts,8),[("tuer_auf.wav".to_string(),6.0)]);
  assert_eq!(listen(&mut scripts,20),[("CarDoorClose.wav".to_string(),5.0),("tuer_zu.wav".to_string(),6.0)]);
  // A door scripts open by its name makes no sound of the engine's.
  scripts.add("object Turn : CommandScript { void PushActions(GameObject *Caller, Actor *Target, int childID) {
    Vehicle v(Caller); v.PlayAnimOpenDoor(\"G_1\", 1.0f, NULL); v.PlayAnimCloseDoor(\"G_1\", 1.0f, NULL); } };").unwrap();
  scripts.order(6,"Turn");
  assert!(listen(&mut scripts,8).is_empty());
  assert!(scripts.stage().thing(6).unwrap().ajar.is_empty());
  fs::remove_dir_all(root).unwrap();
 }
 #[test] fn a_vehicle_tells_its_free_seats_and_where_its_doors_are(){
  let mut stage=stage();
  stage.add(Thing::new(5,"rtw","p",VEHICLE,[100.0,200.0,0.0]));
  for id in [9,10,11]{stage.add(Thing::new(id,"fm","",PERSON,[0.0;3]));stage.thing_mut(id).unwrap().commands.insert("Ride".into());}
  stage.prototypes.insert("p".into(),Prototype{parts:vec![("POS_D1".into(),[10.0,-20.0,0.0])],passengers:2,..Default::default()});
  // The vehicle faces up the map: its +x axis points along y.
  stage.thing_mut(5).unwrap().rotation=[0.0,-1.0,0.0,1.0,0.0,0.0,0.0,0.0,1.0];
  let mut scripts=Scripts::new(stage);
  scripts.add("object Ride : CommandScript {
   void PushActions(GameObject *Caller, Actor *Target, int childID) {
    Vehicle v(Target);
    if (v.GetFreePassengers() == 0 || v.GetEnergy() <= 0.1f * v.GetMaxEnergy() || Caller->GetObjectType() != TYPE_PERSON) return;
    Vector door = v.GetPosition();
    if (v.HasChild(\"POS_D1\")) door = v.GetChildPosition(\"pos_d1\");
    Caller->PushActionMove(ACTION_NEWLIST, door);
    Caller->PushActionEnterCar(ACTION_APPEND, Target); } };
   object Spot : CommandScript {
    void PushActions(GameObject *Caller, Actor *Target, int childID) {
     Vector pos = Caller->GetPosition();
     if (Game::FindFreePosition(Caller, pos, 150)) Caller->SetPosition(pos); } };").unwrap();
  let mut goals=Vec::new();
  for person in [9,10,11] {
   assert!(scripts.aim(person,"Ride",Some(5),[0.0;3]));
   scripts.step(0.1);
   goals.push(scripts.stage().goal(person));
   scripts.stage().arrived(person);
   scripts.step(0.1);
  }
  // The door is turned with the vehicle, and the third person finds no seat.
  let door=Some([120.0,210.0,0.0]);
  assert_eq!((scripts.stage().riders(5),goals,scripts.problems.len()),(vec![9,10],vec![door,door,None],0));
  // Those who get out do not stand in each other, and a script finds room beside both.
  let stage=scripts.stage();
  stage.board(9,5,false);
  stage.board(10,5,false);
  let first=stage.thing(9).unwrap().position;
  stage.thing_mut(11).unwrap().position=first;
  scripts.order(11,"Spot");
  scripts.step(0.1);
  let spots=[9,10,11].map(|id|scripts.stage().thing(id).unwrap().position);
  assert_eq!(first,[190.0,240.0,0.0]);
  assert!([(0,1),(0,2),(1,2)].iter().all(|&(a,b)|(spots[a][0]-spots[b][0]).hypot(spots[a][1]-spots[b][1])>=36.0),"{spots:?}");
  // Nobody finds room in a vehicle: this one is long along y, as it is turned, and the nearest way out is past its side.
  let stage=scripts.stage();
  let prototype=stage.thing(5).unwrap().prototype.clone();
  stage.extents.insert(prototype,Some([-200.0,-40.0,200.0,40.0]));
  let middle=stage.thing(5).unwrap().position;
  stage.thing_mut(11).unwrap().position=[middle[0]+500.0,middle[1],middle[2]];
  let apart=stage.method(11,"GetBoundingRadiusDistXYToObject",&[handle(5)]).unwrap().float();
  assert!((apart-(500.0-200.0f64.hypot(40.0)-BODY)).abs()<0.01,"{apart}");
  let spot=stage.free_spot(11,middle,150.0).unwrap();
  assert_eq!(((spot[0]-middle[0]).abs().round(),(spot[1]-middle[1]).round(),stage.free_spot(11,middle,50.0)),(57.0,57.0,None));
 }
 #[test] fn the_mission_sees_every_frame_what_is_selected(){
  let mut stage=stage();
  stage.add(Thing::new(9,"rtw","",VEHICLE,[0.0;3]));
  let mut scripts=Scripts::new(stage);
  scripts.mission=Some(scripts.add("int frame = 0; object Mission : MissionScript { void Update() { frame++;
   GameObjectList gl = Game::GetSelectedGameObjects();
   if (gl.GetNumObjects() == 1 && gl.GetObject(0)->IsCommandable() && gl.GetObject(0)->GetUserData() != frame) {
    gl.GetObject(0)->SetUserData(frame); gl.GetObject(0)->EnableCommand(\"moveTo\", false);
    System::Log(\"%s %d %d %d\", gl.GetObject(0)->GetName(), frame, Game::GetGameObjects(TYPE_VEHICLE).GetNumObjects(),
     gl.GetObject(0)->IsCommandEnabled(\"moveTo\") + 2 * Game::HasNamePrefix(\"gate_1\", \"gate_\"));
   } } };").unwrap());
  scripts.update();
  scripts.stage().selected=vec![9,404];
  scripts.update();
  scripts.step(0.5);
  scripts.update();
  assert_eq!(scripts.stage().log,["rtw 2 1 2","rtw 3 1 2"]);
  assert_eq!((scripts.stage().thing(9).unwrap().data,scripts.problems.len()),(3,0));
 }
 #[test] fn a_command_without_an_icon_shows_if_a_picture_has_its_name(){
  let root=std::env::temp_dir().join(format!("openem4_scripts_icons_{}",std::process::id()));
  fs::create_dir_all(root.join("UI/Game/Icons/Commands")).unwrap();
  fs::write(root.join("UI/Game/Icons/Commands/halt_normal.dds"),b"").unwrap();
  let mut stage=stage();
  stage.root=Some(root.clone());
  let mut car=Thing::new(9,"rtw","",VEHICLE,[0.0;3]);
  car.commands.extend(["Halt".to_string(),"HasHose".to_string()]);
  stage.add(car);
  let mut scripts=Scripts::new(stage);
  scripts.add("object Halt : CommandScript { Halt() { SetRestrictions(RESTRICT_SELFEXECUTE); } }; object HasHose : CommandScript { HasHose() {} };").unwrap();
  assert_eq!(scripts.offers(9),[("Halt".to_string(),true)]);
  assert!(scripts.picture("HALT").is_some_and(|file|file.is_file())&&scripts.picture("HasHose").is_none());
  let _=fs::remove_dir_all(root);
 }
 #[test] fn a_script_tells_the_player_something_and_switches_blue_lights(){
  let mut stage=stage();
  stage.add(Thing::new(9,"rtw","",VEHICLE,[0.0;3]));
  let mut scripts=Scripts::new(stage);
  scripts.mission=Some(scripts.add("object Mission : MissionScript { void Update() {
   Vehicle v = Game::GetGameObjects(TYPE_VEHICLE).GetObject(0);
   if (!v.IsBlueLightEnabled()) { v.EnableBlueLights(true); Game::ShowHelpTextWindow(\"Status 3\"); }
  } };").unwrap());
  scripts.update();
  scripts.update();
  let stage=scripts.stage();
  assert_eq!((stage.hint.clone().map(|hint|hint.0),stage.thing(9).unwrap().blue,stage.changes.clone()),(Some("Status 3".to_string()),true,vec![Change::Child(9)]));
 }
 #[test] fn a_vehicle_is_of_the_type_its_prototype_names(){
  let root=std::env::temp_dir().join(format!("openem4-types-{}",std::process::id()));
  fs::create_dir_all(root.join("Prototypes")).unwrap();
  let field:Vec<u8>=8u32.to_le_bytes().into_iter().chain("TaskType".encode_utf16().flat_map(u16::to_le_bytes))
   .chain(1u32.to_le_bytes()).chain(24u32.to_le_bytes())
   .chain(7u32.to_le_bytes()).chain("command".encode_utf16().flat_map(u16::to_le_bytes)).chain([0;4]).chain(1u32.to_le_bytes())
   .chain(4u32.to_le_bytes()).chain("name".encode_utf16().flat_map(u16::to_le_bytes))
   .chain(4u32.to_le_bytes()).chain(6u32.to_le_bytes()).chain("MoveTo".encode_utf16().flat_map(u16::to_le_bytes)).collect();
  fs::write(root.join("Prototypes/rtw.e4p"),field).unwrap();
  let mut stage=stage();
  stage.root=Some(root.clone());
  stage.add(Thing::new(9,"rtw","mod:Prototypes/rtw.e4p",VEHICLE,[0.0;3]));
  stage.add(Thing::new(10,"car","mod:Prototypes/none.e4p",VEHICLE,[0.0;3]));
  let mut scripts=Scripts::new(stage);
  scripts.mission=Some(scripts.add("bool OnLoad() { VehicleList rtw(\"rtw\"); VehicleList car(\"car\");
   System::Log(\"%d %d %d\", rtw.GetVehicle(0)->GetVehicleType() == VT_AMBULANCE_RTW, car.GetVehicle(0)->GetVehicleType() == VT_NOSQUAD,
    car.GetVehicle(0)->GetVehicleType() == VT_AMBULANCE_RTW);
   System::Log(\"%d %d\", rtw.GetVehicle(0)->HasCommand(\"MoveTo\"), car.GetVehicle(0)->HasCommand(\"MoveTo\")); return true; }").unwrap());
  scripts.start();
  fs::remove_dir_all(&root).unwrap();
  assert_eq!(scripts.stage().log,["1 1 0","1 0"]);
 }
 #[test] fn texts_are_read_from_language_files(){
  // AUBPlus asks for `FHINT_9` and has the text as `FHint_9`.
  assert_eq!(stage().strings["q"],"a & b");
  assert_eq!(Thing::new(1,"","Prototypes\\Vehicles\\x.y.E4P",8,[0.0;3]).prototype_name(),"x.y");
 }
}
