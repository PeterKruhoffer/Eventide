use std::process::ExitCode;

use laravel::Application;
use laravel::foundation::ApplicationBuilder;

fn configure() -> ApplicationBuilder {
    Application::configure().with_routing(|routing, _| {
        routing
            .web(|route| {
                route.get("/", async || "Eventide");
            })
            .health("/up");
    })
}

fn main() -> ExitCode {
    configure().run()
}

#[cfg(test)]
mod tests {
    use laravel::testing::prelude::*;

    #[laravel::test]
    async fn eventide_answers_requests_and_health_probes() {
        let app = super::configure()
            .for_testing(env!("CARGO_MANIFEST_DIR"))
            .create();

        app.get("/").await.assert_ok().assert_see("Eventide");
        app.get("/up").await.assert_ok();
    }
}
