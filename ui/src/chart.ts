// Minimal canvas line chart: shared x axis, one y axis per series, markers.

import { C, MONO } from "./common";

export interface Series { name: string; color: string; values: (number | null)[]; unit?: string }
export interface Marker { x: number; color: string; label: string }

/** Gives back where a time is drawn, for the playhead of a replay (null without samples). */
export function lineChart(canvas: HTMLCanvasElement, xs: number[], series: Series[], markers: Marker[] = []): { px: (t: number) => number; at: (px: number) => number } | null {
  const dpr = window.devicePixelRatio || 1;
  const W = canvas.clientWidth;
  const H = canvas.clientHeight;
  canvas.width = W * dpr;
  canvas.height = H * dpr;
  const c = canvas.getContext("2d")!;
  c.scale(dpr, dpr);
  c.clearRect(0, 0, W, H);
  if (xs.length < 2) {
    c.fillStyle = C.mu;
    c.font = `400 13px ${MONO}`;
    c.fillText("No samples recorded for this battle.", 16, 28);
    return null;
  }
  // A mono figure at 12px is 7px wide: 44px holds five digits and a gap.
  const AX = 44;
  const pad = { l: AX, r: series.length > 1 ? AX * (series.length - 1) + 4 : 22, t: 38, b: 28 };
  const x0 = xs[0];
  const x1 = xs[xs.length - 1];
  const px = (x: number) => pad.l + ((x - x0) / (x1 - x0 || 1)) * (W - pad.l - pad.r);

  // grid + x labels (mm:ss)
  c.strokeStyle = C.ln;
  c.fillStyle = C.mu;
  c.lineWidth = 1;
  c.font = `400 12px ${MONO}`;
  c.textAlign = "center";
  // Fewer time marks on a phone, so they never run into each other.
  const marks = Math.min(6, Math.max(2, Math.floor((W - pad.l - pad.r) / 60)));
  for (let i = 0; i <= marks; i++) {
    const x = x0 + ((x1 - x0) * i) / marks;
    const X = Math.round(px(x)) + 0.5;
    c.beginPath(); c.moveTo(X, pad.t); c.lineTo(X, H - pad.b); c.stroke();
    const m = Math.floor(x / 60), s = Math.floor(x % 60);
    c.fillText(`${m}:${String(s).padStart(2, "0")}`, X, H - 10);
  }
  c.textAlign = "start";
  c.beginPath(); c.moveTo(pad.l, H - pad.b + 0.5); c.lineTo(W - pad.r, H - pad.b + 0.5); c.stroke();

  // Legend: a square and a name per series, each as wide as its own text.
  // On a phone it starts at the edge, and loses the units only if it must.
  c.font = `400 12px ${MONO}`;
  const full = series.map((s) => (s.unit ? `${s.name} (${s.unit})` : s.name));
  const wide = (names: string[]) => names.reduce((n, t) => n + 14 + c.measureText(t).width + 18, -18);
  const names = wide(full) <= W - 24 ? full : series.map((s) => s.name);
  let lx = Math.max(12, Math.min(pad.l, W - 12 - wide(names)));
  series.forEach((s, si) => {
    c.fillStyle = s.color;
    c.fillRect(lx, 14, 8, 8);
    c.fillStyle = C.fg;
    c.fillText(names[si], lx + 14, 22.5);
    lx += 14 + c.measureText(names[si]).width + 18;
  });

  series.forEach((s, si) => {
    const vals = s.values.filter((v): v is number => v != null && isFinite(v));
    if (!vals.length) return;
    let lo = Math.min(...vals), hi = Math.max(...vals);
    if (hi - lo < 1e-6) { hi += 1; lo -= 1; }
    const py = (v: number) => H - pad.b - ((v - lo) / (hi - lo)) * (H - pad.t - pad.b);
    c.strokeStyle = s.color;
    c.lineWidth = 1.75;
    c.lineJoin = "miter";
    c.beginPath();
    let pen = false;
    s.values.forEach((v, i) => {
      if (v == null || !isFinite(v)) { pen = false; return; }
      const X = px(xs[i]), Y = py(v);
      if (pen) c.lineTo(X, Y); else c.moveTo(X, Y);
      pen = true;
    });
    c.stroke();
    // axis labels
    c.fillStyle = s.color;
    c.font = `400 12px ${MONO}`;
    c.textAlign = si === 0 ? "right" : "start";
    const ax = si === 0 ? pad.l - 8 : W - pad.r + 8 + (si - 1) * AX;
    c.fillText(`${hi.toFixed(0)}`, ax, pad.t + 9);
    c.fillText(`${lo.toFixed(0)}`, ax, H - pad.b);
    c.textAlign = "start";
  });

  const at = (m: Marker) => px(Math.min(x1, Math.max(x0, m.x)));
  for (const m of markers) {
    const X = at(m);
    c.strokeStyle = m.color;
    c.lineWidth = 1;
    c.setLineDash([4, 3]);
    c.beginPath(); c.moveTo(X, pad.t); c.lineTo(X, H - pad.b); c.stroke();
    c.setLineDash([]);
    c.fillStyle = m.color;
    c.save();
    c.font = `400 12px ${MONO}`;
    // The label sits right of its line, or left of it when another marker or
    // the right axis is about to run over it.
    const crowded = X + 16 > W - pad.r || markers.some((o) => at(o) > X && at(o) - X < 18);
    c.translate(crowded ? X - 13 : X + 4, pad.t + 4);
    c.rotate(Math.PI / 2);
    c.lineWidth = 3;
    c.lineJoin = "round"; // the dark edge under the letters
    c.strokeStyle = C.bg;
    c.strokeText(m.label.slice(0, 40), 0, 0);
    c.fillText(m.label.slice(0, 40), 0, 0);
    c.restore();
  }
  const clamp = (t: number) => Math.min(x1, Math.max(x0, t));
  return {
    px: (t) => px(clamp(t)),
    at: (X) => clamp(x0 + ((X - pad.l) / (W - pad.l - pad.r)) * (x1 - x0)),
  };
}
