// A plain format string goes to std unchanged, so users get std's own explanation.
fn main() {
    let price = 1234.5;
    fstrs::println!("{price:,.2}");
}
