fn main() {
    // Embed the application icon into the executable (Windows only). The icon is
    // shared with the Tauri app, so both builds look the same in the taskbar.
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=app.rc");
        println!("cargo:rerun-if-changed=../src-tauri/icons/icon.ico");
        let _ = embed_resource::compile("app.rc", embed_resource::NONE);
    }
}
