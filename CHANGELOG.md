# Changelog

## 0.3.0

- Needs Laravel for Rust 0.2 and MCP for Laravel Rust 2. An application on Laravel for Rust 0.1 stays on version 0.2 of this package. Nothing else changes: no code or configuration of an application needs to be touched for this package.

## 0.2.1

- The documentation on docs.rs builds again. The framework's database needs a driver to build since Laravel for Rust 0.1.6; the feature `docs-rs` chooses SQLite for the documentation only. Nothing changes for applications.

## 0.2.0

- The tools for agents need an ability from callers with a token of their own: `kv.read` for `kv_keys`, `kv_get`. Nothing changes for `MCP_TOKEN` and for `mcp:serve`.
- Needs MCP for Laravel Rust 1.2.

## 0.1.0

- `kv::set`, `kv::get`, `kv::get_or`, `kv::has`, and `kv::forget`: values of any type `serde` can write, kept in one table of the application's database and read back as the type asked for.
- `kv::increment` and `kv::decrement`: counters that hand out each number once, across processes.
- `kv::scope` for the values of a user, a team, or anything else, with `all`, `keys`, and `clear`.
- `KV_REMEMBER_SECONDS` remembers values that were read in memory.
- `kv:get`, `kv:set`, `kv:forget`, and `kv:list`.
- The read-only tools `kv_keys` and `kv_get` for agents, off by default, and an agent skill.
