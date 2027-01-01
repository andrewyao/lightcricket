# Assets

- `figures.bin`: the man (format v4), from Quaternius's Universal Base
  Characters and Universal Animation Library, CC0 1.0. `Paint` dresses
  him, so he plays in whites. Cut from lightlifesim's `crates/art/assets/figures.bin`
  to the man, the five clips every figure plays, and a 1024² texture:

  ```sh
  cargo run -p lightrender --example trim_figures -- in.bin figures.bin \
      --bodies 1 --halve 1 --clips Idle_Loop,Walk_Loop,Jog_Fwd_Loop,Sprint_Loop,Jump_Loop
  ```

  `scripts/bake_hands.py` then adds the umpire's hands, open and pointing,
  from his own skeleton at rest.

  `scripts/loosen_clothes.py` then gives him an ordinary build, for the pack
  has only a superhero's: a shirt that hangs straight, a slimmer neck and
  arms, and looser trousers. It does the same for the batter below, whose own
  shirt came as deep in the chest. Run it last, as `bake-batter.sh` does: it
  leaves alone whoever it has already done.

  The second body in it is the batter, in shirt, pads and helmet. His
  clothes and kit are Mint's Cricket Player Character, Cricket Helmet and
  Cricket Pads (<https://mint.gg/free-3d-models/collection/cricket>), CC0
  1.0, on the man's skeleton, with the man's head and trousers.
  `scripts/bake-batter.sh` fetches them and adds him. It also models his
  gloves in `../src/gloves.bin`, which ship inside the wasm; those are our own.
- `../motions.blend`: the throw, the bowler's follow-through, the umpire's wait and the ease of a player
  between balls, keyed on a rig with the men's measurements. Ours: the pack has
  no clip for them. `scripts/motions.py` made it, and writes the tables in
  `crates/client/src/motion_tables.rs` from it after a change in Blender.
