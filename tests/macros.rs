use std::cell::Cell;
use std::collections::HashMap;
use std::fmt::Write as _;

#[test]
fn the_original_line() {
    let grid = [[1, 2], [3, 4]];
    let (i, j, offset) = (1, 0, 7);
    assert_eq!(
        fstrs::f!("{i};{j}-{i}{j}#" grid[i][j] "-{i}{j}#" grid[i][j] ", {offset}"),
        "1;0-10#3-10#3, 7"
    );
}

#[test]
fn single_string_is_exactly_std() {
    let (x, w, p) = (2.71, 9, 2);
    assert_eq!(
        fstrs::format!("{} {0} {x} {x:>w$.p$} {{lit}} {n}", 1, n = 5),
        std::format!("{} {0} {x} {x:>w$.p$} {{lit}} {n}", 1, n = 5)
    );
    // Strings that only use std placeholders are never rewritten (`:` as fill character).
    assert_eq!(fstrs::format!("[{x::>9}]"), "[:::::2.71]");
    assert_eq!(fstrs::format!(""), "");
}

#[test]
fn expressions_and_specs() {
    let v = [10, 20, 30];
    let s = "a:b";
    assert_eq!(
        fstrs::f!(v.len() " " v[1] + 1:>5 " " v[0]:#x " " v.iter().sum::<i32>():?),
        "3    21 0xa 60"
    );
    assert_eq!(
        fstrs::f!(s.split(':').count() " " (1, 'x'):? " " -v[2]:+),
        "2 (1, 'x') -30"
    );
    assert_eq!(
        fstrs::f!("max=" v.iter().max().unwrap():>5 " sum=" v.iter().sum::<i32>()),
        "max=   30 sum=60"
    );
}

#[test]
fn width_and_precision_variables() {
    let (x, width, prec) = (2.5, 8, 2);
    assert_eq!(fstrs::f!("[" x * 2.0:>width$.prec$ "]"), "[    5.00]");
    assert_eq!(fstrs::f!("[" x:^width$ "]"), "[  2.5   ]");
}

#[test]
fn pieces_with_captures_and_escapes() {
    let (name, n) = ("ann", 3);
    assert_eq!(
        fstrs::f!("{name}: " n * 2 " {{items}} {n:>3}"),
        "ann: 6 {items}   3"
    );
    assert_eq!(fstrs::f!("a" "b" "c"), "abc");
    assert_eq!(fstrs::f!(n), "3");
    assert_eq!(fstrs::f!(r#"raw "quoted" "# n), r#"raw "quoted" 3"#);
}

#[test]
fn string_literals_inside_expressions() {
    let m = HashMap::from([("k", 1)]);
    let s = "a";
    assert_eq!(fstrs::f!("eq=" s == "a" " get=" m["k"]), "eq=true get=1");
    assert_eq!(fstrs::f!("abc".len() " chars"), "3 chars");
    let (x, flag) = (4, true);
    assert_eq!(
        fstrs::f!("neg=" -x " not=" !flag " ref=" &x),
        "neg=-4 not=false ref=4"
    );
}

#[test]
fn generics_with_commas() {
    let v = [1, 2, 2];
    assert_eq!(
        fstrs::f!("unique=" v.iter().map(|x| (*x, ())).collect::<HashMap<_, _>>().len()),
        "unique=2"
    );
    let mut out = String::new();
    fstrs::write!(out, "n=" std::convert::identity::<i32>(5)).unwrap();
    assert_eq!(out, "n=5");
}

#[test]
fn evaluates_each_expression_once_in_order() {
    let calls = Cell::new(0);
    let next = || {
        calls.set(calls.get() + 1);
        calls.get()
    };
    assert_eq!(fstrs::f!(next() " " next() " " next()), "1 2 3");
    assert_eq!(calls.get(), 3);
}

#[test]
fn non_copy_places_are_borrowed() {
    let names = vec![String::from("ann"), String::from("bob")];
    assert_eq!(fstrs::f!(names[1] " " names[0].len()), "bob 3");
    drop(names);
}

#[test]
fn write_and_writeln() {
    let mut out = String::new();
    let n = 4;
    fstrs::write!(out, n * 2).unwrap();
    fstrs::writeln!(out, " " n - 1:03).unwrap();
    fstrs::writeln!(out).unwrap();
    fstrs::write!(out, "{n}").unwrap();
    assert_eq!(out, "8 003\n\n4");
}

#[test]
fn format_args_inline() {
    let x = 5;
    assert_eq!(fstrs::format_args!("x+1=" x + 1).to_string(), "x+1=6");
}

#[allow(clippy::extra_unused_type_parameters)]
fn generic<A, B>() -> u32 {
    3
}

#[test]
fn assert_messages() {
    let v = [1, 2];
    fstrs::assert!(v.len() == 2, "len " v.len());
    fstrs::assert_eq!(generic::<u8, u16>(), 3, "sum " v[0] + v[1]);
    fstrs::assert_ne!(v[0], v[1]);
    fstrs::debug_assert!(true);
    let message =
        std::panic::catch_unwind(|| fstrs::assert_eq!(generic::<u8, u16>(), 4, "got " v[0] * 100))
            .unwrap_err()
            .downcast::<String>()
            .unwrap();
    assert!(message.contains("got 100"), "{message}");
}

#[test]
fn panic_family() {
    let n = 7;
    let message = std::panic::catch_unwind(|| -> () { fstrs::panic!("boom " n * 6) })
        .unwrap_err()
        .downcast::<String>()
        .unwrap();
    assert_eq!(*message, "boom 42");
}

#[test]
fn literal_through_macro_rules() {
    macro_rules! wrap {
        ($fmt:literal, $e:expr) => {
            fstrs::f!($fmt $e)
        };
    }
    let x = 2;
    assert_eq!(wrap!("x+1=", x + 1), "x+1=3");
}

mod named_import_shadows_std {
    use fstrs::{assert_eq, format, println};

    #[test]
    fn works() {
        let xs = [1, 2, 3];
        let s = format!("len=" xs.len());
        assert_eq!(s, "len=3");
        println!("first=" xs[0]);
    }
}

#[test]
fn self_and_keywords() {
    struct S(u8);
    impl S {
        fn show(&self) -> String {
            fstrs::f!("S(" self.0 ")")
        }
    }
    assert_eq!(S(9).show(), "S(9)");
    assert_eq!(fstrs::f!(if 1 > 0 { 'y' } else { 'n' }), "y");
}
