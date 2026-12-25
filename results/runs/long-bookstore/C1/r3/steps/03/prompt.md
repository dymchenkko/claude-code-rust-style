Step 3: add discounts.

- Store owners and other teams will write their own kinds of discount, so make discounts
  extensible. A discount looks at a cart (and the catalog) and says how many cents it takes off.
- Built-in discounts: `AuthorDiscount::new(author, percent: u8)` takes `percent`% off every
  copy by that author, and `BulkDiscount::new(min_items: u32, percent: u8)` takes `percent`%
  off the whole subtotal when the cart has at least `min_items` copies. Round amounts down to
  whole cents.
- `PriceCalculator::new()`, `add_discount(&mut self, discount)` which takes any discount by
  value (built-in or user-written), and `total_cents(&self, cart: &Cart, catalog: &Catalog)`:
  the subtotal minus the single largest applicable discount (discounts don't stack).

Include tests, including one with a discount type defined in the test.
