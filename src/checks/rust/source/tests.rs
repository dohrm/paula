use super::check;
use crate::rules::Rule;

fn lines(text: &str, rule: Rule) -> Vec<usize> {
    let found = check(text).unwrap();
    assert!(found.iter().all(|f| f.rule == rule), "{found:?}");
    found.iter().map(|f| f.line).collect()
}

#[test]
fn a_test_module_with_a_body_is_found_at_any_depth() {
    let rule = Rule::UnitTestsInTheirOwnFile;
    for bad in [
        "\n#[cfg(test)]\nmod tests {}",
        "\n#[cfg(any(test, feature = \"x\"))]\npub mod testkit { }",
        "\n#[cfg(all(unix, any(test)))]\nmod checks {}",
        "mod a {\n#[cfg(test)]\nmod tests {} }",
        "fn f() {\n#[cfg(test)]\nmod tests {} }",
    ] {
        assert_eq!(lines(bad, rule), [3], "{bad}");
    }
    for good in [
        "#[cfg(test)]\nmod tests;",
        "#[cfg(not(test))]\nmod real {}",
        "#[cfg(feature = \"test\")]\nmod x {}",
        "mod plain {}",
        "// #[cfg(test)] mod tests {}\nconst S: &str = \"#[cfg(test)] mod tests {}\";",
    ] {
        assert_eq!(lines(good, rule), [0; 0], "{good}");
    }
}

#[test]
fn instrument_needs_skip_all_itself() {
    let rule = Rule::InstrumentSkipsAll;
    for bad in [
        "#[instrument]\nfn f() {}",
        "#[tracing::instrument(level = \"debug\", skip(a, b))]\nfn f() {}",
        "#[instrument(fields(skip_all = 1))]\nfn f() {}",
        "#[cfg_attr(feature = \"trace\", tracing::instrument(err))]\nfn f() {}",
        "impl A { #[instrument(err)] fn f() {} }",
        "trait A { #[instrument] fn f() {} }",
    ] {
        assert_eq!(lines(bad, rule), [1], "{bad}");
    }
    for good in [
        "#[instrument(skip_all, fields(user = %cmd.user, n = a.len()))]\nfn f() {}",
        "#[tracing::instrument(\n    level = \"debug\",\n    skip_all\n)]\nfn f() {}",
        "#[cfg_attr(feature = \"trace\", instrument(skip_all))]\nfn f() {}",
        "fn f() { g().instrument(span); }",
    ] {
        assert_eq!(lines(good, rule), [0; 0], "{good}");
    }
}

#[test]
fn other_with_only_text_is_found_in_an_error() {
    let rule = Rule::NoCatchAllError;
    for bad in [
        "enum StoreError { A,\nOther(String) }",
        "#[derive(Debug, thiserror::Error)] enum Failure {\nOther(&'static str) }",
        "#[derive(Error)] enum Failure {\nOther { message: std::string::String } }",
        "enum StoreError {\nOther(Box<str>) }",
        "enum StoreError {\nOther(Cow<'static, str>) }",
    ] {
        assert_eq!(lines(bad, rule), [2], "{bad}");
    }
    for good in [
        "enum Pet { Other(String) }",
        "enum StoreError { Other(#[from] anyhow::Error) }",
        "enum StoreError { Other(Box<dyn Error>) }",
        "enum StoreError { Other { code: u8, message: String } }",
        "enum StoreError { UnknownKey(String), Other }",
    ] {
        assert_eq!(lines(good, rule), [0; 0], "{good}");
    }
}
