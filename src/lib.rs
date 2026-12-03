//! A durable key-value store for Laravel for Rust applications.
//!
//! The cache is for what may be lost. This is for what may not: a setting an administrator
//! chose, the number of the next invoice, the moment of the last sync. Values are kept in one
//! table of your database, as JSON, and read back as the type you ask for.
//!
//! ```no_run
//! # async fn example() -> laravel::Result<()> {
//! kv::set("site.name", "Acme").await?;
//! let name: Option<String> = kv::get("site.name").await?;
//!
//! let number = kv::increment("invoices.last", 1).await?;
//! # Ok(())
//! # }
//! ```
//!
//! See the [README](https://github.com/swissrust/key-value-for-laravel-rust) for the guide.

mod commands;
mod config;
mod provider;
mod store;
mod tools;

use serde::Serialize;
use serde::de::DeserializeOwned;

pub use config::KvConfig;
pub use provider::KvServiceProvider;
pub use store::{Memory, Store};

/// The values of a scope: of a user, a team, or anything else you name, such as `user:7`.
pub fn scope(scope: &str) -> Store {
    Store::of(scope)
}

/// The application's own values.
pub fn store() -> Store {
    Store::of("")
}

/// The value of a key, or `None` when there is none. See [`Store::get`].
///
/// # Errors
///
/// Fails when the database can't be read, or the value isn't of the type asked for.
pub async fn get<T: DeserializeOwned>(key: &str) -> laravel::Result<Option<T>> {
    store().get(key).await
}

/// The value of a key, or a fallback when there is none. See [`Store::get_or`].
///
/// # Errors
///
/// Fails when [`get`] does.
pub async fn get_or<T: DeserializeOwned>(key: &str, fallback: T) -> laravel::Result<T> {
    store().get_or(key, fallback).await
}

/// Stores a value under a key. See [`Store::set`].
///
/// # Errors
///
/// Fails when the key can't be one, the value is too large, or the database can't be written.
pub async fn set<T: Serialize + ?Sized>(key: &str, value: &T) -> laravel::Result<()> {
    store().set(key, value).await
}

/// Whether a key has a value.
///
/// # Errors
///
/// Fails when the database can't be read.
pub async fn has(key: &str) -> laravel::Result<bool> {
    store().has(key).await
}

/// Removes a key. Returns whether it had a value.
///
/// # Errors
///
/// Fails when the database can't be written.
pub async fn forget(key: &str) -> laravel::Result<bool> {
    store().forget(key).await
}

/// Adds to a counter and returns what it is now. See [`Store::increment`].
///
/// # Errors
///
/// Fails when the key holds something that isn't a counter, or the database can't be written.
pub async fn increment(key: &str, by: i64) -> laravel::Result<i64> {
    store().increment(key, by).await
}

/// Takes from a counter and returns what it is now.
///
/// # Errors
///
/// Fails when [`increment`] does.
pub async fn decrement(key: &str, by: i64) -> laravel::Result<i64> {
    store().decrement(key, by).await
}
