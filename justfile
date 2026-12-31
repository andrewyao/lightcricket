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

# The same, with the Camera way to bat, which is off everywhere else.
serve-camera:
    cd crates/client && LIGHTCRICKET_CAMERA=1 trunk serve --release --address 127.0.0.1 --port 8080

# The pairing relay for batting with a phone, deployed to Cloudflare.
relay:
    cd relay && npx --yes wrangler@4 deploy

# The relay, at ws://127.0.0.1:8787. Open the game with
# ?relay=ws://127.0.0.1:8787/pair/ to use it.
relay-dev:
    cd relay && npx --yes wrangler@4 dev --ip 0.0.0.0 --port 8787

# The web client, built into the iPhone app's bundle.
ios-web:
    cd crates/client && trunk build --release --no-sri true --public-url / --dist ../../ios/web

# The iPhone app, for the simulator.
ios: ios-web
    cd ios && xcodegen && xcodebuild -project LightCricket.xcodeproj -scheme LightCricket -destination 'generic/platform=iOS Simulator' -derivedDataPath build build -quiet

# The iPhone app, installed and opened on the paired iPhone. Unlock it first.
phone: ios-web
    #!/usr/bin/env bash
    set -euo pipefail
    cd ios
    xcodegen
    id=$(xcodebuild -project LightCricket.xcodeproj -scheme LightCricket -showdestinations 2>/dev/null | sed -n 's/.*platform:iOS, arch:[^,]*, id:\([^,]*\), name:.*/\1/p' | head -1)
    [ -n "$id" ] || { echo "No iPhone found: connect and unlock it." >&2; exit 1; }
    xcodebuild -project LightCricket.xcodeproj -scheme LightCricket -destination "id=$id" -derivedDataPath build -allowProvisioningUpdates -allowProvisioningDeviceRegistration build -quiet
    xcrun devicectl device install app --device "$id" build/Build/Products/Debug-iphoneos/LightCricket.app
    xcrun devicectl device process launch --device "$id" com.andrewyao.lightcricket

# Plays a game on the largest and smallest iPhones, in simulators of those names.
ios-test: ios-web
    cd ios && xcodegen && xcodebuild -project LightCricket.xcodeproj -scheme LightCricket -destination 'platform=iOS Simulator,name=iPhone 17 Pro Max' -destination 'platform=iOS Simulator,name=iPhone SE (3rd generation)' -derivedDataPath build test -quiet

# The Mac app, signed only to run on this Mac.
mac: ios-web
    cd ios && xcodegen && xcodebuild -project LightCricket.xcodeproj -scheme LightCricketMac -derivedDataPath build CODE_SIGN_STYLE=Manual CODE_SIGN_IDENTITY=- DEVELOPMENT_TEAM= build -quiet
    open "ios/build/Build/Products/Debug/Light Cricket.app"

# Plays a game in the Mac app, out of sight: its window is there but see-through.
mac-test: ios-web
    cd ios && xcodegen && xcodebuild -project LightCricket.xcodeproj -scheme LightCricketMac -destination 'platform=macOS' -derivedDataPath build CODE_SIGN_STYLE=Manual CODE_SIGN_IDENTITY=- DEVELOPMENT_TEAM= ID_SUFFIX=.test test -quiet

# Headless PNGs of the stadium, the stance, and the replay cameras.
scenes out="target/scenes":
    cargo run --release -p client --example scenes -- {{out}}

# Pictures of the web build at fixed moments of each shot, on a computer and a
# phone, by both hands, with a contact sheet for each. Needs Google Chrome,
# which it runs hidden. `only` picks some: just moments target/moments pull
moments out="target/moments" only=".":
    cd crates/client && trunk build --release --dist ../../target/moments-page
    cd scripts/demo && npm install --silent
    node scripts/demo/moments.mjs target/moments-page {{out}} '{{only}}'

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

# Pictures of every screen, on a computer and a phone, and each kind of match
# played to its end. Needs Google Chrome, which it runs hidden.
tour out="target/tour" only=".":
    cd crates/client && trunk build --release --dist ../../target/moments-page
    cd scripts/demo && npm install --silent
    node scripts/demo/tour.mjs target/moments-page {{out}} '{{only}}'
