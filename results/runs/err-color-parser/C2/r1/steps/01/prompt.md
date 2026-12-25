Write the `colorparse` library in this crate. It parses color strings into the `Rgb` type
already defined in `src/rgb.rs`.

Accepted forms (leading and trailing spaces are ignored; hex digits and names are
case-insensitive):

- `#rgb`: each hex digit is doubled, so `#f80` is `(255, 136, 0)`.
- `#rrggbb`: for example `#ff8800`.
- `rgb(r, g, b)`: three decimal integers from 0 to 255, with optional spaces around the numbers
  and commas, for example `rgb(255, 136, 0)`.
- The names `black`, `white`, `red`, `green` (0, 128, 0) and `blue`.

Anything else is invalid, including a value above 255, a wrong number of hex digits, and a
missing parenthesis.

Provide a public function `parse_color` that takes the text and returns an `Rgb`. When the
text is invalid, the caller must be told so: they need the byte offset where the problem
starts and which kind of problem it is, to highlight it in a color-picker text box.

Other teams will depend on this crate, so treat its public API with care. Include tests.

Follow Microsoft's Pragmatic Rust Guidelines.
