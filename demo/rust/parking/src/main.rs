fn main() {
    for minutes in [15, 75, 76] {
        println!("{minutes} min = {} cents", tariff::cents(minutes));
    }
}
