use openem4::menu::First;
use std::{env, path::PathBuf};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    env_logger::init();
    openem4::menu::keep_crashes();
    let args: Vec<String> = env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("openEM4 v0.1.0-dev\n  --help                 Show this message\n  --game <folder>        Take the game from there in the menu that opens without --map\n  --map <file.e4m>       Open a map from Data/Maps or Mods/<name>/Maps\n  --camera x,y,distance,yaw,pitch   Start view for --map (angles in degrees)\n  --call <name,name>     Start --map with these vehicles in service, e.g. --call rtw,nef\n  --no-scripts           Start --map without the scripts of the game and of the mod\n  --no-intro             Open the menu without the film before it\n  --credits              Open the menu with who made the game\n  --through              Open --map from the menu, which shows how far it is, as it does without other options\n  --volume <0 to 1>      How loud openEM4 is as a whole, 0 is silent\n  --music <0 to 1>       How loud the music is in that, 0.5 if not given\n  --load                 Take up the last saved game of --map\n  --challenge            Play a map of the free play as the challenge, which gets harder and can be lost\n  --cargo <name,name>    Start a mission with a transport plane that brings these, without the page where it is loaded\n  --load-file <file.save> Take up this saved game of --map\n  --host <port>          Let others join the game of --map on this port\n  --players <2 to 4>     How many may play in it, 4 if not given\n  --title <name>         What others read of it in their list, the player's name if not given\n  --serve                Have the game of --map run for others without showing it, on port 24004 unless --host says otherwise\n  --join <address>       Join the game somebody has running on --map, with --name <name>\n  --edit                 Change the objects of --map and save it as a map of your own\n  --background           Open --map without taking the focus from the window in use\n  --nav-image <file.png> Save the obstacle grid of the map as an image\n  --scan <directory>     Output installation and mod inventory as JSON\n  --headless             Do not create a GPU window (requires --scan)\n\nEsc has the game wait, F5 saves it and F9 loads what was saved.\nMap controls: WASD or arrows move, mouse wheel zooms, dragging with the right mouse button or Q/E turns.\nCall vehicles from the list, left click selects one of them, right click sends it to that spot.\nKeys 1 to 3 send it to the incident of that number, H sends it home, space shows it. A vehicle works on an incident while it stands inside the red ring.");
        return Ok(());
    }
    let value = |flag: &str| args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1));
    let share = |flag: &str, usual: f32| match value(flag) {
        Some(text) => text.parse::<f32>().ok().filter(|v| (0.0..=1.0).contains(v)).ok_or(format!("{flag} needs a number from 0 to 1")),
        None => Ok(usual),
    };
    let kept = openem4::settings::Settings::load();
    let settings = openem4::settings::Settings { volume: share("--volume", kept.volume)?, music: share("--music", kept.music)?, ..kept };
    if let Some(map) = value("--map") {
        let camera = match value("--camera") {
            Some(text) => {
                let parts: Vec<f32> = text.split(',').filter_map(|p| p.trim().parse().ok()).collect();
                Some(<[f32; 5]>::try_from(parts).map_err(|_| "--camera needs five numbers: x,y,distance,yaw,pitch")?)
            }
            None => None,
        };
        let nav_image = value("--nav-image").map(PathBuf::from);
        let call = value("--call").map(|names| names.split(',').map(str::to_string).collect()).unwrap_or_default();
        let load = value("--load-file").map(PathBuf::from).or_else(|| args.iter().any(|a| a == "--load").then(|| openem4::menu::games(&PathBuf::from(map)).into_iter().next()).flatten().map(|kept| kept.file));
        let serve = args.iter().any(|a| a == "--serve");
        let host = match value("--host") {
            Some(port) => Some(port.parse::<u16>().map_err(|_| "--host needs the number of a port, such as 24004")?),
            None => serve.then_some(openem4::coop::PORT),
        };
        let players = value("--players").and_then(|count| count.parse().ok()).unwrap_or(4);
        let title = value("--title").cloned().unwrap_or_default();
        let scripts = !args.iter().any(|a| a == "--no-scripts");
        let word = env::var(openem4::coop::PASSWORD).unwrap_or_default();
        let background = args.iter().any(|a| a == "--background");
        let name = value("--name").cloned().unwrap_or_default();
        let held = value("--held").map(|port| port.parse::<u16>().map_err(|_| "--held needs the number of a port")).transpose()?;
        let join = match value("--join").map(|host| openem4::coop::Joined::join(host, &name, &word, &PathBuf::from(map))).transpose() {
            Ok(join) => join,
            Err(why) => {
                eprintln!("the game cannot be joined: {why}");
                if let Some(port) = held {
                    return Ok(openem4::curtain::Held::new(port)?.refuse(&why)?);
                }
                return openem4::menu::run(value("--game").map(PathBuf::from), settings, background, Some(why), First::Page);
            }
        };
        let edit = args.iter().any(|a| a == "--edit");
        let cargo = value("--cargo").map(|names| names.split(',').map(str::to_string).collect());
        // The menu shows how far the map is, and there the player loads the transport plane first.
        // What the menu does not hand on, or what wants no menu, opens the map by itself.
        let alone = ["--camera", "--call", "--nav-image", "--host", "--join", "--serve", "--edit", "--held", "--cargo", "--challenge", "--background"];
        if args.iter().any(|a| a == "--through") || !args.iter().any(|a| alone.contains(&a.as_str())) {
            return openem4::menu::run(value("--game").map(PathBuf::from), settings, background, None, First::Map(&PathBuf::from(map), load.as_deref()));
        }
        if scripts && !edit && cargo.is_none() && held.is_none() && load.is_none() && host.is_none() && join.is_none() && openem4::airlift::Freight::of(&PathBuf::from(map)).is_some() {
            return openem4::menu::run(value("--game").map(PathBuf::from), settings, background, None, First::Map(&PathBuf::from(map), None));
        }
        return openem4::world::run(&PathBuf::from(map), openem4::world::Options { camera, nav_image, call, scripts, settings, load, background, challenge: args.iter().any(|a| a == "--challenge"),
            held, host, players, title, serve, cargo, edit, word, join });
    }
    if let Some(index) = args.iter().position(|a| a == "--scan") {
        let path = args.get(index + 1).ok_or("--scan requires a directory argument")?;
        let report = em4_vfs::scan_installation(&PathBuf::from(path));
        println!("{}", serde_json::to_string_pretty(&report)?);
        if args.iter().any(|a| a == "--headless") { return Ok(()); }
    } else if args.iter().any(|a| a == "--headless") {
        return Err("--headless requires --scan <directory>".into());
    }
    let has = |flag: &str| args.iter().any(|a| a == flag);
    let first = if has("--credits") { First::Credits } else if has("--no-intro") { First::Page } else { First::Intro };
    openem4::menu::run(value("--game").map(PathBuf::from), settings, args.iter().any(|a| a == "--background"), None, first)
}
