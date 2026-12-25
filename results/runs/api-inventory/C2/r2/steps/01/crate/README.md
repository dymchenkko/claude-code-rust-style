# stockroom

Tracks a shop's inventory: items, stock levels, and the value of stock on hand.
Intended as a shared foundation for point-of-sale and reporting tools.

```rust
use stockroom::{Category, Inventory};

let mut inventory = Inventory::new();
inventory.add("TV-55", "55\" Television", 49_999, Category::Electronics)?;
inventory.restock("TV-55", 4)?;
inventory.sell("TV-55", 1)?;
assert_eq!(inventory.quantity_of("TV-55"), Some(3));
# Ok::<(), stockroom::InventoryError>(())
```

All fallible operations return `InventoryError` and leave the inventory
unchanged on failure. `Category` is `#[non_exhaustive]`; more categories will
be added in future releases.
