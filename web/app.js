import { messages } from "./i18n.js";

const root = document.documentElement;
let text = messages[root.lang];
let serviceOffline = false;
function remember(key, value) {
  try {
    localStorage.setItem("netpulse." + key, value);
  } catch {
    // Preferences still apply to this page when storage is disabled.
  }
}
const $ = (id) => document.getElementById(id);
const svg = (id) => '<svg aria-hidden="true"><use href="#' + id + '"/></svg>';
const fmt = (v, n = 2) =>
  v == null
    ? "—"
    : v.toLocaleString(text.locale, {
        minimumFractionDigits: n,
        maximumFractionDigits: n,
      });
const D = 86400000,
  durations = { hour: D / 24, day: D, week: 7 * D, month: 30 * D };
let data = null,
  period = "month",
  zoom = null,
  custom = null,
  gb = false,
  page = 0,
  show = [true, true],
  records = [];
const local = (t, options, locale = text.locale) =>
  new Intl.DateTimeFormat(locale, { timeZone: data.zone, ...options }).format(
    t,
  );
const iso = (t) =>
  local(t, { year: "numeric", month: "2-digit", day: "2-digit" }, "sv-SE");
const time = (t, sec = false) =>
  local(t, {
    hour: "2-digit",
    minute: "2-digit",
    second: sec ? "2-digit" : undefined,
  });
const short = (t) => local(t, { day: "2-digit", month: "2-digit" });
const dateLabel = (t, year = false) =>
  local(t, {
    day: "numeric",
    month: "short",
    year: year ? "numeric" : undefined,
  })
    .replace(" г.", "")
    .replace(".", "");
const stamp = (t) => local(t, { dateStyle: "short", timeStyle: "medium" });
const range = () => [data.a, data.b];
function connectionStatus() {
  if (serviceOffline) return text.offline;
  if (!data) return text.status[0];
  return data.stale && data.last ? text.stale : text.status[data.status];
}
function cards() {
  $("clock").textContent = data.last ? stamp(data.last) : "—";
  document.querySelector(".port").textContent = data.wan;
  $("status").textContent = connectionStatus();
  document
    .querySelector(".online")
    .classList.toggle(
      "offline",
      serviceOffline || data.stale || data.status !== 1,
    );
  document.querySelector("footer span").textContent =
    data.zone + " · " + text.polling(data.step / 1000);
  $("since").textContent =
    (data.first ? text.since + " " + stamp(data.first) + " · " : "") +
    data.zone;
  $("cards").innerHTML = text.cards
    .map((label, j) => {
      const k = j % 2,
        val =
          j < 2
            ? data.speed?.[k]
            : data.today[k] == null
              ? null
              : data.today[k] / 1e9;
      const values =
        j < 2
          ? data.recent.map((v) => v[k])
          : data.spark.map((p) => (p.cut[k] ? null : p.avg[k]));
      const max = Math.max(...values, 0.001);
      const path = values
        .map((v, i) =>
          v == null
            ? ""
            : (values[i - 1] != null ? "L" : "M") +
              ((i * 100) / Math.max(values.length - 1, 1)).toFixed(2) +
              " " +
              (39 - (v / max) * 36).toFixed(1),
        )
        .join("");
      return (
        '<article><div class="card-label"><b>' +
        svg(["down", "up", "dl", "ul"][j]) +
        "</b>" +
        label +
        '</div><div class="value">' +
        fmt(val, val > 0 && val < 0.01 ? 4 : 2) +
        " <small>" +
        (j < 2 ? text.mbps : text.gb) +
        '</small></div><svg class="spark" viewBox="0 0 100 44" preserveAspectRatio="none" aria-hidden="true"><defs><linearGradient id="s' +
        j +
        '" x2="0" y2="1"><stop stop-color="currentColor" stop-opacity=".22"/><stop offset="1" stop-color="currentColor" stop-opacity="0"/></linearGradient></defs><path d="' +
        (path && !values.includes(null) ? path + "V44H0Z" : "") +
        '" fill="url(#s' +
        j +
        ')"/><path d="' +
        path +
        '" stroke="currentColor" stroke-width="1.7" vector-effect="non-scaling-stroke"/></svg></article>'
      );
    })
    .join("");
}
function state(r) {
  return (
    [
      r.today ? text.today : "",
      r.clipped ? text.clipped : "",
      r.partial ? text.incomplete : "",
    ]
      .filter(Boolean)
      .join(" · ") || text.complete
  );
}
const sum = (x, y) => (x == null && y == null ? null : (x ?? 0) + (y ?? 0));
const unit = () => (gb ? text.gb : text.mb);
const divisor = () => (gb ? 1e9 : 1e6);
const column = (key) => text[key] + ", " + unit();
function updateColumns() {
  document.querySelectorAll("[data-column]").forEach((el) => {
    el.textContent = column(el.dataset.column);
  });
}
function table() {
  if (!data) return;
  const value = (v) => (v == null ? "—" : fmt(v / divisor()));
  const max = Math.max(...records.map((r) => sum(...r.bytes)), 1);
  const pages = Math.ceil(records.length / 7);
  page = Math.max(0, Math.min(page, pages - 1));
  const startRow = page * 7,
    stop = Math.min(records.length, startRow + 7);
  const cells = (x, y) =>
    "<td>" +
    value(x) +
    "</td><td>" +
    value(y) +
    "</td><td>" +
    value(sum(x, y)) +
    "</td>";
  updateColumns();
  $("rows").innerHTML = records
    .slice(startRow, stop)
    .map((r) => {
      const [x, y] = r.bytes;
      return (
        '<tr><td><button data-date="' +
        r.date +
        '" title="' +
        text.showDay +
        '">' +
        new Date(r.date + "T00:00:00Z").toLocaleDateString(text.locale, {
          timeZone: "UTC",
          day: "2-digit",
          month: "2-digit",
          year: "numeric",
        }) +
        "</button></td>" +
        cells(x, y) +
        '<td class="bars"><div class="bar"><i style="width:' +
        (100 * x) / max +
        '%"></i><i style="width:' +
        (100 * y) / max +
        '%"></i></div></td><td class="status"><span class="state ' +
        (r.partial ? "missing" : r.today || r.clipped ? "current" : "") +
        '">' +
        state(r) +
        "</span></td></tr>"
      );
    })
    .join("");
  $("total").innerHTML =
    "<tr><td>" +
    column("grandTotal") +
    "</td>" +
    cells(...data.total) +
    '<td class="bars"></td><td class="status"></td></tr>';
  $("pages").textContent = records.length
    ? startRow + 1 + "–" + stop + " " + text.of + " " + records.length
    : text.noData;
  $("gaps").hidden = !data.gaps.length;
  $("gaps").innerHTML = data.gaps
    .map(
      (g) =>
        text.excluded +
        " · " +
        stamp(g.l) +
        " — " +
        stamp(g.r) +
        " · ↓ " +
        value(g.bytes[0]) +
        " " +
        unit() +
        " · ↑ " +
        value(g.bytes[1]) +
        " " +
        unit(),
    )
    .join("<br>");
  const btn = (p, label, disabled = false) =>
    '<button data-page="' +
    p +
    '" aria-label="' +
    text.page +
    " " +
    (p + 1) +
    '" ' +
    (disabled ? "disabled" : "") +
    ' class="' +
    (p === page ? "selected" : "") +
    '">' +
    label +
    "</button>";
  let first = Math.max(0, Math.min(pages - 5, page - 2));
  $("pager").innerHTML =
    pages <= 1
      ? ""
      : btn(page - 1, svg("chev"), page === 0) +
        Array.from({ length: Math.min(pages, 5) }, (_, i) =>
          btn(first + i, first + i + 1),
        ).join("") +
        btn(page + 1, svg("chev"), page === pages - 1);
}

function csv() {
  if (!data) return;
  const val = (x) =>
    x == null
      ? ""
      : (x / divisor()).toLocaleString(text.locale, {
          useGrouping: false,
          minimumFractionDigits: gb ? 9 : 6,
          maximumFractionDigits: gb ? 9 : 6,
        });
  const row = (name, [x, y], status) => [
    name,
    val(x),
    val(y),
    val(sum(x, y)),
    status,
  ];
  const rows = [
    [
      text.date,
      column("downloaded"),
      column("uploaded"),
      column("total"),
      text.coverage,
    ],
    ...records.map((r) => row(r.date, r.bytes, state(r))),
    row(text.grandTotal, data.total, ""),
    ...data.gaps.map((g) =>
      row(stamp(g.l) + " — " + stamp(g.r), g.bytes, text.excluded),
    ),
  ];
  const link = document.createElement("a"),
    [a, b] = range();
  link.href = URL.createObjectURL(
    new Blob(["\ufeff" + rows.map((r) => r.join(";")).join("\r\n")], {
      type: "text/csv;charset=utf-8",
    }),
  );
  link.download = "NetPulse_" + iso(a) + "_" + iso(b - 1) + ".csv";
  link.click();
  setTimeout(() => URL.revokeObjectURL(link.href), 1000);
}
const canvas = $("graph"),
  c = canvas.getContext("2d"),
  layer = document.createElement("canvas"),
  ctx = layer.getContext("2d");
let pts = [],
  w,
  h,
  L,
  R,
  T,
  B,
  topValue,
  colors,
  ratio,
  focus = -1,
  drag = null;
const clamp = (x, a, b) => Math.max(a, Math.min(x, b));

let axisStart, axisEnd;
const coord = (t) =>
  L + ((R - L) * (t - axisStart)) / Math.max(1, axisEnd - axisStart);
const X = (i) => coord((pts[i].l + pts[i].r) / 2),
  Y = (v) => B - (v / topValue) * (B - T);
function idx(x) {
  let best = -1;
  pts.forEach((p, i) => {
    if (best < 0 || Math.abs(X(i) - x) < Math.abs(X(best) - x)) best = i;
  });
  return best;
}
function line(p, x, y, x1, y1, color) {
  p.strokeStyle = color;
  p.lineWidth = 1;
  p.beginPath();
  p.moveTo(x, y);
  p.lineTo(x1, y1);
  p.stroke();
}
function chart() {
  if (!data || !canvas.clientWidth || !canvas.clientHeight) return;
  const [a, b] = range(),
    css = getComputedStyle(document.documentElement),
    get = (n) => css.getPropertyValue("--" + n).trim();
  colors = [get("blue"), get("orange")];
  ratio = Math.max(devicePixelRatio, 1);
  w = canvas.clientWidth;
  h = canvas.clientHeight;
  const small = w < 560;
  L = small ? 40 : 48;
  R = w - (small ? 14 : 22);
  T = 15;
  B = h - 34;
  for (const el of [canvas, layer]) {
    el.width = Math.round(w * ratio);
    el.height = Math.round(h * ratio);
  }
  ctx.scale(ratio, ratio);
  c.scale(ratio, ratio);

  pts = data.points;
  axisStart =
    data.first != null && data.first < b ? Math.max(a, data.first) : a;
  axisEnd = b;
  const valid = pts.flatMap((p) => p.v.filter((v, k) => show[k] && v != null));
  $("empty").hidden = valid.length > 0;
  $("empty").textContent =
    data.first == null
      ? text.first
      : data.first === data.last
        ? text.second
        : text.noSpeed;
  const max = Math.max(0.01, ...valid);
  const scale = 10 ** Math.floor(Math.log10(max / 5));
  const stepY = [1, 2, 2.5, 5, 10]
    .map((v) => v * scale)
    .find((y) => max / y <= 6);
  topValue = Math.ceil(max / stepY) * stepY;
  ctx.font = (small ? "12" : "13") + "px Arial, sans-serif";
  ctx.fillStyle = get("muted");
  ctx.textAlign = "right";
  ctx.textBaseline = "middle";
  for (let i = 0; i <= Math.round(topValue / stepY); i++) {
    const v = i * stepY,
      y = Y(v);
    line(ctx, L, y, R, y, get("grid"));
    ctx.fillText(
      fmt(
        v,
        Math.max(
          0,
          Math.ceil(-Math.log10(scale)) + (stepY === 2.5 * scale ? 1 : 0),
        ),
      ),
      L - 10,
      y,
    );
  }
  const n = Math.max(
    2,
    Math.min(
      Math.floor((R - L) / (small ? 75 : 83)),
      Math.floor((axisEnd - axisStart) / 1000),
    ),
  );
  ctx.textAlign = "center";
  ctx.textBaseline = "top";

  const span = axisEnd - axisStart;
  let prevTick = -100;
  for (let j = 0; j <= n; j++) {
    const t = axisStart + Math.floor((j * span) / n);
    const x = coord(t);
    const label = span > 1.8 * D ? short(t) : time(t, span < 1200000);
    const width = ctx.measureText(label).width;
    const pos = clamp(x, width / 2 + 1, w - width / 2 - 1);
    if (pos - prevTick < width + 5) continue;
    prevTick = pos;
    if (j > 0 && j < n) {
      ctx.setLineDash([3, 5]);
      line(ctx, x, T, x, B, get("grid"));
      ctx.setLineDash([]);
    }
    ctx.fillText(label, pos, B + 15);
  }
  ctx.save();
  ctx.beginPath();
  ctx.rect(L - 2, T - 2, R - L + 4, B - T + 4);
  ctx.clip();
  for (let k = 0; k < 2; k++) {
    if (!show[k]) continue;
    const grad = ctx.createLinearGradient(
      0,
      k === 0 ? T : Y(topValue * 0.4),
      0,
      B,
    );
    grad.addColorStop(0, colors[k] + "50");
    grad.addColorStop(1, colors[k] + "08");
    ctx.lineWidth = 1.65;
    ctx.lineJoin = "round";
    ctx.lineCap = "round";
    ctx.strokeStyle = colors[k];
    let start = null;
    function finish(i) {
      if (start === null) return;
      if (start === i) {
        ctx.fillStyle = colors[k];
        ctx.beginPath();
        ctx.arc(X(i), Y(pts[i].v[k]), 2, 0, Math.PI * 2);
        ctx.fill();
      } else {
        ctx.stroke();
        ctx.lineTo(X(i), B);
        ctx.lineTo(X(start), B);
        ctx.closePath();
        ctx.fillStyle = grad;
        ctx.fill();
      }
      start = null;
    }
    pts.forEach((p, i) => {
      if (p.cut[k] || p.v[k] == null) finish(i - 1);
      if (p.v[k] == null) return;
      if (start === null) {
        start = i;
        ctx.beginPath();
        ctx.moveTo(X(i), Y(p.v[k]));
      } else ctx.lineTo(X(i), Y(p.v[k]));
      if (p.cut[k]) finish(i);
    });
    finish(pts.length - 1);
  }
  ctx.restore();
  focus = -1;
  drag = null;
  paint();
}
function paint() {
  if (!layer.width || !layer.height || !w || !h) return;
  c.clearRect(0, 0, w, h);
  c.drawImage(layer, 0, 0, w, h);
  const tip = $("tip");
  tip.hidden = true;
  if (focus < 0 || !pts[focus]) return;
  const x = X(focus),
    { l, r, v } = pts[focus];
  if (drag !== null && Math.abs(focus - drag) > 3) {
    c.fillStyle = colors[0] + "20";
    c.fillRect(X(drag), T, x - X(drag), B - T);
    return;
  }
  c.setLineDash([4, 3]);
  line(c, x, T, x, B, "#96a4ba");
  c.setLineDash([]);

  const peak = r - l > data.step * 1.5;
  let tooltip =
    "<strong>" +
    dateLabel(l) +
    " · " +
    time(l, true) +
    "–" +
    (iso(l) !== iso(r) ? short(r) + " " : "") +
    time(r, true) +
    "</strong>";
  if (peak) tooltip += "<br>" + text.peak + ", " + text.mbps;
  v.forEach((value, k) => {
    if (!show[k]) return;
    if (value != null) {
      c.fillStyle = colors[k];
      c.strokeStyle = "white";
      c.lineWidth = 2;
      c.beginPath();
      c.arc(x, Y(value), 4.5, 0, Math.PI * 2);
      c.fill();
      c.stroke();
    }
    tooltip +=
      '<div><i style="background:' +
      colors[k] +
      '"></i>' +
      (k ? text.upload : text.download) +
      "<b>" +
      fmt(value) +
      (peak ? " / " + fmt(pts[focus].avg[k]) : " " + text.mbps) +
      "</b></div>";
  });
  tip.innerHTML = tooltip;
  tip.hidden = false;
  tip.style.left =
    clamp(x + 250 > w ? x - 250 : x + 13, 0, Math.max(0, w - 237)) + "px";
  tip.style.top = "12px";
}
function draw() {
  const [a, b] = range();
  $("dates").textContent =
    iso(a) === iso(b - 1)
      ? dateLabel(a, true)
      : dateLabel(a) + " – " + dateLabel(b - 1, true);
  $("reset").hidden = !zoom;
  $("zoomTip").hidden = !!zoom;
  document
    .querySelectorAll("#period button")
    .forEach((el) =>
      el.classList.toggle(
        "active",
        !zoom && !custom && el.dataset.p === period,
      ),
    );
  cards();
  records = data.days;
  table();
  chart();
}
const at = (e) => idx(e.clientX - canvas.getBoundingClientRect().left);
canvas.onpointerdown = (e) => {
  if (!pts.length || e.button !== 0) return;
  drag = focus = at(e);
  canvas.setPointerCapture(e.pointerId);
  paint();
};
canvas.onpointermove = (e) => {
  focus = at(e);
  paint();
};
canvas.onpointerup = (e) => {
  const i = at(e);
  if (drag !== null && Math.abs(i - drag) > 3) {
    zoom = [pts[Math.min(i, drag)].l, pts[Math.max(i, drag)].r];
    drag = null;
    page = 0;
    render();
  } else {
    drag = null;
    focus = i;
    paint();
  }
};
canvas.onpointercancel = canvas.onblur = () => {
  drag = null;
  focus = -1;
  paint();
};
canvas.onpointerleave = (e) => {
  if (drag === null && e.pointerType === "mouse") {
    focus = -1;
    paint();
  }
};
canvas.onkeydown = (e) => {
  if (e.key === "Escape") {
    focus = -1;
    paint();
    return;
  }
  if (!["ArrowLeft", "ArrowRight"].includes(e.key)) return;
  e.preventDefault();
  focus = clamp(
    focus < 0
      ? Math.floor(pts.length / 2)
      : focus + (e.key === "ArrowRight" ? 1 : -1),
    0,
    pts.length - 1,
  );
  paint();
};
function setRange(p, dates = null) {
  period = p;
  custom = dates;
  zoom = null;
  page = 0;
  render();
}
$("period").onclick = (e) => {
  if (e.target.dataset.p) setRange(e.target.dataset.p);
};
$("units").onclick = (e) => {
  if (e.target.tagName !== "BUTTON") return;
  gb = e.target.dataset.i18n === "gb";
  for (const el of $("units").children)
    el.classList.toggle("active", el === e.target);
  table();
};
$("rows").onclick = (e) => {
  if (e.target.dataset.date) {
    const t = e.target.dataset.date;
    setRange(null, [t, t]);
    document
      .querySelector(".chart")
      .scrollIntoView({ block: "start", behavior: "smooth" });
  }
};
$("pager").onclick = (e) => {
  const btn = e.target.closest("button");
  if (btn && !btn.disabled) {
    page = +btn.dataset.page;
    table();
  }
};
$("csv").onclick = csv;
$("reset").onclick = () => {
  zoom = null;
  page = 0;
  render();
};
["download", "upload"].forEach(
  (id, k) =>
    ($(id).onclick = () => {
      show[k] = !show[k];
      if (!show[1 - k] && !show[k]) show[1 - k] = true;
      ["download", "upload"].forEach((id, i) =>
        $(id).setAttribute("aria-pressed", show[i]),
      );
      chart();
    }),
);
function updateThemeButton() {
  const dark = root.classList.contains("dark");
  $("theme").innerHTML = svg(dark ? "sun" : "moon");
  $("theme").title = dark ? text.light : text.dark;
  $("theme").setAttribute("aria-label", $("theme").title);
}
function setLanguage(lang) {
  root.lang = lang;
  text = messages[lang];
  document.title = "NetPulse · " + text.heading;
  for (const el of document.querySelectorAll("[data-i18n]")) {
    el.textContent = text[el.dataset.i18n];
  }
  for (const el of document.querySelectorAll("[data-label]")) {
    const label = text[el.dataset.label];
    el.setAttribute("aria-label", label);
    if (el.tagName === "BUTTON") el.title = label;
  }
  for (const button of $("language").children) {
    const active = button.dataset.lang === lang;
    button.classList.toggle("active", active);
    button.setAttribute("aria-pressed", active);
  }
  $("status").textContent = connectionStatus();
  updateThemeButton();
  if (data) draw();
  else updateColumns();
}
$("language").onclick = (event) => {
  const lang = event.target.dataset.lang;
  if (!lang || lang === root.lang) return;
  setLanguage(lang);
  remember("language", lang);
};
$("theme").onclick = () => {
  const dark = root.classList.toggle("dark");
  remember("theme", dark ? "dark" : "light");
  updateThemeButton();
  chart();
};
$("help").onclick = () => $("about").showModal();
document.querySelectorAll("dialog").forEach((el) => {
  el.querySelector(".close").onclick = () => el.close();
  el.onclick = (e) => {
    if (
      e.target === el &&
      !el.contains(
        document.elementFromPoint(e.clientX, e.clientY)?.closest("form"),
      )
    ) {
      const r = el.getBoundingClientRect();
      if (
        e.clientX < r.left ||
        e.clientX > r.right ||
        e.clientY < r.top ||
        e.clientY > r.bottom
      )
        el.close();
    }
  };
});

$("calendarBtn").onclick = () => {
  if (!data) return;
  const [a, b] = range();
  for (const id of ["from", "to"]) {
    const el = $(id);
    el.min = iso(Math.min(a, data.first ?? a));
    el.max = iso(data.now);
    el.value = iso(id === "from" ? a : b - 1);
  }
  $("error").textContent = "";
  $("dateDialog").showModal();
};
$("form").onsubmit = (e) => {
  e.preventDefault();
  const a = $("from").value,
    b = $("to").value;
  if (a > b) {
    $("error").textContent = text.invalidRange;
    return;
  }
  $("dateDialog").close();
  setRange(null, [a, b]);
};
let request = 0,
  timer;
async function render() {
  const id = ++request;
  const params = new URLSearchParams(
    zoom
      ? { start: zoom[0], end: zoom[1] }
      : custom
        ? { from: custom[0], to: custom[1] }
        : { span: durations[period] },
  );
  params.set("width", canvas.clientWidth);
  try {
    const response = await fetch("/api/history?" + params, {
      cache: "no-store",
      signal: AbortSignal.timeout(15000),
    });
    if (!response.ok) throw Error("history");
    const next = await response.json();
    if (id !== request || drag !== null) return;
    const old = focus;
    serviceOffline = false;
    data = next;
    draw();
    if (old >= 0) {
      focus = old;
      paint();
    }
  } catch (e) {
    if (id === request) {
      serviceOffline = true;
      $("status").textContent = connectionStatus();
      document.querySelector(".online").classList.add("offline");
    }
  } finally {
    if (id === request) {
      clearTimeout(timer);
      timer = setTimeout(render, data?.step ?? 5000);
    }
  }
}
$("refreshBtn").onclick = () => {
  render();
  $("refreshBtn").classList.add("spin");
  setTimeout(() => $("refreshBtn").classList.remove("spin"), 520);
};
setLanguage(root.lang);
new ResizeObserver(() => {
  chart();
  render();
}).observe($("plot"));
