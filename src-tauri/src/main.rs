// In release builds, no console window behind the app (Windows GUI subsystem).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    romulti_lib::run();
}
