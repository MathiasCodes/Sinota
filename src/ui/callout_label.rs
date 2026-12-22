//! Effective callout labels (`spec/60-content-formatting.md` §3.4B.5).

use crate::core::config::CalloutsConfig;
use crate::core::format::CalloutKind;

/// Effective label of a callout kind: the configured `label` verbatim, or the
/// translated default label for the explicit `locale`.
pub fn callout_label(callouts: &CalloutsConfig, kind: CalloutKind, locale: &str) -> String {
    if let Some(label) = &callouts.get(kind).label {
        return label.clone();
    }
    match kind {
        CalloutKind::Note => rust_i18n::t!("callouts.note", locale = locale),
        CalloutKind::Tip => rust_i18n::t!("callouts.tip", locale = locale),
        CalloutKind::Important => rust_i18n::t!("callouts.important", locale = locale),
        CalloutKind::Warning => rust_i18n::t!("callouts.warning", locale = locale),
        CalloutKind::Caution => rust_i18n::t!("callouts.caution", locale = locale),
    }
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_labels_follow_explicit_locale() {
        let callouts = CalloutsConfig::default();
        let en = [
            (CalloutKind::Note, "Note"),
            (CalloutKind::Tip, "Tip"),
            (CalloutKind::Important, "Important"),
            (CalloutKind::Warning, "Warning"),
            (CalloutKind::Caution, "Caution"),
        ];
        let de = [
            (CalloutKind::Note, "Hinweis"),
            (CalloutKind::Tip, "Tipp"),
            (CalloutKind::Important, "Wichtig"),
            (CalloutKind::Warning, "Warnung"),
            (CalloutKind::Caution, "Vorsicht"),
        ];
        for (kind, label) in en {
            assert_eq!(callout_label(&callouts, kind, "en"), label);
        }
        for (kind, label) in de {
            assert_eq!(callout_label(&callouts, kind, "de"), label);
        }
    }

    #[test]
    fn configured_label_is_shown_verbatim_in_every_language() {
        let mut callouts = CalloutsConfig::default();
        callouts.warning.label = Some("Achtung".to_string());
        assert_eq!(
            callout_label(&callouts, CalloutKind::Warning, "en"),
            "Achtung"
        );
        assert_eq!(
            callout_label(&callouts, CalloutKind::Warning, "de"),
            "Achtung"
        );
        assert_eq!(callout_label(&callouts, CalloutKind::Tip, "en"), "Tip");
    }
}
