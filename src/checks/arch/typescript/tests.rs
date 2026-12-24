use super::{Cruise, RULES, Unusable, read_report};
use crate::rules::Rule;
use clap::ValueEnum;

const CLEAN: &str = "\n✔ no dependency violations found (9 modules, 9 dependencies cruised)\n\n";
const BROKEN: &str = "\n  error no-cross-feature: src/a.ts → src/b.ts\n  error local-import-resolves: src/c.ts → @/d\n\nx 2 dependency violations (2 errors, 0 warnings). 12 modules, 11 dependencies cruised.\n\n";

#[test]
fn both_reports_are_read() {
    let clean = Cruise {
        modules: 9,
        violations: vec![],
    };
    assert_eq!(read_report(CLEAN), Ok(clean));
    let broken = Cruise {
        modules: 12,
        violations: vec![
            (Rule::NoCrossFeature, "src/a.ts → src/b.ts".to_owned()),
            (Rule::LocalImportResolves, "src/c.ts → @/d".to_owned()),
        ],
    };
    assert_eq!(read_report(BROKEN), Ok(broken));
}

#[test]
fn a_report_that_does_not_add_up_is_no_answer() {
    let cases = [
        ("", Unusable::NoSummary),
        ("DECOY\n", Unusable::UnknownLine),
        (
            "✔ no dependency violations found (0 modules, 0 dependencies cruised)",
            Unusable::NothingRead,
        ),
        (&BROKEN.replace("x 2 ", "x 3 "), Unusable::Miscounted),
        (
            &format!("{CLEAN}‼ missing-tsc-transpiler: sources may be missed"),
            Unusable::UnknownLine,
        ),
        (
            &BROKEN.replace("no-cross-feature", "unheard-of"),
            Unusable::UnknownLine,
        ),
    ];
    for (text, why) in cases {
        assert_eq!(read_report(text), Err(why), "{text}");
    }
}

#[test]
fn every_rule_given_to_the_tool_is_one_paula_explains() {
    let names: Vec<&str> = RULES
        .split("\"name\": \"")
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
        .collect();
    assert_eq!(names.len(), 5);
    for name in names {
        assert!(Rule::from_str(name, false).is_ok(), "{name}");
    }
}
