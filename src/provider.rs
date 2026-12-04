use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;

use crate::config::KvConfig;
use crate::store::Memory;

laravel::db::migrations!(fn migrations = "database/migrations");

/// Registers the store: the migration for its table, the commands, and the tools for agents.
///
/// ```no_run
/// use laravel::Application;
///
/// Application::configure().with_providers(|providers| {
///     providers.add(kv::KvServiceProvider);
/// });
/// ```
pub struct KvServiceProvider;

impl ServiceProvider for KvServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        let config = app.config().section::<KvConfig>().clone();

        app.discover(env!("CARGO_CRATE_NAME"));
        app.migrations().add(migrations());
        app.instance(Memory::new(config.remember_seconds));

        mcp::skill("key-value", include_str!("../skills/key-value/SKILL.md"));
        if config.agent_tools {
            crate::tools::register();
        }
    }
}
