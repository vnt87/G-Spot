//! Manual check: shows the toast for its full duration, then exits.
//! `cargo run --example toast -- "optional text"`

#[cfg(windows)]
fn main() {
    let text = std::env::args().nth(1).unwrap_or_else(|| "G-Spot Cursor is Active".to_string());
    gspot_padmouse::show_toast(&text);
    std::thread::sleep(std::time::Duration::from_millis(3600));
}

#[cfg(not(windows))]
fn main() {}
