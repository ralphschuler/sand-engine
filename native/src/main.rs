use std::ffi::OsString;
use std::io;
use std::path::Path;

fn run_mod_event(mut args: impl Iterator<Item = OsString>) -> io::Result<()> {
    let bad = || {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "usage: sand-host --mod-event MOD_DIR EVENT [JSON_OBJECT]",
        )
    };
    let root = args.next().ok_or_else(bad)?;
    let event = args
        .next()
        .and_then(|v| v.into_string().ok())
        .ok_or_else(bad)?;
    let input = match args.next() {
        Some(arg) => {
            let text = arg.into_string().map_err(|_| bad())?;
            if text.len() > 16 * 1024 {
                return Err(bad());
            }
            let value: serde_json::Value = serde_json::from_str(&text)?;
            if !value.is_object() || args.next().is_some() {
                return Err(bad());
            }
            value
        }
        None => serde_json::json!({}),
    };
    let module = sand_host::script_mod::ScriptMod::load(Path::new(&root))?;
    let writes = module.dispatch(&event, input)?;
    println!("{}", serde_json::to_string_pretty(&writes)?);
    Ok(())
}

fn main() {
    let mut args = std::env::args_os().skip(1);
    let first = args.next();
    if first.as_deref().is_some_and(|arg| arg == "--version") {
        println!("sand-host {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    let outcome = if first.as_deref().is_some_and(|arg| arg == "--mod-window") {
        match (args.next(), args.next(), args.next(), args.next()) {
            (Some(root), None, None, None) => sand_host::script_scene::window(Path::new(&root)),
            (Some(root), Some(flag), Some(core), None) if flag == "--core" => {
                sand_host::script_scene::window_with_core(Path::new(&root), Some(Path::new(&core)))
            }
            _ => Err("usage: sand-host --mod-window MOD_DIR [--core CORE_DIR]".into()),
        }
    } else if first.as_deref().is_some_and(|arg| arg == "--mod-event") {
        run_mod_event(args).map_err(|error| -> Box<dyn std::error::Error> { Box::new(error) })
    } else {
        sand_host::run()
    };
    if let Err(err) = outcome {
        eprintln!("Sand Host – {err}");
        std::process::exit(1)
    }
}
