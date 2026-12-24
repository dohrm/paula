#[test]
fn deposit_adds() {
    assert_eq!(ledger::deposit(1, 2), Ok(3));
}
