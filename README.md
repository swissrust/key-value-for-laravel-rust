# Key-Value for Laravel Rust

[![Tests](https://github.com/swissrust/key-value-for-laravel-rust/actions/workflows/tests.yml/badge.svg)](https://github.com/swissrust/key-value-for-laravel-rust/actions/workflows/tests.yml)
[![Crates.io](https://img.shields.io/crates/v/key-value-for-laravel-rust.svg)](https://crates.io/crates/key-value-for-laravel-rust)
[![License](https://img.shields.io/crates/l/key-value-for-laravel-rust.svg)](LICENSE.md)

A durable key-value store for [Laravel for Rust](https://laravel.com/rust) applications. Settings, counters, and markers that are kept in your database and must not be lost.

An administrator closes sign-ups on Friday evening. The next invoice needs the number after 141. The nightly import has to know where it stopped. Each is a single value. None deserves a table, a model, and a migration of its own, and none may sit in the cache, which is allowed to forget.

```rust
// A setting somebody chose. It is still there after a deploy, a restart, and a cache flush.
kv::set("signup.open", &false).await?;
let open: bool = kv::get_or("signup.open", true).await?; // false

// The next invoice number, after 141. Two requests at the same moment get 142 and 143, never the same one.
let number = kv::increment("invoices.last", 1).await?; // 142

// Where the nightly import stopped.
kv::set("import.orders.until", "2026-12-02T23:59:00Z").await?;
let until: Option<String> = kv::get("import.orders.until").await?; // Some("2026-12-02T23:59:00Z")
```

All three are rows of one table, `key_values`, in the database you already have:

```sh
laravel kv:list
```

```text
┌─────────────────────┬────────────────────────┐
│ Key                 ┆ Value                  │
╞═════════════════════╪════════════════════════╡
│ import.orders.until ┆ "2026-12-02T23:59:00Z" │
│ invoices.last       ┆ 142                    │
│ signup.open         ┆ false                  │
└─────────────────────┴────────────────────────┘
```

What you get over doing it by hand:

| By hand | With this store |
| --- | --- |
| A table with one row, a migration, and a query for each value | One line to write, one to read |
| A text column that you parse on every read | The type you ask for, and an error when the value isn't of that type |
| `SELECT`, add one, `UPDATE`, and now and then two invoices with one number | `kv::increment`, which hands out each number once, across processes and servers |
| The cache, until somebody flushes it | The database, backed up with the rest |

It isn't for what should expire, for what you search by its value, or for secrets. See [what it doesn't do](#what-it-doesnt-do).

- [The cache, or this](#the-cache-or-this)
- [Installation](#installation)
- [Values](#values)
- [Counters](#counters)
- [Scopes](#scopes)
- [Settings as a struct](#settings-as-a-struct)
- [Reading often](#reading-often)
- [Commands and agents](#commands-and-agents)
- [Configuration](#configuration)
- [What it doesn't do](#what-it-doesnt-do)

## The cache, or this

| | The framework's cache | This store |
| --- | --- | --- |
| For | What can be made again: a rendered page, the answer of a slow query | What can't: a setting somebody chose, the last invoice number, when a sync last ran |
| When it is gone | Nothing is lost | Something is |
| Lives in | Memory, Redis, or the database, and may be flushed | One table of your database, backed up with the rest |
| Expires | Yes | No |

If losing the value would be a bug, it belongs here. If it would only be slower, it belongs in the cache.

It is also what you reach for before adding a table with one row: `settings`, `counters`, `sync_state`.

## Installation

```sh
cargo add key-value-for-laravel-rust
```

Register the provider in `src/app.rs`, and create the table:

```rust
Application::configure().with_providers(|providers| {
    providers.add(kv::KvServiceProvider);
})
```

```sh
laravel migrate
```

## Values

A value is anything `serde` can write, and is read back as the type you ask for:

```rust
kv::set("site.name", "Acme").await?;
kv::set("signup.open", &true).await?;
kv::set("signup.allowed_domains", &vec!["example.com", "example.org"]).await?;

let name: Option<String> = kv::get("site.name").await?;
let open: bool = kv::get_or("signup.open", false).await?;
let domains: Vec<String> = kv::get_or("signup.allowed_domains", Vec::new()).await?;
```

| | |
| --- | --- |
| `kv::get::<T>(key)` | The value, or `None` |
| `kv::get_or(key, fallback)` | The value, or the fallback |
| `kv::set(key, &value)` | Stores the value, replacing what was there |
| `kv::has(key)` | Whether the key has a value |
| `kv::forget(key)` | Removes the key. Tells whether it had a value |

A key is any text of up to 190 bytes without line breaks or other control characters. Dots make groups that are easy to list: `site.name`, `site.logo`. A value holds up to a mebibyte as JSON. A key or a value that doesn't fit is refused with an error, and nothing is stored.

Reading a value as a type it isn't, such as text as a number, is an error and not `None`: a setting that silently reads as "not set" is how wrong defaults reach production.

```rust
kv::set("site.name", "Acme").await?;

kv::get::<String>("site.name").await?;  // Some("Acme")
kv::get::<String>("site.motto").await?; // None: the key has no value
kv::get::<u32>("site.name").await;      // Err: The value of `site.name` isn't what was asked for
```

## Counters

```rust
let number = kv::increment("invoices.last", 1).await?; // 1, then 2, then 3
let left = kv::decrement("seats.free", 1).await?;      // -1 for a key without a value
```

A key without a value counts from zero. Adding and reading happen in one transaction, in which the database locks the counter's row (SQLite locks the whole database): two requests that count at the same time get two different numbers, across processes and servers. That makes it fit for numbering invoices or orders.

A counter is read like any value: `kv::get::<i64>("invoices.last")`.

A counter is a key that was only ever counted. `kv::set` on it stores an ordinary value, and the next `kv::increment` fails with *`invoices.last` holds a value that isn't a counter.* The same goes for a key that was set first. To start a counter at a number, count that far once, while the key has no value:

```rust
if !kv::has("invoices.last").await? {
    kv::increment("invoices.last", 141).await?; // The next invoice is 142.
}
```

To move a counter that exists, `kv::forget` it and count again.

## Scopes

The application's own values are one scope. A user, a team, or anything else can have its own:

```rust
let preferences = kv::scope(&format!("user:{}", user.id));

preferences.set("theme", "dark").await?;
preferences.set("locale", "de").await?;

let theme: String = preferences.get_or("theme", "system".to_owned()).await?; // "dark"
let keys = preferences.keys("").await?;                                      // ["locale", "theme"]
let removed = preferences.clear().await?;                                    // 2
```

A key belongs to its scope: `theme` of `user:1`, `theme` of `user:2`, and the application's own `theme` are three values.

A scope has everything the functions above have, and:

| | |
| --- | --- |
| `.all()` | Every key of the scope with its value |
| `.keys("site.")` | The keys that start with a prefix |
| `.clear()` | Removes every key of the scope: call it when what the scope belongs to is deleted |

`kv::store()` is the application's own scope, for `all`, `keys`, and `clear`.

## Settings as a struct

A group of settings that belong together is one value:

```rust
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MailSettings {
    pub from_name: String,
    pub footer: String,
    pub digest: bool,
}

let mut settings: MailSettings = kv::get_or("mail", MailSettings::default()).await?;
settings.digest = true;
kv::set("mail", &settings).await?;
```

`#[serde(default)]` lets you add a field later without breaking what is already stored.

## Reading often

By default every read is one indexed query. For values that every request reads, remember them in memory:

```ini
KV_REMEMBER_SECONDS=30
```

A value that was read, also the fact that a key has none, is then kept for that long. A change made through the store is known at once in the process that made it. Other processes, and changes made directly in the table, catch up when the memory runs out, so a setting can be stale for up to that many seconds on another server. Counters are always counted in the database.

## Commands and agents

```sh
laravel kv:set signup.open true
laravel kv:get signup.open
laravel kv:list site.
laravel kv:forget signup.open
laravel kv:set theme dark --scope user:7
```

`kv:set` takes JSON, and stores what isn't JSON as text:

| Command | Stores | Read it as |
| --- | --- | --- |
| `kv:set signup.open true` | `true` | `bool` |
| `kv:set site.name Acme` | `"Acme"` | `String` |
| `kv:set shop.zip 8001` | `8001`, a number | `u32`, not `String` |
| `kv:set shop.zip '"8001"'` | `"8001"`, a text | `String` |

`kv:get` prints the value as JSON, and exits with `1` when the key has none. `kv:list` takes the start of the keys to list. `kv:set` on a counter makes it an ordinary value, as `kv::set` does.

With the [MCP package](https://crates.io/crates/mcp-for-laravel-rust) and `KV_AGENT_TOOLS=true`, agents can read, and only read:

| Tool | Answers |
| --- | --- |
| `kv_keys` | The keys of a scope, without their values. Takes `scope` and `prefix`, both optional |
| `kv_get` | The value of one key. Takes `key`, and `scope` if it isn't the application's own |

`kv_get` with `{ "key": "signup.open" }` answers `{ "key": "signup.open", "exists": true, "value": false }`. For a key without a value, `exists` is `false` and `value` is `null`.

Values are whatever you stored, so the tools are off unless you turn them on. There is no tool that writes.

A caller with a token of its own (`MCP_TOKENS`) needs an ability for these tools: `kv.read` for `kv_keys`, `kv_get`. The owner of `MCP_TOKEN` and `mcp:serve` at the terminal may call them all.

The package ships an [agent skill](https://agentskills.io), which `laravel mcp:install` writes to `.agents/skills`.

## Configuration

| Variable | Default | |
| --- | --- | --- |
| `KV_REMEMBER_SECONDS` | `0` | How long a value that was read is remembered in memory |
| `KV_AGENT_TOOLS` | `false` | Whether agents may read keys and values |

## What it doesn't do

- **It doesn't expire values.** What should disappear by itself belongs in the cache.
- **It doesn't encrypt.** Values are stored as JSON, readable by whoever reads the database. Encrypt a secret before you store it, or keep it in the environment.
- **It doesn't query by value.** There is no "every user whose theme is dark". Data you search belongs in a table of its own.
- **It doesn't keep a history.** A value that is replaced is gone.
- **It doesn't tell other processes about a change.** With `KV_REMEMBER_SECONDS`, they notice when their memory runs out.

## License

MIT. See [LICENSE.md](LICENSE.md).
