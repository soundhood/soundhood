//! The Tauri host: thin commands over `soundhood_core::api::Core`, plus what only a host can do
//! (app folders, events, spawning the desktop yt-dlp). Every write to a user file (audio files,
//! `_Playlists/**/*.m3u8` and playlist covers) goes through the core's one write path; nothing here writes one itself.
//! The command names and argument shapes are the binding "Host IPC" contract in `core/CONTRACT.md`.

mod clean;
mod covers;
mod details;
mod dev;
mod download;
mod enrich;
mod ffmpeg;
mod files;
mod library;
mod paths;
#[cfg(desktop)]
mod sidecar;
mod state;
mod titles;
mod vpn;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
  tauri::Builder::default()
    .plugin(tauri_plugin_dialog::init())
    .plugin(tauri_plugin_shell::init())
    .plugin(tauri_plugin_store::Builder::default().build())
    .plugin(tauri_plugin_soundhood_ytdl::init())
    .manage(state::Cores::default())
    .manage(details::Details::default())
    .manage(clean::Cleaning::default())
    .manage(enrich::Enriching::default())
    .manage(ffmpeg::Fetching::default())
    .setup(|app| {
      enrich::setup(app.handle());
      Ok(())
    })
    .invoke_handler(tauri::generate_handler![
      library::scan_music_folder,
      details::list_tracks,
      download::ytdlp_download_audio,
      download::downloader_path,
      ffmpeg::ffmpeg_state,
      ffmpeg::ffmpeg_fetch,
      ffmpeg::ffmpeg_fetch_stop,
      vpn::vpn_state,
      library::move_track,
      library::delete_track,
      library::write_tags,
      library::list_playlists,
      library::playlist_add,
      library::playlist_remove,
      library::playlist_create,
      library::playlist_delete,
      library::playlists_from_folders,
      covers::playlist_cover,
      covers::playlist_cover_set,
      covers::playlist_cover_mix,
      library::last_change,
      library::undo_last,
      library::undo_batch,
      library::rebuild_index,
      clean::clean_scan,
      clean::clean_run,
      clean::clean_stop,
      clean::clean_last,
      titles::download_titles,
      enrich::enrich_state,
      enrich::enrich_look,
      enrich::enrich_look_stop,
      enrich::enrich_start,
      enrich::enrich_stop,
      enrich::enrich_stop_writing,
      enrich::enrich_dismiss,
      enrich::enrich_apply,
      enrich::enrich_new,
      enrich::one::enrich_lyrics_known,
      enrich::one::enrich_lyrics,
      files::platform,
      files::read_file_bytes,
      files::cover_art,
      files::lyrics,
      files::queue_read,
      files::queue_write,
      dev::dev_fixture_root,
      dev::self_test,
      dev::diagnostics
    ])
    .run(tauri::generate_context!())
    .expect("error while running tauri application");
}
