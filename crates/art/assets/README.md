# Assets

- `figures.bin`: the man (format v4), from Quaternius's Universal Base
  Characters and Universal Animation Library, CC0 1.0. `Paint` dresses
  him, so he plays in whites. Cut from lightlifesim's `crates/art/assets/figures.bin`
  to the man, the five clips every figure plays, and a 1024² texture:

  ```sh
  cargo run -p lightrender --example trim_figures -- in.bin figures.bin \
      --bodies 1 --halve 1 --clips Idle_Loop,Walk_Loop,Jog_Fwd_Loop,Sprint_Loop,Jump_Loop
  ```
