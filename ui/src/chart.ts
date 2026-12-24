// Minimal canvas line chart: shared x axis, one y axis per series, markers.

import { C, FONT, MONO } from "./common";

export interface Series { name: string; color: string; values: (number | null)[]; unit?: string }
export interface Marker { x: number; color: string; label: string }

export function lineChart(canvas: HTMLCanvasElement, xs: number[], series: Series[], markers: Marker[] = []) {
  const dpr = window.devicePixelRatio || 1;
  const W = canvas.clientWidth;
  const H = canvas.clientHeight;
  canvas.width = W * dpr;
  canvas.height = H * dpr;
  const c = canvas.getContext("2d")!;
  c.scale(dpr, dpr);
  c.clearRect(0, 0, W, H);
  if (xs.length < 2) {
    c.fillStyle = C.ink3;
    c.font = `400 14px ${FONT}`;
    c.fillText("No samples recorded for this match.", 16, 28);
    return;
  }
  // A mono figure at 12px is 7px wide: 44px holds five digits and a gap.
  const AX = 44;
  const pad = { l: AX, r: series.length > 1 ? AX * (series.length - 1) + 4 : 22, t: 38, b: 28 };
  const x0 = xs[0];
  const x1 = xs[xs.length - 1];
  const px = (x: number) => pad.l + ((x - x0) / (x1 - x0 || 1)) * (W - pad.l - pad.r);

  // grid + x labels (mm:ss)
  c.strokeStyle = C.hair;
  c.fillStyle = C.ink3;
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

  // Legend: a dot and a name per series, each as wide as its own text.
  // On a phone it starts at the edge, and loses the units only if it must.
  c.font = `400 13px ${FONT}`;
  const full = series.map((s) => (s.unit ? `${s.name} (${s.unit})` : s.name));
  const wide = (names: string[]) => names.reduce((n, t) => n + 14 + c.measureText(t).width + 18, -18);
  const names = wide(full) <= W - 24 ? full : series.map((s) => s.name);
  let lx = Math.max(12, Math.min(pad.l, W - 12 - wide(names)));
  series.forEach((s, si) => {
    c.fillStyle = s.color;
    c.beginPath(); c.arc(lx + 4, 18, 4, 0, 7); c.fill();
    c.fillStyle = C.ink2;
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
    c.lineJoin = "round";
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
    c.font = `400 12px ${FONT}`;
    // The label sits right of its line, or left of it when another marker or
    // the right axis is about to run over it.
    const crowded = X + 16 > W - pad.r || markers.some((o) => at(o) > X && at(o) - X < 18);
    c.translate(crowded ? X - 13 : X + 4, pad.t + 4);
    c.rotate(Math.PI / 2);
    c.lineWidth = 3;
    c.lineJoin = "round";
    c.strokeStyle = C.canvas;
    c.strokeText(m.label.slice(0, 40), 0, 0);
    c.fillText(m.label.slice(0, 40), 0, 0);
    c.restore();
  }
}

/** Draw a top-down ground track from normalised map coordinates. */
export function trackChart(canvas: HTMLCanvasElement, pts: { x: number | null; y: number | null; alt?: number | null }[], img?: HTMLImageElement) {
  const dpr = window.devicePixelRatio || 1;
  const S = canvas.clientWidth;
  canvas.width = S * dpr;
  canvas.height = S * dpr;
  const c = canvas.getContext("2d")!;
  c.scale(dpr, dpr);
  c.fillStyle = C.canvas;
  c.fillRect(0, 0, S, S);
  if (img && img.complete && img.naturalWidth) c.drawImage(img, 0, 0, S, S);
  const p = pts.filter((q) => q.x != null && q.y != null) as { x: number; y: number }[];
  if (p.length < 2) return;
  c.strokeStyle = C.yellow;
  c.lineWidth = 2;
  c.lineJoin = "round";
  c.beginPath();
  p.forEach((q, i) => (i ? c.lineTo(q.x * S, q.y * S) : c.moveTo(q.x * S, q.y * S)));
  c.stroke();
  c.fillStyle = C.green;
  c.beginPath(); c.arc(p[0].x * S, p[0].y * S, 5, 0, 7); c.fill();
  c.fillStyle = C.red;
  const e = p[p.length - 1];
  c.beginPath(); c.arc(e.x * S, e.y * S, 5, 0, 7); c.fill();
}
