fn main() {
    if let Err(err) = sand_host::run() {
        eprintln!("Sand Host – {err}");
        std::process::exit(1)
    }
}
