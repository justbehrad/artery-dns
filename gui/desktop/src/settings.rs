//! What the user set for the app itself.

use crate::files;
use crate::json::{obj, Json};
use std::path::Path;

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// "en", "fa", or empty: the browser decides.
    pub lang: String,
    /// The beating heart.
    pub motion: bool,
    /// Connect as soon as the app starts.
    pub connect: bool,
    /// The profile the page shows and `connect` uses.
    pub profile: String,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings { lang: String::new(), motion: true, connect: false, profile: String::new() }
    }
}

impl Settings {
    pub fn update(&mut self, v: &Json) {
        if let Some(lang) = v.str_at("lang").filter(|l| ["", "en", "fa"].contains(l)) {
            self.lang = lang.into();
        }
        self.motion = v.bool_at("motion").unwrap_or(self.motion);
        self.connect = v.bool_at("connect").unwrap_or(self.connect);
        if let Some(id) = v.str_at("profile") {
            self.profile = id.into();
        }
    }
    pub fn to_json(&self) -> Json {
        obj([
            ("lang", self.lang.as_str().into()),
            ("motion", self.motion.into()),
            ("connect", self.connect.into()),
            ("profile", self.profile.as_str().into()),
        ])
    }
}

pub fn load(data: &Path) -> Settings {
    let mut s = Settings::default();
    if let Some(v) = files::read_json(&data.join("settings.json")) {
        s.update(&v);
    }
    s
}

pub fn save(data: &Path, s: &Settings) -> Result<(), String> {
    files::write_private(&data.join("settings.json"), s.to_json().to_string().as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_survive_and_junk_is_ignored() {
        let dir = files::test_dir("settings");
        assert_eq!(load(&dir), Settings::default());
        let mut s = Settings::default();
        s.update(&crate::json::parse(r#"{"lang":"fa","motion":false,"connect":7,"profile":"p1"}"#).unwrap());
        assert!(!s.motion && !s.connect);
        save(&dir, &s).unwrap();
        assert_eq!(load(&dir), s);
        s.update(&crate::json::parse(r#"{"lang":"xx"}"#).unwrap());
        assert_eq!(s.lang, "fa");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
