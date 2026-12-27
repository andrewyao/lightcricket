// Finds the player in each picture, off the page's own thread: MediaPipe's
// detection call blocks whatever thread it is on. Pictures come in, places in
// metres go out, and no picture leaves this device.
import { FilesetResolver, PoseLandmarker } from "./vision/vision_bundle.mjs";
import { place } from "./watch-place.mjs";

let finder = null;

async function load() {
  const here = new URL("./vision/", import.meta.url).href;
  const files = await FilesetResolver.forVisionTasks(here, true);
  let failed;
  for (const delegate of ["GPU", "CPU"]) {
    try {
      finder = await PoseLandmarker.createFromOptions(files, {
        baseOptions: { modelAssetPath: `${here}pose_landmarker_lite.task`, delegate },
        runningMode: "VIDEO",
        numPoses: 1,
      });
      return delegate;
    } catch (e) {
      failed = e;
    }
  }
  throw failed;
}

self.onmessage = async ({ data }) => {
  if (data.load) {
    try {
      self.postMessage({ ready: await load() });
    } catch (e) {
      self.postMessage({ failed: String(e) });
    }
    return;
  }
  const { picture, t } = data;
  const began = performance.now();
  let seen = null;
  let marks = null;
  try {
    const { landmarks, worldLandmarks } = finder.detectForVideo(picture, t);
    if (landmarks[0]) {
      seen = place(landmarks[0], worldLandmarks[0], picture.width, picture.height);
      marks = landmarks[0].map(({ x, y, visibility }) => ({ x, y, visibility }));
    }
  } catch (e) {
    picture.close();
    self.postMessage({ failed: String(e) });
    return;
  }
  // The picture goes back with what was found in it, to be shown together.
  self.postMessage({ t, seen, marks, picture, took: performance.now() - began }, [picture]);
};
