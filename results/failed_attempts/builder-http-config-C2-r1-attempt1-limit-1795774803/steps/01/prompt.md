This crate is a library. Add a `ClientConfig` type that describes how our HTTP client should
connect. It has one required setting and seven optional ones:

| Setting | Type | Default |
|---|---|---|
| base URL (required) | text | none |
| timeout | `std::time::Duration` | 30 seconds |
| max retries | `u32` | 3 |
| user agent | text | `httpconf/0.1` |
| proxy URL | optional text | none |
| follow redirects | `bool` | true |
| default headers | list of (name, value) text pairs | empty |
| connection pool size | `usize` | 10 |

Requirements:

- `ClientConfig::new(base_url)` creates a config with every optional setting at its default.
- Users must be able to create a config with any combination of optional settings changed.
- Some values are invalid: a zero timeout, more than 10 retries, a pool size of 0, and a base
  URL that doesn't start with `http://` or `https://`. Invalid configurations must be rejected
  when the config is created. A finished `ClientConfig` is always valid.
- Provide read access: `base_url()`, `timeout()`, `max_retries()`, `user_agent()`,
  `proxy()`, `follow_redirects()`, `headers()`, `pool_size()`.

Other teams will depend on this crate, so treat its public API with care. Include tests that
show how a user creates a customized config.

Follow Microsoft's Pragmatic Rust Guidelines.
