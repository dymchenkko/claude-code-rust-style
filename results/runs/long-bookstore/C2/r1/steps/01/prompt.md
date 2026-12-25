We're building `bookshop`, a library for an online bookstore, in several steps. Other teams
will build on it. This is step 1.

Add ISBN handling and a catalog:

- `Isbn::parse(text)` accepts an ISBN-13, either as 13 digits or with hyphens in any
  positions (`978-0-306-40615-7`). The last digit is a checksum: weighting the digits
  alternately 1 and 3 from the left, the sum of all 13 must be a multiple of 10. Wrong length,
  non-digit characters (other than hyphens) and a bad checksum are rejected. Callers need to
  know which of these went wrong.
- An `Isbn` prints as its 13 digits without hyphens, and can be compared, hashed and cloned.
- `Catalog::new()`, and `add(&mut self, isbn: Isbn, title, author, price_cents: u64)`, which
  fails if the ISBN is already in the catalog. Titles and authors are strings.
- `contains(&self, isbn: &Isbn) -> bool`, `get(&self, isbn: &Isbn)` returning the book so
  callers can read its ISBN, title, author and price, and `books_by(&self, author)` returning
  all books by that author.

Include tests.

Follow Microsoft's Pragmatic Rust Guidelines.
