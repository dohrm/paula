use super::*;

#[test]
fn the_embedded_defaults_parse_and_hold_every_list() {
    let d = embedded().unwrap();
    assert_eq!(d.adr.dir, PathBuf::from("docs/adr"));
    assert_eq!(d.docs.dir, PathBuf::from("docs"));
    for list in [
        &d.adr.external_prefixes,
        &d.adr.statuses,
        &d.adr.section_keywords,
        &d.docs.experience.required_fields,
        &d.docs.experience.required_sections,
    ] {
        assert!(!list.is_empty());
        assert!(list.iter().all(|s| !s.trim().is_empty()));
    }
    assert!(!d.adr.never_scanned.is_empty());
    assert!(!d.rust.forbidden.is_empty());
}

#[test]
fn every_ban_and_exemption_says_why() {
    let d = embedded().unwrap();
    assert!(
        d.adr
            .never_scanned
            .iter()
            .all(|n| !n.path.trim().is_empty() && !n.reason.trim().is_empty())
    );
    assert!(
        d.rust
            .forbidden
            .iter()
            .all(|f| !f.krate.trim().is_empty() && !f.reason.trim().is_empty())
    );
}

#[test]
fn a_broken_file_is_an_error_not_a_panic() {
    let err = parse("[adr]\ndir = 1\n").unwrap_err();
    assert!(err.to_string().contains("defaults.toml"), "{err}");
    assert!(parse("[[rust.forbidden]]\ncrate = \"x\"\n").is_err());
}

#[test]
fn document_sections_are_ordered_and_unique() {
    let d = embedded().unwrap();
    assert_eq!(
        d.adr.required_sections,
        [
            "Context",
            "Decision",
            "Consequences",
            "Alternatives considered"
        ]
    );
    assert_eq!(d.adr.optional_section, "Implemented");
    assert_eq!(
        d.docs.product.index_sections,
        [
            "Problem",
            "Solution",
            "Target User",
            "Capabilities",
            "Success Criteria",
            "Out of Scope",
            "Additional Notes"
        ]
    );
    assert_eq!(
        d.docs.product.unit_sections,
        [
            "User Stories",
            "Behavior decisions",
            "Out of scope for this capability"
        ]
    );
    assert_eq!(
        d.docs.product.statuses,
        ["Not started", "In progress", "Shipped"]
    );
}
