use super::*;
use crate::config;

#[test]
fn only_second_level_headings_outside_the_canonical_five_are_odd() {
    let text = "# ADR-0001: x\n## Context\n## Decision drivers\n### Detail\n## Notes \n\
                ## Consequences\n## Alternatives considered\n## Implemented\n## Amendment\n";
    let keywords = &config::builtin().unwrap().adr.section_keywords;
    assert_eq!(odd_sections(text, keywords), ["Notes", "Amendment"]);
}

#[test]
fn every_pattern_compiles() {
    assert!(!HEADING.as_str().is_empty());
}
