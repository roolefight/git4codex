use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::{
    OnceLock,
    atomic::{AtomicBool, Ordering},
};

#[derive(Clone, Copy, Default, Debug, PartialEq, Serialize, Deserialize)]
pub enum Language {
    #[default]
    System,
    Chinese,
    English,
}

static ENGLISH: AtomicBool = AtomicBool::new(false);
type Catalog = BTreeMap<String, [String; 2]>;
static CATALOG: OnceLock<Catalog> = OnceLock::new();

fn catalog() -> &'static Catalog {
    CATALOG.get_or_init(|| {
        serde_json::from_str(include_str!("locales/messages.json"))
            .expect("Validated translation catalog")
    })
}

pub fn set_language(language: Language) {
    let english = match language {
        Language::Chinese => false,
        Language::English => true,
        Language::System => {
            #[cfg(windows)]
            {
                unsafe {
                    windows_sys::Win32::Globalization::GetUserDefaultUILanguage() & 0x3ff != 4
                }
            }
            #[cfg(not(windows))]
            {
                !std::env::var("LC_ALL")
                    .or_else(|_| std::env::var("LANG"))
                    .unwrap_or_default()
                    .starts_with("zh")
            }
        }
    };
    ENGLISH.store(english, Ordering::Relaxed);
}

pub fn tr(source: &str) -> &str {
    catalog()
        .get(source)
        .map(|entry| entry[usize::from(ENGLISH.load(Ordering::Relaxed))].as_str())
        .unwrap_or(source)
}

// Translate the template before inserting values. Paths, revisions, comments and
// command output are data and must never be searched/replaced by the translator.
pub fn tf(source: &str, values: &[(&str, String)]) -> String {
    interpolate(tr(source), values)
}

fn interpolate(template: &str, values: &[(&str, String)]) -> String {
    let mut result = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        let Some(end) = rest[start..].find('}').map(|end| start + end) else {
            break;
        };
        result.push_str(&rest[..start]);
        let key = &rest[start + 1..end];
        if let Some((_, value)) = values.iter().find(|(name, _)| *name == key) {
            result.push_str(value);
        } else {
            result.push_str(&rest[start..=end]);
        }
        rest = &rest[end + 1..];
    }
    result.push_str(rest);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn interpolated_values_are_never_translated_or_reprocessed() {
        assert_eq!(
            interpolate(
                "{count} changes in {path}",
                &[
                    ("path", "F:/提交/{count}/中文.rs".into()),
                    ("count", "2".into())
                ]
            ),
            "2 changes in F:/提交/{count}/中文.rs"
        );
    }
    #[test]
    fn catalogs_preserve_placeholders_and_have_both_languages() {
        fn placeholders(text: &str) -> Vec<&str> {
            let mut values: Vec<_> = text
                .split('{')
                .skip(1)
                .filter_map(|part| part.split_once('}').map(|(name, _)| name))
                .collect();
            values.sort();
            values
        }
        for (key, variants) in catalog() {
            for value in variants {
                assert!(!value.trim().is_empty(), "Missing translation: {key}");
                assert_eq!(
                    placeholders(key),
                    placeholders(value),
                    "Placeholder mismatch: {key}"
                );
            }
        }
        let legacy = serde_json::from_str::<super::super::ui::Preferences>(
            "{\"projects\":[],\"current\":null,\"drafts\":{}}",
        );
        assert!(legacy.is_ok());
    }
}
