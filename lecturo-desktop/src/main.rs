fn main() {
    if let Err(error) = lecturo_desktop::ui::run() {
        eprintln!("lecturo-desktop: {error:#}");
        std::process::exit(1);
    }
}
