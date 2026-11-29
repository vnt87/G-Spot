//! Tauri commands for the in-app file browser. A gamepad can't drive the system
//! file dialog, so the frontend renders its own picker from these two commands.
//! The listing logic (and its tests) lives in the shared `gspot-browse` crate.

use gspot_browse::{Listing, Place, checked_path, list_dir, places};

#[tauri::command]
pub async fn browse_places() -> Result<Vec<Place>, String> {
    tauri::async_runtime::spawn_blocking(places)
        .await
        .map_err(|error| format!("Couldn't list places. {error}"))
}

#[tauri::command]
pub async fn browse_directory(
    path: String,
    files: bool,
    extensions: Vec<String>,
) -> Result<Listing, String> {
    let path = checked_path(&path)?;
    tauri::async_runtime::spawn_blocking(move || list_dir(&path, files, &extensions))
        .await
        .map_err(|error| format!("Couldn't open that folder. {error}"))?
}
