// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    if std::env::args().nth(1).as_deref() == Some(dealscout_lib::ownership::FLAG) {
        std::process::exit(dealscout_lib::ownership::run_child());
    }
    dealscout_lib::run()
}
