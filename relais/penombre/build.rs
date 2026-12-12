// Nom et marqueur CLI de l'ancienne appli : les appelants détectent ce marqueur.
fn main() {
    println!("cargo:rerun-if-changed=../../assets/relais-penombre.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../../assets/relais-penombre.ico")
            .set("FileDescription", "Penombre (Control)")
            .set("PenombreCli", "niveau urgence pause noir etat")
            .set("ProductName", "Control")
            .set("OriginalFilename", "Penombre.exe")
            .set("CompanyName", "Desarrh")
            .set("LegalCopyright", "GPL-3.0-or-later");
        if let Err(e) = res.compile() {
            println!("cargo:warning=icône non intégrée : {e}");
        }
    }
}
