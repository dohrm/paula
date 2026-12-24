//! An account balance, in cents.

pub fn deposit(balance: u64, amount: u64) -> Result<u64, LedgerError> {
    balance.checked_add(amount).ok_or(LedgerError::Overflow)
}

#[derive(Debug, PartialEq, Eq)]
pub enum LedgerError {
    /// The balance does not fit.
    Overflow,
    /// Anything else.
    Other(String),
}

pub fn withdraw(balance: u64, amount: u64) -> Result<u64, LedgerError> {
    if amount > balance {
        return Err(LedgerError::Other(format!("{} short", amount - balance)));
    }
    Ok(balance - amount)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_overdraft_is_refused() {
        assert!(withdraw(1, 2).is_err());
    }
}
