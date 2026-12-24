fn main() {
    let balance = ledger::deposit(0, 50).and_then(|b| ledger::withdraw(b, 20));
    println!("Balance = {}", balance.unwrap_or_default());
}
