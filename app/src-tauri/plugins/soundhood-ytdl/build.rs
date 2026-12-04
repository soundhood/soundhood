// register_listener / remove_listener: the webview subscribes to the plugin's events ("progress", "sync", "media") through them
const COMMANDS: &[&str] = &["download", "cancel", "ytdlp_version", "ytdlp_update", "netcheck", "proton_status", "proton_login", "proton_check", "proton_check_stop", "proton_logout", "playback", "pick_folder", "leave_app", "register_listener", "remove_listener"];

fn main() {
  tauri_plugin::Builder::new(COMMANDS)
    .android_path("android")
    .build();
}
