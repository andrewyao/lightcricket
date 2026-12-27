// Shows what the tracker sees: the very picture it looked at, as a mirror,
// with the points it found. Those it is sure of are filled; those it only
// guesses at, and the game leaves out, are red rings.

const SURE = 0.5;
const USED = "#f2c14e";
const OTHER = "#ffffff";
const GUESS = "#ff6b5b";
const LINES = [[11, 12], [11, 13], [13, 15], [12, 14], [14, 16], [11, 23], [12, 24], [23, 24], [23, 25], [25, 27], [24, 26], [26, 28]];
const POINTS = [0, 11, 12, 13, 14, 15, 16, 23, 24, 25, 26, 27, 28];
// What the game goes by: the shoulders and the wrists.
const GOES_BY = new Set([11, 12, 15, 16]);

export function draw(canvas, picture, marks) {
  const [w, h] = [picture.width, picture.height];
  if (canvas.width !== w || canvas.height !== h) Object.assign(canvas, { width: w, height: h });
  const g = canvas.getContext("2d");
  g.save();
  g.translate(w, 0);
  g.scale(-1, 1);
  g.drawImage(picture, 0, 0);
  if (marks) {
    const unit = h / 100;
    const at = (i) => [marks[i].x * w, marks[i].y * h];
    const sure = (i) => marks[i].visibility > SURE;
    g.lineWidth = unit;
    for (const [a, b] of LINES) {
      g.strokeStyle = sure(a) && sure(b) ? OTHER : GUESS;
      g.setLineDash(sure(a) && sure(b) ? [] : [2 * unit, 2 * unit]);
      g.beginPath();
      g.moveTo(...at(a));
      g.lineTo(...at(b));
      g.stroke();
    }
    g.setLineDash([]);
    for (const i of POINTS) {
      g.beginPath();
      g.arc(...at(i), (GOES_BY.has(i) ? 2.2 : 1.3) * unit, 0, 7);
      if (sure(i)) {
        g.fillStyle = GOES_BY.has(i) ? USED : OTHER;
        g.fill();
      } else {
        g.strokeStyle = GUESS;
        g.stroke();
      }
    }
  }
  g.restore();
}
