#[test]
fn withdraw_subtracts() {
    assert_eq!(ledger::withdraw(3, 2), Ok(1));
}
