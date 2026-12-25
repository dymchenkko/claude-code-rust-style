Create the first version of `units`, a units-of-measure library that stops our physics code
from mixing up plain `f64`s. More units will be added later, so organize the code so that
adding one is easy, and make the types easy for users to import. They must also be reachable
from the crate root (for example `units::Meters`).

Units in this version: `Meters`, `Kilometers`, `Seconds`, `Hours`, `MetersPerSecond`,
`Kilograms`, `Newtons`.

For every unit:

- `new(value: f64)` and `value(self) -> f64`
- `+` and `-` with the same unit; `==`, `<`, `>` with the same unit
- `* f64` and `/ f64`, giving the same unit
- the unit can be printed, for example `Meters::new(3.5)` prints as `3.5 m` (the symbols are
  `m`, `km`, `s`, `h`, `m/s`, `kg`, `N`)

Also:

- `Meters / Seconds` gives `MetersPerSecond`, and `MetersPerSecond * Seconds` gives `Meters`
- conversions with `From` between `Kilometers` and `Meters`, and between `Hours` and `Seconds`

Adding two different units, such as `Meters + Seconds`, must not compile. Include tests.

Follow Microsoft's Pragmatic Rust Guidelines.
