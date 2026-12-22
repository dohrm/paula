use super::*;

#[test]
fn skips_comments_and_fences_without_losing_positions() {
    let s = "<!--\r\n## hidden\r\n-->\r\n~~~~md\n### fake\n~~~\n~~~~\n## Real";
    let parsed = lines(s);
    assert_eq!(parsed.len(), 1);
    assert_eq!(parsed[0].number, 8);
    assert_eq!(&s[parsed[0].offset..], "## Real");
}

#[test]
fn dates_and_names_are_canonical() {
    assert!(date("2024-02-29"));
    assert!(!date("2023-02-29"));
    assert!(!date("2024-02-29T12:00:00"));
    assert_eq!(slug("  Des ÉTÉS / en ... France "), "des-étés-en-france");
    assert_eq!(numbered("0001-un-été.md", 4), Some("0001"));
    assert_eq!(numbered("0001-bad--slug.md", 4), None);
}
