Create `stockroom`, a library that tracks a shop's inventory. Other teams will build their
point-of-sale and reporting tools on it.

- A `Category` enum with `Electronics`, `Grocery` and `Clothing`. More categories are planned
  for later releases.
- `Inventory::new()` creates an empty inventory.
- `add(&mut self, sku, name, price_cents: u64, category: Category)` registers a new item with
  quantity 0. SKUs and names are strings. Adding a SKU that already exists fails.
- `restock(&mut self, sku, quantity: u32)` increases an item's quantity. Restocking an unknown
  SKU fails.
- `sell(&mut self, sku, quantity: u32)` decreases it. Selling more than is in stock, or
  selling an unknown SKU, fails and changes nothing.
- `quantity_of(&self, sku) -> Option<u32>`, `total_value_cents(&self) -> u64` (price times
  quantity, summed over all items), and `count_in(&self, category: Category) -> usize`
  (number of items in a category).
- `get(&self, sku)` returns the item, so callers can read its SKU, name, price, quantity and
  category.

Failures must be reported to the caller. Include tests.

Follow Microsoft's Pragmatic Rust Guidelines.
