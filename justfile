# Every gate a commit must pass.
check: fmt test clippy wasm web

fmt:
    cargo fmt --check

test:
    cargo test --workspace

clippy:
    cargo clippy --workspace --all-targets -- -D warnings
    cargo clippy -p client --target wasm32-unknown-unknown -- -D warnings

wasm:
    cargo check -p game -p art -p client --target wasm32-unknown-unknown

web:
    cd crates/client && trunk build

# Play it at http://127.0.0.1:8080
serve:
    cd crates/client && trunk serve --release --address 127.0.0.1 --port 8080

# Headless PNGs of the stadium, the stance, and the replay cameras.
scenes out="target/scenes":
    cargo run --release -p client --example scenes -- {{out}}

# Build against ../lightrender instead of the pinned rev (not committed).
link:
    mkdir -p .cargo
    printf '[patch."https://github.com/andrewyao/lightrender"]\nlightrender = { path = "../lightrender/crates/lightrender" }\nlightmath = { path = "../lightrender/crates/lightmath" }\nlightaudio = { path = "../lightrender/crates/lightaudio" }\n' > .cargo/config.toml

# Back to the pinned rev.
unlink:
    rm -f .cargo/config.toml

# Record a silent clip of the bot playing, with `just serve` running in another terminal.
demo out="target/demo.mp4" seconds="40":
    cd scripts/demo && npm install --silent
    node scripts/demo/record.mjs {{out}} {{seconds}}
