//! What AI agents can read of the store, through the application's MCP server. They can't
//! change it.

use mcp::Tool;
use serde_json::{Value, json};

pub(crate) fn register() {
    mcp::register(
        Tool::new(
            "kv_keys",
            "The keys of the application's durable key-value store (settings, counters, and markers kept in the \
             database), for one scope. Without their values.",
        )
        .optional_text("scope", "Whose keys: a scope such as `user:7`. By default the application's own.")
        .optional_text("prefix", "Only keys that start with this.")
        .closed_world()
        .idempotent()
        .requires("kv.read")
        .handle(|arguments| async move {
            let keys = crate::scope(arguments["scope"].as_str().unwrap_or_default())
                .keys(arguments["prefix"].as_str().unwrap_or_default())
                .await
                .map_err(|error| error.to_string())?;

            Ok(json!({ "keys": keys }))
        }),
    );

    mcp::register(
        Tool::new(
            "kv_get",
            "The value of one key of the application's durable key-value store.",
        )
        .text("key", "The key.")
        .optional_text(
            "scope",
            "Whose value: a scope such as `user:7`. By default the application's own.",
        )
        .closed_world()
        .idempotent()
        .requires("kv.read")
        .handle(|arguments| async move {
            let key = arguments["key"].as_str().unwrap_or_default();
            let value = crate::scope(arguments["scope"].as_str().unwrap_or_default())
                .get::<Value>(key)
                .await
                .map_err(|error| error.to_string())?;

            Ok(json!({ "key": key, "exists": value.is_some(), "value": value }))
        }),
    );
}
