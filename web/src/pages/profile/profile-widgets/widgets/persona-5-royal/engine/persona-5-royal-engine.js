export function createPersona5RoyalEngine({
  page,
  data: D,
  language: L,
  base,
}) {
  const K = "save",
    S = D.saves[K],
    SP = Object.assign({}, D.sp, (D.lsp || {})[L]);
  const LOC = () => ({ pt: "pt-BR", zhs: "zh-Hans", zht: "zh-Hant" })[L] || L;
  const CJK = () => ["ja", "ko", "zhs", "zht"].includes(L);
  const tr = (k) => {
    const r = D.tr[k],
      i = D.tr._l.indexOf(L);
    return r && i >= 0 ? r[i] : k;
  };
  const EL = (k) => D.places[k] || k;
  const NL = (q) => {
    const k = EL(q);
    return D.names.n[k] || (L === "en" ? k : L === "pt" ? D.pt[k] || k : tr(k));
  };
  const QT = (v, en, pt, k) => {
    if (L === "en") return v + " " + en;
    if (L === "pt") return v + " " + pt;
    const r = tr(k).split("|");
    return (v === 1 || !r[1] ? r[0] : r[1]).replace("{n}", v);
  };
  const md = (m, d) =>
    ["fr", "it", "es"].includes(L)
      ? d + "/" + m
      : L === "de"
        ? d + "." + m + "."
        : m + "/" + d;
  const lvT = () =>
    ({ pt: "NV.", fr: "NIV.", it: "LIV", es: "NV." })[L] || "LV";
  const lvS = () =>
    ({ pt: "Nv.", fr: "Niv.", it: "Liv", es: "Nv." })[L] || "Lv";
  const mxT = () => (L === "es" ? "MÁX." : "MAX");
  const wl = (s) =>
    [...String(s)].reduce((a, c) => a + (c > "\u2e7f" ? 1.75 : 1), 0);
  const STL = {
    fr: "Fo Ma En Ag Ch",
    it: "Fr Ma Rs Ag Fo",
    de: "St Ma Au Bw Gl",
    es: "Fr Ma Rs Ag Su",
    ja: "力 魔 耐 速 運",
    ko: "힘 마 내 속 운",
    zhs: "力 魔 耐 速 运",
    zht: "力 魔 耐 速 運",
  };
  const stL = () => (STL[L] || "St Ma En Ag Lu").split(" ");
  const WKL = {
    fr: "DiM LuN MaR MeR JeU VeN SaM",
    it: "DoM LuN MaR MeR GiO VeN SaB",
    de: "So Mo Di Mi Do FR Sa",
    es: "DoM LuN MaR MiÉ JuE ViE SáB",
  };
  const WKJ = {
    ja: "日月火水木金土",
    ko: "일월화수목금토",
    zhs: "日一二三四五六",
    zht: "日一二三四五六",
  };
  const wkS = (w) =>
    WKL[L] ? WKL[L].split(" ")[w] : CWD[w][L === "pt" ? 1 : 0];
  const wkT = (w) => (WKJ[L] ? WKJ[L][w] : wkS(w));
  const t = (en, pt) =>
    L === "en" ? en : L === "pt" ? pt || D.pt[en] || en : tr(en);
  const esc = (s) =>
    String(s == null ? "" : s).replace(
      /[&<>"]/g,
      (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]
    );
  const n = (v) => Number(v).toLocaleString(L === "en" ? "en-US" : LOC());
  const tips = new Map();
  let tid = 0;
  function tip(h) {
    const id = "t" + tid++;
    tips.set(id, h);
    return ' data-tip="' + id + '" tabindex="0"';
  }
  function spr(k, h, cls, st) {
    const s = SP[k];
    if (!s) return "";
    const a = s[0],
      x = s[1],
      y = s[2],
      w = s[3],
      hh = s[4],
      z = h / hh,
      A = D.as[a];
    return (
      '<i class="sp a' +
      a +
      " " +
      (cls || "") +
      '" style="width:' +
      (w * z).toFixed(1) +
      "px;height:" +
      h +
      "px;background-size:" +
      (A[0] * z).toFixed(1) +
      "px " +
      (A[1] * z).toFixed(1) +
      "px;background-position:-" +
      (x * z).toFixed(1) +
      "px -" +
      (y * z).toFixed(1) +
      "px;" +
      (st || "") +
      '"></i>'
    );
  }
  function sprW(k, w, cls, st) {
    const s = SP[k];
    if (!s) return "";
    return spr(k, +((s[4] * w) / s[3]).toFixed(1), cls, st);
  }
  function sprB(k, w, h, cls, st) {
    const s = SP[k];
    if (!s) return "";
    const z = Math.min(w / s[3], h / s[4]);
    return spr(k, +(s[4] * z).toFixed(1), cls, st);
  }
  function digits(str, set, h) {
    let q = 0;
    return (
      '<span class="dg">' +
      [...String(str)]
        .map((c) =>
          /\d/.test(c)
            ? spr(set + ":" + c, h, "", "--d:" + q++ + ";")
            : '<b class="sep" style="font-size:' +
              h * 0.8 +
              'px">' +
              esc(c) +
              "</b>"
        )
        .join("") +
      "</span>"
    );
  }
  function hash(s) {
    let h = 2166136261;
    for (const c of s) {
      h ^= c.charCodeAt(0);
      h = Math.imul(h, 16777619);
    }
    return h >>> 0;
  }
  function rn(str, size, seed) {
    let h = hash((seed || "") + str),
      i = 0;
    return (
      '<span class="rn" style="font-size:' +
      size +
      'px">' +
      str
        .split(" ")
        .map(
          (w) =>
            '<span class="wd">' +
            [...w]
              .map((c) => {
                i++;
                h = Math.imul(h ^ (i * 2654435761), 1597334677) >>> 0;
                const k = h % 5,
                  r = ((h >>> 5) % 13) - 6,
                  s = 1 + (((h >>> 9) % 5) - 2) * 0.07;
                return (
                  '<i class="sp' +
                  k +
                  '" style="transform:rotate(' +
                  r +
                  "deg) scale(" +
                  s.toFixed(2) +
                  ')">' +
                  esc(i === 1 || h % 3 === 0 ? c.toUpperCase() : c) +
                  "</i>"
                );
              })
              .join("") +
            "</span>"
        )
        .join('<i class="gap"></i>') +
      "</span>"
    );
  }
  function fitSize(str, w, max) {
    return Math.max(11, Math.min(max, (w / wl(str) - 4) / 0.78));
  }
  function row(a, b) {
    return '<div class="row"><span>' + a + "</span><b>" + b + "</b></div>";
  }
  function hm(sec) {
    const h = Math.floor(sec / 3600),
      m = Math.floor((sec % 3600) / 60);
    return h + "h " + String(m).padStart(2, "0") + "m";
  }
  const SOC = ["Knowledge", "Charm", "Proficiency", "Guts", "Kindness"];
  const SOC_PT = {
    Knowledge: "Conhecimento",
    Charm: "Carisma",
    Proficiency: "Destreza",
    Guts: "Coragem",
    Kindness: "Gentileza",
  };
  const SOC_N = {
    Knowledge: ["Oblivious", "Learned", "Scholarly", "Encyclopedic", "Erudite"],
    Charm: ["Existent", "Head-Turning", "Suave", "Charismatic", "Debonair"],
    Proficiency: ["Bumbling", "Decent", "Skilled", "Masterful", "Transcendent"],
    Guts: ["Milquetoast", "Bold", "Staunch", "Dauntless", "Lionhearted"],
    Kindness: [
      "Inoffensive",
      "Considerate",
      "Empathetic",
      "Selfless",
      "Angelic",
    ],
  };
  const ARC_PT = {
    Fool: "Louco",
    Magician: "Mago",
    Priestess: "Sacerdotisa",
    Empress: "Imperatriz",
    Emperor: "Imperador",
    Hierophant: "Hierofante",
    Lovers: "Enamorados",
    Chariot: "Carro",
    Justice: "Justiça",
    Hermit: "Eremita",
    Fortune: "Fortuna",
    Strength: "Força",
    "Hanged Man": "Enforcado",
    Death: "Morte",
    Temperance: "Temperança",
    Devil: "Diabo",
    Tower: "Torre",
    Star: "Estrela",
    Moon: "Lua",
    Sun: "Sol",
    Judgement: "Julgamento",
    Faith: "Fé",
    Councillor: "Conselheiro",
  };
  const arc = (a) => t(a, ARC_PT[a] || a);
  function el(c) {
    if (c === 255) return "passive";
    if (c >= 11 && c <= 19) return "ailment";
    return (
      [
        "phys",
        "gun",
        "fire",
        "ice",
        "elec",
        "wind",
        "psy",
        "nuke",
        "bless",
        "curse",
        "almighty",
      ][c] || (c === 20 ? "heal" : c === 21 ? "support" : "passive")
    );
  }
  const EL_N = {
    phys: ["Physical", "Físico"],
    gun: ["Gun", "Arma de Fogo"],
    fire: ["Fire", "Fogo"],
    ice: ["Ice", "Gelo"],
    elec: ["Electric", "Elétrico"],
    wind: ["Wind", "Vento"],
    psy: ["Psychokinesis", "Psíquico"],
    nuke: ["Nuclear", "Nuclear"],
    bless: ["Bless", "Luz"],
    curse: ["Curse", "Sombrio"],
    almighty: ["Almighty", "Onipotente"],
    ailment: ["Ailment", "Status"],
    heal: ["Healing", "Cura"],
    support: ["Support", "Suporte"],
    passive: ["Passive", "Passiva"],
  };
  const MD = [30, 31, 30, 31, 31, 30, 31, 30, 31, 31, 29, 31];
  function doy(m, d) {
    const i = m >= 4 ? m - 4 : m + 8;
    let s = 0;
    for (let k = 0; k < i; k++) s += MD[k];
    return s + d - 1;
  }
  const PAL = [
    ["Kamoshida", "Suguru Kamoshida", "Lust", "Luxúria", 4, 11, 5, 2],
    ["Madarame", "Ichiryusai Madarame", "Vanity", "Vaidade", 5, 5, 6, 5],
    ["Kaneshiro", "Junya Kaneshiro", "Gluttony", "Gula", 6, 11, 7, 9],
    ["Futaba", "Futaba Sakura", "Wrath", "Ira", 7, 25, 8, 21],
    ["Okumura", "Kunikazu Okumura", "Greed", "Ganância", 9, 13, 10, 11],
    ["Niijima", "Sae Niijima", "Envy", "Inveja", 10, 28, 11, 20],
    ["Shido", "Masayoshi Shido", "Pride", "Orgulho", 11, 24, 12, 18],
    ["Mementos", "the Holy Grail", "Sloth", "Preguiça", 12, 20, 12, 24],
    ["???", "Takuto Maruki", "unknown", "desconhecido", 1, 1, 2, 2],
  ];
  function target() {
    const loc = EL(S.location || "");
    let p = PAL.find((p) => loc.includes(p[0]));
    if (!p) {
      const x = doy(S.month, S.dom);
      p = PAL.find((p) => doy(p[6], p[7]) >= x) || PAL[PAL.length - 1];
    }
    return p;
  }

  const STAR = (() => {
    let d = "";
    for (let i = 0; i < 10; i++) {
      const a = -Math.PI / 2 + (i * Math.PI) / 5,
        r = i % 2 ? 0.42 : 1;
      d +=
        (i ? "L" : "M") +
        (Math.cos(a) * r).toFixed(3) +
        " " +
        (Math.sin(a) * r).toFixed(3);
    }
    return d + "Z";
  })();
  function hud(v, h) {
    return digits(v, "hd", h || 22);
  }
  const X7 = (k) => (L === "en" ? k : L === "pt" ? D.pt[k] || k : tr(k));
  const LX = () =>
    ["en", "pt", "fr", "it", "de", "es", "ja", "ko", "zhs", "zht"].indexOf(L);
  const HD = (k) => {
    const v = D.ex.hd[k];
    return D.names.h[k] || (v ? v[LX()] || v[0] : "");
  };
  const DMY = () => ["fr", "it", "es", "de"].includes(L);
  const rd7 = (sd) => {
    let x = hash("j" + sd) || 1;
    return () => {
      x ^= x << 13;
      x >>>= 0;
      x ^= x >>> 17;
      x ^= x << 5;
      x >>>= 0;
      return x / 4294967296;
    };
  };
  function jag7(w, h, sd, k) {
    const q = rd7(sd),
      P = [],
      a = (x, y) => P.push([x, y]),
      j = (v) => (q() - 0.5) * v;
    a(-7 - q() * 5, -4 - q() * 5);
    a(w * (0.24 + q() * 0.12), 3 + q() * 3);
    a(w * (0.3 + q() * 0.1), -5 - q() * 4);
    a(w * (0.7 + q() * 0.1), 2 + j(4));
    a(w + 7 + q() * 6, -7 - q() * 4);
    a(w - 1 - q() * 3, h * (0.34 + q() * 0.14));
    a(w + 5 + q() * 3, h * (0.52 + q() * 0.1));
    a(w + 2 + q() * 5, h + 6 + q() * 4);
    a(w * (0.68 + q() * 0.1), h - 1 - q() * 2);
    a(w * (0.6 + q() * 0.06), h + 6 + q() * 3);
    a(-4 - q() * 6, h + 2 + q() * 5);
    a(1 + q() * 3, h * (0.56 + q() * 0.12));
    a(-6 - q() * 3, h * (0.4 + q() * 0.08));
    const s = P.map((p) => p[0].toFixed(1) + "," + p[1].toFixed(1)).join(" "),
      C = {
        k: ["#0a0a0a", "#fff", "#e5191c", "#e5191c"],
        w: ["#fff", "#0a0a0a", "#e5191c", "#e5191c"],
        r: ["#e5191c", "#fff", "#0a0a0a", "#0a0a0a"],
      }[k],
      R = Math.max(46, Math.min(76, h * 0.42));
    const st = [1, 0.8, 0.62, 0.45, 0.28]
      .map(
        (z, i) =>
          '<use href="#p5s" transform="scale(' +
          (R * z).toFixed(1) +
          ')" fill="' +
          (i % 2 ? C[0] : C[3]) +
          '"/>'
      )
      .join("");
    return (
      '<svg class="jg7" width="' +
      w +
      '" height="' +
      h +
      '" viewBox="0 0 ' +
      w +
      " " +
      h +
      '" aria-hidden="true"><defs><clipPath id="jc7"><polygon points="' +
      s +
      '"/></clipPath><pattern id="jh7" width="7" height="7" patternUnits="userSpaceOnUse" patternTransform="rotate(24)"><circle cx="3.5" cy="3.5" r="1.7" fill="' +
      C[3] +
      '"/></pattern></defs>' +
      '<polygon points="' +
      s +
      '" fill="' +
      C[2] +
      '" transform="translate(9 9) rotate(.8)"/><polygon points="' +
      s +
      '" fill="' +
      C[0] +
      '" stroke="' +
      C[1] +
      '" stroke-width="7" stroke-linejoin="miter" paint-order="stroke"/>' +
      '<g clip-path="url(#jc7)"><g class="jb7" transform="translate(' +
      (w - R * 0.32).toFixed(0) +
      " " +
      (R * 0.22).toFixed(0) +
      ") rotate(" +
      (q() * 50).toFixed(0) +
      ')">' +
      st +
      '</g><polygon points="-20,' +
      (h * 0.62).toFixed(0) +
      " " +
      (w * 0.55).toFixed(0) +
      "," +
      (h + 12) +
      " -20," +
      (h + 12) +
      '" fill="url(#jh7)" opacity=".5"/></g></svg>'
    );
  }
  const T7 = (k, c, h) =>
    '<div class="t7 ' + c + '" data-k="' + k + '">' + h + "</div>";
  const H7 = (x, z) =>
    '<div class="h7">' +
    rn(String(x), z || fitSize(String(x), 200, 19), "t7") +
    "</div>";
  const S7 = (...a) =>
    '<div class="s7">' +
    a
      .filter(Boolean)
      .map(
        (v, i) =>
          '<div class="q7" style="--i:' +
          i +
          '"><span>' +
          v[0] +
          "</span><b>" +
          v[1] +
          "</b></div>"
      )
      .join("") +
    "</div>";
  const pal7 = (p) => NL(p[0] === "???" ? "Maruki" : p[0]);
  const left7 = () => {
    const p = target();
    return doy(p[6], p[7]) - doy(S.month, S.dom);
  };
  const noTg = () =>
    S.noT ||
    (!PAL.some((p) => (S.location || "").includes(p[0])) && left7() < 0);
  const num7 = (m, d, h) =>
    '<span class="n7">' +
    (DMY() ? [d, m] : [m, d])
      .map((v, i) => sprB("day:" + v, h * 1.5, (DMY() ? !i : i) ? h : h * 0.8))
      .join("<i></i>") +
    "</span>";
  function tpTime() {
    const dn = Math.max(1, doy(S.month, S.dom) - doy(4, 9) + 1),
      v = S.seconds / dn,
      h = Math.floor(v / 3600),
      m = Math.floor((v % 3600) / 60);
    return T7(
      "k",
      "tm7",
      '<div class="g7">' +
        (h ? h + "<small>h</small> " : "") +
        String(m).padStart(h ? 2 : 1, "0") +
        "<small>m</small></div><p>" +
        esc(X7("Play time per in-game day")) +
        "</p>"
    );
  }
  function cfA(c) {
    const A = D.cf[c.id === 33 || c.id === 34 ? 36 : c.id] || [],
      mx = c.rank >= 10,
      a = mx
        ? A.filter((x) => x[0] === 10).pop() || A[A.length - 1]
        : A.find((x) => x[0] > c.rank);
    if (!a) return "";
    const x = D.cx[a[1]],
      k = LX(),
      nm = x[0][k] || x[0][0];
    return (
      '<div class="ca9' +
      (mx ? " mx" : "") +
      '"><div class="cl9"><i>' +
      esc(X7(mx ? "Final ability" : "Next ability")) +
      "</i>" +
      (mx
        ? ""
        : "<span><em>" +
          t("RANK") +
          "</em>" +
          sprB("rk:" + a[0], 30, 28) +
          "</span>") +
      '</div><b style="font-size:' +
      Math.min(23, Math.floor(400 / wl(nm))) +
      'px">' +
      esc(nm) +
      "</b><p>" +
      esc(x[1][k] || x[1][0]) +
      "</p>" +
      (c.points && !mx
        ? "<u>" + t("Affinity") + "<em>" + n(c.points) + "</em></u>"
        : "") +
      "</div>"
    );
  }
  function tpConf(c, who, nm, an) {
    const mx = c.rank >= 10;
    return (
      '<div class="ct5 ct7"><div class="bg">' +
      starsF(640, 360, { w: 380, h: 236, x: 60, y: -40, cls: "cst7" }) +
      '</div><svg class="br7" viewBox="-1.1 -1.1 2.2 2.2"><use href="#p5s" fill="#fff"/><use href="#p5s" fill="#0a0a0a" transform="scale(.84)"/><use href="#p5s" fill="#e5191c" transform="scale(.68)"/></svg><span class="po">' +
      sprB("cpt:" + who, 158, 178) +
      '</span><div class="ns"><b>' +
      esc(nm) +
      '</b></div><div class="sb"><div><i class="q1">' +
      t("ARCANA") +
      '</i><i class="q2" style="font-size:' +
      Math.min(22, Math.floor(176 / wl(an))) +
      'px">' +
      esc(an) +
      "</i>" +
      rstars(c.rank, c.romance) +
      '</div></div><div class="cw">' +
      sprB("card:" + c.arcana, 54, 108) +
      '</div><span class="rb7">' +
      (mx
        ? sprB("max", 78, 44)
        : "<i>" + t("RANK") + "</i>" + sprB("rk:" + c.rank, 46, 46)) +
      "</span>" +
      cfA(c) +
      '<span class="lo">' +
      sprB("logo:" + who, 170, 52) +
      "</span></div>"
    );
  }
  function tpBag(c, v) {
    const X = D.ex.top[K] || {},
      hd =
        '<div class="bh7">' +
        sprB("ic:" + c[0], 66, 22) +
        "<b>" +
        v[0] +
        "</b><span>" +
        esc(X7("different")) +
        "</span></div>";
    if (c[0] === "outfit") {
      const o = X.of || {};
      return T7(
        "r",
        "ou7",
        '<div class="og7">' +
          Object.keys(o)
            .filter((k) => SP["head:" + k])
            .map(
              (k, i) =>
                '<span style="--i:' +
                i +
                '">' +
                sprB("head:" + k, 38, 40) +
                "<b>" +
                o[k] +
                "</b></span>"
            )
            .join("") +
          "</div>"
      );
    }
    return T7(
      "r",
      "bg7",
      hd + S7(...(X[c[0]] || []).map((x) => [esc(NL(x[0])), "×" + x[1]]))
    );
  }
  function tpDate(p, pn, cw, left) {
    const s = S;
    return T7(
      "k",
      "dt7",
      '<div class="l7"><svg viewBox="0 0 20 24"><path d="M10 0C4 0 0 4 0 9.6 0 16 10 24 10 24S20 16 20 9.6C20 4 16 0 10 0Z" fill="#e5191c"/><use href="#p5s" fill="#fff" transform="translate(10 10) scale(6)"/></svg><b>' +
        esc(NL(s.location)) +
        "</b></div>" +
        S7(
          [
            t("Day of the year"),
            doy(s.month, s.dom) - doy(4, 9) + 1 + " / 349",
          ],
          cw && cw[0] === 1 && [t("School"), t("Day off")],
          left >= 0 && [t("Deadline"), md(p[6], p[7])]
        )
    );
  }
  function tpSoc(k, v, nx) {
    return T7(
      "w",
      "so7",
      '<div class="sh7">' +
        sprB("sbig:" + k, 54, 38, "inv") +
        '<div class="g7">' +
        v.pts +
        (v.next == null ? "" : "<small> / " + v.next + "</small>") +
        "</div></div>" +
        (nx != null
          ? '<div class="pr7"><i style="width:' +
            Math.round((100 * v.pts) / v.next) +
            '%"></i></div><p>' +
            QT(nx, "points to go", "pontos para subir", "{n} points to go") +
            "</p>"
          : "<p>" + t("Points") + "</p>")
    );
  }
  function pbod(x) {
    const lab = stL();
    return (
      '<div class="ps7">' +
      x.stats
        .map(
          (v, i) =>
            '<div style="--i:' +
            i +
            ";--v:" +
            Math.min(100, v) +
            '"><b>' +
            lab[i] +
            "</b><em>" +
            v +
            "</em><i></i></div>"
        )
        .join("") +
      '</div><div class="sk7">' +
      x.skills
        .map(
          (k, i) =>
            '<div style="--i:' +
            i +
            '">' +
            sprB("ic:" + el(k.el), 36, 12) +
            "<span>" +
            esc(NL(k.name)) +
            "</span></div>"
        )
        .join("") +
      "</div>"
    );
  }
  const pnm7 = (x, z) =>
    '<div class="pn7"><b style="font-size:' +
    Math.min(z ? 17 : 21, Math.floor((z || 300) / wl(NL(x.name)))) +
    'px">' +
    esc(NL(x.name)) +
    "</b><em>" +
    lvT() +
    " " +
    x.lv +
    "</em></div>" +
    (x.trait
      ? '<div class="tr7"><i>' +
        t("Trait") +
        "</i>" +
        esc(NL(x.trait)) +
        "</div>"
      : "");
  function tpParty(p) {
    const nm = p.name;
    return T7(
      "k",
      "pt7",
      '<div class="ph7"><svg viewBox="-1.1 -1.1 2.2 2.2"><use href="#p5s" fill="#fff"/><use href="#p5s" fill="#e5191c" transform="scale(.88)"/><use href="#p5s" fill="#0a0a0a" transform="scale(.62)"/><use href="#p5s" fill="#e5191c" transform="scale(.44)"/></svg>' +
        sprB(SP["mask:" + nm] ? "mask:" + nm : "head:" + nm, 84, 92) +
        "<div>" +
        sprB("lab:persona", 112, 28) +
        pnm7(p.persona, 205) +
        "</div></div>" +
        pbod(p.persona)
    );
  }
  function tpPers(x) {
    return T7("k", "st7", pnm7(x) + pbod(x));
  }
  function tpTrait(p) {
    return T7(
      "k",
      "sk8",
      (p.trait
        ? H7(t("Trait"), 16) + "<p>" + esc(HD("T:" + p.trait)) + "</p>"
        : "") + (p.exp ? S7(["EXP", n(p.exp)]) : "")
    );
  }
  function tpSkill(k) {
    const e = el(k.el);
    return T7(
      "k",
      "sk8",
      '<div class="e7x">' +
        sprB("ic:" + e, 72, 24) +
        "<b>" +
        esc(t(...EL_N[e])) +
        "</b></div><p>" +
        esc(HD(k.name)) +
        "</p>"
    );
  }
  function tpDay(o) {
    return T7(
      "w",
      "dy7",
      '<div class="dh7">' +
        num7(o.m, o.d, 38) +
        '<span class="wd7">' +
        sprB("wdr:" + o.w, 88, 30) +
        "</span>" +
        (o.wx
          ? '<span class="wx7">' + sprB("hwx:" + o.wx, 26, 26) + "</span>"
          : "") +
        "</div>" +
        (o.rel ? '<div class="rl7">' + esc(o.rel) + "</div>" : "") +
        (o.ev.length
          ? "<ul>" + o.ev.map((x) => "<li>" + x + "</li>").join("") + "</ul>"
          : "") +
        (o.q
          ? '<div class="sc7"><b>' +
            esc(pal7(o.q)) +
            "</b><i></i><p>" +
            (o.ql
              ? QT(
                  o.ql,
                  o.ql === 1 ? "day left" : "days left",
                  o.ql === 1 ? "dia restante" : "dias restantes",
                  "{n} days left"
                )
              : t("Last day")) +
            "</p></div>"
          : "")
    );
  }
  function tpPal(p) {
    return T7(
      "r",
      "pl7",
      H7(NL(p[1])) +
        S7(
          [t("Sin"), esc(t(p[2], p[3]))],
          [t("Window"), md(p[4], p[5]) + " – " + md(p[6], p[7])]
        )
    );
  }
  function tpSave(j, show) {
    return T7(
      "k",
      "sv7",
      '<div class="dh7">' +
        num7(j.m, j.d, 34) +
        '<span class="wd7">' +
        sprB("tmb:" + j.t, 112, 34) +
        '</span></div><div class="l7"><b>' +
        esc(NL(j.loc)) +
        "</b></div>" +
        S7(
          !show && [t("Level"), j.lv],
          [t("Play time"), hm(j.sec)],
          [t("Thieves"), j.party + "/10"],
          [t("Confidants"), j.conf],
          ["¥", n(j.money)]
        )
    );
  }
  const eb7 = (k, z) =>
    '<div class="eb7"><b style="font-size:' +
    Math.min(19, Math.floor(((z || 270) / wl(X7(k))) * 1.55)) +
    'px">' +
    esc(X7(k)) +
    "</b></div>";
  function emConf() {
    return (
      '<div class="tl s32 conf e7">' +
      starsF(528, 348, { cls: "est7" }) +
      '<i class="ew7"></i><div class="hd">' +
      sprW("confw", 126) +
      '</div><div class="ec7">' +
      [0, 1, 2, 3, 4]
        .map((i) => '<span style="--i:' + i + '"><i>?</i></span>')
        .join("") +
      "</div>" +
      sprB("pose:mission", 250, 250, "ep7") +
      eb7("No confidants yet", 300) +
      "</div>"
    );
  }
  function soloP(p) {
    const mh = Math.max(1, p.hp || 1),
      ps = p.persona;
    return (
      '<div class="tl s12 party5 solo7"' +
      (ps ? tip(tpParty(p)) : "") +
      '><i class="sw5"></i><i class="sr7"></i>' +
      sprB("wanted", 250, 168, "wj7") +
      '<div class="sn7"><b>' +
      esc(NL(CODE[p.name])) +
      "</b><em>" +
      lvT() +
      " " +
      p.lv +
      '</em></div><div class="sg7"><div>' +
      sprB("hl:hp", 18, 12) +
      digits(p.hp, "bd", Math.max(p.hp, p.sp) > 99 && p.sp > 99 ? 17 : 22) +
      '<u style="--c:' +
      HPC +
      '"></u></div><div>' +
      sprB("hl:sp", 18, 12) +
      digits(p.sp, "bd", p.sp > 99 ? 17 : 22) +
      '<u style="--c:' +
      SPC +
      '"></u></div></div><div class="sh8">' +
      ["Ryuji", "Morgana", "Ann", "Yusuke"]
        .map(
          (k, i) =>
            '<span style="--i:' +
            i +
            '">' +
            sprB("head:" + k, 34, 34) +
            "</span>"
        )
        .join("") +
      "</div>" +
      eb7("No one else has joined yet", 190) +
      "</div>"
    );
  }
  function emPers() {
    return (
      '<div class="tl s31 pers pers5 hasart e7">' +
      sprB("pose:skill", 220, 176, "ep7") +
      '<span class="lb">' +
      t("Persona") +
      '</span><div class="em7">' +
      sprB("jmask", 150, 72) +
      "</div>" +
      eb7("No Personas in stock", 300) +
      "</div>"
    );
  }
  function emBag() {
    return (
      '<div class="tl bag dots e7">' +
      sprB("pose:item", 160, 146, "ep7") +
      '<span class="lb">' +
      t("Item") +
      "</span>" +
      eb7("The bag is empty", 170) +
      "</div>"
    );
  }
  function emCall() {
    return (
      '<div class="tl s21 call e7"><div class="flip"><div class="fi"><div class="fa">' +
      sprB("cc:P5_CARD02", 170, 92) +
      '</div><div class="fb">' +
      sprB("cc:P5_CARD01", 170, 92) +
      '</div></div></div><div class="txt"><div class="to">' +
      rn(X7("No target"), fitSize(X7("No target"), 120, 17), "cc") +
      '</div><div class="body">' +
      esc(X7("No heart left to steal this year.")) +
      "</div></div></div>"
    );
  }
  function emJr() {
    return (
      '<div class="tl s31 jr2 e7"><i class="jbg"></i><div class="jh">' +
      rn(t("Journey"), 20, "jr") +
      '</div><div class="jax"></div>' +
      [4, 5, 6, 7, 8, 9, 10, 11, 12, 1, 2, 3]
        .map(
          (m, i) =>
            '<span class="jm" style="left:calc(18px + (100% - 36px) * ' +
            (i / 12 + 0.02).toFixed(3) +
            ')">' +
            m +
            "</span>"
        )
        .join("") +
      sprB("van", 74, 50, "vn7") +
      sprB("cat", 50, 39, "ct8") +
      eb7("No saves yet", 220) +
      "</div>"
    );
  }
  function wCard() {
    const s = S,
      h = Math.floor(s.seconds / 3600),
      m = String(Math.floor((s.seconds % 3600) / 60)).padStart(2, "0"),
      mn = n(s.money),
      z = mn.length > 8 ? 17 : mn.length > 6 ? 20 : 23;
    const jk =
      '<div class="jk go" role="img" aria-label="' +
      esc(t("Joker's camp-menu pose")) +
      '">' +
      '<i class="jkF"></i><span class="jkA"><i class="jkB"></i><span class="jkL"><i></i></span><span class="jkR"><i></i></span></span></div>';
    return (
      '<div class="tl s31 card dots" tabindex="0">' +
      '<i class="band"></i><i class="shard">' +
      stars() +
      "</i>" +
      jk +
      '<div class="who"><div class="nm">' +
      rn(s.name, fitSize(s.name, 190, 24), "nm") +
      '</div><div class="grp">' +
      esc(s.group || t("The Phantom Thieves")) +
      "</div></div>" +
      '<div class="st8"><div class="pt8"><span>' +
      digits(h, "dg", 30) +
      "<i>h</i>" +
      digits(m, "dg", 30) +
      "<i>m</i></span></div>" +
      '<div class="mo8">' +
      spr("yen", z + 9, "yn8") +
      '<span class="dc8">' +
      [...mn]
        .map((c) =>
          /\d/.test(c) ? spr("pd:" + c, z) : "<b>" + esc(c) + "</b>"
        )
        .join("") +
      "</span></div></div>" +
      '<div class="lv"><b>' +
      lvT() +
      "</b>" +
      digits(s.level, "dg", 36) +
      '<span class="df">' +
      sprB("diff:" + s.diff, 96, 22) +
      "</span></div></div>"
    );
  }
  function wTime() {
    const s = S,
      h = Math.floor(s.seconds / 3600),
      m = Math.floor((s.seconds % 3600) / 60);
    return (
      '<div class="tl ttime"' +
      tip(tpTime()) +
      ">" +
      spr("hat", 70, "hat") +
      spr("chibi", 104, "chb") +
      '<div class="tyt">' +
      sprW("tyt", 120) +
      "</div>" +
      spr("spark", 22, "spk", "left:96px;top:44px") +
      spr("spark", 14, "spk", "left:120px;top:30px;transition-delay:.08s") +
      spr("spark", 16, "spk", "left:70px;top:58px;transition-delay:.16s") +
      '<div class="hrs">' +
      h +
      "<small>h</small> " +
      String(m).padStart(2, "0") +
      '<small>m</small></div><div class="cap">' +
      t("Take your time") +
      "</div></div>"
    );
  }
  function rstars(n, v) {
    return (
      '<div class="rst' +
      (v ? " lv" : "") +
      '">' +
      Array.from(
        { length: 10 },
        (_, k) =>
          '<i class="' + (k < n ? "on" : "") + '" style="--k:' + k + '"></i>'
      ).join("") +
      "</div>"
    );
  }
  function wConf() {
    const cs = [...S.confidants].sort(
      (a, b) => b.rank - a.rank || b.points - a.points
    );
    if (!cs.length) return emConf();
    const N = cs.length,
      W = 490,
      H = 244;
    let B = { cw: 0, per: 1, step: 0 };
    for (let r = 1; r <= 4; r++) {
      const per = Math.ceil(N / r);
      let cw = Math.min(80, (H - (r - 1) * 12) / r / 2);
      cw = Math.min(cw, W / (1 + 0.5 * Math.max(0, per - 1)));
      const step = per > 1 ? Math.min(cw + 8, (W - cw) / (per - 1)) : cw;
      if (cw > B.cw + 0.5) B = { cw, per, step };
    }
    const cw = Math.floor(B.cw),
      ov = B.step < cw;
    const mx = cs.filter((c) => c.rank >= 10).length,
      lov = cs.filter((c) => c.romance).length;
    const cards =
      cs
        .map((c, i) => {
          const who = c.sumire ? "Sumire" : c.arcana,
            nm = NL(
              c.sumire ? "Sumire Yoshizawa" : D.who[c.arcana] || c.arcana
            );
          const an = arc(c.arcana),
            tp = tpConf(c, who, nm, an);
          return (
            (i % B.per === 0
              ? (i ? "</div>" : "") + '<div class="crow">'
              : "") +
            '<div class="cd" style="margin-left:' +
            (i % B.per ? Math.round(B.step - cw) : 0) +
            "px;--d:" +
            i +
            ";--rot:" +
            (((i * 7) % 5) - 2) * 1.2 +
            'deg"' +
            tip(tp) +
            ">" +
            sprB("card:" + c.arcana, cw, cw * 2, "cv") +
            '<span class="rk">' +
            (c.rank >= 10
              ? sprB("max", cw * 0.75, cw * 0.45)
              : sprB("rk:" + c.rank, cw * 0.5, cw * 0.5)) +
            "</span>" +
            (c.romance ? '<span class="hrt">♥</span>' : "") +
            "</div>"
          );
        })
        .join("") + (N ? "</div>" : "");
    return (
      '<div class="tl s32 conf"><div class="hd">' +
      sprW("confw", 126) +
      '</div><div class="grid' +
      (ov ? " ov" : "") +
      '">' +
      cards +
      "</div>" +
      '<div class="ft"><span>' +
      N +
      " " +
      t("BONDS") +
      "</span><span>" +
      mx +
      " " +
      mxT() +
      (lov ? " · " + lov + " ♥" : "") +
      "</span></div></div>"
    );
  }
  function skillTip(p) {
    return (
      '<div class="sk2">' +
      p.skills
        .map(
          (k) =>
            "<div>" +
            sprB("ic:" + el(k.el), 36, 12) +
            "<span>" +
            esc(NL(k.name)) +
            "</span></div>"
        )
        .join("") +
      "</div>"
    );
  }
  const CODE = {
    Joker: "Joker",
    Ryuji: "Skull",
    Morgana: "Mona",
    Ann: "Panther",
    Yusuke: "Fox",
    Makoto: "Queen",
    Haru: "Noir",
    Futaba: "Oracle",
    Akechi: "Crow",
    Kasumi: "Violet",
  };
  const MN = [
    ["January", "Janeiro"],
    ["February", "Fevereiro"],
    ["March", "Março"],
    ["April", "Abril"],
    ["May", "Maio"],
    ["June", "Junho"],
    ["July", "Julho"],
    ["August", "Agosto"],
    ["September", "Setembro"],
    ["October", "Outubro"],
    ["November", "Novembro"],
    ["December", "Dezembro"],
  ];
  const WDN = {
    Sun: ["Sunday", "Domingo"],
    Mon: ["Monday", "Segunda"],
    Tue: ["Tuesday", "Terça"],
    Wed: ["Wednesday", "Quarta"],
    Thu: ["Thursday", "Quinta"],
    Fri: ["Friday", "Sexta"],
    Sat: ["Saturday", "Sábado"],
  };
  function wComp() {
    const c = S.comp,
      T = D.compTot,
      p = Math.floor((c / T) * 100);
    return (
      '<div class="tl comp c9' +
      (c ? "" : " e7") +
      '" style="--p:' +
      (c / T).toFixed(4) +
      '"><i class="wl9"></i>' +
      sprB("port:Lavenza", 104, 104, "lav") +
      '<i class="br9"></i>' +
      '<i class="bf" style="left:112px;top:52px"></i><i class="bf" style="left:134px;top:78px;animation-delay:.4s"></i><i class="bf" style="left:84px;top:112px;animation-delay:.9s"></i>' +
      '<div class="vr">' +
      (CJK()
        ? '<b class="vrt">' + esc(NL("Velvet Room")) + "</b>"
        : sprB("velvet", 134, 36)) +
      "</div>" +
      '<div class="pc9"><span class="pn9">' +
      [...String(p)].map((x) => sprM("v" + x, 40, "#fff")).join("") +
      sprM("v%", 24, "#5fd2ff") +
      "</span>" +
      sprM("vC", CJK() ? 22 : 25, "#fff", "cw9") +
      "</div>" +
      '<div class="cb9"><i></i><b>' +
      c +
      "<small>/" +
      T +
      "</small></b></div></div>"
    );
  }
  let X9 = null,
    RC9 = null;
  const AT9 = {},
    TN9 = new Map();
  const at9 = (a) => {
    if (AT9[a]) return AT9[a];
    const e = document.createElement("i");
    e.className = "a" + a;
    e.hidden = true;
    page.element.append(e);
    const u = getComputedStyle(e)
      .getPropertyValue("--u")
      .trim()
      .replace(/^url\(["']?/, "")
      .replace(/["']?\)$/, "");
    e.remove();
    const m = new Image();
    AT9[a] = m;
    m.onload = () => dr9();
    m.src = u;
    return m;
  };
  const tn9 = (k, c) => {
    const q = k + c + L;
    let v = TN9.get(q);
    if (v) return v;
    const s = SP[k];
    if (!s) return null;
    const m = at9(s[0]);
    if (!m.complete || !m.naturalWidth) return null;
    v = document.createElement("canvas");
    v.width = s[3];
    v.height = s[4];
    const x = v.getContext("2d");
    x.drawImage(m, s[1], s[2], s[3], s[4], 0, 0, s[3], s[4]);
    x.globalCompositeOperation = "source-in";
    x.fillStyle = c;
    x.fillRect(0, 0, s[3], s[4]);
    if (TN9.size > 900) TN9.clear();
    TN9.set(q, v);
    return v;
  };
  const Q9 = (k, x, y, r, c, z, x2) => {
    const s = SP[k];
    if (!s) return "";
    const n = k === "sHat" ? 0.34 : 0.42,
      h = (s[4] / n) * (z || 0.5),
      w = (s[3] / n) * (z || 0.5);
    if (X9) {
      if (RC9) {
        RC9.push({ k, x, y, r, c, h, w, cl: x2 });
        return "";
      }
      const v = tn9(k, c);
      if (v) {
        X9.save();
        X9.translate(x, y);
        X9.rotate((r * Math.PI) / 180);
        X9.drawImage(v, -w / 2, -h / 2, w, h);
        X9.restore();
      }
      return "";
    }
    return sprM(
      k,
      +h.toFixed(1),
      c,
      "q9 " + (x2 || ""),
      "left:" +
        (x - w / 2).toFixed(1) +
        "px;top:" +
        (y - h / 2).toFixed(1) +
        "px;rotate:" +
        r +
        "deg"
    );
  };
  const W9 = (k, z) => {
    const s = SP[k];
    return s ? (s[3] / 0.42) * (z || 0.5) : 0;
  };
  const R9 = (k, x, y, r, c, z, w0, cl) => {
    const e = (W9(k, z) - w0) / 2,
      a = (r * Math.PI) / 180;
    return Q9(k, x - e * Math.cos(a), y - e * Math.sin(a), r, c, z, cl);
  };
  const G9 = (str, x, y, r, h, c, cl, al) => {
    if (!X9) return gd9(str, x, y, r, h, c, cl, al);
    if (RC9) {
      RC9.push({ g: str, x, y, r, c, h, cl });
      return "";
    }
    const F =
      "700 " +
      h * 0.62 +
      "px " +
      (getComputedStyle(page.element).getPropertyValue("--cj") || "") +
      (getComputedStyle(page.element).getPropertyValue("--cj") ? "," : "") +
      "sans-serif";
    X9.save();
    X9.translate(x, y);
    X9.rotate((r * Math.PI) / 180);
    X9.font = F;
    X9.fillStyle = c;
    X9.textBaseline = "middle";
    const g = [...String(str)].map((ch) => {
      const s = SP["g:" + ch];
      return [
        ch,
        s,
        ch === " "
          ? h * 0.26
          : s
            ? (s[3] * h) / s[4] - h * 0.036
            : X9.measureText(ch).width,
      ];
    });
    let q = -g.reduce((a, b) => a + b[2], 0) / 2;
    for (const [ch, s, w] of g) {
      if (s) {
        const v = tn9("g:" + ch, c);
        if (v) X9.drawImage(v, q - h * 0.018, -h / 2, w + h * 0.036, h);
      } else if (ch !== " ") X9.fillText(ch, q, 0);
      q += w;
    }
    X9.restore();
    return "";
  };
  const gd9 = (str, x, y, r, h, c, cl, al) =>
    '<span class="g9 ' +
    (cl || "") +
    '" style="left:' +
    x +
    "px;top:" +
    y +
    "px;height:" +
    h +
    "px;line-height:" +
    h +
    "px;--r:" +
    r +
    "deg;--fs:" +
    (h * 0.62).toFixed(1) +
    "px;color:" +
    c +
    ";" +
    (al === "l" ? "--ax:0%" : "") +
    '">' +
    [...String(str)]
      .map((ch) =>
        ch === " "
          ? '<i class="sg9" style="width:' + (h * 0.26).toFixed(1) + 'px"></i>'
          : SP["g:" + ch]
            ? sprM(
                "g:" + ch,
                h,
                c,
                "gc9",
                "margin:0 " + (-h * 0.018).toFixed(1) + "px"
              )
            : "<b>" + esc(ch) + "</b>"
      )
      .join("") +
    "</span>";
  const PG9 = {
    "-2": [
      [
        643, 130, 1918, 8, 1918, 46, 613, 270, 578, 136, 598, 134, 613, 185,
        650, 172,
      ],
      [896, 163, -8],
    ],
    "-1": [
      [
        643, 230, 1918, 108, 1918, 147, 613, 371, 578, 236, 598, 234, 613, 285,
        650, 272,
      ],
      [896, 264, -10],
    ],
    0: [
      [
        580, 231, 1918, 103, 1918, 272, 365, 768, 300, 520, 240, 300, 227, 251,
        300, 247,
      ],
      [790, 470, -16],
    ],
    1: [
      [
        715, 675, 1918, 300, 1916, 371, 712, 827, 655, 694, 673, 687, 693, 726,
        727, 703,
      ],
      [976, 672, -20],
    ],
    2: [
      [
        707, 835, 1918, 387, 1918, 479, 707, 992, 638, 842, 579, 716, 645, 696,
        703, 833,
      ],
      [943, 821, -22],
    ],
    3: [
      [
        814, 972, 1918, 496, 1918, 590, 798, 1078, 757, 997, 774, 990, 798,
        1029, 830, 1003,
      ],
      [1078, 957, -26],
    ],
    4: [
      [
        830, 1097, 1918, 606, 1918, 648, 830, 1140, 824, 1126, 820, 1118, 818,
        1112, 820, 1106,
      ],
      [1150, 985, -25],
    ],
    5: [
      [
        870, 1100, 1918, 660, 1918, 678, 870, 1130, 866, 1124, 864, 1118, 862,
        1112, 864, 1106,
      ],
      [1190, 1000, -24],
    ],
    6: [
      [
        900, 1110, 1918, 690, 1918, 702, 900, 1140, 896, 1134, 894, 1128, 892,
        1122, 894, 1116,
      ],
      [1230, 1010, -23],
    ],
    7: [
      [
        930, 1110, 1918, 712, 1918, 718, 930, 1136, 926, 1130, 924, 1126, 922,
        1120, 924, 1114,
      ],
      [1250, 1020, -22],
    ],
  };
  const RD9 = "#e60f12",
    PA9 = "#ebebeb";
  let IX9 = {};
  const LV9 = ["sLv", "slv"].map((k) => D.sp[k][3] / 0.84);
  for (const k in D.slots)
    for (const q of D.slots[k]) {
      if (!q) continue;
      const j = (D.saves[k].journey || []).find(
        (j) => j.m === q[0] && j.d === q[1] && j.sec === q[6]
      );
      if (j) q[3] = j.t;
    }
  function pgA9(s, i, f) {
    const N = Q9("sN:" + (i + 1), 488, 694, -1, "#0f0f0f");
    if (!s)
      return (
        N +
        Q9("sNone", 1010, 455, -15, f ? "rgba(20,0,0,.62)" : "#4b4b4b", 0.95)
      );
    const [m, d, w, tm, loc, lv, sec, df, cy, nm] = s,
      M = String(m),
      dd = String(d),
      W = f ? "#fff" : RD9;
    let o = "";
    if (cy)
      o += Q9("sHat", 545, 452, -14, f ? "rgba(0,0,0,.3)" : "#bdbdbd", 0.42);
    [...M]
      .reverse()
      .forEach(
        (c, j) => (o += Q9("sD:" + c, 565 - 95 * j, 498 + 6.6 * j, -4, W))
      );
    o += Q9("sD:s", 648, 492, -4, W);
    [...dd].forEach(
      (c, j) => (o += Q9("sD:" + c, 728 + 95 * j, 487 - 6.6 * j, -4, W))
    );
    const tx = dd.length > 1 ? 908 : 804,
      ty = dd.length > 1 ? 492 : 498;
    o +=
      Q9("sp:" + w, tx, ty, 0, W) +
      Q9("sw:" + w, tx, ty, 0, f ? RD9 : PA9, L === "pt" ? 0.39 : 0.5) +
      Q9(
        "sT:" + tm,
        tx + 42 + W9("sT:" + tm) / 2,
        ty + 27 - W9("sT:" + tm) * 0.044,
        -5,
        W
      );
    o +=
      G9(NL(loc), 1307, 355, -14.5, 46, W, "pl9") +
      Q9("sPT", 1152, 486, -16, "#0f0f0f", 0.5, "ph9");
    const h =
      Math.floor(sec / 3600) +
      ":" +
      String(Math.floor((sec % 3600) / 60)).padStart(2, "0");
    [...h]
      .reverse()
      .forEach(
        (c, j) =>
          (o += Q9(
            "sm:" + (c === ":" ? "c" : c),
            1436 - 36.4 * j,
            398 + 10.6 * j,
            -16,
            "#0f0f0f",
            0.5,
            "ph9"
          ))
      );
    o += R9("sLv", 1658, 270, -16, W, 0.5, LV9[0], "lv9");
    [...String(lv)].forEach(
      (c, j) =>
        (o += Q9("sd:" + c, 1714 + 43 * j, 240 - 12 * j, -16, W, 0.5, "lv9"))
    );
    o += G9(nm, 1700, 314, -14.5, 42, "#0f0f0f", "nm9");
    return (
      o +
      Q9("sB:" + df, 688, 638, -1, "#0f0f0f") +
      (cy ? Q9("s*", 397, 679, -2, "#0f0f0f") : "") +
      N
    );
  }
  function pgB9(s, i) {
    const N = Q9("sN:" + (i + 1), -196, 27, 16, "#0f0f0f", 0.4);
    if (!s) return N + Q9("sNone", 338, 2, 0, "#4b4b4b", 0.5);
    const [m, d, w, tm, loc, lv, sec, df, cy] = s;
    let o = cy ? Q9("sHat", -86, -6, 8, "#bdbdbd", 0.165) : "";
    [...String(m)]
      .reverse()
      .forEach((c, j) => (o += Q9("sd:" + c, -33 - 36 * j, 0, 0, RD9)));
    o += Q9("sd:s", 0, 0, 0, RD9);
    const dd = String(d);
    [...dd].forEach((c, j) => (o += Q9("sd:" + c, 30 + 36 * j, 0, 0, RD9)));
    const tx = 30 + 36 * (dd.length - 1) + 53;
    o +=
      Q9("st:" + w, tx, 0, 0, RD9) +
      Q9("sT:" + tm, tx + 32 + W9("sT:" + tm, 0.4) / 2, 7, 0, RD9, 0.4) +
      G9(NL(loc), 497, 8, 0, 45, "#0f0f0f", "pb9") +
      R9("slv", 776, 13, 0, "#0f0f0f", 0.5, LV9[1], "lb9");
    [...String(lv)].forEach(
      (c, j) => (o += Q9("sm:" + c, 815 + 35 * j, 4, 0, "#0f0f0f", 0.56, "lb9"))
    );
    return o + (cy ? Q9("s*", -252, -9, 16, "#0f0f0f", 0.42) : "") + N;
  }
  const rc9 = (f) => {
    RC9 = [];
    f();
    const o = RC9;
    RC9 = null;
    return o;
  };
  const dw9 = (e, x, y, r, z) => {
    if (e.g != null) {
      G9(e.g, x, y, r, e.h * z, e.c, "");
      return;
    }
    const v = tn9(e.k, e.c);
    if (!v) return;
    X9.save();
    X9.translate(x, y);
    X9.rotate((r * Math.PI) / 180);
    X9.drawImage(v, (-e.w * z) / 2, (-e.h * z) / 2, e.w * z, e.h * z);
    X9.restore();
  };
  const tg9 = (l, A) => {
    let D9 = 0,
      V9 = 0;
    return l.map((e) => {
      const k = e.k,
        p = k && k.slice(0, 3);
      return e.g != null
        ? e.cl === "nm9"
          ? ""
          : "P"
        : k === "sHat" || k === "sNone" || k === "s*"
          ? k
          : p === "sN:"
            ? "N"
            : p === "sT:"
              ? "T"
              : p === "sp:" || p === "st:"
                ? "W"
                : p === "sw:"
                  ? "w"
                  : k === "sLv" || k === "slv"
                    ? "V"
                    : p === "sD:" || (!A && p === "sd:")
                      ? "D" + D9++
                      : p === "sd:" || (!A && p === "sm:")
                        ? "L" + V9++
                        : "";
    });
  };
  function pgM9(s, i, f, b, on, al) {
    const A = rc9(() => pgA9(s, i, on)),
      B = rc9(() => pgB9(s, i)),
      ta = tg9(A, 1),
      tb = tg9(B, 0),
      a = (b[2] * Math.PI) / 180,
      ca = Math.cos(a),
      sa = Math.sin(a),
      g = X9.globalAlpha;
    A.forEach((e, n) => {
      const j = ta[n] ? tb.indexOf(ta[n] === "w" ? "W" : ta[n]) : -1;
      if (j < 0) {
        if (al > 0) {
          X9.globalAlpha = g * al;
          dw9(e, e.x, e.y, e.r, 1);
          X9.globalAlpha = g;
        }
        return;
      }
      const q = B[j],
        m = ta[n] === "w" ? A[ta.indexOf("W")] : e,
        h = lp9(m.h, q.h, f),
        x = lp9(e.x, b[0] + q.x * ca - q.y * sa, f),
        y = lp9(e.y, b[1] + q.x * sa + q.y * ca, f),
        r = lp9(e.r, q.r + b[2], f);
      if (f < 0.5) dw9(e, x, y, r, h / m.h);
      else if (ta[n] !== "w") dw9(q, x, y, r, h / q.h);
    });
  }
  const lp9 = (a, b, f) => a + (b - a) * f,
    hx9 = (h) => [1, 3, 5].map((i) => parseInt(h.substr(i, 2), 16));
  const ps9 = (d) => {
    d = Math.max(-2, Math.min(7, d));
    const a = Math.floor(d),
      f = d - a,
      p = PG9[a],
      q = PG9[Math.min(7, a + 1)];
    return [
      p[0].map((v, i) => lp9(v, q[0][i], f)),
      p[1].map((v, i) => lp9(v, q[1][i], f)),
    ];
  };
  const HO9 = new Path2D(
    "M211 265 247 256 268 319 236 331ZM251 370 285 360 311 425 273 443ZM286 497 326 477 349 541 312 567 297 572 283 535ZM328 628 367 610 390 666 351 689Z"
  );
  const od9 = (q) => {
    const o = [];
    for (let k = 0; k < 16; k++) {
      const d = k - q;
      if (d > -1.9 && d < 6.5) o.push(k);
    }
    return o.sort((a, b) => {
      const z = (k) => (k - q < -0.5 ? -1 - (q - k) * 0.01 : k - q);
      return z(b) - z(a);
    });
  };
  let PQ9 = {},
    TO9 = null,
    RF9 = 0,
    HV9 = -1,
    FR9 = 1,
    FT9 = 1,
    FL9 = 0;
  const fr9 = (v) => {
    if (FT9 === v) return;
    FT9 = v;
    if (matchMedia("(prefers-reduced-motion:reduce)").matches) {
      FR9 = v;
      dr9();
      return;
    }
    FL9 = performance.now();
    if (!RF9) RF9 = requestAnimationFrame(st9);
  };
  function dr9(z) {
    const a = page.query("#pf .sv9x:not(.e9) .cv9"),
      b = !z && page.query("#pf .e9 .cv9"),
      h = HV9,
      g = FR9;
    if (a) pn9(a, PQ9[K], D.slots[K] || []);
    if (b) {
      HV9 = -1;
      FR9 = 1;
      try {
        pn9(b, 0, []);
      } finally {
        HV9 = h;
        FR9 = g;
      }
    }
  }
  function pn9(c, q, Z) {
    const dp = Math.min(3, devicePixelRatio || 1),
      sc = 0.36875 * dp,
      sh = 1080,
      W = Math.round(1920 * sc),
      H = Math.round(sh * sc);
    if (c.width !== W || c.height !== H) {
      c.width = W;
      c.height = H;
    }
    const x = c.getContext("2d");
    x.setTransform(1, 0, 0, 1, 0, 0);
    x.clearRect(0, 0, W, H);
    x.setTransform(W / 1920, 0, 0, H / sh, 0, 0);
    x.imageSmoothingQuality = "high";
    X9 = x;
    for (const k of od9(q)) {
      const d = k - q,
        [p, b] = ps9(d),
        s = Z[k],
        al = Math.max(0, 1 - Math.abs(d) * 1.6),
        on = Math.max(0, 1 - Math.abs(d)) * FR9,
        bg = hx9(
          s ? (k === HV9 ? "#ffffff" : PA9) : k === HV9 ? "#b4b4b4" : "#a0a0a0"
        ),
        rd = hx9(RD9);
      x.save();
      x.globalAlpha = d < -1 ? Math.max(0, 1 - (-1 - d) * 1.4) : 1;
      x.beginPath();
      for (let i = 0; i < 16; i += 2) x.lineTo(p[i], p[i + 1]);
      x.closePath();
      if (FR9 < 1 && d < 1) {
        x.strokeStyle = "rgba(15,15,15," + (1 - FR9) + ")";
        x.lineWidth = 26 * Math.min(1, 1 - d);
        x.stroke();
      }
      x.fillStyle =
        "rgb(" + bg.map((v, i) => Math.round(lp9(v, rd[i], on))) + ")";
      x.fill();
      x.clip();
      const g = x.globalAlpha;
      const f = Math.min(1, Math.abs(d));
      if (f === 1) {
        x.save();
        x.translate(b[0], b[1]);
        x.rotate((b[2] * Math.PI) / 180);
        pgB9(s, k);
        x.restore();
      } else {
        if (f) pgM9(s, k, f, PG9[d < 0 ? -1 : 1][1], FR9 > 0.5, al);
        else pgA9(s, k, FR9 > 0.5);
        x.save();
        x.globalAlpha = g * al;
        x.translate(d * 150, d * 190);
        x.fillStyle = "#0f0f0f";
        x.fill(HO9);
        x.restore();
      }
      x.restore();
    }
    X9 = null;
  }
  function hit9(e) {
    const c = page.query("#pf .sv9x:not(.e9) .cv9");
    if (!c) return -1;
    const r = c.getBoundingClientRect(),
      x = ((e.clientX - r.left) / r.width) * 1920,
      y = ((e.clientY - r.top) / r.height) * 1080;
    for (const k of od9(PQ9[K]).reverse()) {
      const p = ps9(k - PQ9[K])[0];
      let n = false;
      for (let i = 0, j = 14; i < 16; j = i, i += 2)
        if (
          p[i + 1] > y !== p[j + 1] > y &&
          x < ((p[j] - p[i]) * (y - p[i + 1])) / (p[j + 1] - p[i + 1]) + p[i]
        )
          n = !n;
      if (n) return k;
    }
    return -1;
  }
  const ar9 = (s, i) =>
    t("Slot") +
    " " +
    (i + 1) +
    (s
      ? ": " + s[0] + "/" + s[1] + ", " + NL(s[4]) + ", " + lvS() + " " + s[5]
      : "");

  function sv9(em) {
    const Z = em ? [] : D.slots[K] || [],
      i = em ? 0 : IX9[K] == null ? Math.max(0, Z.length - 1) : IX9[K];
    if (!em) {
      IX9[K] = PQ9[K] = i;
      HV9 = -1;
      FR9 = FT9 = 1;
    }
    return (
      (em
        ? '<div class="tl sv9x e9" role="img" aria-label="' +
          esc(X7("No saves yet")) +
          '">'
        : '<div class="tl sv9x" tabindex="0" role="slider" aria-orientation="vertical" aria-valuemin="1" aria-valuemax="16" aria-valuenow="' +
          (i + 1) +
          '" aria-valuetext="' +
          esc(ar9(Z[i], i)) +
          '" aria-label="' +
          esc(t("Saves")) +
          '">') +
      '<div class="ld9"><svg class="bg9" viewBox="0 0 1920 1080"><g fill="#4d0b0e"><path d="M719 1016 677 956 522 982 428 1072 318 1180H719Z"/><path d="M1920 750 1872 766 1830 808 1812 885 1758 923 1746 1049 1650 1180H1920Z"/><path d="M0 294 85 372 83 435 34 441 13 490H0Z"/><path d="M1412 0 1416 15 1480 61 1561 54 1599 75 1656 17V0Z"/><path d="M884 0 894 43 951 55 981 0Z"/><path d="M444 0V25L538 29 601 0Z"/></g><path fill="' +
      RD9 +
      '" d="M170 0 178 35 218 32 228 71 229 58 373 55 384 73 437 75 423 26 467 21 443 0Z"/><path fill="#ebebeb" d="M80 0 96 41 175 35 167 0Z"/></svg>' +
      '<canvas class="cv9"></canvas><svg class="fg9" viewBox="0 0 1920 1080"><path fill="' +
      RD9 +
      '" d="M288 244 327 238 330 234 326 222 396 218 443 222 495 228 508 214 551 208 559 238 562 262 280 262Z"/><path fill="#ebebeb" d="M180 256 222 251 211 265 240 336 283 541Z"/><path fill="#ebebeb" d="M183 556 207 545 365 822 350 835Z"/><path fill="#0f0f0f" d="M203 566 212 562 352 816 345 821Z"/></svg><i class="tk9" style="--i9:' +
      (i / 15).toFixed(4) +
      '"></i>' +
      '<div class="lt9">' +
      Q9("sL:w", 375, 142, 0, "#ebebeb") +
      Q9("sL:r", L === "pt" ? 375 : 323, L === "pt" ? 142 : 138, 0, RD9) +
      "</div>" +
      G9(D.pr9[L], 713, 137, -3, 44, "#fff", "qm9", "l") +
      "</div>" +
      (em
        ? eb7("No saves yet", 560)
        : '<button class="ab9 up" data-v9="-1" aria-label="' +
          esc(t("Previous slot")) +
          '"' +
          (i < 1 ? " disabled" : "") +
          '></button><button class="ab9 dn" data-v9="1" aria-label="' +
          esc(t("Next slot")) +
          '"' +
          (i > 14 ? " disabled" : "") +
          "></button>") +
      "</div>"
    );
  }
  function go9(i) {
    i = Math.max(0, Math.min(15, i));
    const e = page.query("#pf .sv9x");
    if (!e || i === IX9[K]) return;
    IX9[K] = i;
    const Z = D.slots[K] || [];
    e.querySelector(".tk9").style.setProperty("--i9", (i / 15).toFixed(4));
    e.setAttribute("aria-valuenow", i + 1);
    e.setAttribute("aria-valuetext", ar9(Z[i], i));
    e.querySelector(".ab9.up").disabled = i < 1;
    e.querySelector(".ab9.dn").disabled = i > 14;
    if (matchMedia("(prefers-reduced-motion:reduce)").matches) {
      PQ9[K] = i;
      dr9();
      return;
    }
    TO9 = {
      k: K,
      f: PQ9[K],
      t: performance.now(),
      d: 240 + Math.min(5, Math.abs(i - PQ9[K])) * 40,
    };
    if (!RF9) RF9 = requestAnimationFrame(st9);
  }
  function st9(n) {
    RF9 = 0;
    const o = TO9;
    let m = 0;
    if (FR9 !== FT9) {
      const v = Math.min(1, Math.max(0, n - FL9) / 110);
      FL9 = n;
      FR9 = FT9 > FR9 ? Math.min(FT9, FR9 + v) : Math.max(FT9, FR9 - v);
      m = 1;
    }
    if (o) {
      if (o.k !== K) TO9 = null;
      else {
        const f = Math.max(0, Math.min(1, (n - o.t) / o.d));
        PQ9[K] = f < 1 ? lp9(o.f, IX9[K], 1 - Math.pow(1 - f, 3)) : IX9[K];
        if (f >= 1) TO9 = null;
        m = 1;
      }
    }
    const w = TO9 || FR9 !== FT9;
    if (m) dr9(w ? 1 : 0);
    if (w) RF9 = requestAnimationFrame(st9);
  }
  page.onResize(() => dr9());
  page.listen("click", (e) => {
    const c = e.target.closest(".sv9x:not(.e9)");
    if (!c) return;
    const b = e.target.closest("[data-v9]");
    if (b) {
      go9(IX9[K] + +b.dataset.v9);
      return;
    }
    const h = hit9(e);
    if (h >= 0) go9(h);
  });
  page.listen("keydown", (e) => {
    const c = e.target.closest(".sv9x:not(.e9)");
    if (!c) return;
    const v = { ArrowDown: 1, ArrowUp: -1 }[e.key];
    if (v) {
      e.preventDefault();
      go9(IX9[K] + v);
    } else if (e.key === "Home" || e.key === "End") {
      e.preventDefault();
      go9(e.key === "Home" ? 0 : 15);
    }
  });
  function wCall() {
    if (noTg()) return emCall();
    const p = target(),
      sin = t(p[2], p[3]);
    const body =
      p[0] === "???"
        ? t(
            "Your perfect reality is a cage. We are coming to break it, whatever it costs us."
          )
        : L !== "en" && L !== "pt"
          ? tr("You are a sinner of {s}.").replace(
              "{s}",
              L === "de" ? sin : sin.toLowerCase()
            )
          : t(
              "You are a sinner of " +
                sin.toLowerCase() +
                ". We know what you did, and we will take your distorted desires from you.",
              "Você é um pecador da " +
                sin.toLowerCase() +
                ". Sabemos o que fez, e vamos roubar seus desejos distorcidos."
            );
    return (
      '<div class="tl s21 call"' +
      ">" +
      '<div class="flip"><div class="fi"><div class="fa">' +
      sprB("cc:P5_CARD01", 170, 92) +
      '</div><div class="fb">' +
      sprB("cc:P5_CARD02", 170, 92) +
      "</div></div></div>" +
      '<div class="txt"><div class="to">' +
      rn(
        tr("To {n}") === "To {n}"
          ? t("To ") + p[1]
          : tr("To {n}").replace("{n}", NL(p[1])),
        13,
        "cc"
      ) +
      '</div><div class="body">' +
      esc(body) +
      '</div><div class="sig">' +
      t("— The Phantom Thieves") +
      '</div></div><span class="dl">' +
      t("DEADLINE") +
      " " +
      md(p[6], p[7]) +
      "</span></div>"
    );
  }
  const BSH = {
    fr: { skillcard: "Cartes de comp." },
    de: { consumable: "Verbrauch", key: "Wichtiges" },
    es: { skillcard: "Cartas de hab." },
  };
  function wBag() {
    const inv = S.inv;
    if (!Object.values(inv).some((v) => v[1])) return emBag();
    const cats = [
      ["consumable", "Consumables", "Consumíveis"],
      ["skillcard", "Skill cards", "Cartas de hab."],
      ["treasure", "Treasures", "Tesouros"],
      ["key", "Key items", "Itens-chave"],
      ["outfit", "Outfits", "Roupas"],
      ["accessory", "Accessories", "Acessórios"],
    ];
    const g = (k) => inv[k] || [0, 0];
    const rows = cats
      .map((c) => {
        const v = g(c[0]);
        return (
          '<div class="it"' +
          (v[1] ? tip(tpBag(c, v)) : "") +
          ">" +
          sprB("ic:" + c[0], 36, 12) +
          "<span>" +
          esc((BSH[L] || {})[c[0]] || t(c[1], c[2])) +
          "</span><b>" +
          v[1] +
          "</b></div>"
        );
      })
      .join("");
    return (
      '<div class="tl bag dots"><span class="lb">' +
      t("Item") +
      '</span><div class="lst">' +
      rows +
      "</div></div>"
    );
  }
  function wCycle() {
    const s = S,
      c = s.cycle;
    return (
      '<div class="tl cyc' +
      (s.clear ? " clr" : "") +
      '"' +
      ">" +
      '<span class="lb">' +
      t("Run") +
      '</span><div class="st">' +
      sprB("showtime", 118, 38) +
      '</div><div class="ng">' +
      (c ? "<small>NG+</small>" + c : "<small>" + t("RUN") + "</small>1") +
      '</div><div class="dfc">' +
      sprB("diff:" + s.diff, 104, 26, "", "filter:invert(1)") +
      "</div>" +
      spr("done", 70, "dn") +
      "</div>"
    );
  }
  const SFV = Array.from({ length: 10 }, (_, i) => {
    const a = -Math.PI / 2 + (i * Math.PI) / 5,
      r = i % 2 ? 0.5 : 1;
    return [Math.cos(a) * r, Math.sin(a) * r];
  });
  function starsF(W, H, o) {
    o = o || {};
    const w = o.w || W,
      h = o.h || H,
      F = Math.max(W / 1280, H / 720) * (o.z || 1);
    return (
      '<canvas class="stf ' +
      (o.cls || "") +
      '" data-g="' +
      [
        w,
        h,
        F,
        (1280 * F - W) / 2 + (o.x || 0),
        (720 * F - H) / 2 + (o.y || 0),
      ].join(",") +
      '" style="width:' +
      w +
      "px;height:" +
      h +
      'px" aria-hidden="true"></canvas>'
    );
  }
  function stars() {
    return starsF(528, 168, { w: 278, h: 216, x: 274, y: -24 });
  }
  function stfDraw(c, T) {
    const G = c._g || (c._g = c.dataset.g.split(",").map(Number)),
      W = G[0],
      H = G[1],
      F = G[2],
      q = Math.min(2, devicePixelRatio || 1);
    if (!c._s) {
      c.width = Math.round(W * q);
      c.height = Math.round(H * q);
      c._s = (D.stars || [])
        .map((s, i) => ({
          x: s[0] * 1280 * F - G[3],
          y: s[1] * 720 * F - G[4],
          u: 12.4 * s[3] * F,
          a: (-s[4] * Math.PI) / 180,
          g: !s[2],
          n: 7,
          p: (i * 0.37) % 2,
        }))
        .filter((s) => {
          const r = s.u * s.n;
          return s.x > -r && s.x < W + r && s.y > -r && s.y < H + r;
        })
        .reverse();
      if (c._s.length) {
        const m = c._s[0];
        c._s.unshift({ ...m, n: Math.ceil((2.2 * (W + H)) / m.u) });
      }
    }
    const x = c.getContext("2d");
    x.setTransform(q, 0, 0, q, 0, 0);
    c._s.forEach((s) => {
      const f = (T / 1.47 + s.p) % 2,
        k = s.g ? "#686868" : "#000",
        w = "#d0d0d0",
        cs = Math.cos(s.a),
        sn = Math.sin(s.a),
        V =
          s.v ||
          (s.v = SFV.map((v) => [
            cs * v[0] - sn * v[1],
            sn * v[0] + cs * v[1],
          ])),
        n = Math.floor(s.n + f);
      const st = (r) => {
        x.moveTo(s.x + V[0][0] * r, s.y + V[0][1] * r);
        for (let i = 1; i < 10; i++)
          x.lineTo(s.x + V[i][0] * r, s.y + V[i][1] * r);
        x.closePath();
      };
      x.fillStyle = n % 2 ? k : w;
      x.beginPath();
      st(s.n * s.u);
      x.fill();
      x.fillStyle = n % 2 ? w : k;
      x.beginPath();
      for (let r = (n - f) * s.u, m = n; r > 0; m--, r = (m - f) * s.u) st(r);
      x.fill("evenodd");
    });
  }
  const sfRM = matchMedia("(prefers-reduced-motion:reduce)");
  let sfT = 0;
  function sfTick(t) {
    if (page.signal.aborted) return;
    if (t - sfT < 40) {
      requestAnimationFrame(sfTick);
      return;
    }
    sfT = t;
    setTimeout(() => requestAnimationFrame(sfTick), 32);
    page.queryAll("canvas.stf").forEach((c) => {
      if (c._s && (sfRM.matches || c.closest(".zz"))) return;
      stfDraw(c, sfRM.matches ? 0 : t / 1000);
    });
  }
  function sprM(k, h, col, cls, st) {
    const s = SP[k];
    if (!s) return "";
    const a = s[0],
      z = h / s[4],
      A = D.as[a],
      sz = (A[0] * z).toFixed(1) + "px " + (A[1] * z).toFixed(1) + "px",
      ps = "-" + (s[1] * z).toFixed(1) + "px -" + (s[2] * z).toFixed(1) + "px";
    return (
      '<i class="sp msk a' +
      a +
      " " +
      (cls || "") +
      '" style="width:' +
      (s[3] * z).toFixed(1) +
      "px;height:" +
      h +
      "px;--nc:" +
      col +
      ";-webkit-mask-size:" +
      sz +
      ";mask-size:" +
      sz +
      ";-webkit-mask-position:" +
      ps +
      ";mask-position:" +
      ps +
      ";" +
      (st || "") +
      '"></i>'
    );
  }
  function sprS(k, w, h, cls, st, col) {
    const s = SP[k];
    if (!s) return "";
    const a = s[0],
      zx = w / s[3],
      zy = h / s[4],
      A = D.as[a],
      sz = (A[0] * zx).toFixed(1) + "px " + (A[1] * zy).toFixed(1) + "px",
      ps =
        "-" + (s[1] * zx).toFixed(1) + "px -" + (s[2] * zy).toFixed(1) + "px";
    return col
      ? '<i class="sp msk a' +
          a +
          " " +
          (cls || "") +
          '" style="width:' +
          w +
          "px;height:" +
          h +
          "px;--nc:" +
          col +
          ";-webkit-mask-size:" +
          sz +
          ";mask-size:" +
          sz +
          ";-webkit-mask-position:" +
          ps +
          ";mask-position:" +
          ps +
          ";" +
          (st || "") +
          '"></i>'
      : '<i class="sp a' +
          a +
          " " +
          (cls || "") +
          '" style="width:' +
          w +
          "px;height:" +
          h +
          "px;background-size:" +
          sz +
          ";background-position:" +
          ps +
          ";" +
          (st || "") +
          '"></i>';
  }
  const WX = [
    "sun",
    "rain",
    "cloud",
    "snow",
    "rain",
    null,
    "rain",
    null,
    "sun",
    "sun",
    "cloud",
    "cloud",
    "snow",
  ];
  const WXN = {
    sun: ["Sunny", "Sol"],
    cloud: ["Cloudy", "Nublado"],
    rain: ["Rain", "Chuva"],
    snow: ["Snow", "Neve"],
  };
  const HOL = [
    "4/29",
    "5/3",
    "5/4",
    "5/5",
    "7/18",
    "8/11",
    "9/19",
    "9/22",
    "10/10",
    "11/3",
    "11/23",
    "12/23",
    "1/1",
    "1/2",
    "1/9",
    "2/11",
    "3/20",
  ];
  function cwAt(m, d) {
    if (!D.cw) return null;
    const y = m >= 4 ? 2016 : 2017,
      i = Math.round((Date.UTC(y, m - 1, d) - Date.UTC(2016, 3, 1)) / 864e5);
    if (i < 0 || i > 364) return null;
    return [0, 1, 2, 3].map((k) =>
      parseInt(D.cw.substr((i * 4 + k) * 2, 2), 16)
    );
  }
  function slotOf(tn) {
    return /Early|^Morning/.test(tn || "")
      ? 1
      : /Evening|Night/.test(tn || "")
        ? 3
        : 2;
  }
  const HDX = {
      Mon: 169,
      Tue: 172,
      Wed: 186,
      Thu: 175,
      Fri: 166,
      Sat: 181,
      Sun: 179,
    },
    HTX = {
      "Early Morning": [86, 166],
      Morning: [77, 168],
      Daytime: [76, 167],
      Lunchtime: [70, 170],
      Afternoon: [73, 170],
      Evening: [78, 170],
      "Late Night": [74, 169],
      "After School": [89, 164],
    };
  const DLW = {
    Kamoshida: ["Expulsion", "Expulsão"],
    Niijima: ["Investigation", "Investigação"],
  };
  function wDate() {
    const s = S,
      p = target(),
      left = doy(p[6], p[7]) - doy(s.month, s.dom),
      cw = cwAt(s.month, s.dom),
      wx = cw ? WX[cw[slotOf(s.timeName)]] : null;
    const night = /Evening|Late Night/.test(s.timeName),
      pk = p[0] === "???" ? "Maruki" : p[0],
      pn = NL(pk),
      U = D.hud,
      LH = (D.lhud || {})[L],
      red = s.wday === "Sun" || HOL.includes(s.month + "/" + s.dom);
    const tp = tpDate(p, pn, cw, left);
    const P = (k, x, y, r, g, o, e) => {
      const q = SP[k];
      if (!q) return "";
      e = e || 1;
      const w = q[3] * U.z * e,
        h = q[4] * U.z * e;
      o = (o || [0, 0]).map((v) => v * e);
      return (
        '<span class="fp" style="left:' +
        (x - w / 2).toFixed(1) +
        "px;top:" +
        (y - h / 2).toFixed(1) +
        "px;--k:" +
        g +
        ";transform:rotate(" +
        r +
        "deg) translate(" +
        o[0] +
        "px," +
        o[1] +
        'px)">' +
        sprS(k, +w.toFixed(1), +h.toFixed(1)) +
        "</span>"
      );
    };
    const dd = [...String(s.dom)],
      two = dd.length > 1,
      m = s.month,
      wd = s.wday,
      tm = s.timeName,
      wide = m > 9;
    const M = wide ? [66, 77, 0] : two ? [73, 78, 0] : [73, 75, 4],
      Dg = dd.map((c, i) => (two ? [c, 122 + i * 50, 66, 0] : [c, 147, 67, 5])),
      ww = (SP["hwo:" + wd] || [0, 0, 0, 0])[3] * U.z,
      we = LH ? Math.min(1, 196 / ww) : 1,
      wk = [LH ? 99 + (ww * we) / 2 : HDX[wd], two ? 104 : 106, -12.5],
      bx = two ? [240, 45] : [231, 43],
      tw = (SP["htm:" + tm] || [0, 0, 0, 0])[3] * U.z,
      te = LH ? Math.min(1, 118 / tw) : 1,
      T = LH ? [131 - (tw * te) / 2, 168] : HTX[tm] || [76, 168];
    const om = U.p["m" + m],
      od = (c) => U.p["d" + c],
      ow = LH ? LH["w" + wd] : U.p["w" + wd];
    const dig = String(Math.max(0, left)).split(""),
      nm = t(...(DLW[p[0]] || ["Deadline", "Prazo"])),
      d1 =
        L === "en" || L === "pt"
          ? t("Days until")
          : tr("D1").replace("{n}", nm),
      d2 = L === "en" || L === "pt" ? nm + ":" : tr("D2").replace("{n}", nm);
    return (
      '<div class="tl date5 ' +
      (night ? "nite n8" : "d8") +
      "-" +
      (wx || "sun") +
      '"' +
      tip(tp) +
      '><i class="dk"></i><div class="stk6">' +
      P("hbx", ...bx, 0, 3) +
      (wx
        ? P(
            "hwx:" + wx,
            two ? 244 : 234,
            45,
            wx === "sun" ? -16 : wx === "cloud" ? 4 : 0,
            3
          )
        : "") +
      P("hmo:" + m, ...M, 0) +
      Dg.map((q, i) => P("hdo:" + q[0], q[1], q[2], q[3], 1 + i)).join("") +
      P("hwo:" + wd, ...wk, 4, null, we) +
      P("hmi:" + m, ...M, 0, om) +
      Dg.map((q, i) =>
        P("hdi:" + q[0], q[1], q[2], q[3], 1 + i, od(q[0]))
      ).join("") +
      P("hwi:" + wd, ...wk, 4, ow, we) +
      P("hmg:" + m, ...M, 0, om.slice(2)) +
      Dg.map((q, i) =>
        P("hdg:" + q[0], q[1], q[2], q[3], 1 + i, od(q[0]).slice(2))
      ).join("") +
      P((red ? "hwr:" : "hwg:") + wd, ...wk, 4, ow.slice(2), we) +
      P("htm:" + tm, ...T, -22.4, 5, null, te) +
      "</div>" +
      (left >= 0
        ? '<div class="dl6' +
          (left <= 3 ? " urg" : "") +
          '"><div class="dt6"><span><i>' +
          esc(d1) +
          "</i><b>" +
          esc(d2) +
          "</b></span><em>" +
          dig
            .map(
              (c, i) =>
                '<u style="--r:' +
                (i % 2 ? -7 : -13) +
                'deg">' +
                sprM("hdg:" + c, 17, "#0a0a0a") +
                "</u>"
            )
            .join("") +
          '</em></div><div class="ds6"><span>' +
          (p[0] === "Mementos"
            ? NL("Mementos")
            : L === "en" || L === "pt"
              ? t(
                  "Steal " + esc(pn) + "'s heart",
                  "Roube o coração de " + esc(pn)
                )
              : esc(tr("H:" + pk))) +
          "</span></div></div>"
        : "") +
      "</div>"
    );
  }
  const soc9 = (k) => {
    const q = SP["soc:" + k];
    if (!q) return "";
    const h = 28,
      w = Math.min(
        110,
        (q[3] / q[4]) *
          h *
          (L === "pt" && /Know|Charm|Guts/.test(k) ? 1.6 : 2.1)
      );
    return sprS("soc:" + k, +w.toFixed(1), h);
  };
  function wSocial() {
    const s = S.social,
      cx = 112,
      cy = 74,
      R = 42;
    const pt = (i, r) => {
      const a = -Math.PI / 2 + (i * 2 * Math.PI) / 5;
      return [cx + Math.cos(a) * r, cy + Math.sin(a) * r];
    };
    let grid =
      '<circle class="orb" cx="' +
      cx +
      '" cy="' +
      cy +
      '" r="' +
      (R + 27) +
      '"/>';
    for (let k = 1; k <= 5; k++)
      grid +=
        '<polygon points="' +
        SOC.map((_, i) => pt(i, (R * k) / 5).join(",")).join(" ") +
        '" fill="' +
        (k === 5 ? "#000" : "none") +
        '" stroke="' +
        (k === 5 ? "#000" : "#555") +
        '" stroke-width="' +
        (k === 5 ? 3 : 1) +
        '"/>';
    const val =
      '<polygon class="val" points="' +
      SOC.map((k, i) => pt(i, (R * s[k].rank) / 5).join(",")).join(" ") +
      '" fill="rgba(229,25,28,.9)" stroke="#fff" stroke-width="2" stroke-linejoin="round"/>';
    const ax = SOC.map((k, i) => {
      const p = pt(i, R);
      return (
        '<line class="ax-' +
        k +
        '" x1="' +
        cx +
        '" y1="' +
        cy +
        '" x2="' +
        p[0] +
        '" y2="' +
        p[1] +
        '" stroke="#ffd400" stroke-width="3" opacity="0"/>'
      );
    }).join("");
    const ic = SOC.map((k, i) => {
      const p = pt(i, R + 16);
      return (
        '<span class="si5 v-' +
        k +
        '" style="left:' +
        (p[0] - 20).toFixed(1) +
        "px;top:" +
        (p[1] - 13).toFixed(1) +
        "px;--k:" +
        i +
        ";--r:" +
        [-4, 6, -5, 5, -6][i] +
        'deg"' +
        tip(tpSoc(k, s[k], s[k].next == null ? null : s[k].next - s[k].pts)) +
        ">" +
        sprB("sbig:" + k, 28, 18, "inv") +
        "</span>"
      );
    }).join("");
    const rows = SOC.map((k, ri) => {
      const v = s[k],
        nm = NL(SOC_N[k][v.rank - 1]),
        nx = v.next == null ? null : v.next - v.pts;
      return (
        '<div class="r" data-s="' +
        k +
        '" style="--row:' +
        ri +
        '"' +
        tip(tpSoc(k, v, nx)) +
        '><span class="lbl5">' +
        soc9(k) +
        '</span><span class="t5">' +
        esc(nm) +
        '</span><span class="pp">' +
        [1, 2, 3, 4, 5]
          .map(
            (i) =>
              '<i style="--k:' +
              i +
              '" class="' +
              (i <= v.rank ? (v.rank === 5 ? "mx" : "on") : "") +
              '"></i>'
          )
          .join("") +
        "</span></div>"
      );
    }).join("");
    return (
      '<div class="tl s31 soc soc5">' +
      starsF(528, 168, { w: 262, h: 168, x: 20, y: -40, cls: "sst" }) +
      '<span class="lb">' +
      t("Social stats") +
      '</span><svg class="pent" width="224" height="168" viewBox="0 0 224 168">' +
      grid +
      val +
      ax +
      "</svg>" +
      ic +
      '<div class="rows">' +
      rows +
      "</div></div>"
    );
  }
  const HPC = "#62f8d8",
    SPC = "#fa62e4";
  function gauge(k, v, c, mx) {
    return (
      '<div class="gg">' +
      sprB("hl:" + k, 26, 14) +
      '<span class="gv">' +
      digits(v, "bd", 18) +
      '</span><i class="bar"><b style="width:' +
      Math.min(100, (100 * v) / mx).toFixed(0) +
      "%;background:" +
      c +
      '"></b></i></div>'
    );
  }
  function statBars(st) {
    const lab = stL();
    return (
      '<div class="tsb">' +
      st
        .map(
          (v, i) =>
            '<div style="--k:' +
            i +
            '"><b>' +
            lab[i] +
            '</b><span><i style="width:' +
            Math.min(100, v) +
            '%"></i></span><em>' +
            v +
            "</em></div>"
        )
        .join("") +
      "</div>"
    );
  }
  const dgC = (v, h, c) =>
    '<span class="dc8">' +
    [...String(v)].map((x) => sprM("pd:" + x, h, c)).join("") +
    "</span>";
  const PS8 = [
    [
      0, 30, 24, 14, 27, 24, 72, 8, 74, 0, 100, 6, 95, 46, 99, 60, 93, 100, 30,
      92, 28, 100, 4, 88,
    ],
    [
      2, 22, 30, 16, 33, 4, 68, 12, 71, 2, 97, 8, 100, 40, 94, 52, 98, 94, 62,
      90, 60, 100, 0, 92,
    ],
    [
      0, 26, 28, 10, 30, 20, 70, 6, 72, 14, 100, 0, 96, 50, 100, 64, 95, 96, 34,
      100, 31, 90, 3, 96,
    ],
    [
      3, 18, 26, 22, 29, 8, 66, 14, 69, 4, 98, 10, 94, 42, 100, 56, 96, 100, 58,
      92, 55, 98, 0, 86,
    ],
  ];
  const ply = (i) =>
    "polygon(" +
    PS8[i % 4]
      .map((v, k) => v + "%" + (k % 2 && k < 23 ? "," : " "))
      .join("")
      .trim() +
    ")";
  function wParty() {
    const ps = S.party,
      ord = [
        "Joker",
        "Ryuji",
        "Morgana",
        "Ann",
        "Yusuke",
        "Makoto",
        "Haru",
        "Futaba",
        "Akechi",
        "Kasumi",
      ],
      th = ps.filter((p) => p.joined).length;
    const J = ord
        .map((nm) => ps.find((x) => x.name === nm))
        .filter((p) => p && p.joined),
      N = Math.max(1, J.length);
    if (J.length < 2 && J[0]) return soloP(J[0]);
    const N0 = J.length,
      T0 = N0 > 6 ? 27 : 34,
      pt = Math.min(76, (348 - T0 - 6) / N),
      rh = pt * (N > 6 ? 0.94 : 0.86),
      hs = Math.round(Math.min(pt * 1.3, 82)),
      big = pt > 44,
      zl = big ? 24 : Math.round(pt * 0.56),
      zd = big ? 13 : +(pt * (N0 > 6 ? 0.28 : 0.33)).toFixed(1),
      zn = big ? 16 : Math.min(12, +(pt * (N0 > 6 ? 0.32 : 0.4)).toFixed(1)),
      x0 = Math.round(hs * 0.64);
    const top = (i) => (T0 + i * pt).toFixed(1),
      jx = (i) => [0, 5, -3, 3][i % 4] * (big ? 1 : 0.6);
    const hd = (nm, c) =>
      sprB((c ? "mask:" : "head:") + nm, hs, hs, c ? "mk8" : "hh8");
    const box = (i) =>
      "top:" +
      top(i) +
      "px;height:" +
      rh.toFixed(1) +
      "px;--x:" +
      jx(i) +
      "px;--hs:" +
      hs +
      "px;--d:" +
      i;
    const shp = J.map(
      (p, i) =>
        '<div class="sh9" style="' +
        box(i) +
        '"><i style="clip-path:' +
        ply(i) +
        '"></i>' +
        hd(p.name) +
        "</div>"
    ).join("");
    const rows = J.map((p, i) => {
      const nm = p.name,
        cn = NL(CODE[nm]),
        fz = big ? Math.min(16, Math.floor(100 / Math.max(6.2, wl(cn)))) : zn,
        mk = SP["mask:" + nm];
      return (
        '<div class="pr8' +
        (big ? " big" : "") +
        '" style="' +
        box(i) +
        ";--zn:" +
        fz +
        "px;--x0:" +
        x0 +
        'px"' +
        (p.persona ? tip(tpParty(p)) : "") +
        ">" +
        '<div class="hv8"><u></u><i style="clip-path:' +
        ply(i) +
        '"></i>' +
        hd(nm, mk) +
        "</div>" +
        (big ? "" : '<span class="lv8">' + dgC(p.lv, zl, "#fff") + "</span>") +
        '<span class="tx8"><span class="nl8">' +
        (big
          ? '<span class="lv9">' +
            sprM("pl:lv", 9, "#fff") +
            dgC(p.lv, 17, "#fff") +
            "</span>"
          : "") +
        "<b>" +
        esc(cn) +
        '</b></span><span class="vl8"><span class="v8" style="--c:' +
        HPC +
        '">' +
        sprM("pl:hp", Math.round(zd * 0.78), HPC) +
        dgC(p.hp, zd, HPC) +
        '</span><span class="v8" style="--c:' +
        SPC +
        '">' +
        sprM("pl:sp", Math.round(zd * 0.78), SPC) +
        dgC(p.sp, zd, SPC) +
        "</span></span></span></div>"
      );
    }).join("");
    return (
      '<div class="tl s12 party5 party8">' +
      starsF(168, 348, { cls: "pst8", z: 1.15 }) +
      '<div class="ly8">' +
      shp +
      "</div>" +
      rows +
      '<span class="lb">' +
      th +
      "/10 " +
      t("Thieves") +
      "</span></div>"
    );
  }
  function pzA(id, c) {
    if (SP["pz:" + id]) return sprB("pz:" + id, 230, 196, c);
    const s = D.portraits?.[id];
    if (!s) return "";
    const z = +Math.min(230 / s[3], 196 / s[4]).toFixed(4),
      q = (v) => (v * z).toFixed(1) + "px";
    return (
      '<i class="sp ' +
      c +
      '" style="width:' +
      q(s[3]) +
      ";height:" +
      q(s[4]) +
      ";background:url(" +
      base +
      "/img/pz" +
      s[0] +
      ".webp) -" +
      q(s[1]) +
      " -" +
      q(s[2]) +
      "/" +
      q(s[5]) +
      " " +
      q(s[6]) +
      ' no-repeat"></i>'
    );
  }
  function wPersona() {
    const st = S.stock || [],
      p = st[0];
    if (!p) return emPers();
    const lab = stL();
    const sk = p.skills
      .map(
        (k) =>
          '<div class="k"' +
          (HD(k.name) ? tip(tpSkill(k)) : "") +
          ">" +
          sprB("ic:" + el(k.el), 36, 12) +
          "<span>" +
          esc(NL(k.name)) +
          "</span></div>"
      )
      .join("");
    const art = pzA(p.id, "pzr") + pzA(p.id, "pzi");
    const stk = st
      .slice(1)
      .map(
        (x, i) =>
          '<div class="sx" style="--k:' +
          i +
          '"' +
          tip(tpPers(x)) +
          "><span>" +
          esc(NL(x.name)) +
          "</span><b><small>" +
          lvS() +
          "</small>" +
          x.lv +
          "</b></div>"
      )
      .join("");
    const pnm = NL(p.name),
      fs = wl(pnm) > 18 ? 13 : wl(pnm) > 12 ? 15 : 18;
    return (
      '<div class="tl s31 pers pers5 hasart">' +
      (art ? '<div class="pza">' + art + "</div>" : "") +
      '<span class="lb">' +
      t("Persona") +
      '</span><div class="nm5"' +
      tip(tpTrait(p)) +
      '><div class="lv5"><i>' +
      lvT() +
      "</i><b>" +
      p.lv +
      "</b>" +
      (p.trait ? "<span>" + esc(NL(p.trait)) + "</span>" : "") +
      '</div><div class="pn5" style="font-size:' +
      fs +
      'px">' +
      esc(pnm) +
      "</div></div>" +
      '<div class="stt">' +
      p.stats
        .map(
          (v, i) =>
            '<div class="s"><b>' +
            lab[i] +
            "</b><em>" +
            v +
            '</em><span><i style="width:' +
            Math.min(100, v) +
            "%;--d:" +
            i +
            '"></i></span></div>'
        )
        .join("") +
      '</div><div class="sk">' +
      sk +
      "</div>" +
      '<div class="stk5"><div class="sh5"><span class="st5">' +
      t("Stock") +
      "</span>" +
      hud(st.length, 14) +
      '<em>/12</em></div><div class="sxl">' +
      (stk || '<div class="sx"><span>—</span></div>') +
      "</div></div></div>"
    );
  }
  const CWD = [
    ["SuN", "DoM"],
    ["MoN", "SeG"],
    ["TuE", "TeR"],
    ["WeD", "QuA"],
    ["ThU", "QuI"],
    ["FRi", "SeX"],
    ["SaT", "SáB"],
  ];
  let CM5 = null,
    CK5 = null;
  const MO5 = [4, 5, 6, 7, 8, 9, 10, 11, 12, 1, 2, 3];
  function wCal() {
    if (CK5 !== K) {
      CK5 = K;
      CM5 = S.month;
    }
    const s = S,
      m = CM5,
      cur = m === s.month,
      Y = m >= 4 ? 2016 : 2017,
      first = new Date(Y, m - 1, 1).getDay(),
      dim = new Date(Y, m, 0).getDate(),
      td = cur ? s.dom : 0,
      sd = doy(s.month, s.dom),
      WD = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    const tg = target(),
      X = (d) => doy(m, d),
      win = (d) =>
        PAL.find((p) => X(d) >= doy(p[4], p[5]) && X(d) <= doy(p[6], p[7]));
    const svs = {};
    (S.journey || []).forEach((j) => {
      if (j.m === m) (svs[j.d] = svs[j.d] || []).push(j);
    });
    const rows = Math.ceil((first + dim) / 7),
      rh = Math.floor(252 / rows);
    let cells = "";
    for (let i = 0; i < first; i++) cells += '<i class="c5 out"></i>';
    for (let d = 1; d <= dim; d++) {
      const w = (first + d - 1) % 7,
        cw = cwAt(m, d),
        hol = HOL.includes(m + "/" + d),
        past = X(d) < sd,
        p = win(d),
        sv = svs[d] || [];
      const isDl = PAL.find((q) => q[6] === m && q[7] === d),
        isSt = PAL.find((q) => q[4] === m && q[5] === d);
      const red = w === 0 || hol,
        cy = w === 6 && !hol,
        col = red
          ? past
            ? "#7d1212"
            : "#e5141b"
          : cy
            ? past
              ? "#0e6f78"
              : "#16c6d3"
            : past
              ? "#6e6e6e"
              : "#dcdcdc";
      const wn = p
        ? " wl" +
          (p[4] === m && p[5] === d ? " ws" : "") +
          (p[6] === m && p[7] === d ? " we" : "")
        : "";
      const dd = X(d) - sd,
        rel =
          dd === 0
            ? ""
            : dd < 0
              ? QT(
                  -dd,
                  -dd === 1 ? "day ago" : "days ago",
                  -dd === 1 ? "dia atrás" : "dias atrás",
                  "{n} days ago"
                )
              : (L === "en" ? "In " : L === "pt" ? "Em " : "") +
                QT(
                  dd,
                  dd === 1 ? "day" : "days",
                  dd === 1 ? "dia" : "dias",
                  "In {n} days"
                );
      const lj = sv[sv.length - 1],
        wx = cw ? WX[cw[d === td ? slotOf(s.timeName) : 2]] : null,
        tl = doy(tg[6], tg[7]) - X(d);
      const ev = [],
        lc = d === td ? s.location : lj ? lj.loc : "",
        tn = d === td ? s.timeName : lj ? lj.t : "";
      if (isSt) ev.push(t("Infiltration opens"));
      if (isDl) ev.push('<b class="red5">' + t("Deadline") + "</b>");
      if (lc) ev.push(esc(NL(lc)));
      if (tn) ev.push(esc(NL(tn)));
      if (wx) ev.push(esc(t(...WXN[wx])));
      if (cw && cw[0] === 1) ev.push(t("No school"));
      const q = p || (tl >= 0 ? tg : null),
        ql = q ? doy(q[6], q[7]) - X(d) : -1,
        dot = sv.length || isDl || isSt;
      cells +=
        '<div class="c5' +
        (past ? " past" : "") +
        (d === td ? " today sel" : "") +
        wn +
        '" data-cd="' +
        d +
        '"' +
        tip(tpDay({ m, d, w: WD[w], wx, rel, ev, q: ql >= 0 ? q : null, ql })) +
        ' aria-label="' +
        m +
        "/" +
        d +
        '" style="--k:' +
        (first + d - 1) +
        ";--r:" +
        (((d * 37) % 9) - 4) +
        'deg">' +
        '<i class="dm5"></i>' +
        sprM("cn:" + d, Math.min(32, rh - 12), col) +
        (d === td ? '<i class="tdy">' + t("TODAY") + "</i>" : "") +
        (isDl ? sprB("cc:P5_CARD01", 24, 17, "ccm") : "") +
        (dot ? '<b class="dt"></b>' : "") +
        "</div>";
    }
    const mi = MO5.indexOf(m),
      mn = t(MN[m - 1][0], MN[m - 1][1]),
      ab = (k, dir, lab) =>
        '<button class="cm5 ' +
        k +
        '" data-cm5="' +
        dir +
        '" aria-label="' +
        esc(lab) +
        '"' +
        ((dir < 0 ? mi === 0 : mi === 11) ? " hidden" : "") +
        "><i></i></button>";
    const from = cur ? sd : X(1),
      nx = PAL.find(
        (q) => doy(q[6], q[7]) >= from && doy(q[4], q[5]) <= X(dim)
      ),
      nl = nx ? doy(nx[6], nx[7]) - sd : 0;
    return (
      '<div class="tl s22 cal5" data-td="' +
      td +
      '"><i class="hb7"></i><div class="mh5"><span class="mn7">' +
      (CJK() ? "" : sprM("cn:" + m, 42, "#fff")) +
      '<b style="font-size:' +
      Math.min(CJK() ? 34 : 28, Math.floor((114 / wl(mn)) * 1.5)) +
      'px">' +
      esc(mn).toUpperCase() +
      "</b></span>" +
      ab(
        "p",
        -1,
        mi > 0 ? t(MN[MO5[mi - 1] - 1][0], MN[MO5[mi - 1] - 1][1]) : ""
      ) +
      ab(
        "n",
        1,
        mi < 11 ? t(MN[MO5[mi + 1] - 1][0], MN[MO5[mi + 1] - 1][1]) : ""
      ) +
      "</div>" +
      (nx
        ? '<div class="nx7">' +
          sprB("cc:P5_CARD01", 42, 30) +
          "<span><b>" +
          esc(pal7(nx)) +
          "</b><i>" +
          t("Deadline") +
          " " +
          md(nx[6], nx[7]) +
          "</i></span></div>"
        : "") +
      '<div class="cg5"><div class="wk5">' +
      CWD.map(
        (w, i) =>
          '<span class="' +
          (i === 0 ? "r" : i === 6 ? "c" : "") +
          '" style="--r:' +
          [-6, 3, -4, 5, -3, 4, -5][i] +
          'deg">' +
          esc(wkS(i)) +
          "</span>"
      ).join("") +
      '</div><div class="gd5" style="--rh:' +
      rh +
      'px">' +
      cells +
      "</div></div></div>"
    );
  }
  function wJourney() {
    const J = (S.journey || [])
      .slice()
      .sort((a, b) => doy(a.m, a.d) - doy(b.m, b.d));
    if (!J.length) return emJr();
    const last = J[J.length - 1],
      H = doy(last.m, last.d),
      L0 = 18,
      nm = last.m === 12 ? 1 : last.m + 1,
      HE =
        nm === 4 ? 366 : Math.min(366, doy(nm, 1) + (MD[(nm + 8) % 12] || 30)),
      FW = HE < 366 ? 0.2 : 0,
      K = (1 - FW) / HE,
      W = (v) =>
        "calc(" +
        L0 +
        "px + (100% - " +
        2 * L0 +
        "px) * " +
        (Math.min(v, HE) * K).toFixed(4) +
        ")";
    const X = (m, d) => W(doy(m, d));
    const seen = PAL.filter((p) => doy(p[4], p[5]) <= H),
      hid = PAL.length - seen.length;
    const pal = seen
      .map((p, i) => {
        const a = doy(p[4], p[5]),
          b = Math.min(doy(p[6], p[7]), H + 4);
        const done = doy(p[6], p[7]) <= H;
        return (
          '<div class="jp' +
          (done ? " dn" : "") +
          '" style="left:' +
          W(a) +
          ";width:calc((100% - " +
          2 * L0 +
          "px) * " +
          ((Math.min(b, HE) - a + 1) * K).toFixed(4) +
          ");--i:" +
          i +
          '"' +
          tip(tpPal(p)) +
          "><span" +
          (i % 2 ? ' class="lo"' : "") +
          ">" +
          esc(NL(p[0])) +
          "</span></div>"
        );
      })
      .join("");
    const mos = [4, 5, 6, 7, 8, 9, 10, 11, 12, 1, 2, 3]
      .filter((m) => doy(m, 1) < HE)
      .map(
        (m) => '<span class="jm" style="left:' + X(m, 1) + '">' + m + "</span>"
      )
      .join("");
    let prev = -1,
      lab = 0;
    const LE = [-1, -1],
      pts = J.map((j, i) => {
        const cur = j === last,
          ps = Math.min(doy(j.m, j.d), HE) * K;
        let show = cur || j.lv !== prev;
        prev = j.lv;
        let up = lab++ % 2 === 0;
        if (show && !cur) {
          const fr = (q) => ps - LE[q] >= 0.055 || LE[q] < 0;
          if (!fr(up ? 0 : 1)) {
            if (fr(up ? 1 : 0)) up = !up;
            else show = false;
          }
          if (show) LE[up ? 0 : 1] = ps;
        }
        const tp = tpSave(j, show);
        return (
          (cur
            ? '<svg class="jst" style="left:' +
              X(j.m, j.d) +
              '" viewBox="-1.2 -1.2 2.4 2.4"' +
              tip(tp) +
              '><use href="#p5s"/></svg>'
            : '<span class="jd" style="left:' +
              X(j.m, j.d) +
              ";--d:" +
              i +
              '"' +
              tip(tp) +
              "></span>") +
          (show && !cur
            ? '<span class="jl' +
              (up ? "" : " dw") +
              '" style="left:' +
              X(j.m, j.d) +
              '">' +
              lvT() +
              " " +
              j.lv +
              "</span>"
            : "")
        );
      }).join("");
    const fog = FW
      ? '<div class="jf" style="left:calc(' +
        L0 +
        "px + (100% - " +
        2 * L0 +
        "px) * " +
        (1 - FW).toFixed(4) +
        ')"><b>' +
        rn("???", 22, "fog") +
        "</b><i>" +
        (hid
          ? QT(hid, "more ahead", "à frente", "{n} more ahead")
          : t("Keep going")) +
        "</i></div>"
      : "";
    return (
      '<div class="tl s31 jr2"><i class="jbg"></i><div class="jh">' +
      rn(t("Journey"), 20, "jr") +
      "<small>" +
      QT(
        J.length,
        J.length === 1 ? "save slot" : "save slots",
        J.length === 1 ? "slot de save" : "slots de save",
        "{n} save slots"
      ) +
      "</small></div>" +
      pal +
      '<div class="jax"></div><div class="jaf" style="width:calc((100% - ' +
      2 * L0 +
      "px) * " +
      (H * K).toFixed(4) +
      ')"></div>' +
      mos +
      pts +
      fog +
      '<span class="jcur" style="left:' +
      X(last.m, last.d) +
      '">' +
      sprB("day:" + last.d, 28, 22) +
      "<b>" +
      lvT() +
      " " +
      last.lv +
      "</b></span></div>"
    );
  }
  const AC10 = {},
    AI10 = {},
    AT10 = {},
    TB10 = [
      { x: 80, y: 51, p: "91.5,106.9 254.9,47.8 241.7,105.9 82.4,142.5" },
      { x: 146, y: 64, p: "142,136 313,50.6 359.6,93 183,190.6" },
      { x: 309, y: 81, p: "292.5,102.6 453,77.6 480,133.6 287,170" },
      { x: 421, y: 63, p: "426.3,135.8 634,30 671.6,92 481,181" },
    ],
    pg10 = (i) =>
      "polygon(" +
      TB10[i].p
        .split(" ")
        .map((v) =>
          v
            .split(",")
            .map((u) => u + "px")
            .join(" ")
        )
        .join(",") +
      ")";
  let FK10 = -1;
  const AL10 = [
      ["School Life", "Vida Escolar"],
      ["Confidants", "Confidentes"],
      ["Battle", "Batalha"],
      ["Phantom", "Ladrão-Fantasma"],
    ],
    PR10 = () => D.aw.p[K] || D.aw.z,
    dn10 = (i, P) => P[i] >= D.aw.g[i];
  const x10 = (s, h, c, w, cls, st) =>
    '<canvas class="x10 ' +
    (cls || "") +
    '" width="1" height="1" data-s="' +
    esc(s) +
    '" data-h="' +
    h +
    '" data-c="' +
    c +
    '"' +
    (w ? ' data-w="' + w + '"' : "") +
    (st ? ' style="' + st + '"' : "") +
    "></canvas>";
  const gk10 = (ch) =>
    SP["h:" + ch] ? "h:" + ch : SP["g:" + ch] ? "g:" + ch : null;
  function pt10(root) {
    const z = 0.5 * Math.min(3, Math.max(1, devicePixelRatio || 1)),
      wait = new Set();
    (root || page.board).querySelectorAll(".x10").forEach((e) => {
      const h = +e.dataset.h,
        c = e.dataset.c,
        mw = +e.dataset.w || 1e4,
        g = [...e.dataset.s].map((ch) => {
          const k = gk10(ch),
            s = k && SP[k];
          return [
            ch,
            k,
            ch === " " ? h * 0.27 : s ? (s[3] * h) / s[4] - h * 0.036 : h * 0.5,
          ];
        }),
        W = g.reduce((a, b) => a + b[2], 0),
        q = Math.min(1, mw / W),
        w = W * q + 4;
      e.style.width = w.toFixed(1) + "px";
      e.style.height = h + "px";
      if (e.classList.contains("a"))
        e.parentNode.style.setProperty(
          "--k",
          Math.max(1, (w + 82) / 452).toFixed(3)
        );
      e.width = Math.ceil(w * z);
      e.height = Math.ceil(h * z);
      const x = e.getContext("2d");
      x.scale(z * q, z);
      x.imageSmoothingQuality = "high";
      let p = 2;
      for (const [ch, k, w] of g) {
        if (k) {
          const v = tn9(k, c);
          if (v) x.drawImage(v, p - h * 0.018, 0, w + h * 0.036, h);
          else wait.add(SP[k][0]);
        } else if (ch !== " ") {
          x.fillStyle = c;
          x.font = "700 " + h * 0.6 + "px sans-serif";
          x.textBaseline = "middle";
          x.fillText(ch, p, h / 2);
        }
        p += w;
      }
    });
    wait.forEach((a) => {
      const m = at9(a);
      if (m.complete && m.naturalWidth) return;
      m.addEventListener("load", () => pt10(), { once: true });
    });
  }
  const nz10 = (k, z) => +(SP[k][4] * (z || 0.5)).toFixed(1);
  const s10 = (k, x, y, z, cls, st) =>
    SP[k]
      ? spr(
          k,
          nz10(k, z),
          "q10 " + (cls || ""),
          "left:" + x + "px;top:" + y + "px;" + (st || "")
        )
      : "";
  const m10 = (k, x, y, z, c, cls) =>
    SP[k]
      ? sprM(
          k,
          nz10(k, z),
          c,
          "q10 " + (cls || ""),
          "left:" + x + "px;top:" + y + "px"
        )
      : "";
  const row10 = (str, pre, x, y, c, ax, gap) => {
    let w = 0;
    const g = [...str].map((ch) => {
      const s = SP["w:" + pre + ch],
        r = [ch, w, s[3] * 0.5];
      w += s[3] * 0.5 - (gap || 0);
      return r;
    });
    const o = ax == null ? 0 : ax * w;
    return g
      .map(([ch, l]) =>
        m10(
          "w:" + pre + ch,
          +(x - o + l).toFixed(1),
          y,
          0.5,
          typeof c === "function" ? c(ch) : c
        )
      )
      .join("");
  };
  const XY10 = (k) => [k * 760, [252, 292, 236, 274][k % 4]];
  function wd10(c, P) {
    const ids = D.aw.c[c];
    let r = "",
      s = "";
    for (let k = -1; k <= ids.length; k++) {
      const [x, y] = XY10((k + 4) % 4),
        X = k * 760,
        [, y2] = XY10((k + 5) % 4);
      r +=
        '<path fill="#c60f00" d="M' +
        (X + 452) +
        " 660 " +
        (X + 706) +
        " " +
        (y2 - 10) +
        " " +
        (X + 760) +
        " " +
        (y2 - 78) +
        " " +
        (X + 764) +
        " " +
        (y2 + 20) +
        " " +
        (X + 500) +
        " 800 " +
        (X + 404) +
        ' 776Z"/><path fill="#f51600" d="M' +
        X +
        " " +
        (y - 78) +
        " " +
        (X + 66) +
        " " +
        (y - 34) +
        " " +
        (X + 452) +
        " 660 " +
        (X + 404) +
        " 776 " +
        (X + 346) +
        " 744 " +
        (X - 8) +
        " " +
        (y + 20) +
        'Z"/>';
    }
    ids.forEach((id, k) => {
      const [x, y] = XY10(k),
        a = [-5, 4, -3, 6][k % 4];
      if (dn10(id, P)) {
        const q = SP["a:" + id],
          z = 1.62,
          w = q[3] * z,
          h = q[4] * z;
        s += spr(
          "a:" + id,
          +h.toFixed(1),
          "ar10",
          "left:" +
            (x - w / 2).toFixed(1) +
            "px;top:" +
            (y - h / 2 - 14).toFixed(1) +
            "px"
        );
      } else
        s +=
          '<i class="cd10" style="left:' +
          (x - 88) +
          "px;top:" +
          (y - 58) +
          "px;rotate:" +
          a +
          'deg">' +
          spr("w:fr", 96, "") +
          "</i>";
    });
    return (
      '<svg class="rb10" viewBox="-600 0 ' +
      (ids.length * 760 + 1200) +
      ' 760" style="width:' +
      (ids.length * 760 + 1200) +
      'px">' +
      r +
      "</svg>" +
      s
    );
  }
  const xr10 = (r) => 187 + Math.round(7.9 * r);
  function ls10(c, i, P, em) {
    const ids = D.aw.c[c],
      T = AT10[K + c] || 0,
      N = D.aw.n[L] || D.aw.n.en;
    let o = "";
    for (let r = 0; r < 9 && T + r < ids.length; r++) {
      const id = ids[T + r],
        d = dn10(id, P),
        x = xr10(r);
      o +=
        (em
          ? "<div"
          : '<div role="option" id="o10-' +
            id +
            '" data-a10="' +
            (T + r) +
            '" aria-selected="' +
            (T + r === i) +
            '"') +
        ' class="rw10" style="left:' +
        (x - 62) +
        "px;top:" +
        (194 + 38.75 * r) +
        'px" aria-label="' +
        esc(N[id]) +
        (d ? ", " + esc(t("Completed")) : "") +
        '">' +
        (d ? s10("w:s0", 14, -8, 0.5) + s10("w:s1", 14, -8, 0.5) : "") +
        x10(N[id], 30.5, "#ffffff", 588 - x, "a") +
        "</div>";
    }
    return o + (em ? "" : '<div class="hb10" aria-hidden="true" hidden></div>');
  }
  function foc10(i) {
    const e = page.query("#pf .aw10x:not(.e10)");
    FK10 = -1;
    if (!e) return;
    const c = AC10[K],
      T = AT10[K + c] || 0,
      r = i - T,
      ids = D.aw.c[c],
      N = D.aw.n[L] || D.aw.n.en,
      h = e.querySelector(".hb10");
    e.querySelectorAll(".rw10").forEach((x) =>
      x.classList.toggle("on", i >= 0 && +x.dataset.a10 === i)
    );
    if (i < 0 || r < 0 || r > 8) {
      h.hidden = true;
      h.innerHTML = "";
      return;
    }
    FK10 = i;
    let o = "";
    const X = xr10(r) - 72;
    for (
      let q = Math.max(0, r - 1);
      q <= r + 1 && q < 9 && T + q < ids.length;
      q++
    )
      o += x10(
        N[ids[T + q]],
        30.5,
        "#12e4ff",
        588 - xr10(q),
        "",
        "left:" + (xr10(q) - 2 - X) + "px;top:" + (24 + 38.75 * (q - r)) + "px"
      );
    h.style.cssText =
      "left:" +
      X +
      "px;top:" +
      (174 + 38.75 * r) +
      "px;--k:" +
      (e.querySelector(".rw10.on").style.getPropertyValue("--k") || 1);
    h.innerHTML = o;
    h.hidden = false;
    pt10(h);
  }
  function bx10(id, P) {
    const d = dn10(id, P),
      g = D.aw.g[id],
      v = Math.min(P[id], g),
      lf = (x) => Number(x).toLocaleString("en-US"),
      tx = (D.aw.t[L] || D.aw.t.en)[id].replace("{n}", g).split("\n");
    let n = "";
    if (id === 1) {
      const p = Math.floor((100 * v) / g);
      n =
        '<svg class="q10" style="left:1160px;top:617px" width="180" height="46" viewBox="0 0 180 46"><path fill="#fff" d="M2 9 156 3 156 38 4 36Z"/><path fill="#050505" d="M7 14 151 8 151 33 9 31Z"/><path fill="#ff2412" d="M9 15 ' +
        (9 + (140 * p) / 100) +
        " " +
        (15 - (5.4 * p) / 100) +
        " " +
        (9 + (140 * p) / 100) +
        " " +
        (29.5 + (2.4 * p) / 100) +
        ' 10 29.5Z"/></svg>' +
        row10(String(p), "n", 1204 + 136, 622, "#fff", 0.5, 2) +
        m10("w:n%", 1204 + 136 + row9w(String(p)), 638, 0.36, "#fff");
    } else if (g === 1) {
      const k = d ? "w:dn" : "w:un",
        q = SP[k];
      n = q
        ? spr(
            k,
            +(q[4] * Math.min(0.5, 128 / q[3])).toFixed(1),
            "q10",
            "left:" +
              (1130 + 136 - Math.min(q[3] * 0.5, 128) / 2) +
              "px;top:" +
              (638 - (q[4] * Math.min(0.5, 128 / q[3])) / 2).toFixed(1) +
              "px"
          )
        : "";
    } else {
      const a = lf(v),
        b = a + "/" + lf(g);
      let seen = 0;
      n =
        (id === 20 ? mx10() : "") +
        row10(
          id === 20 ? a : b,
          "n",
          1130 + 136 + (id === 20 ? 50 : 0),
          622,
          (ch) => {
            if (ch === "/") seen = 1;
            return seen || d ? "#a0a0a0" : "#fff";
          },
          0.5,
          2
        );
    }
    return (
      '<svg class="q10" style="left:816px;top:396px" width="600" height="310" viewBox="816 396 600 310"><path fill="#050505" d="M824 480 1282 480 1289 592 1388 584 1405 692 1128 675 1129 652 862 658Z"/>' +
      (d
        ? '<path fill="#141414" d="M1146 448 1341 434 1332 519 1148 517Z"/>'
        : '<path fill="#050505" d="M1146 448 1341 434 1332 519 1148 517Z"/><path fill="#fff" d="M1163 461 1327 444 1318 508 1166 513Z"/>') +
      '<path fill="#fff" d="M837 491 1277 491 1284 603 1379 594 1396 680 1138 667 1140 643 870 649Z"/><path fill="#050505" d="M853 505 1267 502 1274 611 1374 602 1384 670 1145 659 1147 636 873 642Z"/></svg>' +
      m10("w:c2", 851, 444, 0.5, "#050505") +
      s10("w:c1", 855, 453, 0.5) +
      s10("w:cd", 862, 459, 0.5) +
      s10("w:rp", 1147, 408, 0.5) +
      s10("w:rw", 1155, 413, 0.5) +
      '<i class="k10 a"></i><i class="k10 b"></i><i class="k10 c"></i>' +
      (d
        ? s10("w:aq", 1198, 437, 0.5) + s10("w:cl", 958, 560, 0.5, "cl10")
        : m10("w:pm", 1188, 458, 0.5, "#050505") +
          row10(String(D.aw.m[id]), "r", 1232, 459, "#050505", 0, 1)) +
      tx
        .map((s, j) =>
          x10(
            s.trim(),
            30.5,
            d ? "#a3a3a3" : "#ffffff",
            360,
            "q10 tx10",
            "left:893px;top:" + (523 + 30 * j) + "px"
          )
        )
        .join("") +
      n
    );
  }
  const SB10 = 98,
    row9w = (s) =>
      [...s].reduce((a, ch) => a + SP["w:n" + ch][3] * 0.5 - 2, 0) / 2 + 2;
  const mx10 = () => {
    const q = SP["w:mx"],
      z = Math.min(0.5, 122 / q[3]);
    return m10("w:mx", 1152, +(638 - (q[4] * z) / 2).toFixed(1), z, "#fff");
  };
  function st10(P, em) {
    const all = D.aw.c.flat(),
      dn = all.filter((i) => dn10(i, P)).length,
      p = Math.floor((100 * dn) / all.length),
      N = [...String(p)],
      w = N.length * 31;
    const tp = em
      ? ""
      : tip(
          T7(
            "k",
            "aw7",
            '<div class="sh7"><div class="g7">' +
              dn +
              "<small> / " +
              all.length +
              "</small></div></div>" +
              D.aw.c
                .map(
                  (c, i) =>
                    "<p>" +
                    esc(t(...AL10[i])) +
                    " <b>" +
                    c.filter((x) => dn10(x, P)).length +
                    "/" +
                    c.length +
                    "</b></p>"
                )
                .join("")
          )
        );
    return (
      '<div class="sr10"' +
      tp +
      ' role="img" aria-label="' +
      esc(t("Awards")) +
      " " +
      dn +
      "/" +
      all.length +
      '">' +
      spr("w:st0", 178, "q10") +
      (p
        ? spr(
            "w:st1",
            152,
            "q10 g10",
            "scale:" +
              (p >= 100 ? 1 : Math.max(0.14, Math.sqrt(p / 100))).toFixed(3)
          )
        : "") +
      s10("w:cp", 112, 48, 0.5) +
      s10("w:cm", 119, 53, 0.5) +
      N.map((c, j) =>
        m10("w:b" + c, 150 + j * 30 - 9, 86 - 9, 0.5, "#050505")
      ).join("") +
      m10("w:b%", 150 + w - 5, 86 + 13, 0.5, "#050505") +
      N.map((c, j) =>
        m10(
          "w:p" + c,
          150 + j * 30 - 2,
          86 - 2,
          0.5,
          p >= 100 ? "#ffe100" : "#fff"
        )
      ).join("") +
      m10("w:p%", 150 + w + 5, 86 + 25, 0.5, p >= 100 ? "#ffe100" : "#fff") +
      "</div>"
    );
  }
  function tb10(c, em) {
    const B =
      '<svg class="q10 bg10t" width="760" height="190" viewBox="0 0 760 190"><g fill="#fff"><path d="M53 111 279 31 284 68 292 130 64 169Z"/><path d="M130 110 377 34 370 85 374 130 137 180Z"/><path d="M290 110 482 44 476 97 476 142 292 171Z"/><path d="M408 100 714 28 720 118 408 180Z"/></g><g class="l110"><path fill="#fff" d="M26 128 75 112 78 158 26 177Z"/><path fill="#050505" d="M31 132 62 122 66 158 34 168Z"/><path fill="#fff" d="M37 140 70 129 74 147 42 156Z"/><path fill="#050505" d="M46 144 60 135 62 150Z"/></g><g fill="#050505"><path d="M62 118 272 40 281 76 288 128 72 158Z"/><path d="M138 118 367 49 376 86 376 128 145 170Z"/><path d="M300 118 476 56 474 98 474 138 300 161Z"/><path d="M416 108 698 41 700 64 698 115 416 172Z"/></g><g class="r110"><path fill="#fff" d="M700 57 749 45 746 101 706 109Z"/><path fill="#050505" d="M690 65 739 53 738 95 692 105Z"/><path fill="#fff" d="M695 74 730 66 733 86 698 94Z"/><path fill="#050505" d="M722 78 707 74 709 88Z"/></g></svg>' +
      (em
        ? ""
        : '<button class="nt10" data-n10="-1" tabindex="-1" style="left:24px;top:116px" aria-label="' +
          esc(t("Previous")) +
          '"></button><button class="nt10" data-n10="1" tabindex="-1" style="left:690px;top:50px" aria-label="' +
          esc(t("Next")) +
          '"></button>');
    return (
      B +
      '<div class="rm10"><i class="pl10"></i>' +
      (em
        ? ""
        : TB10.map(
            (_, i) =>
              '<i class="ph10 h' +
              i +
              '" style="clip-path:' +
              pg10(i) +
              '"></i>'
          ).join("")) +
      "</div>" +
      TB10.map((q, i) => {
        const s = (m) =>
          m
            ? m10("w:t" + i, q.x, q.y, 0.5, "#0a0a0a")
            : s10("w:t" + i, q.x, q.y, 0.5);
        return (
          (em
            ? "<div"
            : '<button role="tab" data-t10="' +
              i +
              '" aria-selected="' +
              (i === c) +
              '" aria-label="' +
              esc(t(...AL10[i])) +
              '"') +
          ' class="tb10' +
          (i === c ? " on" : "") +
          '"><i class="ht10" style="clip-path:' +
          pg10(i) +
          '"></i>' +
          s() +
          '<span class="bk10">' +
          s(1) +
          "</span>" +
          (em
            ? "</div>"
            : '<span class="bh10" style="clip-path:' +
              pg10(i) +
              '">' +
              s(1) +
              "</span></button>")
        );
      }).join("")
    );
  }
  const cm10 = (c, i, P) => {
    const [x, y] = XY10(i),
      d = dn10(D.aw.c[c][i], P);
    return (
      "--x:" +
      x +
      "px;--y:" +
      y +
      "px;--ty:" +
      (d ? 246 : 262) +
      "px;--bx:" +
      (-(i * 37) % 260) +
      "px"
    );
  };
  function df10() {
    const P = PR10();
    if (AC10[K] != null) return;
    let b = [-1, 3, 0];
    D.aw.c.forEach((ids, c) =>
      ids.forEach((id, i) => {
        const v = dn10(id, P) ? 10 + D.aw.m[id] : P[id] / D.aw.g[id];
        if (v > b[0]) b = [v, c, i];
      })
    );
    D.aw.c.forEach((_, c) => (AI10[K + c] = 0));
    AC10[K] = b[1];
    AI10[K + b[1]] = b[2];
    fx10(b[1]);
  }
  function fx10(c) {
    const i = AI10[K + c] || 0,
      n = D.aw.c[c].length;
    let T = AT10[K + c] || 0;
    if (i < T + 1) T = i - 1;
    if (i > T + 7) T = i - 7;
    AT10[K + c] = Math.max(0, Math.min(n - 9, T));
  }
  const sb10 = (c, em) => {
    const n = D.aw.c[c].length,
      T = em ? 0 : AT10[K + c] || 0;
    return (
      s10("w:sb", 600, 415, 0.5) +
      '<i class="th10" style="transform:translateY(' +
      (n > 9 ? (SB10 * T) / (n - 9) : 0).toFixed(1) +
      'px)"></i>' +
      (em
        ? ""
        : '<button class="ab10 up" data-m10="-1" tabindex="-1" aria-label="' +
          esc(t("Previous")) +
          '"></button><button class="ab10 dn" data-m10="1" tabindex="-1" aria-label="' +
          esc(t("Next")) +
          '"></button>')
    );
  };
  function wAwards(em) {
    if (!em) {
      df10();
      FK10 = -1;
    }
    const P = em ? D.aw.z : PR10(),
      c = em ? 3 : AC10[K],
      i = em ? 0 : AI10[K + c] || 0;
    return (
      '<div class="tl aw10x' +
      (em ? " e10" : "") +
      '"' +
      (em
        ? ' role="img" aria-label="' + esc(X7("No awards yet")) + '"'
        : ' role="group" aria-label="' + esc(t("Awards")) + '"') +
      '><div class="sg10"><i class="wl10"></i><div class="cam10" style="' +
      cm10(c, i, P) +
      '"><i class="wl10"></i><i class="lt10 a"></i><i class="lt10 b"></i><div class="wd10">' +
      wd10(c, P) +
      "</div></div>" +
      '<svg class="rd10" viewBox="0 0 800 730"><g class="fc10"><path fill="#d81200" d="M640 482 706 450 690 520 668 652 630 590Z"/><path fill="#e21400" d="M445 586 634 584 670 650 445 644Z"/><path fill="#b30d00" d="M445 643 670 649 770 730 548 730Z"/></g><path fill="#ff1d00" d="M18 -4 582 -4 634 586 213 595Z"/></svg>' +
      (em
        ? '<div class="ls10">' + ls10(c, i, P, 1) + "</div>"
        : '<div class="ls10" role="listbox" tabindex="0" aria-label="' +
          esc(t(...AL10[c])) +
          '" aria-activedescendant="o10-' +
          D.aw.c[c][i] +
          '">' +
          ls10(c, i, P) +
          "</div>") +
      '<div class="sc10">' +
      sb10(c, em) +
      '</div><div class="tt10" style="--q:' +
      pg10(c) +
      '"' +
      (em ? "" : ' role="tablist"') +
      ">" +
      tb10(c, em) +
      "</div>" +
      st10(P, em) +
      (em
        ? ""
        : '<div class="bx10" aria-live="polite">' +
          bx10(D.aw.c[c][i], P) +
          "</div>") +
      "</div>" +
      (em ? eb7("No awards yet", 320) : "") +
      "</div>"
    );
  }
  const th10 = () => {
    const c = AC10[K],
      n = D.aw.c[c].length,
      e = page.query("#pf .aw10x .th10");
    if (e)
      e.style.transform =
        "translateY(" +
        (n > 9 ? (SB10 * (AT10[K + c] || 0)) / (n - 9) : 0).toFixed(1) +
        "px)";
  };
  function rl10(e) {
    const c = AC10[K],
      l = e.querySelector(".ls10");
    l.innerHTML = ls10(c, AI10[K + c] || 0, PR10());
    l.setAttribute(
      "aria-activedescendant",
      "o10-" + D.aw.c[c][AI10[K + c] || 0]
    );
    FK10 = -1;
    th10();
    pt10(l);
  }
  function scr10(s) {
    const e = page.query("#pf .aw10x"),
      c = AC10[K];
    if (!e) return;
    s = Math.max(0, Math.min(Math.max(0, D.aw.c[c].length - 9), s));
    if (s === (AT10[K + c] || 0)) return;
    AT10[K + c] = s;
    rl10(e);
  }
  function go10(c, i, k) {
    const e = page.query("#pf .aw10x");
    if (!e) return;
    const P = PR10(),
      n = D.aw.c[c].length,
      o = AC10[K],
      oi = AI10[K + o] || 0,
      T = AT10[K + c] || 0;
    i = Math.max(0, Math.min(n - 1, i));
    AC10[K] = c;
    AI10[K + c] = i;
    if (k) fx10(c);
    const q = (s) => e.querySelector(s),
      cam = q(".cam10");
    if (c !== o) {
      cam.classList.add("cut10");
      q(".wd10").innerHTML = wd10(c, P);
      q(".tt10").style.setProperty("--q", pg10(c));
      q(".tt10")
        .querySelectorAll(".tb10")
        .forEach((b, j) => {
          b.classList.toggle("on", j === c);
          b.setAttribute("aria-selected", j === c);
        });
      q(".ls10").setAttribute("aria-label", t(...AL10[c]));
    }
    if (c !== o || i !== oi) {
      cam.style.cssText = cm10(c, i, P);
      if (c !== o) {
        cam.getBoundingClientRect();
        cam.classList.remove("cut10");
        cam.classList.remove("in10");
        cam.getBoundingClientRect();
        cam.classList.add("in10");
      }
      q(".bx10").innerHTML = bx10(D.aw.c[c][i], P);
      pt10(q(".bx10"));
    }
    if (c !== o || T !== (AT10[K + c] || 0)) rl10(e);
    else if (i !== oi) {
      e.querySelectorAll(".rw10").forEach((r) =>
        r.setAttribute("aria-selected", +r.dataset.a10 === i)
      );
      q(".ls10").setAttribute("aria-activedescendant", "o10-" + D.aw.c[c][i]);
    }
    if (k) foc10(i);
  }
  const nb10 = (d) => {
    const g = page.query("#pf .aw10x " + (d > 0 ? ".r110" : ".l110"));
    if (g && !matchMedia("(prefers-reduced-motion:reduce)").matches)
      g.animate(
        [
          { translate: "0 0" },
          { translate: 21 * d + "px " + -4 * d + "px", offset: 0.34 },
          { translate: 6 * d + "px " + -1 * d + "px", offset: 0.67 },
          { translate: "0 0" },
        ],
        { duration: 100 }
      );
  };
  page.listen("click", (e) => {
    const x = e.target.closest("#pf .aw10x");
    if (!x) return;
    const r = e.target.closest("[data-a10]"),
      b = e.target.closest("[data-t10]"),
      m = e.target.closest("[data-m10]"),
      n = e.target.closest("[data-n10]"),
      c = AC10[K];
    if (n) {
      const v = +n.dataset.n10,
        d = (c + v + 4) % 4;
      go10(d, AI10[K + d] || 0);
      nb10(v);
      return;
    }
    if (r) {
      go10(c, +r.dataset.a10);
      foc10(+r.dataset.a10);
    } else if (b) go10(+b.dataset.t10, AI10[K + b.dataset.t10] || 0);
    else if (m) scr10((AT10[K + c] || 0) + 3 * m.dataset.m10);
  });
  page.listen("keydown", (e) => {
    const x = e.target.closest("#pf .aw10x");
    if (!x) return;
    const c = AC10[K],
      i = AI10[K + c] || 0,
      k = e.key,
      l = !!e.target.closest(".ls10");
    let h = 1;
    if (l && (k === "ArrowDown" || k === "ArrowUp"))
      go10(c, FK10 < 0 ? i : i + (k === "ArrowDown" ? 1 : -1), 1);
    else if (l && k === "Home") go10(c, 0, 1);
    else if (l && k === "End") go10(c, 99, 1);
    else if (k === "ArrowLeft" || k === "ArrowRight") {
      const v = k === "ArrowRight" ? 1 : -1,
        d = (c + v + 4) % 4;
      go10(d, AI10[K + d] || 0);
      nb10(v);
      const f = e.target.closest("[data-t10]");
      if (f) x.querySelector('[data-t10="' + d + '"]').focus();
    } else h = 0;
    if (h) e.preventDefault();
  });
  const FIT = [
    [".pf .sk .k span", 7],
    [".pers5 .sx span", 7],
    [".bag .it span", 6.5],
    [".soc5 .t5", 9],
    [".pr8 .tx8 b", 8],
  ];
  function fitOne(el, mw, min) {
    let z = parseFloat(getComputedStyle(el).fontSize),
      g = 0;
    while (
      el.scrollWidth > (mw || el.clientWidth) + 0.5 &&
      z > min &&
      g++ < 60
    ) {
      z -= 0.25;
      el.style.fontSize = z + "px";
    }
  }
  function fitW(q, mw, min) {
    page.queryAll(".pf " + q).forEach((el) => {
      let z = parseFloat(getComputedStyle(el).fontSize),
        g = 0;
      while (el.offsetWidth > mw && z > min && g++ < 60) {
        z -= 0.25;
        el.style.fontSize = z + "px";
      }
    });
  }
  function fitAll() {
    if (L === "en") {
      page.queryAll("#pf .bag .it span").forEach((el) => fitOne(el, 0, 6.5));
      return;
    }
    FIT.forEach(([q, m]) =>
      page
        .queryAll(".pf " + q.replace(".pf ", ""))
        .forEach((el) => fitOne(el, 0, m))
    );
    fitW(".pers5 .lv5 span", 118, 6.5);
    fitW(".pers5 .pn5", 176, 9);
    fitW(".date5 .ds6", 166, 6);
    fitW(".date5 .dt6 b", 92, 8);
    fitW(".date5 .dt6 i", 92, 6);
    fitW(".c5 .tdy", 44, 7);
    fitW(".lb", 132, 8);
    fitW(".ttime .cap", 118, 7);
  }

  const rm = matchMedia("(prefers-reduced-motion:reduce)");
  const JS9 = [
    [22, -8],
    [0, 18],
    [26, 12],
    [-20, -14],
    [14, -20],
    [-24, 8],
    [10, 14],
  ];
  const shake = (c) => {
    if (rm.matches) return;
    const k = JS9.map((p) => ({
      translate:
        (p[0] * 0.27).toFixed(1) + "px " + (p[1] * 0.27).toFixed(1) + "px",
      easing: "steps(1,end)",
    }));
    k.push({ translate: "0 0" });
    c.animate(k, { duration: 117 });
  };
  const atAnimation = (el, nm, t, fn) => {
    const get = () =>
      el && el.getAnimations().find((x) => x.animationName === nm);
    let a = get();
    if (!a) {
      setTimeout(fn, t);
      return;
    }
    const tick = () => {
      if (!el.isConnected) return;
      if (a.playState === "idle" && !(a = get())) {
        fn();
        return;
      }
      const ct = a.currentTime;
      if (a.playState === "finished" || (ct != null && ct >= t)) fn();
      else requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
  };
  const arm = () => {
    const c = page.query(".pf>.card");
    if (!c || c.dataset.jk) return;
    c.dataset.jk = 1;
    const fin = () => {
      if (!c.isConnected) return;
      shake(c);
      c.dataset.done = 1;
    };
    if (rm.matches) {
      fin();
      return;
    }
    atAnimation(c.querySelector(".jkL i"), "jkH5", 250 + 720 * 0.42, fin);
  };
  let last = 0;
  const go = (c) => {
    if (!c.dataset.done || rm.matches) return;
    const now = performance.now();
    if (now - last < 900) return;
    last = now;
    const j = c.querySelector(".jk");
    if (!j) return;
    j.classList.remove("hv");
    void j.offsetWidth;
    j.classList.add("hv");
    atAnimation(j.querySelector(".jkL i"), "jkHv", 600 * 0.44, () => {
      if (c.isConnected) shake(c);
    });
  };
  page.listen("mouseover", (e) => {
    const c = e.target.closest(".pf>.card");
    if (c && !(e.relatedTarget && c.contains(e.relatedTarget))) go(c);
  });
  page.listen("focusin", (e) => {
    const c = e.target.closest(".pf>.card");
    if (c && e.target === c) go(c);
  });
  const selectDay = (tl, d) => {
    tl.querySelectorAll(".c5.sel").forEach((x) => x.classList.remove("sel"));
    const cell = tl.querySelector('.c5[data-cd="' + d + '"]');
    if (cell) cell.classList.add("sel");
  };
  page.listen("mouseover", (e) => {
    const c = e.target.closest(".c5[data-cd]");
    if (c) selectDay(c.closest(".cal5"), c.dataset.cd);
  });
  page.listen("focusin", (e) => {
    const c = e.target.closest(".c5[data-cd]");
    if (c) selectDay(c.closest(".cal5"), c.dataset.cd);
  });
  page.listen("mouseout", (e) => {
    const tl = e.target.closest(".cal5");
    if (tl && !(e.relatedTarget && tl.contains(e.relatedTarget)))
      selectDay(tl, tl.dataset.td);
  });
  page.listen("click", (e) => {
    const b = e.target.closest("[data-cm5]");
    if (!b) return;
    const tl = b.closest(".cal5"),
      i = MO5.indexOf(CM5) + +b.dataset.cm5;
    if (!tl || i < 0 || i > 11) return;
    CM5 = MO5[i];
    const ix = tl.style.getPropertyValue("--i");
    tl.outerHTML = wCal();
    fitAll();
    const nt = page.query("#pf .cal5");
    if (!nt) return;
    nt.style.setProperty("--i", ix);
    nt.style.animation = "none";
    nt.style.setProperty("--dx", +b.dataset.cm5 > 0 ? 1 : -1);
    nt.classList.add("cin5");
    const f =
      nt.querySelector('[data-cm5="' + b.dataset.cm5 + '"]:not([hidden])') ||
      nt.querySelector("[data-cm5]:not([hidden])");
    if (f) f.focus();
  });
  function txt9(e) {
    return e ? (e.innerText || "").replace(/\s+/g, " ").trim() : "";
  }
  const drags = [
    {
      selector: ".sv9x:not(.e9)",
      track: (e) => {
        const r = e.querySelector(".cv9").getBoundingClientRect(),
          z = r.width / 1920;
        if (!z) return null;
        const x = r.left + 208 * z,
          y = r.top + 564.5 * z;
        return {
          a: [x, y],
          b: [x + 139 * z, y + 247 * z],
          h: Math.max(5, 3.5 * z),
          w: 18 * z + 4,
        };
      },
      value: () => IX9[K] / 15,
      go: (f) => {
        HV9 = -1;
        const i = Math.round(f * 15);
        if (i !== IX9[K]) {
          fr9(0);
          go9(i);
        }
      },
      end: () => fr9(1),
      set: (e, f) =>
        e.querySelector(".tk9").style.setProperty("--i9", f.toFixed(4)),
    },
    {
      selector: ".aw10x:not(.e10)",
      track: (e) => {
        const c = AC10[K],
          n = D.aw.c[c].length;
        if (n <= 9) return null;
        const T = e.querySelector(".th10").getBoundingClientRect(),
          z = T.height / 26,
          y = T.top + T.height / 2 - (SB10 * z * (AT10[K + c] || 0)) / (n - 9),
          x = T.left + T.width / 2;
        return {
          a: [x, y],
          b: [x, y + SB10 * z],
          h: T.height / 2,
          w: T.width / 2 + 5,
        };
      },
      value: () => {
        const c = AC10[K];
        return (AT10[K + c] || 0) / Math.max(1, D.aw.c[c].length - 9);
      },
      go: (f) => scr10(Math.round(f * (D.aw.c[AC10[K]].length - 9))),
      set: (e, f) => {
        e.querySelector(".th10").style.transform =
          "translateY(" + (SB10 * f).toFixed(1) + "px)";
      },
    },
  ];
  const rwF = (k) => (e) => {
    const r = e.target.closest("[data-" + k + "]");
    return r ? +r.getAttribute("data-" + k) : -1;
  };
  const hovers = [
    {
      selector: ".aw10x:not(.e10)",
      ignore: ".ab10",
      hit: rwF("a10"),
      get: () => FK10,
      set: (i) => {
        if (i >= 0) go10(AC10[K], i);
        foc10(i);
      },
    },
    {
      selector: ".sv9x:not(.e9)",
      ignore: "[data-v9]",
      pointer: true,
      hit: (e) => {
        const h = hit9(e);
        return h === IX9[K] ? -1 : h;
      },
      get: () => HV9,
      set: (i) => {
        HV9 = i;
        if (!RF9) dr9();
      },
    },
  ];
  const rc5 = (h, a, b) => h.replace(a, b);
  function zCard(z) {
    const W = z === "4x1" ? 708 : 348,
      h = wCard();
    return rc5(
      rc5(h, "tl s31 card", "tl s" + z.replace("x", "") + " card"),
      stars(),
      starsF(
        W,
        168,
        W > 400
          ? { w: 420, h: 216, x: 300, y: -24 }
          : { w: 240, h: 216, x: 128, y: -24 }
      )
    );
  }
  function zDate() {
    return rc5(wDate(), "tl date5", "tl s21 date5");
  }
  function zSoc() {
    const s = S.social,
      cx = 174,
      cy = 104,
      R = 58,
      pt = (i, r) => {
        const a = -Math.PI / 2 + (i * 2 * Math.PI) / 5;
        return [cx + Math.cos(a) * r, cy + Math.sin(a) * r];
      };
    let grid =
      '<circle class="orb" cx="' +
      cx +
      '" cy="' +
      cy +
      '" r="' +
      (R + 33) +
      '"/>';
    for (let k = 1; k <= 5; k++)
      grid +=
        '<polygon points="' +
        SOC.map((_, i) => pt(i, (R * k) / 5).join(",")).join(" ") +
        '" fill="' +
        (k === 5 ? "#000" : "none") +
        '" stroke="' +
        (k === 5 ? "#000" : "#555") +
        '" stroke-width="' +
        (k === 5 ? 3 : 1) +
        '"/>';
    const val =
      '<polygon class="val" points="' +
      SOC.map((k, i) => pt(i, (R * s[k].rank) / 5).join(",")).join(" ") +
      '" fill="rgba(229,25,28,.9)" stroke="#fff" stroke-width="2.5" stroke-linejoin="round"/>';
    const ax = SOC.map((k, i) => {
      const p = pt(i, R);
      return (
        '<line class="ax-' +
        k +
        '" x1="' +
        cx +
        '" y1="' +
        cy +
        '" x2="' +
        p[0] +
        '" y2="' +
        p[1] +
        '" stroke="#ffd400" stroke-width="3.5" opacity="0"/>'
      );
    }).join("");
    const ic = SOC.map((k, i) => {
      const p = pt(i, R + 21);
      return (
        '<span class="si5 v-' +
        k +
        '" style="left:' +
        (p[0] - 27).toFixed(1) +
        "px;top:" +
        (p[1] - 17.5).toFixed(1) +
        "px;--k:" +
        i +
        ";--r:" +
        [-4, 6, -5, 5, -6][i] +
        'deg"' +
        tip(tpSoc(k, s[k], s[k].next == null ? null : s[k].next - s[k].pts)) +
        ">" +
        sprB("sbig:" + k, 38, 25, "inv") +
        "</span>"
      );
    }).join("");
    const rows = SOC.map((k, ri) => {
      const v = s[k],
        nm = NL(SOC_N[k][v.rank - 1]),
        nx = v.next == null ? null : v.next - v.pts;
      return (
        '<div class="r" data-s="' +
        k +
        '" style="--row:' +
        ri +
        '"' +
        tip(tpSoc(k, v, nx)) +
        '><span class="lbl5">' +
        soc9(k) +
        '</span><span class="t5">' +
        esc(nm) +
        '</span><span class="pp">' +
        [1, 2, 3, 4, 5]
          .map(
            (i) =>
              '<i style="--k:' +
              i +
              '" class="' +
              (i <= v.rank ? (v.rank === 5 ? "mx" : "on") : "") +
              '"></i>'
          )
          .join("") +
        "</span></div>"
      );
    }).join("");
    return (
      '<div class="tl s22 soc soc5">' +
      starsF(348, 348, { w: 348, h: 250, x: 0, y: -20, cls: "sst" }) +
      '<span class="lb">' +
      t("Social stats") +
      '</span><svg class="pent" width="348" height="210" viewBox="0 0 348 210">' +
      grid +
      val +
      ax +
      "</svg>" +
      ic +
      '<div class="rows">' +
      rows +
      "</div></div>"
    );
  }
  function zConf(z) {
    const w4 = z === "4x2",
      cs = [...S.confidants].sort(
        (a, b) => b.rank - a.rank || b.points - a.points
      ),
      N = cs.length,
      W = w4 ? 672 : 318,
      H = w4 ? 232 : 236;
    let B = { cw: 0, per: 1, step: 0, v: 0 };
    if (!N)
      return rc5(emConf(), "tl s32 conf", "tl s" + (w4 ? 42 : 22) + " conf");
    for (let r = 1; r <= (w4 ? 3 : 5); r++) {
      const per = Math.ceil(N / r),
        q = (H - (r - 1) * (w4 ? 14 : 9)) / r / 2;
      let cw = Math.min(w4 ? 104 : 80, q);
      cw = Math.min(cw, W / (1 + 0.5 * Math.max(0, per - 1)));
      const step =
        per > 1 ? Math.min(cw + (w4 ? 12 : 8), (W - cw) / (per - 1)) : cw;
      const v = Math.min(step, cw) * cw * (step >= cw ? 1.2 : 1);
      if (v > B.v * 1.02) B = { cw, per, step, v };
    }
    const cw = Math.floor(B.cw),
      ov = B.step < cw,
      mx = cs.filter((c) => c.rank >= 10).length,
      lov = cs.filter((c) => c.romance).length;
    const cards =
      cs
        .map((c, i) => {
          const who = c.sumire ? "Sumire" : c.arcana,
            nm = NL(
              c.sumire ? "Sumire Yoshizawa" : D.who[c.arcana] || c.arcana
            );
          return (
            (i % B.per === 0
              ? (i ? "</div>" : "") + '<div class="crow">'
              : "") +
            '<div class="cd" style="margin-left:' +
            (i % B.per ? Math.round(B.step - cw) : 0) +
            "px;--d:" +
            i +
            ";--rot:" +
            (((i * 7) % 5) - 2) * 1.2 +
            'deg"' +
            tip(tpConf(c, who, nm, arc(c.arcana))) +
            ">" +
            sprB("card:" + c.arcana, cw, cw * 2, "cv") +
            '<span class="rk">' +
            (c.rank >= 10
              ? sprB("max", cw * 0.75, cw * 0.45)
              : sprB("rk:" + c.rank, cw * 0.5, cw * 0.5)) +
            "</span>" +
            (c.romance ? '<span class="hrt">♥</span>' : "") +
            "</div>"
          );
        })
        .join("") + "</div>";
    return (
      '<div class="tl s' +
      (w4 ? 42 : 22) +
      ' conf"><div class="hd">' +
      sprW("confw", w4 ? 150 : 112) +
      '</div><div class="grid' +
      (ov ? " ov" : "") +
      '">' +
      cards +
      '</div><div class="ft"><span>' +
      N +
      " " +
      t("BONDS") +
      "</span><span>" +
      mx +
      " " +
      mxT() +
      (lov ? " · " + lov + " ♥" : "") +
      "</span></div></div>"
    );
  }
  function zParty() {
    const ps = S.party,
      ord = [
        "Joker",
        "Ryuji",
        "Morgana",
        "Ann",
        "Yusuke",
        "Makoto",
        "Haru",
        "Futaba",
        "Akechi",
        "Kasumi",
      ],
      th = ps.filter((p) => p.joined).length,
      J = ord
        .map((nm) => ps.find((x) => x.name === nm))
        .filter((p) => p && p.joined),
      N = J.length,
      two = N > 5,
      R = two ? Math.ceil(N / 2) : Math.max(3, N),
      T0 = 34,
      pt = (348 - T0 - 6) / R,
      rh = pt * 0.88,
      hs = Math.round(Math.min(pt * 1.32, two ? 82 : 104)),
      x0 = Math.round(hs * 0.64);
    if (N === 1)
      return rc5(
        rc5(soloP(J[0]), "tl s12 ", "tl s22 "),
        /(<div class="sh8">[\s\S]*?)<\/div>/,
        (m, a) =>
          a +
          ["Makoto", "Haru", "Futaba"]
            .map(
              (k, i) =>
                '<span style="--i:' +
                (i + 4) +
                '">' +
                sprB("head:" + k, 34, 34) +
                "</span>"
            )
            .join("") +
          "</div>"
      );
    const box = (i) => {
      const c = two ? Math.floor(i / R) : 0,
        r = two ? i % R : i;
      return (
        "top:" +
        (T0 + r * pt).toFixed(1) +
        "px;height:" +
        rh.toFixed(1) +
        "px;" +
        (two
          ? "left:" + (2 + c * 173) + "px;width:164px;right:auto;"
          : "left:4px;right:10px;") +
        "--x:" +
        [0, 5, -3, 3][(r + c) % 4] +
        "px;--hs:" +
        hs +
        "px;--d:" +
        i
      );
    };
    const hd = (nm, c) =>
      sprB((c ? "mask:" : "head:") + nm, hs, hs, c ? "mk8" : "hh8");
    const shp = J.map(
      (p, i) =>
        '<div class="sh9" style="' +
        box(i) +
        '"><i style="clip-path:' +
        ply(i) +
        '"></i>' +
        hd(p.name) +
        "</div>"
    ).join("");
    const rows = J.map((p, i) => {
      const nm = p.name,
        cn = NL(CODE[nm]),
        fz = two
          ? Math.min(16, Math.floor(100 / Math.max(6.2, wl(cn))))
          : Math.min(25, Math.floor(160 / Math.max(6.2, wl(cn)))),
        d = two ? 13 : 19,
        ps = p.persona;
      return (
        '<div class="pr8 big' +
        (two ? "" : " xl8") +
        '" style="' +
        box(i) +
        ";--zn:" +
        fz +
        "px;--x0:" +
        x0 +
        'px"' +
        (ps ? tip(tpParty(p)) : "") +
        '><div class="hv8"><u></u><i style="clip-path:' +
        ply(i) +
        '"></i>' +
        hd(nm, SP["mask:" + nm]) +
        '</div><span class="tx8"><span class="nl8"><span class="lv9">' +
        sprM("pl:lv", two ? 9 : 13, "#fff") +
        dgC(p.lv, two ? 17 : 26, "#fff") +
        "</span><b>" +
        esc(cn) +
        '</b></span><span class="vl8"><span class="v8" style="--c:' +
        HPC +
        '">' +
        sprM("pl:hp", Math.round(d * 0.78), HPC) +
        dgC(p.hp, d, HPC) +
        '</span><span class="v8" style="--c:' +
        SPC +
        '">' +
        sprM("pl:sp", Math.round(d * 0.78), SPC) +
        dgC(p.sp, d, SPC) +
        "</span></span></span></div>"
      );
    }).join("");
    return (
      '<div class="tl s22 party5 party8">' +
      starsF(348, 348, { cls: "pst8", z: 1.15 }) +
      '<div class="ly8">' +
      shp +
      "</div>" +
      rows +
      '<span class="lb">' +
      th +
      "/10 " +
      t("Thieves") +
      "</span></div>"
    );
  }
  function zPers(z) {
    return rc5(
      wPersona(),
      "tl s31 pers",
      "tl s" + z.replace("x", "") + " pers"
    );
  }
  function zComp() {
    return rc5(
      rc5(wComp(), "tl comp c9", "tl s21 comp c9"),
      sprB("port:Lavenza", 104, 104, "lav"),
      sprB("port:Lavenza", 150, 150, "lav")
    );
  }
  function zBag() {
    return rc5(wBag(), "tl bag", "tl s21 bag").replace(
      /<div class="it"/g,
      '<div class="it"'
    );
  }
  function zJr(z) {
    return rc5(wJourney(), "tl s31 jr2", "tl s" + z.replace("x", "") + " jr2");
  }

  const summary = {
    card: () =>
      S.name +
      ", " +
      S.group +
      ", Lv " +
      S.level +
      ", " +
      hm(S.seconds) +
      ", ¥" +
      n(S.money),
    day: () => S.month + "/" + S.dom,
    stats: () => {
      const r = [...page.queryAll("#pf .soc5 .r")];
      return Object.keys(S.social)
        .map((k, i) => NL(k) + " " + (r[i] ? txt9(r[i]) : ""))
        .join(", ");
    },
    bonds: () =>
      S.confidants.map((c) => arc(c.arcana) + " " + c.rank).join(", "),
    letter: () =>
      txt9(page.query("#pf .call")).replace(
        /(^|\s)((?:\S\s){3,}\S)(?=\s|$)/g,
        (m, a, b) => a + b.replace(/\s/g, "")
      ),
    awards: () => {
      const P = PR10(),
        a = D.aw.c.flat();
      return a.filter((i) => dn10(i, P)).length + "/" + a.length;
    },
    party: () =>
      S.party
        .filter((p) => p.joined)
        .map(
          (p) =>
            NL(p.name) +
            " " +
            lvT() +
            " " +
            p.lv +
            ", HP " +
            p.hp +
            ", SP " +
            p.sp
        )
        .join("; "),
    text: () => txt9(page.board),
  };
  const tiles = {
    "phantom-card": {
      mode: "fill",
      summary: summary.card,
      sizes: {
        "2x1": () => zCard("2x1"),
        "3x1": wCard,
        "4x1": () => zCard("4x1"),
      },
      base: "3x1",
    },
    date: {
      mode: "fill",
      summary: summary.day,
      sizes: { "1x1": wDate, "2x1": zDate },
      base: "1x1",
    },
    "play-time": {
      mode: "fill",
      summary: () => hm(S.seconds),
      sizes: { "1x1": wTime },
      base: "1x1",
    },
    "social-stats": {
      mode: "fill",
      summary: summary.stats,
      sizes: { "2x2": zSoc, "3x1": wSocial },
      base: "3x1",
    },
    confidants: {
      mode: "fill",
      summary: summary.bonds,
      sizes: {
        "2x2": () => zConf("2x2"),
        "3x2": () => (S.confidants.length ? wConf() : emConf()),
        "4x2": () => zConf("4x2"),
      },
      base: "3x2",
    },
    "phantom-thieves": {
      mode: "fill",
      summary: summary.party,
      sizes: { "1x2": wParty, "2x2": zParty },
      base: "1x2",
    },
    persona: {
      mode: "fill",
      summary: summary.text,
      sizes: {
        "2x2": () => zPers("2x2"),
        "3x1": wPersona,
        "4x1": () => zPers("4x1"),
      },
      base: "3x1",
    },
    "velvet-room": {
      mode: "fill",
      summary: () => S.comp + "/" + D.compTot,
      sizes: { "1x1": wComp, "2x1": zComp },
      base: "1x1",
    },
    calendar: {
      mode: "fill",
      summary: summary.day,
      sizes: { "2x2": wCal },
      base: "2x2",
    },
    "calling-card": {
      mode: "fill",
      summary: summary.letter,
      sizes: { "2x1": wCall },
      base: "2x1",
    },
    playthrough: {
      mode: "fill",
      summary: summary.text,
      sizes: { "1x1": wCycle },
      base: "1x1",
    },
    items: {
      mode: "fill",
      summary: summary.text,
      sizes: { "1x1": wBag, "2x1": zBag },
      base: "1x1",
    },
    journey: {
      mode: "fill",
      summary: summary.text,
      sizes: { "3x1": wJourney, "4x1": () => zJr("4x1") },
      base: "3x1",
    },
    saves: {
      mode: "center",
      summary: summary.text,
      sizes: { "4x2": () => sv9((D.slots[K] || []).some(Boolean) ? 0 : 1) },
      base: "4x2",
    },
    awards: {
      mode: "center",
      summary: summary.awards,
      sizes: { "4x2": () => wAwards(D.aw.p[K] ? 0 : 1) },
      base: "4x2",
    },
  };
  requestAnimationFrame(sfTick);
  const tornPaper = (el) => {
    const r = el.querySelector(".t7");
    if (r)
      r.insertAdjacentHTML(
        "afterbegin",
        jag7(r.offsetWidth, r.offsetHeight, "t", r.dataset.k)
      );
  };
  return {
    tiles,
    tips,
    drags,
    hovers,
    fitText: fitAll,
    onMount: () => {
      requestAnimationFrame(() => {
        dr9();
        pt10();
      });
      arm();
    },
    decorateTip: tornPaper,
    tipMargin: (el) => (el.querySelector(".ct7,.pt7") ? 42 : 14),
  };
}
