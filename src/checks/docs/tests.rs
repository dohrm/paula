use super::*;

#[test]
fn zero_budget_never_exceeded_by_unlimited() {
    assert!(Budget::Ceiling(500).exceeded_by(501));
    assert!(!Budget::Ceiling(500).exceeded_by(500));
    assert!(!Budget::Unlimited.exceeded_by(usize::MAX));
}
