---
name: key-value
description: Stores and reads durable settings, counters, and markers in a Laravel for Rust application with the key-value-for-laravel-rust package (the `kv` crate). Use when the application needs to keep a single value that must survive restarts and must not be lost (a site or feature setting an admin can change, the next invoice or order number, the time or cursor of the last sync, a per-user preference), before adding a table with one row for it, or when the code mentions `kv::get`, `kv::set`, `kv::increment`, or `kv::scope`.
---

# Key-Value

The `kv` crate keeps values in one table of the application's database. They don't expire.

## This or the cache

- Losing the value would be a bug (a setting, a counter, a sync cursor): `kv`.
- Losing it would only make something slower (a computed result): the framework's cache.

Before adding a table that would hold one row, or a column on `users` for one preference, use `kv`.

## Values

```rust
kv::set("signup.open", &true).await?;
let open: bool = kv::get_or("signup.open", false).await?;
let name: Option<String> = kv::get("site.name").await?;
kv::forget("site.name").await?;
```

- Name keys in groups with dots: `site.name`, `mail.footer`.
- Reading a value as the wrong type is an error, not `None`. Read it as the type it was stored as.
- Settings that belong together are one struct under one key, with `#[serde(default)]` so that fields can be added later.

## Counters

```rust
let number = kv::increment("invoices.last", 1).await?;
```

Use this, not `get` then `set`, whenever two requests could count at once: `increment` hands out each number once. Don't `set` a counter to read-modify-write it.

## Per user, per team

```rust
let preferences = kv::scope(&format!("user:{}", user.id));
preferences.set("theme", "dark").await?;
```

When the user is deleted, `preferences.clear().await?`.

## From a terminal

`laravel kv:list`, `kv:get <key>`, `kv:set <key> <json>`, `kv:forget <key>`, each with `--scope`.

## What not to do

- Don't store secrets (API keys, tokens) unencrypted: values are plain JSON in the database.
- Don't store what you need to search by value, or lists that grow without end. That is a table.
- Don't write to `key_values` with SQL in application code: with `KV_REMEMBER_SECONDS` set, reads would stay stale.
- Don't turn on `KV_AGENT_TOOLS` without being asked: it lets agents read every value.
