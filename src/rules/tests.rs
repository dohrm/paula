use clap::ValueEnum;

use super::{DOC, Rule};

#[test]
fn every_section_is_a_rule_and_every_rule_a_section() {
    let sections: Vec<&str> = DOC.lines().filter_map(|l| l.strip_prefix("## ")).collect();
    let rules: Vec<&str> = Rule::value_variants().iter().map(|r| r.title()).collect();
    assert_eq!(rules, sections);
}

#[test]
fn every_rule_has_a_why_an_example_and_a_fix() {
    for rule in Rule::value_variants() {
        assert!(rule.parts().iter().all(|p| !p.is_empty()), "{rule:?}");
    }
}

#[test]
fn the_name_in_a_message_is_the_one_explain_takes() {
    for rule in Rule::value_variants() {
        assert_eq!(Rule::from_str(&rule.id(), false), Ok(*rule));
    }
}
