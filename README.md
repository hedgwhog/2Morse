### 2Morse

A "notes" app, in which you can secretly send messages in morse code to others.

How do you open the messages, try to find out yourself first!

<details>
<summary>Give up? Open this dropdown for the answer.</summary>

<br>

Hold your mouse on the clock for **3 seconds**. 

Click outside the window or press `Esc` to hide it again.

If the clock shows `14:32.07` instead of `14:32:07`, that means a new message appeared. 

(The last `:` becomes `.`. )

</details>

#### Requirements

- Rust: `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh`
- Browser target: `rustup target add wasm32-unknown-unknown`
- Trunk: `brew install trunk`
- Chrome or Edge (for floating window)

#### Run locally

```sh
cd /path/to/2Morse
./build.sh
cd server && cargo run -- serve
```

Open http://127.0.0.1:8080 and click **Open notes**. The first build takes a few minutes.
