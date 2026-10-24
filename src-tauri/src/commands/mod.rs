//! Commandes Tauri : couche fine entre le frontend et les modules métier.
//! Chaque commande doit aussi être déclarée dans `build.rs` et accordée dans `capabilities/`.

pub mod accounts;
pub mod launch;
pub mod multi;
