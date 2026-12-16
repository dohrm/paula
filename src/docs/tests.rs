use super::markdown::*;
use super::*;

#[test]
fn normalize_folds_dots_lexically() {
    assert_eq!(
        normalize(Path::new("docs/./plan/../prd/a.md")),
        PathBuf::from("docs/prd/a.md")
    );
    assert_eq!(
        normalize(Path::new("docs/../../x.md")),
        PathBuf::from("../x.md")
    );
    assert_eq!(normalize(Path::new("/../x")), PathBuf::from("/x"));
}

#[test]
fn index_links_stop_at_anchor_space_and_paren() {
    let text = "[a](./plan/01-a.md#top) [b](plan/02.md \"t\") [c](#local) ](x.md)";
    assert_eq!(link_targets(text), ["./plan/01-a.md", "plan/02.md", "x.md"]);
}

#[test]
fn inline_links_take_angle_destinations_and_titles() {
    let text = "[x](<../specs/UX reference.svg>) [y](a.md \"Title\") [z](not a link) [w](<a>b)";
    assert_eq!(links(text), ["../specs/UX reference.svg", "a.md", "a>b"]);
}

#[test]
fn fenced_blocks_are_blanked_only_when_closed() {
    assert_eq!(without_code("a\n```md\n- **ID**: x\n```\nb"), "a\n\nb");
    assert_eq!(without_code("a\n~~~~\nx\n~~~\ny"), "a\n\ny");
    assert_eq!(without_code("a\n```\nnever closed"), "a\n```\nnever closed");
}

#[test]
fn sections_and_fields_read_like_the_oracle() {
    let text =
        "# T\n- **ID**: a-b\n- **Status**:   stable  \n\n## Flow\n\nx\n## Empty\n\n## Flow\ny";
    assert_eq!(fields(&header(text)), [("ID", "a-b"), ("Status", "stable")]);
    assert_eq!(section(text, "Flow"), "x");
    assert_eq!(section(text, "Empty"), "");
    assert_eq!(section(text, "Absent"), "");
}

#[test]
fn heading_counters() {
    assert_eq!(
        phase_headings("## Phase 1\n##Phase 2\n### Phase 3\n## Phases\n## Phase"),
        2
    );
    assert_eq!(phase_headings("## Phase\nx"), 1);
    assert_eq!(
        continued_headings(
            "## A (Continued)\n####### B (continued)\n#C (continued)\ntext (continued)"
        ),
        ["## A (Continued)"]
    );
}

#[test]
fn schemes_and_escapes() {
    assert!(has_letter_scheme("mailto:x"));
    assert!(!has_letter_scheme("c++:x"));
    assert!(has_scheme("git+ssh:x"));
    assert!(!has_scheme("./a:b"));
    assert_eq!(
        percent_decode("UX%20ref.svg").as_deref(),
        Some("UX ref.svg")
    );
    assert_eq!(percent_decode("%zz"), None);
    assert_eq!(percent_decode("%+f"), None);
    assert_eq!(percent_decode("%ff"), None);
}

#[test]
fn http_urls_need_a_host() {
    assert!(is_valid_http_url("https://example.com/spec/v2"));
    assert!(is_valid_http_url("http://[::1]:8080/x"));
    assert!(!is_valid_http_url("https://"));
    assert!(!is_valid_http_url("https://host:port/"));
}

#[test]
fn zero_budget_never_exceeded_by_unlimited() {
    assert!(Budget::Ceiling(500).exceeded_by(501));
    assert!(!Budget::Ceiling(500).exceeded_by(500));
    assert!(!Budget::Unlimited.exceeded_by(usize::MAX));
}
