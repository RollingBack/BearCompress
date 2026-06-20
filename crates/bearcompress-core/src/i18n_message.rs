//! Locale-neutral user-facing message keys (translated in the UI layer).

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct I18nMessage {
    pub key: &'static str,
    pub params: Vec<String>,
}

impl I18nMessage {
    pub fn new(key: &'static str) -> Self {
        Self {
            key,
            params: Vec::new(),
        }
    }

    pub fn with_params(key: &'static str, params: Vec<String>) -> Self {
        Self { key, params }
    }

    pub fn is_password_error(&self) -> bool {
        matches!(
            self.key,
            "error.password_required" | "error.password_wrong"
        )
    }
}

pub fn i18n(key: &'static str) -> I18nMessage {
    I18nMessage::new(key)
}

pub fn i18n1(key: &'static str, p0: impl Into<String>) -> I18nMessage {
    I18nMessage::with_params(key, vec![p0.into()])
}

pub fn i18n2(key: &'static str, p0: impl Into<String>, p1: impl Into<String>) -> I18nMessage {
    I18nMessage::with_params(key, vec![p0.into(), p1.into()])
}

pub fn i18n3(
    key: &'static str,
    p0: impl Into<String>,
    p1: impl Into<String>,
    p2: impl Into<String>,
) -> I18nMessage {
    I18nMessage::with_params(key, vec![p0.into(), p1.into(), p2.into()])
}

pub fn i18n4(
    key: &'static str,
    p0: impl Into<String>,
    p1: impl Into<String>,
    p2: impl Into<String>,
    p3: impl Into<String>,
) -> I18nMessage {
    I18nMessage::with_params(key, vec![p0.into(), p1.into(), p2.into(), p3.into()])
}

pub fn i18n5(
    key: &'static str,
    p0: impl Into<String>,
    p1: impl Into<String>,
    p2: impl Into<String>,
    p3: impl Into<String>,
    p4: impl Into<String>,
) -> I18nMessage {
    I18nMessage::with_params(
        key,
        vec![p0.into(), p1.into(), p2.into(), p3.into(), p4.into()],
    )
}

pub fn i18n6(
    key: &'static str,
    p0: impl Into<String>,
    p1: impl Into<String>,
    p2: impl Into<String>,
    p3: impl Into<String>,
    p4: impl Into<String>,
    p5: impl Into<String>,
) -> I18nMessage {
    I18nMessage::with_params(
        key,
        vec![
            p0.into(),
            p1.into(),
            p2.into(),
            p3.into(),
            p4.into(),
            p5.into(),
        ],
    )
}
