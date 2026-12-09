mod api;
mod morse;

use api::Message;
use gloo_storage::{LocalStorage, Storage};
use gloo_timers::callback::Interval;
use leptos::ev;
use leptos::prelude::*;
use leptos::task::spawn_local;
use wasm_bindgen::JsCast;

// hotkeys + positions
const DOT: usize = 0;
const DASH: usize = 1;
const NEXT: usize = 2;
const SPACE: usize = 3;
const BACK: usize = 4;
const SEND: usize = 5;
const REVEAL: usize = 6;
const PANIC: usize = 7;

const KEY_LABELS: [&str; 8] = [
    "Dot", "Dash", "Next letter", "Space", "Backspace", "Send", "Reveal (hold)", "Panic",
];

fn default_keys() -> Vec<String> {
    let keys = ["j", "k", "l", " ", "Backspace", "Enter", "h", "Escape"];
    keys.iter().map(|k| k.to_string()).collect()
}

// Capital and normal counts the same
fn normalize_key(key: &str) -> String {
    if key.chars().count() == 1 {
        key.to_lowercase()
    } else {
        key.to_string()
    }
}

fn key_name(key: &str) -> String {
    if key == " " {
        "Space".to_string()
    } else {
        key.to_string()
    }
}

// app
#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Notes,
    Morse,
}

// app data
#[derive(Clone, Copy)]
struct State {
    mode: RwSignal<Mode>,
    clock: RwSignal<String>,
    pressed_at: RwSignal<Option<f64>>, // when the mouse pressed down
    messages: RwSignal<Vec<Message>>,
    seen_id: RwSignal<i64>, // latest message id you have seen (needed for notifications)
    nick: RwSignal<String>,
    letters: RwSignal<Vec<String>>,
    current: RwSignal<String>, // current letter being pressed
    status: RwSignal<String>,
    reveal: RwSignal<bool>,
    show_settings: RwSignal<bool>,
    show_cheat: RwSignal<bool>,
    keys: RwSignal<Vec<String>>,
    capturing: RwSignal<Option<usize>>, // which hotkey is waiting for a new key
    feed: NodeRef<leptos::html::Div>,
}

impl State {
    fn new() -> State {
        let saved_keys: Vec<String> = LocalStorage::get("keys").unwrap_or_default();
        let keys = if saved_keys.len() == 8 { saved_keys } else { default_keys() };

        State {
            mode: RwSignal::new(Mode::Notes),
            clock: RwSignal::new(String::new()),
            pressed_at: RwSignal::new(None),
            messages: RwSignal::new(Vec::new()),
            seen_id: RwSignal::new(LocalStorage::get("seen_id").unwrap_or(0)),
            nick: RwSignal::new(LocalStorage::get("nick").unwrap_or_default()),
            letters: RwSignal::new(Vec::new()),
            current: RwSignal::new(String::new()),
            status: RwSignal::new(String::new()),
            reveal: RwSignal::new(false),
            show_settings: RwSignal::new(false),
            show_cheat: RwSignal::new(false),
            keys: RwSignal::new(keys),
            capturing: RwSignal::new(None),
            feed: NodeRef::new(),
        }
    }

    // checks for unseen message
    fn has_unread(self) -> bool {
        let me = self.nick.get_untracked();
        let seen = self.seen_id.get_untracked();
        self.messages
            .with_untracked(|list| list.iter().any(|m| m.id > seen && m.nick != me))
    }

    fn last_message_id(self) -> i64 {
        self.messages
            .with_untracked(|list| list.last().map(|m| m.id).unwrap_or(0))
    }

    fn mark_seen(self) {
        let last = self.last_message_id();
        if last > self.seen_id.get_untracked() {
            self.seen_id.set(last);
            let _ = LocalStorage::set("seen_id", last);
        }
    }

    // updates the clock after new message (4 times a second)
    fn tick(self) {
        let now = js_sys::Date::new_0();
        let separator = if self.has_unread() { "." } else { ":" };
        self.clock.set(format!(
            "{:02}:{:02}{}{:02}",
            now.get_hours(),
            now.get_minutes(),
            separator,
            now.get_seconds()
        ));

        if let Some(start) = self.pressed_at.get_untracked() {
            if js_sys::Date::now() - start >= 3000.0 {
                self.pressed_at.set(None);
                self.open_morse();
            }
        }
    }

    fn open_morse(self) {
        self.mode.set(Mode::Morse);
        self.mark_seen();
        self.scroll_feed_down();
    }

    fn go_to_notes(self) {
        self.mode.set(Mode::Notes);
        self.reveal.set(false);
        self.show_settings.set(false);
        self.show_cheat.set(false);
        self.capturing.set(None);
        self.pressed_at.set(None);
    }

    fn scroll_feed_down(self) {
        request_animation_frame(move || {
            if let Some(feed) = self.feed.get_untracked() {
                feed.set_scroll_top(feed.scroll_height());
            }
        });
    }

    // ask server if new message exist
    fn poll(self) {
        spawn_local(async move {
            let after = self.last_message_id();
            let Ok(new_messages) = api::fetch_messages(after).await else {
                return;
            };
            if new_messages.is_empty() {
                return;
            }

            self.messages.update(|list| {
                for message in new_messages {
                    let last_id = list.last().map(|m| m.id).unwrap_or(0);
                    if message.id > last_id {
                        list.push(message);
                    }
                }
                // Keep only the newest 100
                if list.len() > 100 {
                    let extra = list.len() - 100;
                    list.drain(0..extra);
                }
            });

            if self.mode.get_untracked() == Mode::Morse {
                self.mark_seen();
                self.scroll_feed_down();
            }
        });
    }

    fn add_symbol(self, symbol: char) {
        self.current.update(|code| {
            if code.len() < 7 {
                code.push(symbol);
            }
        });
    }

    // current letter in the message. If wrong, return the message
    fn commit_letter(self) -> bool {
        let code = self.current.get_untracked();
        if code.is_empty() {
            return true;
        }
        if morse::decode_letter(&code).is_none() {
            self.status.set("unknown letter".to_string());
            return false;
        }
        self.letters.update(|list| list.push(code));
        self.current.set(String::new());
        self.status.set(String::new());
        true
    }

    fn add_space(self) {
        if !self.commit_letter() {
            return;
        }
        self.letters.update(|list| {
            let last_is_space = list.last().map(|l| l == "/").unwrap_or(true);
            if !last_is_space {
                list.push("/".to_string());
            }
        });
    }

    fn backspace(self) {
        if !self.current.get_untracked().is_empty() {
            self.current.set(String::new());
        } else {
            self.letters.update(|list| {
                list.pop();
            });
        }
        self.status.set(String::new());
    }

    fn send(self) {
        if !self.commit_letter() {
            return;
        }

        let mut parts = self.letters.get_untracked();
        while parts.last().map(|p| p == "/").unwrap_or(false) {
            parts.pop();
        }
        if parts.is_empty() {
            return;
        }

        let nick = self.nick.get_untracked();
        if nick.trim().is_empty() {
            self.status.set("set a nickname in settings".to_string());
            self.show_settings.set(true);
            return;
        }

        let morse_text = parts.join(" ");
        self.status.set("sending...".to_string());

        spawn_local(async move {
            match api::send_message(nick, morse_text).await {
                Ok(()) => {
                    self.letters.set(Vec::new());
                    self.status.set(String::new());
                    self.poll();
                }
                Err(error) => self.status.set(error),
            }
        });
    }

    fn on_key_down(self, event: web_sys::KeyboardEvent) {
        if self.mode.get_untracked() != Mode::Morse {
            return; // in notes mode the keys just type
        }
        let key = normalize_key(&event.key());

        // Settings
        if let Some(index) = self.capturing.get_untracked() {
            event.prevent_default();
            self.keys.update(|keys| keys[index] = key);
            let _ = LocalStorage::set("keys", self.keys.get_untracked());
            self.capturing.set(None);
            return;
        }

        let keys = self.keys.get_untracked();

        if key == keys[PANIC] {
            event.prevent_default();
            self.go_to_notes();
            return;
        }
        if is_typing_in_a_field(&event) {
            return; // In a field, you can type normally
        }
        if !keys.contains(&key) {
            return;
        }
        event.prevent_default();

        if key == keys[REVEAL] {
            self.reveal.set(true);
            return;
        }
        if event.repeat() {
            return; // holding key doesnt repeat it
        }

        if key == keys[DOT] {
            self.add_symbol('.');
        } else if key == keys[DASH] {
            self.add_symbol('-');
        } else if key == keys[NEXT] {
            self.commit_letter();
        } else if key == keys[SPACE] {
            self.add_space();
        } else if key == keys[BACK] {
            self.backspace();
        } else if key == keys[SEND] {
            self.send();
        }
    }

    fn on_key_up(self, event: web_sys::KeyboardEvent) {
        let key = normalize_key(&event.key());
        if key == self.keys.get_untracked()[REVEAL] {
            self.reveal.set(false);
        }
    }
}

fn is_typing_in_a_field(event: &web_sys::KeyboardEvent) -> bool {
    let Some(target) = event.target() else {
        return false;
    };
    match target.dyn_into::<web_sys::Element>() {
        Ok(element) => element.tag_name() == "INPUT" || element.tag_name() == "TEXTAREA",
        Err(_) => false,
    }
}

// view
#[component]
fn App() -> impl IntoView {
    let s = State::new();

    // Clock
    Interval::new(250, move || s.tick()).forget();

    // Check message
    s.poll();
    Interval::new(3000, move || s.poll()).forget();

    // lose focus if you switch windows
    window_event_listener(ev::keydown, move |e| s.on_key_down(e));
    window_event_listener(ev::keyup, move |e| s.on_key_up(e));
    window_event_listener(ev::blur, move |_| s.go_to_notes());

    view! {
        <div style="display: flex; flex-direction: column; height: 100vh; box-sizing: border-box; padding: 4px">
            <div
                style="user-select: none; -webkit-user-select: none; cursor: pointer"
                on:mousedown=move |_| s.pressed_at.set(Some(js_sys::Date::now()))
                on:mouseup=move |_| s.pressed_at.set(None)
                on:mouseleave=move |_| s.pressed_at.set(None)
            >
                {move || s.clock.get()}
            </div>
            <hr style="width: 100%" />
            {move || match s.mode.get() {
                Mode::Notes => notes_view().into_any(),
                Mode::Morse => morse_view(s).into_any(),
            }}
        </div>
    }
}

// cover
fn notes_view() -> impl IntoView {
    let notes = RwSignal::new(LocalStorage::get::<String>("notes").unwrap_or_default());

    view! {
        <textarea
            style="flex: 1; width: 100%; box-sizing: border-box; resize: none"
            prop:value=move || notes.get()
            on:input=move |e| {
                let text = event_target_value(&e);
                let _ = LocalStorage::set("notes", &text);
                notes.set(text);
            }
        >
        </textarea>
    }
}

fn morse_view(s: State) -> impl IntoView {
    let feed_text = move || {
        let reveal = s.reveal.get();
        s.messages
            .get()
            .into_iter()
            .map(|m| {
                let text = if reveal { morse::decode(&m.morse) } else { m.morse.clone() };
                view! { <div>{m.nick}": "{text}</div> }
            })
            .collect_view()
    };

    let draft_text = move || {
        let letters = s.letters.get();
        let current = s.current.get();
        if s.reveal.get() {
            let current_letter = morse::decode_letter(&current)
                .map(|c| c.to_string())
                .unwrap_or_default();
            format!("{}[{}]", morse::decode(&letters.join(" ")), current_letter)
        } else {
            format!("{} [{}]", letters.join(" "), current)
        }
    };

    view! {
        <div style="flex: 1; display: flex; flex-direction: column; min-height: 0; position: relative">
            // cheat sheet
            <div node_ref=s.feed style="flex: 1; overflow-y: auto; min-height: 0">
                <Show when=move || s.show_cheat.get() fallback=feed_text>
                    {cheat_sheet_view(s)}
                </Show>
            </div>
            <hr style="width: 100%" />
            <div>"> "{draft_text}</div>
            <div>{move || s.status.get()}</div>
            <div>
                <Link label="settings" on_click=move || s.show_settings.set(true) />
                " "
                <Link
                    label="cheat sheet"
                    on_click=move || {
                        s.show_cheat.set(!s.show_cheat.get_untracked());
                        s.scroll_feed_down();
                    }
                />
            </div>
            <Show when=move || s.show_settings.get()>{settings_view(s)}</Show>
        </div>
    }
}

fn settings_view(s: State) -> impl IntoView {
    let key_rows = (0..8)
        .map(|index| {
            let current_key = move || {
                if s.capturing.get() == Some(index) {
                    "press a key...".to_string()
                } else {
                    key_name(&s.keys.get()[index])
                }
            };
            view! {
                <div>
                    {KEY_LABELS[index]}": "{current_key}" "
                    <Link label="change" on_click=move || s.capturing.set(Some(index)) />
                </div>
            }
        })
        .collect_view();

    view! {
        <div style="position: absolute; inset: 0; overflow-y: auto; background: Canvas">
            <div>
                "Nickname: "
                <input
                    maxlength="20"
                    prop:value=move || s.nick.get()
                    on:input=move |e| {
                        let nick = event_target_value(&e);
                        let _ = LocalStorage::set("nick", &nick);
                        s.nick.set(nick);
                    }
                />
            </div>
            {key_rows}
            <Link label="reset keys" on_click=move || {
                s.keys.set(default_keys());
                let _ = LocalStorage::set("keys", default_keys());
            } />
            " "
            <Link label="close" on_click=move || {
                s.show_settings.set(false);
                s.capturing.set(None);
            } />
        </div>
    }
}

fn cheat_sheet_view(s: State) -> impl IntoView {
    // current hotkeys
    let hotkeys = move || {
        let keys = s.keys.get();
        (0..8)
            .map(|index| view! { <div>{KEY_LABELS[index]}": "{key_name(&keys[index])}</div> })
            .collect_view()
    };

    let letters = morse::TABLE
        .iter()
        .map(|(letter, code)| view! { <div>{letter.to_string()}" "{*code}</div> })
        .collect_view();

    view! {
        <div style="display: grid; grid-template-columns: repeat(2, 1fr)">{hotkeys}</div>
        <hr />
        <div style="display: grid; grid-template-columns: repeat(3, 1fr)">{letters}</div>
    }
}

#[component]
fn Link(label: &'static str, on_click: impl Fn() + 'static) -> impl IntoView {
    view! {
        <span
            style="text-decoration: underline; cursor: pointer; user-select: none"
            on:mousedown=|e| e.prevent_default()
            on:click=move |_| on_click()
        >
            {label}
        </span>
    }
}

fn main() {
    console_error_panic_hook::set_once();
    leptos::mount::mount_to_body(App);
}
