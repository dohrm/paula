/// The first fifteen minutes are free. Each started hour after that costs €2.
pub fn cents(minutes: u16) -> u32 {
    u32::from(minutes.saturating_sub(15).div_ceil(60)) * 200
}
