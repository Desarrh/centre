//! Aides des tests : un dossier de réglages temporaire, jamais celui de l'utilisateur.

/// Fixe `CENTRE_DIR` sur un dossier temporaire propre à ce processus de test.
pub fn dossier(_module: &str) -> std::path::PathBuf {
    static D: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
    D.get_or_init(|| {
        let d = std::env::temp_dir().join(format!("centre-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&d);
        // SAFETY : fixé une seule fois, avant toute lecture par les tests de ce processus
        unsafe { std::env::set_var("CENTRE_DIR", &d) };
        d
    })
    .clone()
}

/// Tables anglaises : bien formées, et chaque texte `tr!` du code a sa traduction.
#[test]
fn traductions() {
    let mut tout = String::new();
    for (_, t) in crate::LANGUES {
        // seule la table principale porte « @nom »
        if let Err(e) = socle::i18n::check(&format!("@nom = English
{}", t.replace("@nom = English", ""))) {
            panic!("{e:#?}");
        }
        tout.push_str(t);
        tout.push('\n');
    }
    let manque = socle::i18n::missing(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/src")), &tout);
    assert!(manque.is_empty(), "sans traduction : {manque:#?}");
}
