// En release, pas de fenêtre console derrière l'app (sous-système GUI Windows).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    romulti_lib::run();
}
