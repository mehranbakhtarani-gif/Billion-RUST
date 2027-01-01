use sqlx::postgres::PgPoolOptions;
use std::{env, error::Error};

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let database_url = env::var("DATABASE_URL")?;
    let pool = PgPoolOptions::new()
        .max_connections(1)
        .connect(&database_url)
        .await?;

    accounting_infrastructure::MIGRATOR.run(&pool).await?;
    pool.close().await;
    Ok(())
}
