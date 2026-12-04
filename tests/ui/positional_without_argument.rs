// With std a `{}` without an argument is an error; fstrs must not let it pick up a generated one.
fn main() {
    let x = 2;
    fstrs::println!("{} " x + 1);
}
