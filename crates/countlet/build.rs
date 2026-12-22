fn main() {
    slint_build::compile("ui/app.slint").expect("the interface files must compile");
    println!("cargo::rerun-if-changed=assets/countlet.ico");
    let mut res = winresource::WindowsResource::new();
    res.set_icon("assets/countlet.ico").set("ProductName", "Countlet").set("FileDescription", "Countlet");
    res.compile().expect("the Windows SDK is needed to add the icon");
    // Windows' own SQLite is loaded only when usage tracking first needs it.
    println!("cargo::rustc-link-arg=/DELAYLOAD:winsqlite3.dll");
    println!("cargo::rustc-link-arg=delayimp.lib");
}
