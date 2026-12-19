#[allow(dead_code)]
mod db;
#[allow(dead_code)]
mod error;
pub mod ownership;
#[allow(dead_code)]
mod ratelimit;
#[allow(dead_code)]
mod secrets;
#[allow(dead_code)]
mod sources;

// Learn more about Tauri commands at https://tauri.app/develop/calling-rust/
#[tauri::command]
fn greet(name: &str) -> String {
    format!("Hello, {}! You've been greeted from Rust!", name)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![greet])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
