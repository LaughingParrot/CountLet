fn main() {
    slint_build::compile("ui/app.slint").expect("the interface files must compile");
    println!("cargo::rerun-if-changed=assets/countlet.ico");
    let mut res = winresource::WindowsResource::new();
    res.set_icon("assets/countlet.ico").set("ProductName", "CountLet").set("FileDescription", "CountLet").set("LegalCopyright", "© 2026 Rushil Dharwal");
    res.compile().expect("the Windows SDK is needed to add the icon");
    // Windows' own SQLite is loaded only when usage tracking first needs it.
    println!("cargo::rustc-link-arg-bins=/DELAYLOAD:winsqlite3.dll");
    // This one brings another library with it that Windows would look for beside CountLet first.
    // Loaded later, both come under the rule that `main` sets.
    println!("cargo::rustc-link-arg-bins=/DELAYLOAD:wtsapi32.dll");
    // The media library is missing in some editions of Windows, where CountLet must start too. The others are seldom needed.
    for library in ["mfplat.dll", "mfreadwrite.dll", "magnification.dll"] {
        println!("cargo::rustc-link-arg-bins=/DELAYLOAD:{library}");
    }
    println!("cargo::rustc-link-arg-bins=delayimp.lib");
    // Windows' libraries come only from Windows' own folder, never from a file that lies beside CountLet.
    println!("cargo::rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
}
