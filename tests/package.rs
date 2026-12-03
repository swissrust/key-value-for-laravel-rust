use kv::KvServiceProvider;
use laravel::config::database::{ConnectionConfig, Database};
use laravel::db;
use laravel::foundation::ApplicationBuilder;
use laravel::testing::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::json;

#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Banner {
    text: String,
    shown: bool,
    views: u32,
}

fn configure(envs: Vec<(&'static str, &'static str)>) -> ApplicationBuilder {
    let mut all = vec![("DB_CONNECTION", "sqlite")];
    all.extend(envs);

    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs(all)
        .with_config(|config, _| {
            config.section_mut::<Database>().add_connection(
                "sqlite",
                ConnectionConfig::new("sqlite::memory:".to_owned()),
            );
        })
        .with_providers(|providers| {
            providers.add(KvServiceProvider);
        })
        .refresh_database()
}

fn create() -> Application {
    configure(Vec::new()).create()
}

fn remembering() -> Application {
    configure(vec![("KV_REMEMBER_SECONDS", "60")]).create()
}

#[laravel::test(app = create)]
async fn values_are_stored_and_read_back_as_their_type(_app: Application) -> laravel::Result<()> {
    assert_eq!(kv::get::<String>("site.name").await?, None);
    assert!(!kv::has("site.name").await?);

    kv::set("site.name", "Acme").await?;
    kv::set("site.open", &true).await?;
    kv::set("site.limits", &vec![10, 20, 30]).await?;
    let banner = Banner {
        text: "Grüezi".to_owned(),
        shown: true,
        views: 3,
    };
    kv::set("site.banner", &banner).await?;

    assert_eq!(
        kv::get::<String>("site.name").await?.as_deref(),
        Some("Acme")
    );
    assert_eq!(kv::get::<bool>("site.open").await?, Some(true));
    assert_eq!(
        kv::get::<Vec<u32>>("site.limits").await?,
        Some(vec![10, 20, 30])
    );
    assert_eq!(kv::get::<Banner>("site.banner").await?, Some(banner));
    assert!(kv::has("site.name").await?);
    assert_eq!(kv::get_or("site.missing", 7).await?, 7);
    assert_eq!(kv::get_or("site.name", "Other".to_owned()).await?, "Acme");

    kv::set("site.name", "Acme AG").await?;
    assert_eq!(
        kv::get::<String>("site.name").await?.as_deref(),
        Some("Acme AG")
    );
    assert!(
        kv::get::<u32>("site.name").await.is_err(),
        "text isn't a number"
    );

    assert!(kv::forget("site.name").await?);
    assert!(!kv::forget("site.name").await?);
    assert_eq!(kv::get::<String>("site.name").await?, None);

    Ok(())
}

#[laravel::test(app = create)]
async fn counters_count(_app: Application) -> laravel::Result<()> {
    assert_eq!(kv::increment("invoices.last", 1).await?, 1);
    assert_eq!(kv::increment("invoices.last", 1).await?, 2);
    assert_eq!(kv::increment("invoices.last", 10).await?, 12);
    assert_eq!(kv::decrement("invoices.last", 2).await?, 10);
    assert_eq!(kv::get::<i64>("invoices.last").await?, Some(10));

    // A value that was set isn't a counter, and a counter that is set stops being one.
    kv::set("site.name", "Acme").await?;
    assert!(kv::increment("site.name", 1).await.is_err());
    assert_eq!(
        kv::get::<String>("site.name").await?.as_deref(),
        Some("Acme")
    );
    kv::set("invoices.last", &100).await?;
    assert_eq!(kv::get::<i64>("invoices.last").await?, Some(100));

    Ok(())
}

#[laravel::test(app = create)]
async fn counting_at_the_same_time_loses_nothing(_app: Application) -> laravel::Result<()> {
    let counted = futures(50).await;

    assert_eq!(counted.len(), 50);
    assert_eq!(kv::get::<i64>("visits").await?, Some(50));
    let mut numbers = counted;
    numbers.sort_unstable();
    numbers.dedup();
    assert_eq!(numbers.len(), 50, "no number was handed out twice");

    Ok(())
}

async fn futures(times: usize) -> Vec<i64> {
    let mut counted = Vec::with_capacity(times);
    let mut running = tokio::task::JoinSet::new();
    let context = laravel::context::Context::current().expect("a context");
    for _ in 0..times {
        running.spawn(
            context
                .clone()
                .scope(async { kv::increment("visits", 1).await }),
        );
    }
    while let Some(number) = running.join_next().await {
        counted.push(number.expect("a task").expect("a number"));
    }
    counted
}

#[laravel::test(app = create)]
async fn every_scope_has_values_of_its_own(_app: Application) -> laravel::Result<()> {
    let anna = kv::scope("user:1");
    let ben = kv::scope("user:2");
    anna.set("theme", "dark").await?;
    anna.set("locale", "de").await?;
    ben.set("theme", "light").await?;
    kv::set("theme", "system").await?;

    assert_eq!(anna.get::<String>("theme").await?.as_deref(), Some("dark"));
    assert_eq!(ben.get::<String>("theme").await?.as_deref(), Some("light"));
    assert_eq!(kv::get::<String>("theme").await?.as_deref(), Some("system"));
    assert_eq!(anna.keys("").await?, ["locale", "theme"]);
    assert_eq!(anna.keys("th").await?, ["theme"]);
    assert_eq!(anna.all().await?.get("locale"), Some(&json!("de")));

    assert_eq!(anna.clear().await?, 2);
    assert!(anna.all().await?.is_empty());
    assert_eq!(ben.get::<String>("theme").await?.as_deref(), Some("light"));

    Ok(())
}

#[laravel::test(app = create)]
async fn what_can_not_be_a_key_or_a_value_is_refused(_app: Application) {
    assert!(kv::set("", "x").await.is_err());
    assert!(kv::set("line\nbreak", "x").await.is_err());
    assert!(kv::set(&"k".repeat(300), "x").await.is_err());
    assert!(kv::scope(&"s".repeat(300)).set("key", "x").await.is_err());
    assert!(
        kv::set("large", &"x".repeat(2 * 1024 * 1024))
            .await
            .is_err()
    );
    assert!(kv::increment("", 1).await.is_err());
}

#[laravel::test(app = remembering)]
async fn remembered_values_are_forgotten_when_they_change(
    _app: Application,
) -> laravel::Result<()> {
    kv::set("site.name", "Acme").await?;
    assert_eq!(
        kv::get::<String>("site.name").await?.as_deref(),
        Some("Acme")
    );

    // A change made behind the store's back isn't seen until the memory runs out.
    db::query!("UPDATE key_values SET value = '\"Changed\"'")
        .update()
        .await?;
    assert_eq!(
        kv::get::<String>("site.name").await?.as_deref(),
        Some("Acme")
    );

    // A change made through the store is seen at once, and so is a missing key that appears.
    assert_eq!(kv::get::<String>("site.motto").await?, None);
    kv::set("site.motto", "Raw").await?;
    assert_eq!(
        kv::get::<String>("site.motto").await?.as_deref(),
        Some("Raw")
    );
    kv::set("site.name", "Acme AG").await?;
    assert_eq!(
        kv::get::<String>("site.name").await?.as_deref(),
        Some("Acme AG")
    );
    kv::increment("count", 1).await?;
    assert_eq!(kv::get::<i64>("count").await?, Some(1));
    kv::increment("count", 1).await?;
    assert_eq!(kv::get::<i64>("count").await?, Some(2));

    Ok(())
}

#[laravel::test(app = create)]
async fn values_are_read_and_written_from_the_command_line(
    app: Application,
) -> laravel::Result<()> {
    app.command("kv:set site.open true")
        .await
        .assert_successful();
    app.command("kv:set site.name Acme")
        .await
        .assert_successful();
    app.command("kv:set theme dark --scope user:1")
        .await
        .assert_successful();

    assert_eq!(kv::get::<bool>("site.open").await?, Some(true));
    assert_eq!(
        kv::get::<String>("site.name").await?.as_deref(),
        Some("Acme")
    );
    assert_eq!(
        kv::scope("user:1").get::<String>("theme").await?.as_deref(),
        Some("dark")
    );

    app.command("kv:get site.name")
        .await
        .assert_successful()
        .assert_output_contains("\"Acme\"");
    app.command("kv:get site.missing").await.assert_exit_code(1);
    let listed = app.command("kv:list site.").await;
    listed.assert_output_contains("site.open");
    assert!(!listed.output().contains("theme"));

    app.command("kv:forget site.name").await.assert_successful();
    assert!(!kv::has("site.name").await?);

    Ok(())
}

#[laravel::test(app = create)]
async fn agents_read_nothing_unless_they_are_let(_app: Application) -> laravel::Result<()> {
    assert!(
        mcp::tools()
            .iter()
            .all(|tool| !tool.name().starts_with("kv_"))
    );
    let _allowed = configure(vec![("KV_AGENT_TOOLS", "true")]).create();
    kv::set("site.name", "Acme").await?;

    let keys = mcp::testing::tool("kv_keys", json!({ "prefix": "site." })).await;
    assert_eq!(keys.assert_ok().structured()["keys"], json!(["site.name"]));
    let value = mcp::testing::tool("kv_get", json!({ "key": "site.name" })).await;
    assert_eq!(value.assert_ok().structured()["value"], "Acme");
    let missing = mcp::testing::tool("kv_get", json!({ "key": "nothing" })).await;
    assert_eq!(missing.assert_ok().structured()["exists"], false);
    assert!(
        mcp::tools()
            .iter()
            .filter(|tool| tool.name().starts_with("kv_"))
            .all(|tool| !tool.changes_something())
    );

    Ok(())
}
