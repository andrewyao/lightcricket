// Places the player's joints in front of the camera, in metres: x toward
// their own right, y up, z out from the camera. Ported from light3dtracker's
// body.py, where the pose model's own shape, centred on the hips, is slid
// away from the camera until it lines up with the picture.

const HFOV = 60;
const MIN_VISIBILITY = 0.5;
// Nose, ears and shoulders: in the picture even when the legs are not.
const STEADY = [0, 7, 8, 11, 12];
const JOINTS = {
  head: [7, 8],
  leftShoulder: [11],
  rightShoulder: [12],
  leftWrist: [15],
  rightWrist: [16],
};

// The least-squares distance at which `shape` lines up with `slopes`: solves
// for (x, y, z) in x - sx z = sx wz - wx and y - sy z = sy wz - wy.
export function distance(shape, slopes) {
  const n = shape.length;
  let [sx, sy, sxx, tx, ty, st] = [0, 0, 0, 0, 0, 0];
  shape.forEach(([wx, wy, wz], i) => {
    const [a, b] = slopes[i];
    const [ta, tb] = [a * wz - wx, b * wz - wy];
    sx += a;
    sy += b;
    sxx += a * a + b * b;
    tx += ta;
    ty += tb;
    st += a * ta + b * tb;
  });
  return -(st - (sx * tx + sy * ty) / n) / (sxx - (sx * sx + sy * sy) / n);
}

export function place(image, world, width, height, hfov = HFOV) {
  const focal = width / 2 / Math.tan((hfov * Math.PI) / 360);
  const slopes = image.map((p) => [((p.x - 0.5) * width) / focal, ((p.y - 0.5) * height) / focal]);
  const shape = world.map((p) => [p.x, p.y, p.z]);
  const away = distance(STEADY.map((i) => shape[i]), STEADY.map((i) => slopes[i]));
  if (!(away > 0)) return null;
  const shown = (i) => {
    const p = image[i];
    return p.visibility > MIN_VISIBILITY && p.x >= 0 && p.x < 1 && p.y >= 0 && p.y < 1;
  };
  const at = (i) => {
    const z = shape[i][2] + away;
    return [-slopes[i][0] * z, -slopes[i][1] * z, z];
  };
  const seen = {};
  for (const [name, from] of Object.entries(JOINTS)) {
    seen[name] = from.every(shown)
      ? from.map(at).reduce((a, b) => a.map((v, k) => v + b[k])).map((v) => v / from.length)
      : null;
  }
  return seen;
}
