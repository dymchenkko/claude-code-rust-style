Step 4: add stock tracking and checkout.

- `Inventory::new()`, `restock(&mut self, isbn: Isbn, quantity: u32)`, and
  `stock_of(&self, isbn: &Isbn) -> u32` (0 for unknown ISBNs).
- `checkout(&mut self, cart: &Cart)` removes the cart's copies from stock all at once. If any
  ISBN doesn't have enough stock, nothing is removed, and the caller must be told which ISBN was
  short, how many were requested and how many are available. On success it returns an `Order`
  listing the ISBNs and quantities bought.

Include tests.
