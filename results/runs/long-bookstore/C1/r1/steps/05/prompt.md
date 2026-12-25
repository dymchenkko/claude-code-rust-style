Step 5: tie it together for the web application.

Add a `Bookstore` that owns a `Catalog`, an `Inventory` and a `PriceCalculator`:

- `Bookstore::new(catalog, inventory, calculator)`.
- `place_order(&self, cart: &Cart)` checks out the cart against the inventory and, on success,
  returns the order total in cents (`u64`) after discounts. If the cart can't be priced or
  isn't in stock, nothing changes and the caller is told why.
- `stock_of(&self, isbn: &Isbn) -> u32`.

The web application creates one `Bookstore` at startup. Its request handlers run on many
threads at once and all place orders against it, and its admin dashboard reads stock levels at
the same time. Include tests.
