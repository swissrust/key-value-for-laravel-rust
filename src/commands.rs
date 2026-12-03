use laravel::console::{Console, command};
use serde_json::Value;

/// Show the value of a key
#[command("kv:get")]
pub async fn get(
    /// The key.
    key: String,
    /// Whose value: the scope, such as `user:7`. By default the application's own.
    #[arg(long, default_value = "")]
    scope: String,
    console: &mut Console,
) -> laravel::Result<u8> {
    match crate::scope(&scope).get::<Value>(&key).await? {
        Some(value) => {
            console.line(serde_json::to_string_pretty(&value)?);
            Ok(0)
        }
        None => {
            console.warn(format!("`{key}` has no value."));
            Ok(1)
        }
    }
}

/// Store a value under a key
#[command("kv:set")]
pub async fn set(
    /// The key.
    key: String,
    /// The value, as JSON: `true`, `42`, `"text"`, `{"a": 1}`. What isn't JSON is stored as text.
    value: String,
    /// Whose value: the scope, such as `user:7`. By default the application's own.
    #[arg(long, default_value = "")]
    scope: String,
    console: &mut Console,
) -> laravel::Result<u8> {
    let value: Value = serde_json::from_str(&value).unwrap_or(Value::String(value));
    crate::scope(&scope).set(&key, &value).await?;
    console.success(format!("`{key}` is now {value}."));

    Ok(0)
}

/// Remove a key
#[command("kv:forget")]
pub async fn forget(
    /// The key.
    key: String,
    /// Whose value: the scope, such as `user:7`. By default the application's own.
    #[arg(long, default_value = "")]
    scope: String,
    console: &mut Console,
) -> laravel::Result<u8> {
    if crate::scope(&scope).forget(&key).await? {
        console.success(format!("`{key}` was removed."));
    } else {
        console.warn(format!("`{key}` had no value."));
    }

    Ok(0)
}

/// List the keys and their values
#[command("kv:list")]
pub async fn list(
    /// Only keys that start with this.
    prefix: Option<String>,
    /// Whose values: the scope, such as `user:7`. By default the application's own.
    #[arg(long, default_value = "")]
    scope: String,
    console: &mut Console,
) -> laravel::Result<u8> {
    let prefix = prefix.unwrap_or_default();
    let rows: Vec<[String; 2]> = crate::scope(&scope)
        .all()
        .await?
        .into_iter()
        .filter(|(key, _)| key.starts_with(&prefix))
        .map(|(key, value)| [key, shortened(&value.to_string())])
        .collect();

    if rows.is_empty() {
        console.line("No keys.");
    } else {
        console.table(["Key", "Value"], rows);
    }

    Ok(0)
}

/// A value on one line of a table.
fn shortened(json: &str) -> String {
    match json.char_indices().nth(80) {
        Some((end, _)) => format!("{}…", &json[..end]),
        None => json.to_owned(),
    }
}
