use super::*;

fn parse_str(text: &str) -> Result<Config, ConfigError> {
    parse(text, Path::new("paula.toml"))
}

#[test]
fn minimal_file_takes_the_conventions() {
    let config = parse_str("version = 1").unwrap();
    assert_eq!(config.adr.dir, PathBuf::from("docs/adr"));
    assert!(config.modules.is_empty());
}

#[test]
fn full_declaration_parses() {
    let config = parse_str(
        r#"
version = 1

[adr]
dir = "decisions"

[[module]]
path = "apps/api"
lang = "rust"

[module.hexagonal]
core = ["domain"]
wire-features = ["openapi"]
forbid = { extend = ["redis"] }

[[module.hexagonal.exception]]
from = "domain"
to = "uuid"
reason = "IDs serialize at the edge"
"#,
    )
    .unwrap();
    assert_eq!(config.adr.dir, PathBuf::from("decisions"));
    let hex = config.modules[0].hexagonal.as_ref().unwrap();
    assert_eq!(config.modules[0].lang, Lang::Rust);
    assert_eq!(hex.core, ["domain"]);
    assert_eq!(hex.wire_features, ["openapi"]);
    assert_eq!(hex.forbid.extend, ["redis"]);
    assert_eq!(hex.exceptions[0].reason, "IDs serialize at the edge");
}

#[test]
fn unknown_key_is_refused() {
    let err = parse_str("version = 1\n[adr]\ndri = \"x\"").unwrap_err();
    assert!(matches!(err, ConfigError::Syntax { .. }), "{err}");
    assert!(err.to_string().contains("dri"), "{err}");
}

#[test]
fn missing_version_is_refused() {
    let err = parse_str("[adr]\ndir = \"x\"").unwrap_err();
    assert!(matches!(err, ConfigError::MissingVersion { .. }), "{err}");
}

#[test]
fn newer_version_is_refused_for_its_version_not_its_keys() {
    let err = parse_str("version = 2\nfuture-key = true").unwrap_err();
    assert!(
        matches!(err, ConfigError::UnsupportedVersion { ref found, .. } if found == "2"),
        "{err}"
    );
}

#[test]
fn version_of_the_wrong_type_is_refused() {
    let err = parse_str("version = \"1\"").unwrap_err();
    assert!(
        matches!(err, ConfigError::UnsupportedVersion { .. }),
        "{err}"
    );
}

#[test]
fn unsupported_language_is_refused() {
    let err = parse_str("version = 1\n[[module]]\npath = \"x\"\nlang = \"cobol\"").unwrap_err();
    assert!(matches!(err, ConfigError::Syntax { .. }), "{err}");
}

#[test]
fn empty_core_is_refused() {
    let err = parse_str(
        "version = 1\n[[module]]\npath = \"apps/api\"\nlang = \"rust\"\n[module.hexagonal]\ncore = []",
    )
    .unwrap_err();
    assert!(matches!(err, ConfigError::EmptyCore { .. }), "{err}");
    assert!(err.to_string().contains("apps/api"), "{err}");
}

#[test]
fn exception_without_reason_is_refused() {
    let err = parse_str(
        r#"
version = 1
[[module]]
path = "apps/api"
lang = "rust"
[module.hexagonal]
core = ["domain"]
[[module.hexagonal.exception]]
from = "domain"
to = "sqlx"
reason = "   "
"#,
    )
    .unwrap_err();
    assert!(
        matches!(err, ConfigError::ExceptionWithoutReason { ref to, .. } if to == "sqlx"),
        "{err}"
    );
}

#[test]
fn absent_file_means_conventions() {
    let dir = std::env::temp_dir().join(format!("paula-absent-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    assert!(load(&dir).unwrap().is_none());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn docs_budgets_default_to_undeclared() {
    let config = parse_str("version = 1").unwrap();
    assert_eq!(config.docs, Docs::default());
    assert_eq!(config.docs.dir, PathBuf::from("docs"));
}

#[test]
fn docs_budgets_parse_integers_and_none() {
    let config = parse_str(
        "version = 1\n[docs]\nindex-ceiling = 800\n[docs.plan]\nunit-ceiling = \"none\"\nsplit-at = 8",
    )
    .unwrap();
    assert_eq!(config.docs.index_ceiling, Some(Budget::Ceiling(800)));
    assert_eq!(config.docs.plan.unit_ceiling, Some(Budget::Unlimited));
    assert_eq!(config.docs.plan.split_at, Some(Budget::Ceiling(8)));
    assert_eq!(config.docs.prd, DocBudgets::default());
}

#[test]
fn docs_budget_zero_negative_float_or_word_is_refused() {
    for value in ["0", "-1", "1.5", "\"unlimited\""] {
        let err = parse_str(&format!("version = 1\n[docs]\nindex-ceiling = {value}")).unwrap_err();
        assert!(
            err.to_string().contains("positive integer"),
            "{value}: {err}"
        );
    }
}
