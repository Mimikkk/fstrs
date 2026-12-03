use fstrs::{assert_eq, println, write};

fn main() {
    println!("max={v.iter().max().unwrap():>5} sum={total}");
    println!("{grid[i][j]} {a::b::C} {S { a: 1 }:?} {x as u8:#04x} {{lit}}");
    fstrs::f!("{m[\"k}\"].len()} {c == '}'} {self.0:.prec$e} {i8::MAX}");
    println!(r#"{m["}"]} {total}"#);
    write!(out, "{n * 2:03}");
    assert_eq!(a, "plain", "{v.len()} items");
    let after = "{not.a.placeholder}";
}
