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
