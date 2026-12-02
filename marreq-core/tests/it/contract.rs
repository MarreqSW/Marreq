//! Bind the existing Rocket integration scenarios to the published wire contract.
//! No separate response fixtures or route inventory are maintained here.
use rocket::local::asynchronous::Client;
use rocket::{Build, Rocket};

#[cfg(feature = "api-contract-tests")]
#[path = "../../../tests/api-contract.rs"]
mod verifier;

#[cfg(feature = "api-contract-tests")]
struct WireContract;

#[cfg(feature = "api-contract-tests")]
#[rocket::async_trait]
impl rocket::fairing::Fairing for WireContract {
    fn info(&self) -> rocket::fairing::Info {
        rocket::fairing::Info {
            name: "Consumer wire contract assertions",
            kind: rocket::fairing::Kind::Response,
        }
    }

    async fn on_response<'r>(
        &self,
        request: &'r rocket::Request<'_>,
        response: &mut rocket::Response<'r>,
    ) {
        let media_type = response.content_type().map(|value| value.to_string());
        let body = if media_type.as_deref() == Some("application/json") {
            let bytes = response.body_mut().to_bytes().await.unwrap();
            let text = String::from_utf8_lossy(&bytes).into_owned();
            response.set_sized_body(bytes.len(), std::io::Cursor::new(bytes));
            Some(text)
        } else {
            None
        };
        let input = serde_json::json!({
            "method": request.method().as_str(),
            "path": request.uri().path().as_str(),
            "status": response.status().code,
            "headers": response.headers().iter().map(|header| header.name().as_str().to_owned()).collect::<Vec<_>>(),
            "media_type": media_type,
            "body": body
        });
        verifier::run("verify-response", &[], Some(&input))
            .unwrap_or_else(|error| panic!("{error}"));
    }
}

pub async fn tracked(rocket: Rocket<Build>) -> Result<Client, Box<rocket::Error>> {
    #[cfg(feature = "api-contract-tests")]
    let rocket = rocket.attach(WireContract);
    Client::tracked(rocket).await.map_err(Box::new)
}

#[cfg(feature = "api-contract-tests")]
#[rocket::get("/categories")]
fn incompatible_response() -> rocket::serde::json::Json<serde_json::Value> {
    rocket::serde::json::Json(serde_json::json!([{"title":"missing guaranteed fields"}]))
}

#[cfg(feature = "api-contract-tests")]
#[rocket::async_test]
#[should_panic(expected = "wire schema violation")]
async fn response_assertions_reject_real_http_schema_drift() {
    let client = tracked(rocket::build().mount("/api", rocket::routes![incompatible_response]))
        .await
        .unwrap();
    client.get("/api/categories").dispatch().await;
}
