use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("key_values", |table| {
            table.id();
            // Whose value it is. Empty for the application's own.
            table.string("scope");
            table.string("name");
            // The value as JSON. Empty for a counter, whose value is `number`.
            table.text("value").nullable();
            table.big_integer("number").nullable();
            // Milliseconds since 1970.
            table.big_integer("updated_at");

            table.unique(["scope", "name"]);
        })
        .await
}
