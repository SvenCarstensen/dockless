//! The German source strings are keys. Each catalog entry contains en, es and fr.
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::OnceLock;
#[cfg(not(test))]
use std::sync::atomic::{AtomicUsize, Ordering};

pub const LANGUAGES: [(&str, &str); 4] = [
    ("en", "English"),
    ("es", "Español"),
    ("fr", "Français"),
    ("de", "Deutsch"),
];
const GERMAN: usize = 3;
#[cfg(not(test))]
static CURRENT: AtomicUsize = AtomicUsize::new(0);
#[cfg(test)]
thread_local! { static CURRENT: std::cell::Cell<usize> = const { std::cell::Cell::new(GERMAN) }; }

pub fn current() -> usize {
    #[cfg(test)]
    return CURRENT.get();
    #[cfg(not(test))]
    CURRENT.load(Ordering::Relaxed)
}
fn activate(index: usize) {
    #[cfg(test)]
    CURRENT.set(index);
    #[cfg(not(test))]
    CURRENT.store(index, Ordering::Relaxed);
}

fn lookup(tag: &str) -> Option<usize> {
    let primary = tag.trim().split(['-', '_']).next()?;
    LANGUAGES
        .iter()
        .position(|(code, _)| code.eq_ignore_ascii_case(primary))
}

fn detect(tags: impl IntoIterator<Item = impl AsRef<str>>) -> usize {
    tags.into_iter()
        .find_map(|tag| lookup(tag.as_ref()))
        .unwrap_or(0)
}

fn system_language() -> usize {
    let languages = objc2_foundation::NSLocale::preferredLanguages();
    detect((0..languages.count()).map(|i| languages.objectAtIndex(i).to_string()))
}

fn initial(path: &Path, system: impl FnOnce() -> usize) -> usize {
    if let Ok(value) = std::fs::read_to_string(path)
        && let Some(index) = lookup(&value)
    {
        return index;
    }
    let index = system();
    if let Err(e) = persist(path, index) {
        eprintln!("Cannot save language preference: {e}");
    }
    index
}

fn persist(path: &Path, index: usize) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, LANGUAGES[index].0)
}

pub fn init() {
    activate(crate::preferences().map_or_else(system_language, |p| {
        initial(&p.with_file_name("language"), system_language)
    }));
}

pub fn select(index: usize) -> Result<(), &'static str> {
    let Some(path) = crate::preferences() else {
        return Err(tr("HOME nicht gesetzt."));
    };
    persist(&path.with_file_name("language"), index)
        .map_err(|_| tr("Fehler beim Speichern der Sprache."))?;
    activate(index);
    Ok(())
}

type Catalog = BTreeMap<String, [String; 3]>;
fn catalog() -> &'static Catalog {
    static TABLE: OnceLock<Catalog> = OnceLock::new();
    TABLE.get_or_init(|| {
        serde_json::from_str(include_str!("../assets/i18n.json")).expect("invalid language catalog")
    })
}

pub fn tr(key: &'static str) -> &'static str {
    let index = current();
    if index == GERMAN {
        return if key == "Container (Plural)" {
            "Container"
        } else {
            key
        };
    }
    match catalog().get(key) {
        Some(row) => &row[index],
        None => {
            debug_assert!(false, "missing translation: {key}");
            key
        }
    }
}

pub fn decimal() -> &'static str {
    if current() == 0 { "." } else { "," }
}

// Insert values in order, without treating user-supplied braces as placeholders.
pub fn interpolate(mut text: &str, values: &[&dyn std::fmt::Display]) -> String {
    use std::fmt::Write;
    let mut result = String::new();
    for value in values {
        let Some((before, rest)) = text.split_once('{') else {
            break;
        };
        let Some((_, after)) = rest.split_once('}') else {
            break;
        };
        result.push_str(before);
        write!(result, "{value}").unwrap();
        text = after;
    }
    result.push_str(text);
    result
}
#[macro_export]
macro_rules! localized {
    ($key:literal, $($value:expr),+ $(,)?) => {
        $crate::i18n::interpolate($crate::i18n::tr($key), &[$(&$value as &dyn std::fmt::Display),+])
    };
}

#[cfg(test)]
pub fn test_language(code: &str) {
    activate(lookup(code).unwrap());
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn regional_variants_and_fallback() {
        for (tags, expected) in [
            (vec!["fr-CA", "de-CH"], "fr"),
            (vec!["pt-BR", "es_MX"], "es"),
            (vec!["DE-at"], "de"),
            (vec!["en-GB", "fr"], "en"),
            (vec!["zh-Hans", "it"], "en"),
            (vec![], "en"),
        ] {
            assert_eq!(LANGUAGES[detect(tags)].0, expected);
        }
    }

    #[test]
    fn remembers_first_launch_and_later_overrides() {
        let dir = std::env::temp_dir().join(format!("desk-language-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let file = dir.join("language");
        assert_eq!(initial(&file, || detect(["es-ES"])), 1);
        assert_eq!(initial(&file, || panic!("already initialized")), 1);
        persist(&file, 2).unwrap();
        assert_eq!(initial(&file, || detect(["de"])), 2);
        std::fs::write(&file, "invalid").unwrap();
        assert_eq!(initial(&file, || detect(["it-IT"])), 0);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn every_translation_preserves_parameters() {
        fn params(s: &str) -> Vec<&str> {
            s.split('{')
                .skip(1)
                .map(|p| p.split_once('}').unwrap().0)
                .collect()
        }
        assert!(catalog().len() > 200);
        for (key, row) in catalog() {
            for translated in row {
                assert!(!translated.trim().is_empty(), "{key}");
                assert_eq!(params(key), params(translated), "{key}");
            }
        }
        assert_eq!(interpolate("{} and {}", &[&"{x}", &4]), "{x} and 4");
    }
    #[test]
    fn every_literal_call_key_is_in_catalog() {
        let sources = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        for entry in std::fs::read_dir(sources).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|ext| ext != "rs") || path.ends_with("i18n.rs") {
                continue;
            }
            let source = std::fs::read_to_string(&path).unwrap();
            for pattern in ["i18n::tr(", "localized!("] {
                for part in source.split(pattern).skip(1) {
                    let literal = part.trim_start();
                    if literal.starts_with('"') {
                        let key = serde_json::Deserializer::from_str(literal)
                            .into_iter::<String>()
                            .next()
                            .unwrap()
                            .unwrap();
                        assert!(catalog().contains_key(&key), "{}: {key}", path.display());
                    }
                }
            }
        }
    }
}
