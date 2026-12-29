//! On Windows, links the icon and version information into mathgui.exe as resources, which
//! Explorer, the Start menu, the taskbar and the installer's shortcuts show.

fn main() {
    println!("cargo::rerun-if-changed=assets/mathgui.ico");
    println!("cargo::rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut resource = winresource::WindowsResource::new();
    resource
        .set_icon("assets/mathgui.ico")
        .set("ProductName", "MathGUI")
        .set("FileDescription", "MathGUI")
        .set("LegalCopyright", "© MathGUI developers");
    if let Err(error) = resource.compile() {
        let message = format!("cannot link the icon and version into mathgui.exe: {error}");
        // Only a release needs them: a check from another system may lack a resource compiler.
        if std::env::var("PROFILE").as_deref() == Ok("release") {
            panic!("{message}");
        }
        println!("cargo::warning={message}");
    }
}
