use super::*;

#[test]
fn the_status_is_the_first_word_of_the_first_status_line() {
    assert_eq!(
        status_of("# x\n\n- **Status**: Superseded by ADR-0002\n"),
        Some("Superseded")
    );
    assert_eq!(
        status_of("-  **Status**:Accepted\n- **Status**: Proposed\n"),
        Some("Accepted")
    );
    assert_eq!(
        status_of("Status: Accepted\n  - **Status**: Accepted\n"),
        None
    );
}

#[test]
fn a_status_line_in_a_diff_is_one_added_or_removed() {
    assert!(STATUS_IN_DIFF.is_match("@@\n-- **Status**: Proposed\n+- **Status**: Accepted\n"));
    assert!(!STATUS_IN_DIFF.is_match("@@\n - **Status**: Accepted\n+more prose\n"));
}

#[test]
fn only_second_level_headings_outside_the_canonical_five_are_odd() {
    let text = "# ADR-0001: x\n## Context\n## Decision drivers\n### Detail\n## Notes \n\
                ## Consequences\n## Alternatives considered\n## Implemented\n## Amendment\n";
    let keywords = &config::builtin().unwrap().adr.section_keywords;
    assert_eq!(odd_sections(text, keywords), ["Notes", "Amendment"]);
}

#[test]
fn every_pattern_compiles() {
    for re in [&STATUS_LINE, &STATUS_IN_DIFF, &HEADING] {
        assert!(!re.as_str().is_empty());
    }
}
