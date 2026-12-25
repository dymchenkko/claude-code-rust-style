//! Shared helpers for hidden tests. Lets one test accept either a plain value,
//! a `Result<T, E>` or an `Option<T>` from the code under test, so the tests
//! don't decide API-shape choices the benchmark is measuring.
#![allow(dead_code)]

pub struct Wrap<T>(pub Option<T>);

impl<T, E> Wrap<Result<T, E>> {
    pub fn value(&mut self) -> T {
        match self.0.take().expect("value taken twice") {
            Ok(v) => v,
            Err(_) => panic!("expected success, got Err"),
        }
    }
    pub fn failed(&mut self) -> bool { self.0.take().expect("taken").is_err() }
}

impl<T> Wrap<Option<T>> {
    pub fn value(&mut self) -> T { self.0.take().expect("taken").expect("expected Some, got None") }
    pub fn failed(&mut self) -> bool { self.0.take().expect("taken").is_none() }
}

impl Wrap<bool> {
    pub fn value(&mut self) -> bool { self.0.take().expect("taken") }
    /// A `bool` result counts as failed when it is `false`.
    pub fn failed(&mut self) -> bool { !self.0.take().expect("taken") }
}

pub trait Plain<T> {
    fn value(&mut self) -> T;
    fn failed(&mut self) -> bool;
}
impl<T> Plain<T> for Wrap<T> {
    fn value(&mut self) -> T { self.0.take().expect("taken") }
    fn failed(&mut self) -> bool { false }
}

/// Unwraps a plain value, `Ok`, or `Some`.
#[macro_export]
macro_rules! v {
    ($e:expr) => {{
        #[allow(unused_imports)]
        use $crate::support::Plain as _;
        $crate::support::Wrap(Some($e)).value()
    }};
}

/// True if the expression returned `Err`, `None` or `false`. Any other plain value counts as not failed.
#[macro_export]
macro_rules! failed {
    ($e:expr) => {{
        #[allow(unused_imports)]
        use $crate::support::Plain as _;
        $crate::support::Wrap(Some($e)).failed()
    }};
}
