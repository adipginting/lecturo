#[tokio::main]
async fn main() {
    let config = match lecturo_relay::RelayConfig::from_env() {
        Ok(config) => config,
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    };
    if let Err(error) = lecturo_relay::serve(config).await {
        eprintln!("lecturo-relay: {error}");
        std::process::exit(1);
    }
}
