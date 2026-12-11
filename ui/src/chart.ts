// Minimal canvas line chart: shared x axis, one y axis per series, markers.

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
    c.fillStyle = "#8b918a";
    c.font = "500 14px Barlow, system-ui";
    c.fillText("No samples recorded for this match.", 16, 28);
    return;
  }
  const pad = { l: 52, r: 52 * Math.max(0, series.length - 1) + 12, t: 26, b: 24 };
  const x0 = xs[0];
  const x1 = xs[xs.length - 1];
  const px = (x: number) => pad.l + ((x - x0) / (x1 - x0 || 1)) * (W - pad.l - pad.r);

  // grid + x labels (mm:ss)
  c.strokeStyle = "#23272c";
  c.fillStyle = "#8b918a";
  c.font = '600 13px "Barlow Condensed", system-ui';
  for (let i = 0; i <= 6; i++) {
    const x = x0 + ((x1 - x0) * i) / 6;
    const X = px(x);
    c.beginPath(); c.moveTo(X, pad.t); c.lineTo(X, H - pad.b); c.stroke();
    const m = Math.floor(x / 60), s = Math.floor(x % 60);
    c.fillText(`${m}:${String(s).padStart(2, "0")}`, X - 12, H - 7);
  }

  series.forEach((s, si) => {
    const vals = s.values.filter((v): v is number => v != null && isFinite(v));
    if (!vals.length) return;
    let lo = Math.min(...vals), hi = Math.max(...vals);
    if (hi - lo < 1e-6) { hi += 1; lo -= 1; }
    const py = (v: number) => H - pad.b - ((v - lo) / (hi - lo)) * (H - pad.t - pad.b);
    c.strokeStyle = s.color;
    c.lineWidth = 2;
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
    const ax = si === 0 ? 4 : W - pad.r + 8 + (si - 1) * 52;
    c.fillText(`${hi.toFixed(0)}`, ax, pad.t + 4);
    c.fillText(`${lo.toFixed(0)}`, ax, H - pad.b);
    c.fillText(`${s.name}${s.unit ? ` (${s.unit})` : ""}`, pad.l + si * 130, 14);
  });

  for (const m of markers) {
    const X = px(Math.min(x1, Math.max(x0, m.x)));
    c.strokeStyle = m.color;
    c.setLineDash([4, 3]);
    c.beginPath(); c.moveTo(X, pad.t); c.lineTo(X, H - pad.b); c.stroke();
    c.setLineDash([]);
    c.fillStyle = m.color;
    c.save();
    c.translate(X + 3, pad.t + 4);
    c.rotate(Math.PI / 2);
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
  c.fillStyle = "#111315";
  c.fillRect(0, 0, S, S);
  if (img && img.complete && img.naturalWidth) c.drawImage(img, 0, 0, S, S);
  const p = pts.filter((q) => q.x != null && q.y != null) as { x: number; y: number }[];
  if (p.length < 2) return;
  c.strokeStyle = "#f2c230";
  c.lineWidth = 2;
  c.beginPath();
  p.forEach((q, i) => (i ? c.lineTo(q.x * S, q.y * S) : c.moveTo(q.x * S, q.y * S)));
  c.stroke();
  c.fillStyle = "#4cc77f";
  c.beginPath(); c.arc(p[0].x * S, p[0].y * S, 5, 0, 7); c.fill();
  c.fillStyle = "#e5533f";
  const e = p[p.length - 1];
  c.beginPath(); c.arc(e.x * S, e.y * S, 5, 0, 7); c.fill();
}
