use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::time::{SystemTime, UNIX_EPOCH};

// Spam limits
const MAX_MORSE_LEN: usize = 1200; // around 200 letters
const MAX_NICK_LEN: usize = 20;
const MIN_SECONDS_BETWEEN: i64 = 5;
const MAX_PER_HOUR: i64 = 20;

#[derive(Serialize)]
struct Message {
    id: i64,
    nick: String,
    morse: String,
    time: i64,
}

#[derive(Deserialize)]
struct NewMessage {
    nick: String,
    morse: String,
}

struct Reply {
    status: u16,
    body: String,
}

fn main() {
    let args: Vec<String> = std::env::args().collect();

    if args.len() > 1 && args[1] == "serve" {
        run_dev_server();
    } else {
        run_cgi();
    }
}
// Cpanel
fn run_cgi() {
    let method = std::env::var("REQUEST_METHOD").unwrap_or_default();
    let query = std::env::var("QUERY_STRING").unwrap_or_default();
    let ip = std::env::var("REMOTE_ADDR").unwrap_or_default();
    let length: usize = std::env::var("CONTENT_LENGTH")
        .unwrap_or_default()
        .parse()
        .unwrap_or(0);
    let mut body = String::new();
    if length > 0 {
        let _ = std::io::stdin().take(length as u64).read_to_string(&mut body);
    }

    let reply = handle(&method, &query, &body, &ip);

    print!("Status: {}\r\n", reply.status);
    print!("Content-Type: application/json\r\n");
    print!("Cache-Control: no-store\r\n");
    print!("\r\n");
    print!("{}", reply.body);
}

// Local
fn run_dev_server() {
    let server = tiny_http::Server::http("127.0.0.1:8080").expect("couldnt start port 8080");
    println!("Runs at http://127.0.0.1:8080/launch.html");

    for mut request in server.incoming_requests() {
        let url = request.url().to_string();
        let (path, query) = match url.split_once('?') {
            Some((p, q)) => (p.to_string(), q.to_string()),
            None => (url.clone(), String::new()),
        };

        if path == "/api.cgi" {
            let method = request.method().to_string();
            let ip = request
                .remote_addr()
                .map(|a| a.ip().to_string())
                .unwrap_or_default();
            let mut body = String::new();
            let _ = request.as_reader().read_to_string(&mut body);

            let reply = handle(&method, &query, &body, &ip);
            let header = tiny_http::Header::from_bytes("Content-Type", "application/json").unwrap();
            let response = tiny_http::Response::from_string(reply.body)
                .with_status_code(reply.status)
                .with_header(header);
            let _ = request.respond(response);
        } else {
            serve_file(request, &path);
        }
    }
}

// from frontend dist
fn serve_file(request: tiny_http::Request, path: &str) {
    let mut file_path = path.trim_start_matches('/').to_string();
    if file_path.is_empty() {
        file_path = "index.html".to_string();
    }
    if file_path.contains("..") {
        let _ = request.respond(tiny_http::Response::empty(400));
        return;
    }

    let full_path = format!("../frontend/dist/{}", file_path);
    match std::fs::read(&full_path) {
        Ok(bytes) => {
            let content_type = if file_path.ends_with(".html") {
                "text/html; charset=utf-8"
            } else if file_path.ends_with(".js") {
                "text/javascript"
            } else if file_path.ends_with(".wasm") {
                "application/wasm"
            } else {
                "application/octet-stream"
            };
            let header = tiny_http::Header::from_bytes("Content-Type", content_type).unwrap();
            let _ = request.respond(tiny_http::Response::from_data(bytes).with_header(header));
        }
        Err(_) => {
            let _ = request.respond(tiny_http::Response::from_string("not found").with_status_code(404));
        }
    }
}

// API logic
fn handle(method: &str, query: &str, body: &str, ip: &str) -> Reply {
    let db = match open_database() {
        Ok(db) => db,
        Err(e) => return error(500, &format!("database error: {}", e)),
    };

    if method == "GET" {
        get_messages(&db, query)
    } else if method == "POST" {
        post_message(&db, body, ip)
    } else {
        error(405, "method not allowed")
    }
}

fn get_messages(db: &Connection, query: &str) -> Reply {
    let mut after: i64 = 0;
    for part in query.split('&') {
        if let Some(value) = part.strip_prefix("after=") {
            after = value.parse().unwrap_or(0);
        }
    }

    // Newest 100 messages after `after`, returned oldest first.
    let sql = "SELECT id, nick, morse, time FROM (
                 SELECT id, nick, morse, time FROM messages
                 WHERE id > ?1 ORDER BY id DESC LIMIT 100
               ) ORDER BY id ASC";

    let mut statement = db.prepare(sql).unwrap();
    let rows = statement
        .query_map(params![after], |row| {
            Ok(Message {
                id: row.get(0)?,
                nick: row.get(1)?,
                morse: row.get(2)?,
                time: row.get(3)?,
            })
        })
        .unwrap();

    // .flatten() skips any row that failed to read
    let messages: Vec<Message> = rows.flatten().collect();

    Reply {
        status: 200,
        body: serde_json::to_string(&messages).unwrap(),
    }
}

fn post_message(db: &Connection, body: &str, ip: &str) -> Reply {
    let new: NewMessage = match serde_json::from_str(body) {
        Ok(m) => m,
        Err(_) => return error(400, "invalid json"),
    };

    let nick = new.nick.trim().to_string();
    let morse = new.morse.trim().to_string();

    if nick.is_empty() || nick.chars().count() > MAX_NICK_LEN {
        return error(400, "nickname must be 1-20 characters");
    }
    if morse.is_empty() || morse.len() > MAX_MORSE_LEN {
        return error(400, "message is empty or too long");
    }
    let only_morse = morse.chars().all(|c| c == '.' || c == '-' || c == ' ' || c == '/');
    if !only_morse {
        return error(400, "message may only contain . - / and spaces");
    }

    // Rate limit
    let now = now_seconds();

    let last_time: i64 = db
        .query_row(
            "SELECT COALESCE(MAX(time), 0) FROM messages WHERE ip = ?1",
            params![ip],
            |row| row.get(0),
        )
        .unwrap_or(0);
    if now - last_time < MIN_SECONDS_BETWEEN {
        return error(429, "hold your horses");
    }

    let last_hour: i64 = db
        .query_row(
            "SELECT COUNT(*) FROM messages WHERE ip = ?1 AND time > ?2",
            params![ip, now - 3600],
            |row| row.get(0),
        )
        .unwrap_or(0);
    if last_hour >= MAX_PER_HOUR {
        return error(429, "too many messages.. Continue next hour.");
    }

    // Save
    let result = db.execute(
        "INSERT INTO messages (nick, morse, time, ip) VALUES (?1, ?2, ?3, ?4)",
        params![nick, morse, now, ip],
    );
    if result.is_err() {
        return error(500, "could not save message");
    }

    Reply {
        status: 200,
        body: format!("{{\"id\":{}}}", db.last_insert_rowid()),
    }
}

// Helpers
fn open_database() -> rusqlite::Result<Connection> {
    let path = database_path();
    if let Some(folder) = std::path::Path::new(&path).parent() {
        let _ = std::fs::create_dir_all(folder);
    }

    let db = Connection::open(path)?;
    db.busy_timeout(std::time::Duration::from_secs(3))?;
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS messages (
            id    INTEGER PRIMARY KEY AUTOINCREMENT,
            nick  TEXT NOT NULL,
            morse TEXT NOT NULL,
            time  INTEGER NOT NULL,
            ip    TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS messages_ip ON messages (ip, time);",
    )?;
    Ok(db)
}

// Where the database file lives.
//   - MORSE_DB environment variable if set (for local testing)
//   - on cPanel: ~/morse_data/morse.db in your home folder, outside public_html,
//     so it can never be downloaded. The home folder is worked out from where
//     api.cgi itself is, e.g. /home/hedgnebb/2morse.hedgwhog.com/api.cgi -> /home/hedgnebb
//   - otherwise (local dev server): morse.db in the current folder
fn database_path() -> String {
    if let Ok(path) = std::env::var("MORSE_DB") {
        return path;
    }
    let running_as_cgi = std::env::var("GATEWAY_INTERFACE").is_ok();
    if running_as_cgi {
        if let Some(home) = home_folder() {
            return format!("{}/morse_data/morse.db", home);
        }
    }
    "morse.db".to_string()
}

// "/home/user/anything/api.cgi" -> "/home/user"
fn home_folder() -> Option<String> {
    let program = std::env::current_exe().ok()?;
    let parts: Vec<_> = program.components().take(3).collect();
    if parts.len() < 3 {
        return None;
    }
    let home: std::path::PathBuf = parts.iter().collect();
    Some(home.to_string_lossy().to_string())
}

fn now_seconds() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
}

fn error(status: u16, text: &str) -> Reply {
    Reply {
        status,
        body: serde_json::json!({ "error": text }).to_string(),
    }
}
