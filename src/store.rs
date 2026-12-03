//! The values, in the application's database.

use std::collections::{BTreeMap, HashMap};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use laravel::container::Inject;
use laravel::db;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

/// The longest a key or a scope is, and the largest a value is as JSON.
const LONGEST_NAME: usize = 190;
const LARGEST_VALUE: usize = 1024 * 1024;
/// How many values are remembered at most.
const MOST_REMEMBERED: usize = 10_000;

/// When a value was read, and what it was. `None` is remembered too: the key had no value.
type Remembered = (Instant, Option<Value>);

/// What the provider registers: where values that were read are remembered.
pub struct Memory {
    remember_for: Duration,
    remembered: Mutex<HashMap<(String, String), Remembered>>,
}

impl Memory {
    pub(crate) fn new(remember_seconds: u64) -> Self {
        Self {
            remember_for: Duration::from_secs(remember_seconds),
            remembered: Mutex::new(HashMap::new()),
        }
    }

    fn recall(&self, scope: &str, name: &str) -> Option<Option<Value>> {
        if self.remember_for.is_zero() {
            return None;
        }
        let remembered = self
            .remembered
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());

        remembered
            .get(&(scope.to_owned(), name.to_owned()))
            .filter(|(since, _)| since.elapsed() < self.remember_for)
            .map(|(_, value)| value.clone())
    }

    fn remember(&self, scope: &str, name: &str, value: &Option<Value>) {
        if self.remember_for.is_zero() {
            return;
        }
        let mut remembered = self
            .remembered
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());

        if remembered.len() >= MOST_REMEMBERED {
            let remember_for = self.remember_for;
            remembered.retain(|_, (since, _)| since.elapsed() < remember_for);
        }
        if remembered.len() < MOST_REMEMBERED {
            remembered.insert(
                (scope.to_owned(), name.to_owned()),
                (Instant::now(), value.clone()),
            );
        }
    }

    fn forget(&self, scope: &str, name: &str) {
        self.remembered
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(&(scope.to_owned(), name.to_owned()));
    }

    fn forget_scope(&self, scope: &str) {
        self.remembered
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .retain(|(known, _), _| known != scope);
    }
}

#[derive(db::FromRow)]
struct Row {
    name: String,
    value: Option<String>,
    number: Option<i64>,
}

impl Row {
    /// A counter's value is its number; everything else is JSON.
    fn into_value(self) -> Option<Value> {
        match (self.value, self.number) {
            (Some(json), _) => serde_json::from_str(&json).ok(),
            (None, Some(number)) => Some(Value::from(number)),
            (None, None) => None,
        }
    }
}

/// The values of one scope: the application's own, or those of a user, a team, or anything
/// else you name.
///
/// ```no_run
/// # async fn example() -> laravel::Result<()> {
/// let settings = kv::scope("user:7");
///
/// settings.set("theme", "dark").await?;
/// let theme: Option<String> = settings.get("theme").await?;
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Store {
    scope: String,
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| {
            i64::try_from(since.as_millis()).unwrap_or(i64::MAX)
        })
}

fn refused(message: String) -> laravel::Error {
    laravel::Error::new(500, std::io::Error::other(message))
}

/// A key or a scope: some text without control characters, of a length the column holds.
fn checked<'a>(what: &str, name: &'a str, may_be_empty: bool) -> laravel::Result<&'a str> {
    let fits = name.len() <= LONGEST_NAME
        && (may_be_empty || !name.is_empty())
        && !name.chars().any(char::is_control);

    if fits {
        Ok(name)
    } else {
        Err(refused(format!(
            "`{}` can't be a {what}: it must be 1 to {LONGEST_NAME} characters without line breaks.",
            name.escape_debug()
        )))
    }
}

async fn memory() -> laravel::Result<Inject<Memory>> {
    laravel::container::resolve::<Memory>().await
}

impl Store {
    pub(crate) fn of(scope: &str) -> Self {
        Self {
            scope: scope.to_owned(),
        }
    }

    /// The value of a key, or `None` when there is none.
    ///
    /// # Errors
    ///
    /// Fails when the database can't be read, or when the value isn't of the type asked for:
    /// a value that was stored as text can't be read as a number.
    pub async fn get<T: DeserializeOwned>(&self, key: &str) -> laravel::Result<Option<T>> {
        match self.value(key).await? {
            None => Ok(None),
            Some(value) => serde_json::from_value(value).map(Some).map_err(|error| {
                refused(format!(
                    "The value of `{key}` isn't what was asked for: {error}."
                ))
            }),
        }
    }

    /// The value of a key, or a fallback when there is none.
    ///
    /// # Errors
    ///
    /// Fails when [`get`](Self::get) does.
    pub async fn get_or<T: DeserializeOwned>(&self, key: &str, fallback: T) -> laravel::Result<T> {
        Ok(self.get(key).await?.unwrap_or(fallback))
    }

    /// Whether a key has a value.
    ///
    /// # Errors
    ///
    /// Fails when the database can't be read.
    pub async fn has(&self, key: &str) -> laravel::Result<bool> {
        Ok(self.value(key).await?.is_some())
    }

    /// Stores a value under a key, replacing what was there.
    ///
    /// # Errors
    ///
    /// Fails when the key can't be one, the value is larger than a mebibyte as JSON, or the
    /// database can't be written.
    pub async fn set<T: Serialize + ?Sized>(&self, key: &str, value: &T) -> laravel::Result<()> {
        let (scope, name) = (
            checked("scope", &self.scope, true)?,
            checked("key", key, false)?,
        );
        let json = serde_json::to_string(value)?;
        if json.len() > LARGEST_VALUE {
            return Err(refused(format!(
                "The value of `{key}` is {} bytes as JSON; a value holds {LARGEST_VALUE} at most.",
                json.len()
            )));
        }
        let at = now();

        let updated = db::query!(
            "UPDATE key_values SET value = {json}, number = NULL, updated_at = {at} WHERE scope = {scope} AND name = {name}"
        )
        .update()
        .await?;
        if updated == 0 {
            let inserted = db::query!(
                "INSERT INTO key_values (scope, name, value, number, updated_at) VALUES ({scope}, {name}, {json}, NULL, {at})"
            )
            .insert()
            .await;
            // Somebody else stored the key in the same moment; then this value replaces theirs.
            if inserted.is_err() {
                db::query!(
                    "UPDATE key_values SET value = {json}, number = NULL, updated_at = {at} WHERE scope = {scope} AND name = {name}"
                )
                .update()
                .await?;
            }
        }

        memory().await?.forget(scope, name);
        tracing::debug!(target: "kv", scope, key = name, "A value was stored.");

        Ok(())
    }

    /// Adds to a counter and returns what it is now. A key without a value counts from zero.
    /// Adding and reading happen in one transaction in the database, so two processes that count
    /// at the same time never get the same number.
    ///
    /// # Errors
    ///
    /// Fails when the key holds something that isn't a counter, or the database can't be written.
    pub async fn increment(&self, key: &str, by: i64) -> laravel::Result<i64> {
        let (scope, name) = (
            checked("scope", &self.scope, true)?,
            checked("key", key, false)?,
        );
        let at = now();

        // Adding and reading happen in one transaction: the row is locked from the addition on,
        // so the number that is read is this caller's own. A new key that two processes make at
        // once fails for one of them, which then adds to the other's row on its next try.
        let mut outcome = self.add(scope, name, by, at).await;
        for _ in 0..2 {
            if outcome.is_ok() {
                break;
            }
            outcome = self.add(scope, name, by, at).await;
        }

        memory().await?.forget(scope, name);

        outcome?.ok_or_else(|| refused(format!("`{key}` holds a value that isn't a counter.")))
    }

    /// Adds to a counter in one transaction. `None` when the key holds something else.
    async fn add(&self, scope: &str, name: &str, by: i64, at: i64) -> laravel::Result<Option<i64>> {
        db::transaction(async |tx| {
            let updated = db::query!(
                tx,
                "UPDATE key_values SET number = number + {by}, updated_at = {at} WHERE scope = {scope} AND name = {name} AND value IS NULL"
            )
            .update()
            .await?;
            if updated == 0 {
                let taken = db::query!(tx, "SELECT COUNT(*) FROM key_values WHERE scope = {scope} AND name = {name}")
                    .scalar::<i64>()
                    .await?
                    .unwrap_or(0);
                if taken > 0 {
                    return Ok(None);
                }
                db::query!(
                    tx,
                    "INSERT INTO key_values (scope, name, value, number, updated_at) VALUES ({scope}, {name}, NULL, {by}, {at})"
                )
                .insert()
                .await?;
            }

            db::query!(tx, "SELECT number FROM key_values WHERE scope = {scope} AND name = {name}")
                .scalar::<i64>()
                .await
        })
        .await
    }

    /// Takes from a counter and returns what it is now.
    ///
    /// # Errors
    ///
    /// Fails when [`increment`](Self::increment) does.
    pub async fn decrement(&self, key: &str, by: i64) -> laravel::Result<i64> {
        self.increment(key, by.saturating_neg()).await
    }

    /// Removes a key. Returns whether it had a value.
    ///
    /// # Errors
    ///
    /// Fails when the database can't be written.
    pub async fn forget(&self, key: &str) -> laravel::Result<bool> {
        let (scope, name) = (self.scope.as_str(), key);
        let removed = db::query!("DELETE FROM key_values WHERE scope = {scope} AND name = {name}")
            .delete()
            .await?;
        memory().await?.forget(scope, name);

        Ok(removed > 0)
    }

    /// Removes every key of the scope, such as when the user it belongs to is deleted. Returns
    /// how many there were.
    ///
    /// # Errors
    ///
    /// Fails when the database can't be written.
    pub async fn clear(&self) -> laravel::Result<u64> {
        let scope = self.scope.as_str();
        let removed = db::query!("DELETE FROM key_values WHERE scope = {scope}")
            .delete()
            .await?;
        memory().await?.forget_scope(scope);

        Ok(removed)
    }

    /// Every key of the scope with its value, in alphabetical order.
    ///
    /// # Errors
    ///
    /// Fails when the database can't be read.
    pub async fn all(&self) -> laravel::Result<BTreeMap<String, Value>> {
        let scope = self.scope.as_str();
        let rows: Vec<Row> = db::query!(
            "SELECT name, value, number FROM key_values WHERE scope = {scope} ORDER BY name"
        )
        .select_as()
        .await?;

        Ok(rows
            .into_iter()
            .filter_map(|row| {
                let name = row.name.clone();
                Some((name, row.into_value()?))
            })
            .collect())
    }

    /// The keys of the scope that start with a prefix, in alphabetical order.
    ///
    /// # Errors
    ///
    /// Fails when the database can't be read.
    pub async fn keys(&self, prefix: &str) -> laravel::Result<Vec<String>> {
        Ok(self
            .all()
            .await?
            .into_keys()
            .filter(|key| key.starts_with(prefix))
            .collect())
    }

    async fn value(&self, key: &str) -> laravel::Result<Option<Value>> {
        let (scope, name) = (self.scope.as_str(), key);
        let memory = memory().await?;
        if let Some(value) = memory.recall(scope, name) {
            return Ok(value);
        }

        let row: Option<Row> = db::query!(
            "SELECT name, value, number FROM key_values WHERE scope = {scope} AND name = {name}"
        )
        .select_one_as()
        .await?;
        let value = row.and_then(Row::into_value);
        memory.remember(scope, name, &value);

        Ok(value)
    }
}
