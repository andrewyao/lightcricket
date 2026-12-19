// Moves the loading bar as the game downloads. `web.rs` moves it the rest of
// the way, from `GAME` on.
const GAME = 0.5;

export default function () {
  return {
    onProgress: ({ current, total }) => {
      const share = total ? Math.min(current / total, 1) : 0;
      document.getElementById("loading-bar")?.style.setProperty("--loaded", share * GAME);
    },
  };
}
