use super::*;

fn known(names: &[&str], prefixes: &[&str]) -> Known {
    let names: Vec<String> = names.iter().map(|n| (*n).to_owned()).collect();
    let prefixes: Vec<String> = prefixes.iter().map(|p| (*p).to_owned()).collect();
    Known::new(&names, &prefixes)
}

#[test]
fn an_id_is_a_whole_word_and_needs_its_record() {
    let k = known(&["0001-x.md"], &[]);
    assert_eq!(
        dangling_in(
            "ADR-0001 ADR-0002 xADR-0003 ADR-00045 (ADR-0006)",
            false,
            &k
        ),
        ["ADR-0002", "ADR-0006"]
    );
}

#[test]
fn a_link_needs_its_file_unless_it_is_a_url() {
    let k = known(&["0001-x.md"], &[]);
    let text =
        "[a](adr/0001-x.md) [b](../adr/0002-y.md) <https://h/docs/adr/0003-z.md> adr/0004-w.mdx";
    assert_eq!(dangling_in(text, false, &k), ["adr/0002-y.md"]);
}

#[test]
fn a_bare_sibling_link_counts_only_inside_the_corpus() {
    let k = known(&["0001-x.md"], &[]);
    let text = "[a](0001-x.md) [b](./0002-y.md)";
    assert!(dangling_in(text, false, &k).is_empty());
    assert_eq!(dangling_in(text, true, &k), ["0002-y.md"]);
}

#[test]
fn an_external_prefix_is_literal_and_case_blind() {
    let p = ["shared".to_owned(), "org.x".to_owned()];
    assert!(is_external("per Shared ", &p));
    assert!(is_external("enterprise: (", &["enterprise".to_owned()]));
    assert!(is_external("org.x [", &p));
    assert!(!is_external("orgYx ", &p));
    assert!(!is_external("overshared ", &p));
    assert!(!is_external("shared, then ", &p));
    assert!(!is_external("", &p));
}

#[test]
fn a_path_is_under_itself_and_its_children_only() {
    assert!(under("docs/adr", "docs/adr"));
    assert!(under("docs/adr/0001-x.md", "docs/adr"));
    assert!(!under("docs/adrs/0001-x.md", "docs/adr"));
}

#[test]
fn a_record_id_is_four_digits_before_a_dash() {
    assert_eq!(record_id("0042-x.md").as_deref(), Some("0042"));
    assert_eq!(record_id("42-x.md"), None);
    assert_eq!(record_id("README.md"), None);
}
