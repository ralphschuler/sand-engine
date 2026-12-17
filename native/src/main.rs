fn main() {
    if std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == "--version")
    {
        println!("sand-host {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if let Err(err) = sand_host::run() {
        eprintln!("Sand Host – {err}");
        std::process::exit(1)
    }
}
