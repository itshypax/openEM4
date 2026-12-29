use std::{env, path::PathBuf, sync::Arc};
use winit::{event::{Event, WindowEvent}, event_loop::{ControlFlow, EventLoop}, window::WindowBuilder};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    env_logger::init();
    let args: Vec<String> = env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("openEM4 v0.1.0-dev\n  --help                 Show this message\n  --map <file.e4m>       Open a map from Data/Maps or Mods/<name>/Maps\n  --camera x,y,distance,yaw,pitch   Start view for --map (angles in degrees)\n  --call <name,name>     Start --map with these vehicles in service, e.g. --call rtw,nef\n  --no-scripts           Start --map without the scripts of the game and of the mod\n  --volume <0 to 1>      How loud --map is as a whole, 0 is silent\n  --music <0 to 1>       How loud the music is in that, 0.5 if not given\n  --background           Open --map without taking the focus from the window in use\n  --nav-image <file.png> Save the obstacle grid of the map as an image\n  --scan <directory>     Output installation and mod inventory as JSON\n  --headless             Do not create a GPU window (requires --scan)\n\nMap controls: WASD or arrows move, mouse wheel zooms, dragging with the right mouse button or Q/E turns.\nCall vehicles from the list, left click selects one of them, right click sends it to that spot.\nKeys 1 to 3 send it to the incident of that number, H sends it home, space shows it. A vehicle works on an incident while it stands inside the red ring.");
        return Ok(());
    }
    let value = |flag: &str| args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1));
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
        let scripts = !args.iter().any(|a| a == "--no-scripts");
        let share = |flag: &str, usual: f32| match value(flag) {
            Some(text) => text.parse::<f32>().ok().filter(|v| (0.0..=1.0).contains(v)).ok_or(format!("{flag} needs a number from 0 to 1")),
            None => Ok(usual),
        };
        let (volume, music) = (share("--volume", 1.0)?, share("--music", 0.5)?);
        return openem4::world::run(&PathBuf::from(map), openem4::world::Options { camera, nav_image, call, scripts, volume, music, background: args.iter().any(|a| a == "--background") });
    }
    if let Some(index) = args.iter().position(|a| a == "--scan") {
        let path = args.get(index + 1).ok_or("--scan requires a directory argument")?;
        let report = em4_vfs::scan_installation(&PathBuf::from(path));
        println!("{}", serde_json::to_string_pretty(&report)?);
        if args.iter().any(|a| a == "--headless") { return Ok(()); }
    } else if args.iter().any(|a| a == "--headless") {
        return Err("--headless requires --scan <directory>".into());
    }
    let event_loop = EventLoop::new()?;
    let window = Arc::new(WindowBuilder::new().with_title("openEM4 - v0.1.0-dev | Renderer Diagnostic")
        .with_inner_size(winit::dpi::LogicalSize::new(1200.0, 720.0)).build(&event_loop)?);
    let mut renderer = pollster::block_on(em4_render::Renderer::new(window.clone()))
        .map_err(|e| format!("Renderer initialization failed: {e}"))?;
    event_loop.set_control_flow(ControlFlow::Poll);
    event_loop.run(move |event, target| {
        match event {
            Event::WindowEvent { window_id, event } if window_id == window.id() => match event {
                WindowEvent::CloseRequested => target.exit(),
                WindowEvent::Resized(size) => renderer.resize(size.width, size.height),
                WindowEvent::RedrawRequested => match renderer.render() {
                    Ok(()) => {},
                    Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                        let s = window.inner_size(); renderer.resize(s.width, s.height);
                    }
                    Err(wgpu::SurfaceError::OutOfMemory) => target.exit(),
                    Err(wgpu::SurfaceError::Timeout) => log::warn!("GPU surface timeout"),
                },
                _ => {},
            },
            Event::AboutToWait => window.request_redraw(),
            _ => {},
        }
    })?;
    Ok(())
}
