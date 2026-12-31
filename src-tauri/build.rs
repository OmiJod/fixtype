fn main() {
    // Listing the commands makes each page need permission for the ones it uses.
    let commands = tauri_build::AppManifest::new().commands(&[
        "popup_state",
        "rewrite",
        "replace_with",
        "copy_result",
        "fit_popup",
        "close_popup",
        "open_settings",
        "load_settings",
        "test_connection",
        "save_settings",
        "open_key_page",
    ]);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(commands))
        .expect("the Tauri build step failed");
}
