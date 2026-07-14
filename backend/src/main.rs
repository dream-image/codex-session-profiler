use backend::app::start_app;
use backend::config::AppConfig;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let runtime = start_app(AppConfig::from_env()?).await?;
    runtime.wait().await
}
