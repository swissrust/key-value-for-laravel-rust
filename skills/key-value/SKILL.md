---
name: key-value
description: Stores and reads durable settings, counters, and markers in a Laravel for Rust application with the key-value-for-laravel-rust package (the `kv` crate), which keeps them in one table of the application's database. Use when the application needs to keep a single value that must survive restarts and cache flushes and must not be lost, such as "a setting the admin can change", "a maintenance or sign-up switch", "the next invoice or order number", "when the last sync ran" or its cursor, or "a per-user preference"; before adding a table with one row or a column for one preference; or when the code mentions `kv::get`, `kv::set`, `kv::increment`, or `kv::scope`.
---

# Key-Value

The `kv` crate keeps values in one table, `key_values`, of the application's database, as JSON. They don't expire, and they are read back as the type that is asked for.

| The value | Belongs in |
| --- | --- |
| Losing it would be a bug: a setting somebody chose, a counter, a sync cursor, a preference | `kv` |
| Losing it would only make something slower: a computed result, a rendered page | The framework's cache |
| It should expire by itself | The cache |
| You search or sort by it, or it is a list that grows | A table of its own |
| It is a secret: an API key, a token | The environment, or encrypt it before `kv::set` |
| It changes with the deployment, not at runtime | Configuration and `.env` |

Setup, once: `providers.add(kv::KvServiceProvider);` in `src/app.rs`, then `laravel migrate`.

## Values

```rust
kv::set("signup.open", &false).await?;
kv::set("site.name", "Acme").await?;
kv::set("signup.allowed_domains", &vec!["example.com", "example.org"]).await?;

let open: bool = kv::get_or("signup.open", true).await?;      // false
let name: Option<String> = kv::get("site.name").await?;       // Some("Acme")
let known: bool = kv::has("site.motto").await?;               // false
let removed: bool = kv::forget("site.name").await?;           // true: it had a value
```

- `set` takes a reference to anything `serde` can write, and replaces what was there. All functions return `laravel::Result`.
- Name keys in groups with dots: `site.name`, `mail.footer`. A key is 1 to 190 bytes without line breaks; a value is at most 1 MiB as JSON. Anything else is an error.
- Settings that belong together are one struct under one key:

  ```rust
  #[derive(Default, Serialize, Deserialize)]
  #[serde(default)]
  pub struct MailSettings {
      pub from_name: String,
      pub digest: bool,
  }

  let mut settings: MailSettings = kv::get_or("mail", MailSettings::default()).await?;
  settings.digest = true;
  kv::set("mail", &settings).await?;
  ```

  `#[serde(default)]` lets a field be added later without breaking what is stored.

## Counters

```rust
let number = kv::increment("invoices.last", 1).await?; // 1, then 2, then 3
let left = kv::decrement("seats.free", 1).await?;
let current: Option<i64> = kv::get("invoices.last").await?;
```

`increment` hands out each number once, across processes and servers. A key without a value counts from zero. To start at a number, count that far once: `if !kv::has("invoices.last").await? { kv::increment("invoices.last", 141).await?; }`.

## Per user, per team

```rust
let preferences = kv::scope(&format!("user:{}", user.id));

preferences.set("theme", "dark").await?;
let theme: String = preferences.get_or("theme", "system".to_owned()).await?;
let keys: Vec<String> = preferences.keys("").await?;   // Every key; pass a prefix to narrow
let everything = preferences.all().await?;             // BTreeMap<String, serde_json::Value>
preferences.clear().await?;                            // When the user is deleted
```

A scope has `get`, `get_or`, `set`, `has`, `forget`, `increment`, and `decrement` too. `kv::store()` is the application's own scope, for `all`, `keys`, and `clear`.

## Mistakes to avoid

| Mistake | Instead |
| --- | --- |
| `get`, add one, `set` for a number | `kv::increment`. Two requests at once would hand out the same number |
| `kv::set` on a counter, or `increment` on a key that was set | The key stops being a counter, and `increment` fails with "holds a value that isn't a counter". Only count a counter. To move it, `forget` it and `increment` by the new number |
| Reading as another type than was stored, such as `get::<String>` for `8001` | It is an error, not `None`. Read the type that was stored |
| Treating the error of a wrong type as "not set" with `.ok()` or `unwrap_or_default()` | Let it fail with `?`: a wrong default would reach production unseen |
| `UPDATE key_values` with SQL in application code | With `KV_REMEMBER_SECONDS` set, reads stay stale. Go through `kv` |
| Storing an API key or a token as it is | Values are plain JSON in the database |
| A table, a model, and a migration for one row | One key |
| Forgetting a deleted user's scope | `kv::scope(..).clear().await?` where the user is deleted |

## Configuration

| Variable | Default | |
| --- | --- | --- |
| `KV_REMEMBER_SECONDS` | `0` | How long a value that was read is kept in memory. `0` is one indexed query per read. Above it, a change made through `kv` is seen at once in the process that made it, and up to that many seconds later in the others. Counters always count in the database |
| `KV_AGENT_TOOLS` | `false` | Whether agents may read keys and values over MCP. Don't turn it on unasked: it shows every value |

## Commands

```sh
laravel kv:list site.
laravel kv:get signup.open
laravel kv:set signup.open true
laravel kv:set theme dark --scope user:7
laravel kv:forget signup.open
```

Each takes `--scope`. `kv:set` reads its value as JSON and stores what isn't JSON as text, so `kv:set shop.zip 8001` stores a number; write `'"8001"'` for a text. `kv:get` exits with `1` when the key has no value. There is no command that counts.

## MCP tools

Only with `mcp-for-laravel-rust` registered and `KV_AGENT_TOOLS=true`. Both only read, and need the ability `kv.read` from a caller with a token of its own.

| Tool | Arguments | Answers |
| --- | --- | --- |
| `kv_keys` | `scope`, `prefix`, both optional | `{ "keys": ["site.name"] }` |
| `kv_get` | `key`, and `scope`, optional | `{ "key": "site.name", "exists": true, "value": "Acme" }` |

## Testing

The package has no test helpers. With `refresh_database` in the application's `src/testing.rs`, each test has an empty `key_values` table:

```rust
use laravel::testing::prelude::*;

#[laravel::test]
async fn sign_ups_can_be_closed(_app: Application) -> laravel::Result<()> {
    kv::set("signup.open", &false).await?;

    assert_eq!(kv::get::<bool>("signup.open").await?, Some(false));
    assert_eq!(kv::increment("invoices.last", 1).await?, 1);

    Ok(())
}
```

The README has more: "Reading often" and "What it doesn't do".
