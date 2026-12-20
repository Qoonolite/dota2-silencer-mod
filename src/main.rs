#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        if let Err(e) = silencer::gui::run() {
            eprintln!("Ошибка запуска GUI: {e}");
            std::process::exit(1);
        }
        return;
    }
    let code = silencer::cli::run(&args);
    std::process::exit(code);
}
