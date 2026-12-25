# stockroom

Tracks a shop's inventory: registered items, their stock levels, and total stock value.

```rust
use stockroom::{Category, Inventory};

let mut inventory = Inventory::new();
inventory.add("APL-1", "Apple", 45, Category::Grocery)?;
inventory.restock("APL-1", 200)?;
inventory.sell("APL-1", 20)?;
assert_eq!(inventory.quantity_of("APL-1"), Some(180));
# Ok::<(), stockroom::Error>(())
```

Every mutating operation either succeeds completely or returns a `stockroom::Error`
and leaves the inventory unchanged.
