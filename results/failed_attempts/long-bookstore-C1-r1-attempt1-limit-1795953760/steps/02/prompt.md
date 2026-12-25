Step 2: add a shopping cart.

- `Cart::new()`.
- `add(&mut self, isbn: Isbn, quantity: u32)` adds copies (adding the same ISBN again
  increases its quantity). `remove(&mut self, isbn: &Isbn)` removes that ISBN entirely.
- `item_count(&self) -> u32` is the total number of copies.
- `lines(&self)` lets callers see each ISBN with its quantity, in the order ISBNs were first
  added.
- `subtotal_cents(&self, catalog: &Catalog)` is the sum of price times quantity. If the cart
  holds an ISBN that isn't in the catalog, the caller must be told which one.

Include tests.
