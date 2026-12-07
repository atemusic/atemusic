use i18n::*;
use std::collections::BTreeSet;

#[test]
fn lang_of_tag_formas_reales() {
    assert_eq!(lang_of_tag("es-ES"), Some(Lang::Es));
    assert_eq!(lang_of_tag("en_US.UTF-8"), Some(Lang::En));
    assert_eq!(lang_of_tag("pt_BR"), Some(Lang::Pt));
    assert_eq!(lang_of_tag("pt-PT"), Some(Lang::Pt));
    assert_eq!(lang_of_tag("de_DE@euro"), Some(Lang::De));
    assert_eq!(lang_of_tag("ru"), Some(Lang::Ru));
    assert_eq!(lang_of_tag("fr_CA.utf8"), Some(Lang::Fr));
    for t in ["C", "C.UTF-8", "POSIX", "", "ja-JP", "zz", "\u{0}\u{ff}"] {
        assert_eq!(lang_of_tag(t), None, "{t:?}");
    }
}

fn env(pairs: &[(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
    let v: Vec<_> = pairs.to_vec();
    move |k| v.iter().find(|(n, _)| *n == k).map(|(_, x)| x.to_string())
}

#[test]
fn resolve_prioridades() {
    let e = env(&[("LANG", "de_DE.UTF-8")]);
    assert_eq!(resolve(Some(Lang::Ru), Some("es-ES"), &e), Lang::Ru);
    assert_eq!(resolve(None, Some("es-ES"), &e), Lang::Es);
    assert_eq!(resolve(None, Some("ja-JP"), &e), Lang::En);
    let e = env(&[("LC_ALL", ""), ("LANG", "fr_FR.UTF-8")]);
    assert_eq!(resolve(None, None, &e), Lang::Fr);
    assert_eq!(resolve(None, None, &env(&[("LANG", "C")])), Lang::En);
    assert_eq!(resolve(None, None, &env(&[])), Lang::En);
    // LC_ALL manda sobre LANG
    let e = env(&[("LC_ALL", "pt_BR.UTF-8"), ("LANG", "fr_FR")]);
    assert_eq!(resolve(None, None, &e), Lang::Pt);
}

#[test]
fn from_code_y_nombres() {
    assert_eq!(Lang::from_code(" ES\n"), Some(Lang::Es));
    assert_eq!(Lang::from_code("xx"), None);
    assert_eq!(Lang::from_code(""), None);
    assert_eq!(Lang::ALL[0], Lang::En);
    assert_eq!(Lang::Ru.native_name(), "Русский");
    for l in Lang::ALL {
        assert_eq!(Lang::from_code(l.code()), Some(l));
    }
}

#[test]
fn respaldo_a_ingles_y_luego_al_id() {
    assert_eq!(tr_in(Lang::Fr, "test-only-en", &[]), "Only English");
    assert_eq!(tr_in(Lang::Fr, "no-existe-nunca", &[]), "no-existe-nunca");
}

#[test]
fn plural_ruso() {
    for (n, s) in [(1, "1 песня"), (2, "2 песни"), (5, "5 песен"), (11, "11 песен"), (21, "21 песня")] {
        assert_eq!(tr_in(Lang::Ru, "test-songs", &[("count", Arg::Num(n))]), s);
    }
    for (n, s) in [(1, "1 песня"), (2, "2 песни"), (5, "5 песен"), (11, "11 песен"), (21, "21 песня"), (22, "22 песни")] {
        assert_eq!(tr_in(Lang::Ru, "detail-songs", &[("count", Arg::Num(n))]), s);
    }
    for (n, s) in [(1, "1 альбом"), (3, "3 альбома"), (12, "12 альбомов")] {
        assert_eq!(tr_in(Lang::Ru, "detail-albums", &[("count", Arg::Num(n))]), s);
    }
    assert_eq!(tr_in(Lang::En, "test-songs", &[("count", Arg::Num(1))]), "1 song");
    assert_eq!(tr_in(Lang::En, "test-songs", &[("count", Arg::Num(3))]), "3 songs");
}

#[test]
fn tr_usa_es_por_defecto() {
    assert_eq!(current(), Lang::Es);
    assert_eq!(tr("app-description"), "Reproductor nativo de Apple Music");
}

fn ids(l: Lang) -> BTreeSet<String> {
    ftl_ids(l).into_iter().filter(|i| !i.starts_with("test-")).collect()
}

use fluent_syntax::ast::{Entry, Expression, InlineExpression, Pattern, PatternElement};
use std::collections::BTreeMap;

fn expr_vars(e: &InlineExpression<&str>, out: &mut BTreeSet<String>) {
    match e {
        InlineExpression::VariableReference { id } => {
            out.insert(id.name.to_string());
        }
        InlineExpression::Placeable { expression } => sel_vars(expression, out),
        _ => {}
    }
}

fn sel_vars(e: &Expression<&str>, out: &mut BTreeSet<String>) {
    match e {
        Expression::Inline(i) => expr_vars(i, out),
        Expression::Select { selector, variants } => {
            expr_vars(selector, out);
            for v in variants {
                pattern_vars(&v.value, out);
            }
        }
    }
}

fn pattern_vars(p: &Pattern<&str>, out: &mut BTreeSet<String>) {
    for el in &p.elements {
        if let PatternElement::Placeable { expression } = el {
            sel_vars(expression, out);
        }
    }
}

/// id → variables que usa el mensaje, leyendo el `.ftl` del disco.
fn vars(l: Lang) -> BTreeMap<String, BTreeSet<String>> {
    let path = format!("{}/locales/{}/atemusic.ftl", env!("CARGO_MANIFEST_DIR"), l.code());
    let src = std::fs::read_to_string(path).unwrap();
    let res = fluent_syntax::parser::parse(src.as_str()).unwrap_or_else(|(r, _)| r);
    let mut m = BTreeMap::new();
    for e in &res.body {
        if let Entry::Message(msg) = e {
            let mut v = BTreeSet::new();
            if let Some(p) = &msg.value {
                pattern_vars(p, &mut v);
            }
            m.insert(msg.id.name.to_string(), v);
        }
    }
    m
}

#[test]
fn cobertura() {
    for l in Lang::ALL {
        assert!(!ftl_ids(l).is_empty(), "{l:?} vacío o con errores");
    }
    let en = ids(Lang::En);
    for l in Lang::ALL {
        let got = ids(l);
        let missing: Vec<_> = en.difference(&got).collect();
        let extra: Vec<_> = got.difference(&en).collect();
        assert!(missing.is_empty(), "{l:?} no tiene: {missing:?}");
        assert!(extra.is_empty(), "{l:?} tiene ids ajenos a en: {extra:?}");
    }
}

#[test]
fn mismas_variables_que_en() {
    let en = vars(Lang::En);
    for l in Lang::ALL {
        let v = vars(l);
        for (id, want) in en.iter().filter(|(i, _)| !i.starts_with("test-")) {
            assert_eq!(v.get(id), Some(want), "{l:?} {id}: variables distintas de en");
        }
    }
}

#[test]
fn plurales_rusos_completos() {
    // Todo mensaje con plural en ru lleva las formas one, few y many.
    let src = std::fs::read_to_string(format!("{}/locales/ru/atemusic.ftl", env!("CARGO_MANIFEST_DIR"))).unwrap();
    let res = fluent_syntax::parser::parse(src.as_str()).unwrap_or_else(|(r, _)| r);
    for e in &res.body {
        if let Entry::Message(m) = e {
            if let Some(p) = &m.value {
                for el in &p.elements {
                    if let PatternElement::Placeable { expression: Expression::Select { variants, .. } } = el {
                        let keys: Vec<String> = variants
                            .iter()
                            .map(|v| match &v.key {
                                fluent_syntax::ast::VariantKey::Identifier { name } => name.to_string(),
                                fluent_syntax::ast::VariantKey::NumberLiteral { value } => value.to_string(),
                            })
                            .collect();
                        for k in ["one", "few", "many"] {
                            assert!(keys.iter().any(|x| x == k), "ru {}: falta [{k}]", m.id.name);
                        }
                    }
                }
            }
        }
    }
}
