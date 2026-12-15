use std::collections::HashMap;

use rustq_core::AppLanguage;

const ES_TOML: &str = include_str!("../../../resources/locales/es.toml");
const EN_TOML: &str = include_str!("../../../resources/locales/en.toml");

/// Centralized localization catalog loaded from TOML locale files.
#[derive(Debug, Clone)]
pub struct Translator {
    language: AppLanguage,
    entries: HashMap<String, String>,
}

impl Translator {
    pub fn new(language: AppLanguage) -> Self {
        let source = match language {
            AppLanguage::Es => ES_TOML,
            AppLanguage::En => EN_TOML,
        };
        Self {
            language,
            entries: parse_locale_table(source),
        }
    }

    pub fn language(&self) -> AppLanguage {
        self.language
    }

    pub fn t<'a>(&'a self, key: &'a str) -> &'a str {
        self.entries.get(key).map(String::as_str).unwrap_or(key)
    }
}

fn parse_locale_table(raw: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let Ok(value) = toml::from_str::<toml::Value>(raw) else {
        return map;
    };
    if let Some(root) = value.as_table() {
        for (section, section_val) in root {
            if let Some(section_table) = section_val.as_table() {
                for (key, val) in section_table {
                    if let Some(text) = val.as_str() {
                        map.insert(format!("{section}.{key}"), text.to_string());
                    }
                }
            }
        }
    }
    map
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn spanish_and_english_locales_have_matching_keys() {
        let es = parse_locale_table(ES_TOML);
        let en = parse_locale_table(EN_TOML);

        assert!(!es.is_empty());
        let es_keys: HashSet<&String> = es.keys().collect();
        let en_keys: HashSet<&String> = en.keys().collect();

        assert_eq!(
            es_keys, en_keys,
            "es.toml and en.toml must define identical keys"
        );
    }
}
