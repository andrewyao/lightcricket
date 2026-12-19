# Every gate a commit must pass.
check: fmt test clippy wasm web

fmt:
    cargo fmt --check

test:
    cargo test --workspace
    node --test scripts/phone/*.test.mjs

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

# Play with a phone as the bat: the Mac and the phone on the same Wi-Fi.
phone:
    cd crates/client && trunk build --release --no-sri true --public-url / --dist ../../target/phone/web
    node scripts/phone/serve.mjs target/phone/web

# The web client, built into the iPhone app's bundle.
ios-web:
    cd crates/client && trunk build --release --no-sri true --public-url / --dist ../../ios/web

# The iPhone app, for the simulator.
ios: ios-web
    cd ios && xcodegen && xcodebuild -project LightCricket.xcodeproj -scheme LightCricket -destination 'generic/platform=iOS Simulator' -derivedDataPath build build -quiet

# Plays a game on the largest and smallest iPhones, in simulators of those names.
ios-test: ios-web
    cd ios && xcodegen && xcodebuild -project LightCricket.xcodeproj -scheme LightCricket -destination 'platform=iOS Simulator,name=iPhone 17 Pro Max' -destination 'platform=iOS Simulator,name=iPhone SE (3rd generation)' -derivedDataPath build test -quiet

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
