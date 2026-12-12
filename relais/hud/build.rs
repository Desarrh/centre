// Nom et marqueur CLI de l'ancienne appli : les appelants détectent ce marqueur.
fn main() {
    println!("cargo:rerun-if-changed=../../assets/relais-hud.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../../assets/relais-hud.ico")
            .set("FileDescription", "Hud (Control)")
            .set("HudCli", "basculer,afficher,masquer,quitter")
            .set("ProductName", "Control")
            .set("OriginalFilename", "Hud.exe")
            .set("CompanyName", "Desarrh")
            .set("LegalCopyright", "GPL-3.0-or-later");
        if let Err(e) = res.compile() {
            println!("cargo:warning=icône non intégrée : {e}");
        }
    }
}
