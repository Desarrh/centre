// Icône, nom et marqueur CLI dans l'exe.
fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico")
            .set("FileDescription", "Centre")
            .set("CentreCli", "scene urgence micro hud onglet niveau sortie volume muet mode alimentation veille anti-veille etat")
            .set("ProductName", "Centre")
            .set("InternalName", "centre")
            .set("OriginalFilename", "Centre.exe")
            .set("CompanyName", "Desarrh")
            .set("LegalCopyright", "GPL-3.0-or-later");
        if let Err(e) = res.compile() {
            println!("cargo:warning=icône non intégrée : {e}");
        }
    }
}
