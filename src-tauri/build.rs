fn main() {
    // Every app command is declared here: Tauri then generates an `allow-<command>` permission
    // that must be granted explicitly in capabilities/. A command that is not listed, or not
    // granted, is refused.
    const COMMANDS: &[&str] = &[
        "multi_status",
        "multi_retry",
        "accounts_list",
        "account_add_cookie",
        "account_add_login",
        "account_revalidate",
        "account_update",
        "accounts_reorder",
        "account_remove",
        "vault_status",
        "link_resolve",
        "launch",
        "client_check",
        "instances_list",
        "instance_close",
        "instance_set_eco",
        "settings_get",
        "settings_set",
        "app_quit",
    ];

    tauri_build::try_build(
        tauri_build::Attributes::new()
            .app_manifest(tauri_build::AppManifest::new().commands(COMMANDS)),
    )
    .expect("tauri-build failed");
}
