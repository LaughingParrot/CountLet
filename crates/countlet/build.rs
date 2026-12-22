fn main() {
    slint_build::compile("ui/app.slint").expect("the interface files must compile");
    println!("cargo::rerun-if-changed=assets/countlet.ico");
    let mut res = winresource::WindowsResource::new();
    res.set_icon("assets/countlet.ico").set("ProductName", "Countlet").set("FileDescription", "Countlet");
    res.compile().expect("the Windows SDK is needed to add the icon");
}
