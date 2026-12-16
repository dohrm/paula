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
fn every_pattern_compiles() {
    assert!(!STATUS_LINE.as_str().is_empty());
}
