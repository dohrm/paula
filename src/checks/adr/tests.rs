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
fn status_lines_are_compared_and_prose_is_not() {
    let head = "# x\n- **Status**: Proposed\n\nprose\n";
    assert_ne!(
        status_lines(head),
        status_lines("# x\n-  **Status**: Accepted\n\nprose\n")
    );
    assert_eq!(
        status_lines(head),
        status_lines("# x\n- **Status**: Proposed\n\nmore prose\n")
    );
    assert!(status_lines(" - **Status**: Accepted\n").is_empty());
    assert_eq!(
        status_lines(head),
        status_lines(&head.replace('\n', "\r\n"))
    );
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
    for re in [&STATUS_LINE, &HEADING] {
        assert!(!re.as_str().is_empty());
    }
}
