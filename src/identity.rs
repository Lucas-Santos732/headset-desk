//! Application identity is independent of the supported hardware manufacturer.
pub const NAME: &str = "Headset Desk";
pub const COMPATIBILITY: &str = "Controlador não oficial para Havit Fuxi H3";
pub const WINDOW_TITLE: &str = "Headset Desk — Controlador não oficial para Havit Fuxi H3";
pub const LEGAL_NOTICE: &str = "Este é um projeto independente e não oficial. As denominações 'Havit' e 'Fuxi H3' pertencem aos seus respectivos titulares e são mencionadas apenas para indicar compatibilidade.";
pub const NO_AFFILIATION: &str =
    "O projeto não é afiliado, patrocinado, aprovado ou mantido pelo fabricante do dispositivo.";
pub const ARTWORK_NOTICE: &str = "O ícone e a ilustração genérica de headset foram criados para este projeto e são distribuídos sob a licença MIT. Não são fotografias nem representações oficiais do produto compatível.";

#[cfg(test)]
pub fn live_tests_enabled() -> bool {
    // Keep the former test variable as a compatibility alias, not as app identity.
    std::env::var("HEADSET_DESK_LIVE_AUDIO_TEST").as_deref() == Ok("1")
        || std::env::var("HAVIT_LIVE_AUDIO_TEST").as_deref() == Ok("1")
}
