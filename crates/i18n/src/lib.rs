//! Traducciones de atemusic con Fluent. Los `.ftl` van dentro del binario.

use fluent_bundle::concurrent::FluentBundle;
use fluent_bundle::{FluentArgs, FluentResource, FluentValue};
use fluent_syntax::ast::Entry;
use std::sync::{LazyLock, OnceLock};
use unic_langid::LanguageIdentifier;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    Es,
    En,
    Fr,
    De,
    Ru,
    Pt,
}

impl Lang {
    pub const ALL: [Lang; 6] = [Lang::En, Lang::Es, Lang::Fr, Lang::De, Lang::Ru, Lang::Pt];

    pub fn code(self) -> &'static str {
        match self {
            Lang::Es => "es",
            Lang::En => "en",
            Lang::Fr => "fr",
            Lang::De => "de",
            Lang::Ru => "ru",
            Lang::Pt => "pt",
        }
    }

    pub fn from_code(s: &str) -> Option<Lang> {
        let s = s.trim().to_lowercase();
        Lang::ALL.into_iter().find(|l| l.code() == s)
    }

    pub fn native_name(self) -> &'static str {
        match self {
            Lang::Es => "Español",
            Lang::En => "English",
            Lang::Fr => "Français",
            Lang::De => "Deutsch",
            Lang::Ru => "Русский",
            Lang::Pt => "Português",
        }
    }

    fn source(self) -> &'static str {
        match self {
            Lang::Es => include_str!("../locales/es/atemusic.ftl"),
            Lang::En => include_str!("../locales/en/atemusic.ftl"),
            Lang::Fr => include_str!("../locales/fr/atemusic.ftl"),
            Lang::De => include_str!("../locales/de/atemusic.ftl"),
            Lang::Ru => include_str!("../locales/ru/atemusic.ftl"),
            Lang::Pt => include_str!("../locales/pt/atemusic.ftl"),
        }
    }

    fn index(self) -> usize {
        Lang::ALL.iter().position(|l| *l == self).unwrap()
    }
}

/// «es-ES», «pt_BR.UTF-8», «de_DE@euro» → idioma; «C», «POSIX», «», «ja-JP» → None.
pub fn lang_of_tag(tag: &str) -> Option<Lang> {
    let primary = tag
        .trim()
        .split(['-', '_', '.', '@'])
        .next()
        .unwrap_or("");
    Lang::from_code(primary)
}

/// manual > cuenta > LC_ALL, LC_MESSAGES, LANG (primera no vacía) > En.
/// Una cuenta con idioma no soportado da En (no cae a Linux).
pub fn resolve(
    manual: Option<Lang>,
    account_tag: Option<&str>,
    env: &dyn Fn(&str) -> Option<String>,
) -> Lang {
    if let Some(l) = manual {
        return l;
    }
    if let Some(tag) = account_tag {
        return lang_of_tag(tag).unwrap_or(Lang::En);
    }
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .filter_map(|k| env(k))
        .find(|v| !v.trim().is_empty())
        .and_then(|v| lang_of_tag(&v))
        .unwrap_or(Lang::En)
}

static CURRENT: OnceLock<Lang> = OnceLock::new();

/// Fija el idioma del proceso; la primera llamada gana.
pub fn init(lang: Lang) {
    let _ = CURRENT.set(lang);
}

/// Idioma activo; `Es` si no se llamó a `init` (los tests de `app` van en español).
pub fn current() -> Lang {
    CURRENT.get().copied().unwrap_or(Lang::Es)
}

pub enum Arg<'a> {
    Str(&'a str),
    Num(i64),
}

type Bundle = FluentBundle<FluentResource>;

static BUNDLES: LazyLock<Vec<Bundle>> = LazyLock::new(|| {
    Lang::ALL
        .iter()
        .map(|l| {
            let id: LanguageIdentifier = l.code().parse().expect("código de idioma válido");
            let mut b = FluentBundle::new_concurrent(vec![id]);
            b.set_use_isolating(false);
            let res = FluentResource::try_new(l.source().to_string())
                .unwrap_or_else(|(res, _)| res); // los errores los detecta el test de cobertura
            let _ = b.add_resource(res);
            b
        })
        .collect()
});

fn format(lang: Lang, id: &str, args: &[(&str, Arg)]) -> Option<String> {
    let bundle = &BUNDLES[lang.index()];
    let pattern = bundle.get_message(id)?.value()?;
    let mut fa = FluentArgs::new();
    for (k, v) in args {
        match v {
            Arg::Str(s) => fa.set(*k, FluentValue::from(*s)),
            Arg::Num(n) => fa.set(*k, FluentValue::from(*n)),
        }
    }
    let mut errs = vec![];
    Some(bundle.format_pattern(pattern, Some(&fa), &mut errs).into_owned())
}

/// Id ausente en `lang` → en `en`; ausente también ahí → el propio id.
pub fn tr_in(lang: Lang, id: &str, args: &[(&str, Arg)]) -> String {
    format(lang, id, args)
        .or_else(|| format(Lang::En, id, args))
        .unwrap_or_else(|| id.to_string())
}

pub fn tr(id: &str) -> String {
    tr_in(current(), id, &[])
}

pub fn tr_args(id: &str, args: &[(&str, Arg)]) -> String {
    tr_in(current(), id, args)
}

/// Ids de mensajes del `.ftl` (vacío si no parsea del todo, para que los tests lo noten).
pub fn ftl_ids(lang: Lang) -> Vec<String> {
    match FluentResource::try_new(lang.source().to_string()) {
        Ok(res) => res
            .entries()
            .filter_map(|e| match e {
                Entry::Message(m) => Some(m.id.name.to_string()),
                _ => None,
            })
            .collect(),
        Err(_) => vec![],
    }
}
