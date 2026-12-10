fn main() {
    if let Err(error) = app::demo::run() {
        eprintln!("Error: {error}");
        std::process::exit(1);
    }
}
