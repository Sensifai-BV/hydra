// The hydra behind the opening of the home page: necks rise from one body, and
// light runs down them the way ranges from many sources end in one file.
(() => {
  const canvas = document.getElementById("hydra");
  const hero = document.querySelector(".hero");
  const ctx = canvas && canvas.getContext("2d");
  if (!ctx || !hero) return;

  const still = matchMedia("(prefers-reduced-motion: reduce)");
  const STEPS = 96;

  // Head position from the centre in half-widths, height from the top, size,
  // and phase. Drawn back to front.
  const HEADS = [
    { x: 0.03, y: 0.17, size: 0.78, phase: 0.4 },
    { x: -0.42, y: 0.16, size: 0.85, phase: 2.1 },
    { x: 0.47, y: 0.2, size: 0.88, phase: 5.2 },
    { x: -0.86, y: 0.3, size: 1.12, phase: 0.0 },
    { x: 0.88, y: 0.37, size: 1.08, phase: 3.3 },
    { x: -0.8, y: 0.63, size: 1.0, phase: 4.4 },
    { x: 0.8, y: 0.7, size: 0.96, phase: 1.3 },
  ];

  let width = 0, height = 0, scale = 1, colors = {};
  const look = { x: 0, y: 0, weight: 0 };
  let pointer = null, last = 0, born = 0, frame = 0, visible = true;

  const mix = (a, b, t) => a + (b - a) * t;
  const ease = (t) => 1 - (1 - t) ** 3;

  function resize() {
    const ratio = Math.min(devicePixelRatio || 1, 2);
    width = document.documentElement.clientWidth;
    height = Math.round(hero.getBoundingClientRect().bottom + scrollY + 40);
    scale = Math.min(1.15, Math.max(0.6, width / 1250));
    canvas.width = width * ratio;
    canvas.height = height * ratio;
    canvas.style.height = `${height}px`;
    ctx.setTransform(ratio, 0, 0, ratio, 0, 0);
    const page = getComputedStyle(document.body);
    colors = {
      paper: page.backgroundColor,
      ink: page.color,
      glow: getComputedStyle(hero.querySelector("a")).color,
    };
  }

  // Two slow waves whose periods never line up, so no movement repeats visibly.
  const drift = (time, phase) => 0.65 * Math.sin(time * 0.43 + phase) + 0.35 * Math.sin(time * 0.71 + phase * 2.3);

  function neck(head, time) {
    const side = Math.sign(head.x);
    const s = head.size * scale;
    const mid = width / 2;
    const homeX = mid + head.x * (mid - 46 * s);
    const homeY = head.y * height;
    const hx = homeX + drift(time, head.phase) * 22 * s;
    const hy = homeY + drift(time * 0.8, head.phase * 1.7) * 15 * s;
    const rootX = mid + head.x * width * 0.07;
    const root = height + 70;
    const reach = Math.max(90 * s, Math.abs(homeX - mid) * 0.5);
    // The lower neck follows the head a moment later, which reads as weight.
    const ax = mid + side * Math.abs(homeX - mid) * 1.02 + drift(time - 1.1, head.phase) * 15;
    const bx = homeX - side * reach + drift(time - 0.5, head.phase) * 20 * s;
    const by = homeY - (root - homeY) * 0.1 - 20 * s + drift(time * 0.8 - 0.4, head.phase * 1.7) * 14 * s;
    const points = [];
    for (let i = 0; i <= STEPS; i++) {
      const t = i / STEPS, u = 1 - t;
      const wave = Math.sin(t * 7.5 - time * 0.62 + head.phase) * Math.sin(Math.PI * t) ** 2 * 12 * s;
      const breath = 1 + 0.035 * Math.sin(time * 0.9 + head.phase - t * 5);
      points.push({
        x: u ** 3 * rootX + 3 * u * u * t * ax + 3 * u * t * t * bx + t ** 3 * hx + wave,
        y: u ** 3 * root + 3 * u * u * t * (height * 0.84) + 3 * u * t * t * by + t ** 3 * hy,
        r: mix(29, 10, t ** 0.75) * s * breath,
      });
    }
    points.forEach((p, i) => {
      const a = points[Math.max(0, i - 1)], b = points[Math.min(STEPS, i + 1)];
      const length = Math.hypot(b.x - a.x, b.y - a.y) || 1;
      p.tx = (b.x - a.x) / length;
      p.ty = (b.y - a.y) / length;
      p.nx = -p.ty * side;
      p.ny = p.tx * side;
    });
    return { points, side, s };
  }

  // A smooth curve through a run of points, by the midpoints between them.
  function curve(list) {
    ctx.lineTo(...list[0]);
    for (let i = 1; i < list.length - 1; i++) {
      const [x, y] = list[i], [nx, ny] = list[i + 1];
      ctx.quadraticCurveTo(x, y, (x + nx) / 2, (y + ny) / 2);
    }
    ctx.lineTo(...list[list.length - 1]);
  }

  const SCALE_ROWS = [-0.74, -0.4, -0.06, 0.24];

  function drawNeck({ points, s }, grown, time, phase) {
    const reach = Math.max(2, grown * STEPS);
    const shown = points.slice(0, Math.floor(reach) + 1);
    const at = (p, across, along) => [
      p.x + p.nx * p.r * across + p.tx * along * p.r,
      p.y + p.ny * p.r * across + p.ty * along * p.r,
    ];
    // Detail near the growing tip fades in instead of popping.
    const fresh = (i) => Math.min(1, Math.max(0, (reach - i) / 8));
    const stroke = (alpha, line, color, path) => {
      ctx.globalAlpha = alpha;
      ctx.lineWidth = line;
      ctx.strokeStyle = color;
      ctx.beginPath();
      path();
      ctx.stroke();
    };

    // The far side of the crest, seen behind the neck.
    const spines = (across, height, along) => shown.forEach((p, i) => {
      if (i % 4 || i < 6) return;
      const size = height * (0.75 + 0.35 * (i / STEPS)) * fresh(i);
      ctx.moveTo(...at(p, across, along + 0.42));
      ctx.quadraticCurveTo(...at(p, across - size * 0.55, along + 0.12), ...at(p, across - size, along - 0.62));
      ctx.quadraticCurveTo(...at(p, across - size * 0.35, along - 0.3), ...at(p, across, along - 0.4));
    });
    stroke(0.45, 0.8, colors.ink, () => spines(-0.86, 0.62, 0.45));

    ctx.globalAlpha = 1;
    ctx.fillStyle = colors.paper;
    ctx.beginPath();
    curve(shown.map((p) => at(p, 1, 0)));
    curve([...shown].reverse().map((p) => at(p, -1, 0)));
    ctx.fill();

    stroke(1, 1.35, colors.ink, () => {
      for (const edge of [1, -1]) {
        ctx.moveTo(...at(shown[0], edge, 0));
        curve(shown.map((p) => at(p, edge, 0)));
      }
    });
    stroke(0.95, 1, colors.ink, () => spines(-1, 0.72, 0));

    // Belly plates, each lapping the next, with a hairline of shade.
    stroke(0.5, 0.8, colors.ink, () => {
      ctx.moveTo(...at(shown[0], 0.46, 0));
      curve(shown.map((p) => at(p, 0.46, 0)));
    });
    stroke(0.8, 0.85, colors.ink, () => shown.forEach((p, i) => {
      if (i % 2) return;
      ctx.moveTo(...at(p, 1, 0.12));
      ctx.quadraticCurveTo(...at(p, 0.76, -0.36), ...at(p, 0.46, -0.04));
    }));
    stroke(0.3, 0.7, colors.ink, () => shown.forEach((p, i) => {
      if (i % 2) return;
      ctx.moveTo(...at(p, 0.98, 0.26));
      ctx.quadraticCurveTo(...at(p, 0.86, 0), ...at(p, 0.72, -0.04));
    }));

    // Overlapping scales, smaller towards the back, every other row shifted.
    SCALE_ROWS.forEach((row, k) => {
      const half = k === 0 ? 0.15 : 0.19;
      stroke(0.34 + k * 0.09, 0.75, colors.ink, () => shown.forEach((p, i) => {
        if ((i + k) % 2) return;
        ctx.moveTo(...at(p, row + half, 0.16));
        ctx.bezierCurveTo(...at(p, row + half, -0.3), ...at(p, row - half, -0.3), ...at(p, row - half, 0.16));
      }));
    });

    if (still.matches || grown < 1) return void (ctx.globalAlpha = 1);
    ctx.lineCap = "round";
    for (let k = 0; k < 2; k++) {
      const front = (1 - ((time * 0.07 + phase * 0.31 + k * 0.5) % 1)) * STEPS;
      const bright = Math.min(1, front / 14, (STEPS - front) / 6);
      const TAIL = 18;
      for (let i = 0; i < TAIL; i++) {
        const near = front + i * 0.9;
        const n = Math.floor(near);
        if (n + 2 > STEPS) break;
        const f = near - n, a = points[n], b = points[n + 1], c = points[n + 2];
        stroke(bright * (1 - i / TAIL) ** 1.5, mix(3.6, 0.6, i / TAIL) * s, colors.glow, () => {
          ctx.moveTo(mix(a.x, b.x, f), mix(a.y, b.y, f));
          ctx.lineTo(mix(b.x, c.x, f), mix(b.y, c.y, f));
        });
      }
    }
    ctx.globalAlpha = 1;
    ctx.lineCap = "butt";
  }

  const HORN_BACK = new Path2D("M4-12C-6-17-18-28-37-31C-29-22-19-10-5-5Z");
  const HORN = new Path2D("M13-15C4-26-6-41-29-49C-21-37-9-19 2-8Z");
  const HORN_RINGS = new Path2D("M8-19C5-17 2-15 0-11M3-26C0-24-3-21-5-17M-4-34C-7-32-9-29-10-26M-12-41C-14-39-15-37-16-35M-6-17L-10-10M-15-23L-19-17M-24-28L-27-23");
  const FRILL = new Path2D("M-4-8C-14-9-22-6-31-9C-27-3-25 0-28 5C-20 4-17 7-19 14C-11 10-7 11-4 16C-3 9-2 3 0-1Z");
  const FRILL_RIBS = new Path2D("M-3-6L-29-8M-3-3L-26 4M-2 1L-18 12M-1 4L-5 14");
  const JAW = new Path2D("M-14-6C-11 6 0 11 14 10C28 10 39 8 46 3C47 0 45-1 43-1L8-3Z");
  const JAW_DETAIL = new Path2D("M-4 7L-9 17L3 10M7 10L3 19L15 10M17 10L15 16L23 9M-8 0C2 6 24 7 42 2");
  const JAW_TEETH = new Path2D("M41-1L39.5-7L36-1.200M33-1.500L31.500-5.500L29-1.700M26-1.900L24.500-5L22-2.100M19-2.300L17.700-5L15.500-2.500");
  const TONGUE = new Path2D("M10-2C24-6 34 0 44-3C50-5 54-3 60-6M44-3C50-3 54 0 59 1");
  const SKULL = new Path2D("M-8-9C-2-19 9-21 17-19C22-22 28-20 32-15C36-12 40-13 45-13C51-15 56-13 60-10C65-7 67-2 63 2C58 4 54 2 48 3C38 4 30 2 22 5C12 9 0 10-8 9Z");
  const TEETH = new Path2D("M58 2.300L56.500 11L53 2.400M50 2.600L48.500 7L46 3M43 3.200L41.500 7L39 3.200M36 3.200L34.700 6.500L32.500 3.300M29 3.500L27.500 6.500L25.500 4");
  const FACE = new Path2D("M18-16C25-17 31-13 36-9M20-19L16-24M25-20L23-26M30-17L30-23M36-9C43-8 50-9 56-9M58-8C60.500-8.500 61.500-6 59-5M34-4C42-2 50-2 60-2.500M16-3C22 0 28-1 34-4M46-12L48-10M51-12.500L53-10");
  const CHEEK = new Path2D("M3 6C8 1 8-6 3-12M-2 7C3 1 3-7-2-11M10 5C13 2 13-2 11-5M12-9C15-11 17-10 18-7M7-13C10-15 12-14 13-11M13 1C15-1 18-1 20 1M39-7C41-8 43-7 44-5M45-6C47-7 49-6 50-4");

  function drawHead({ points, side, s }, time, phase, grown) {
    const end = points[STEPS], before = points[STEPS - 5];
    let angle = Math.atan2(end.y - before.y, (end.x - before.x) * side) * 0.55 + drift(time * 1.1, phase * 2) * 0.11;
    if (look.weight > 0.001) {
      const want = Math.atan2(look.y - end.y, Math.abs(look.x - end.x) + 120);
      const near = Math.max(0, 1 - Math.hypot(look.x - end.x, look.y - end.y) / 560);
      angle = mix(angle, want, near * near * (3 - 2 * near) * 0.6 * look.weight);
    }
    const jaw = 0.14 + 0.1 * (0.5 + 0.5 * drift(time * 1.4, phase * 3));

    ctx.save();
    ctx.translate(end.x, end.y);
    ctx.scale(side * s * grown, s * grown);
    ctx.rotate(angle);
    ctx.lineJoin = "round";
    ctx.lineCap = "round";
    ctx.strokeStyle = colors.ink;
    ctx.fillStyle = colors.paper;
    const shape = (path) => { ctx.lineWidth = 1.35 / s; ctx.fill(path); ctx.stroke(path); };
    const detail = (path, alpha) => {
      ctx.globalAlpha = alpha;
      ctx.lineWidth = 0.85 / s;
      ctx.stroke(path);
      ctx.globalAlpha = 1;
    };

    shape(HORN_BACK);
    ctx.save();
    ctx.rotate(drift(time * 1.7, phase) * 0.07);
    shape(FRILL);
    detail(FRILL_RIBS, 0.6);
    ctx.restore();
    shape(HORN);
    detail(HORN_RINGS, 0.6);

    ctx.save();
    ctx.translate(12, 4);
    ctx.rotate(jaw);
    const flick = Math.max(0, Math.sin(time * 0.47 + phase * 4) - 0.86) / 0.14;
    if (flick > 0) {
      ctx.save();
      ctx.scale(0.55 + 0.55 * flick, 1 + 0.3 * Math.sin(time * 9) * flick);
      ctx.strokeStyle = colors.glow;
      detail(TONGUE, Math.min(1, flick * 2));
      ctx.restore();
    }
    shape(JAW);
    detail(JAW_DETAIL, 0.7);
    detail(JAW_TEETH, 1);
    ctx.restore();

    shape(SKULL);
    detail(TEETH, 1);
    detail(FACE, 0.85);
    detail(CHEEK, 0.6);

    const blink = 1 - 0.92 * Math.max(0, 1 - Math.abs(((time + phase * 3) % 6.5) - 0.2) / 0.16);
    ctx.fillStyle = colors.glow;
    ctx.beginPath();
    ctx.ellipse(28, -9.5, 4.6, 3 * blink, 0.3, 0, Math.PI * 2);
    ctx.fill();
    ctx.fillStyle = colors.paper;
    ctx.beginPath();
    ctx.ellipse(28.6, -9.5, 0.9, 2.7 * blink, 0.12, 0, Math.PI * 2);
    ctx.fill();
    ctx.restore();
  }

  function draw(now) {
    const time = still.matches ? 4 : now / 1000;
    ctx.clearRect(0, 0, width, height);
    const narrow = width < 700;
    HEADS.forEach((head, i) => {
      if (narrow && i > 0 && i < 3) return;
      const age = still.matches ? 1 : Math.min(1, Math.max(0, (now - born - i * 160) / 2600));
      if (age === 0) return;
      const body = neck(head, time);
      drawNeck(body, ease(age), time, head.phase);
      if (age > 0.7) drawHead(body, time, head.phase, ease((age - 0.7) / 0.3));
    });
  }

  function tick(now) {
    frame = 0;
    if (!visible || document.hidden) return;
    if (pointer) {
      const follow = 1 - Math.exp(-Math.min(100, now - last) / 450);
      if (look.weight === 0) Object.assign(look, pointer);
      look.x = mix(look.x, pointer.x, follow);
      look.y = mix(look.y, pointer.y, follow);
      look.weight = mix(look.weight, 1, follow);
    }
    last = now;
    draw(now);
    if (!still.matches) frame = requestAnimationFrame(tick);
  }
  const wake = () => { if (!frame) frame = requestAnimationFrame(tick); };
  const refresh = () => { resize(); wake(); };

  born = performance.now();
  refresh();
  new ResizeObserver(refresh).observe(hero);
  addEventListener("resize", refresh);
  matchMedia("(prefers-color-scheme: dark)").addEventListener("change", refresh);
  still.addEventListener("change", refresh);
  new MutationObserver(refresh).observe(document.documentElement, { attributeFilter: ["data-theme"] });
  document.addEventListener("visibilitychange", wake);
  addEventListener("pointermove", (e) => { pointer = { x: e.pageX, y: e.pageY }; }, { passive: true });
  new IntersectionObserver(([entry]) => { visible = entry.isIntersecting; wake(); }).observe(canvas);
})();
