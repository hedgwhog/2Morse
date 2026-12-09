use gloo_net::http::Request;
use serde::{Deserialize, Serialize};

#[derive(Clone, Deserialize)]
pub struct Message {
    pub id: i64,
    pub nick: String,
    pub morse: String,
}

#[derive(Serialize)]
struct NewMessage {
    nick: String,
    morse: String,
}

#[derive(Deserialize)]
struct ErrorReply {
    error: String,
}

// Get messages under condition
pub async fn fetch_messages(after: i64) -> Result<Vec<Message>, String> {
    let url = format!("api.cgi?after={}", after);
    let response = Request::get(&url).send().await.map_err(|e| e.to_string())?;

    if !response.ok() {
        return Err(format!("server error {}", response.status()));
    }
    response.json::<Vec<Message>>().await.map_err(|e| e.to_string())
}

// send message (including error message)
pub async fn send_message(nick: String, morse: String) -> Result<(), String> {
    let body = NewMessage { nick, morse };
    let response = Request::post("api.cgi")
        .json(&body)
        .map_err(|e| e.to_string())?
        .send()
        .await
        .map_err(|e| e.to_string())?;

    if response.ok() {
        return Ok(());
    }
    match response.json::<ErrorReply>().await {
        Ok(reply) => Err(reply.error),
        Err(_) => Err(format!("server error {}", response.status())),
    }
}
