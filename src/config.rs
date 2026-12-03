use laravel::config::Section;

/// The store's configuration, read from the `KV_*` environment variables.
#[derive(Debug, Clone, Section)]
pub struct KvConfig {
    /// How many seconds a value that was read is remembered in memory. `0` reads the database
    /// every time. A change is known at once in the process that made it, and after this many
    /// seconds in every other.
    #[env("KV_REMEMBER_SECONDS", default = 0)]
    pub remember_seconds: u64,
    /// Whether AI agents may read keys and values through the application's MCP server.
    #[env("KV_AGENT_TOOLS", default = false)]
    pub agent_tools: bool,
}
