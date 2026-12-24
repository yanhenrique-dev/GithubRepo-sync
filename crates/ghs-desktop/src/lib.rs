//! Lógica pura (view-model), i18n e preferências do frontend GPUI Kit.
//! Separada da renderização para ser testada sem GPU/display.
#![forbid(unsafe_code)]

pub mod model;
pub mod prefs;
pub mod window;

rust_i18n::i18n!("locales", fallback = "en");

/// Tradução da aplicação (pt-BR por padrão no app; fallback en).
pub fn tr(key: &str) -> String {
    rust_i18n::t!(key).to_string()
}

#[cfg(test)]
mod i18n_tests {
    use super::*;

    #[test]
    fn traduz_pt_br_e_fallback_en() {
        rust_i18n::set_locale("pt-BR");
        assert_eq!(tr("app.nav.library"), "Biblioteca");
        assert_eq!(tr("app.actions.scan"), "Escanear");
        assert_eq!(tr("app.settings.title"), "Preferências");
        assert_eq!(
            rust_i18n::t!("app.nav.library", locale = "en").to_string(),
            "Library"
        );
    }
}
