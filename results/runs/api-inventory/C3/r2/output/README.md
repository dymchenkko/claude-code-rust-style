# stockroom

Tracks a shop's inventory: items, stock levels and stock value.

```rust
use stockroom::{Category, Inventory};

let mut inv = Inventory::new();
inv.add("APPLE", "Apple", 45, Category::Grocery)?;
inv.restock("APPLE", 200)?;
inv.sell("APPLE", 30)?;
assert_eq!(inv.quantity_of("APPLE"), Some(170));
# Ok::<(), stockroom::Error>(())
```

Every mutating operation either succeeds or returns a `stockroom::Error`
and leaves the inventory unchanged.
