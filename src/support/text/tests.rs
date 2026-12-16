use super::*;

#[test]
fn every_recognised_ending_splits_the_same_lines() {
    let lines_of = |ending: &str| {
        lines(&["a", "- b", ""].join(ending))
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    for ending in LINE_ENDINGS {
        assert_eq!(lines_of(ending), ["a", "- b", ""], "{ending:?}");
    }
}

#[test]
fn a_lone_carriage_return_inside_a_line_stays() {
    assert_eq!(lines("a\rb\r\n").collect::<Vec<_>>(), ["a\rb", ""]);
}
