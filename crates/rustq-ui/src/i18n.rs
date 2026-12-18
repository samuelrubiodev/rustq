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

fn flatten_toml_table(
    table: &toml::map::Map<String, toml::Value>,
    prefix: &str,
    out: &mut HashMap<String, String>,
) {
    for (key, val) in table {
        let full_key = if prefix.is_empty() {
            key.clone()
        } else {
            format!("{prefix}.{key}")
        };
        match val {
            toml::Value::Table(inner) => flatten_toml_table(inner, &full_key, out),
            toml::Value::String(text) => {
                out.insert(full_key, text.clone());
            }
            _ => {}
        }
    }
}

fn parse_locale_table(raw: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let Ok(value) = toml::from_str::<toml::Value>(raw) else {
        return map;
    };
    if let Some(root) = value.as_table() {
        flatten_toml_table(root, "", &mut map);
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
