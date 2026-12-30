mod app;
mod aria;
mod checkpoint;
mod engine;
mod platform;
mod probe;
mod process;
mod settings;
mod verification;

fn main() {
    if let Err(error) = app::run() {
        eprintln!("potik: {error}");
        std::process::exit(1);
    }
}
