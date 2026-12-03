use std::cell::Cell;
use std::fmt::Write as _;

#[test]
fn the_original_line() {
    let grid = [[1, 2], [3, 4]];
    let (i, j, offset) = (1, 0, 7);
    assert_eq!(
        fstrs::format!("{i};{j}-{i}{j}#{grid[i][j]}-{i}{j}#{grid[i][j]}, {offset}"),
        "1;0-10#3-10#3, 7"
    );
}

#[test]
fn matches_std_for_native_placeholders() {
    let (x, w, p) = (2.71, 9, 2);
    assert_eq!(
        fstrs::format!("{} {0} {x} {x:>w$.p$} {{lit}} {n}", 1, n = 5),
        std::format!("{} {0} {x} {x:>w$.p$} {{lit}} {n}", 1, n = 5)
    );
}

#[test]
fn expressions_with_specs() {
    let v = [10, 20, 30];
    let s = "a:b";
    assert_eq!(
        fstrs::f!("{v.len()} {v[1] + 1:>5} {v[0]:#x} {v.iter().sum::<i32>():?}"),
        "3    21 0xa 60"
    );
    assert_eq!(
        fstrs::f!("{s.split(':').count()} {(1, 'x'):?} {-v[2]:+}"),
        "2 (1, 'x') -30"
    );
    assert_eq!(
        fstrs::f!("{v.len():>w$}|{v[0] as f64 / 3.0:.p$}", w = 4, p = 2),
        "   3|3.33"
    );
}

#[test]
fn mixes_explicit_and_inline_args() {
    let a = 2;
    assert_eq!(fstrs::f!("{} {a * a} {}", "x", "y"), "x 4 y");
    assert_eq!(fstrs::f!("{} {a * a} {}", "x", "y",), "x 4 y");
}

#[test]
fn evaluates_each_placeholder_once_in_order() {
    let calls = Cell::new(0);
    let next = || {
        calls.set(calls.get() + 1);
        calls.get()
    };
    assert_eq!(fstrs::f!("{next()} {next()} {next()}"), "1 2 3");
    assert_eq!(calls.get(), 3);
}

#[test]
fn non_copy_places_are_borrowed() {
    let names = vec![String::from("ann"), String::from("bob")];
    assert_eq!(fstrs::f!("{names[1]} {names[0].len()}"), "bob 3");
    drop(names);
}

#[test]
fn write_and_writeln() {
    let mut out = String::new();
    let n = 4;
    fstrs::write!(out, "{n * 2}").unwrap();
    fstrs::writeln!(out, " {n - 1:03}").unwrap();
    fstrs::writeln!(out).unwrap();
    assert_eq!(out, "8 003\n\n");
}

#[test]
fn format_args_is_lazy() {
    let x = 5;
    assert_eq!(fstrs::format_args!("{x + 1}").to_string(), "6");
}

#[test]
fn assert_messages() {
    let v = [1, 2];
    fstrs::assert!(v.len() == 2, "len {v.len()}");
    fstrs::assert_eq!(v[0] + 1, v[1], "{v[0]} + 1 != {v[1]}");
    fstrs::assert_ne!(v[0], v[1]);
    fstrs::debug_assert!(true);
    let message = std::panic::catch_unwind(|| fstrs::assert_eq!(v[0], v[1], "got {v[0] * 100}"))
        .unwrap_err()
        .downcast::<String>()
        .unwrap();
    assert!(message.contains("got 100"), "{message}");
}

#[test]
fn panic_family() {
    let n = 7;
    let message = std::panic::catch_unwind(|| -> () { fstrs::panic!("boom {n * 6}") })
        .unwrap_err()
        .downcast::<String>()
        .unwrap();
    assert_eq!(*message, "boom 42");
}

#[test]
fn literal_through_macro_rules() {
    macro_rules! wrap {
        ($fmt:literal) => {
            fstrs::f!($fmt)
        };
    }
    let x = 2;
    assert_eq!(wrap!("{x + 1}"), "3");
}

#[test]
fn raw_and_escaped_format_strings() {
    let m = std::collections::HashMap::from([("k}", 1)]);
    assert_eq!(fstrs::f!(r#"{m["k}"]}"#), "1");
    assert_eq!(fstrs::f!("{m[\"k}\"]}\t\u{41}"), "1\tA");
}

mod named_import_shadows_std {
    use fstrs::{assert_eq, format, println};

    #[test]
    fn works() {
        let xs = [1, 2, 3];
        let s = format!("{xs.len()}");
        assert_eq!(s, "3");
        println!("{xs[0]}");
    }
}

#[test]
fn keywords_become_expressions() {
    struct S(u8);
    impl S {
        fn show(&self) -> String {
            fstrs::f!("{self.0}")
        }
    }
    assert_eq!(S(9).show(), "9");
    assert_eq!(
        fstrs::f!("{true} {if 1 > 0 { 'y' } else { 'n' }}"),
        "true y"
    );
}
