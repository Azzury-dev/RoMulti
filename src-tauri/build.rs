fn main() {
    // Chaque commande de l'app est déclarée ici : Tauri génère alors une
    // permission `allow-<commande>` qu'il faut accorder explicitement dans
    // capabilities/. Une commande non listée ou non accordée est refusée.
    const COMMANDS: &[&str] = &[
        "multi_status",
        "multi_retry",
        "accounts_list",
        "account_add_cookie",
        "account_revalidate",
        "account_remove",
        "vault_status",
        "link_resolve",
        "launch",
    ];

    tauri_build::try_build(
        tauri_build::Attributes::new()
            .app_manifest(tauri_build::AppManifest::new().commands(COMMANDS)),
    )
    .expect("échec de tauri-build");
}
