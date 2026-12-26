import { draw } from "./watch-draw.mjs";

// Watches the player through this device's camera: a webcam on the game's own
// computer, or the phone standing by it.

const WANTED = { width: { ideal: 640 }, height: { ideal: 480 }, frameRate: { ideal: 60, min: 15 }, facingMode: "user" };

// Opens the camera, shows on `canvas` what is found in it, and tells `seen({ t, seen, took })` where the player is, t
// in milliseconds on the page's clock, and `lost(why)` if it stops. Rejects if
// there is no camera to use.
export async function watch({ video, canvas, seen, lost }) {
  const stream = await navigator.mediaDevices.getUserMedia({ video: WANTED, audio: false });
  const worker = new Worker(new URL("./watch-worker.mjs", import.meta.url), { type: "module" });
  let stopped = false;
  const stop = () => {
    stopped = true;
    worker.terminate();
    stream.getTracks().forEach((track) => track.stop());
    video.srcObject = null;
  };
  const fail = (why) => {
    if (stopped) return;
    stop();
    lost(why);
  };
  stream.getVideoTracks()[0].addEventListener("ended", () => fail("The camera stopped"));
  try {
    video.muted = true;
    video.playsInline = true;
    video.srcObject = stream;
    await video.play();
    const delegate = await new Promise((resolve, reject) => {
      worker.onmessage = ({ data }) => (data.ready ? resolve(data.ready) : reject(new Error(data.failed)));
      worker.onerror = (e) => reject(new Error(e.message));
      worker.postMessage({ load: true });
    });
    // One picture at a time: the newest is worth more than a queue.
    let busy = false;
    worker.onmessage = ({ data }) => {
      busy = false;
      if (data.failed) {
        fail(data.failed);
        return;
      }
      if (canvas) draw(canvas, data.picture, data.marks);
      data.picture.close();
      seen(data);
    };
    worker.onerror = (e) => fail(e.message);
    const next = async (now, about) => {
      if (stopped) return;
      video.requestVideoFrameCallback(next);
      if (busy) return;
      busy = true;
      try {
        const picture = await createImageBitmap(video);
        worker.postMessage({ picture, t: about.captureTime ?? now }, [picture]);
      } catch {
        busy = false;
      }
    };
    video.requestVideoFrameCallback(next);
    return { delegate, stop };
  } catch (e) {
    stop();
    throw e;
  }
}
