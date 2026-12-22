//! Embeds the icon and version block into the executable.

fn main() {
    println!("cargo:rerun-if-changed=assets/app.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon_with_id("assets/app.ico", "1");
        res.set("ProductName", "TelRus Drive");
        res.set("FileDescription", "TelRus Drive");
        if let Err(error) = res.compile() {
            // The program works without a resource block, but a release without an icon
            // must never go unnoticed.
            panic!("could not embed Windows resources: {error}");
        }
    }
}
