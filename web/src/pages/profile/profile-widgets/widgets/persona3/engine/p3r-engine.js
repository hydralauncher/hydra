const VB = {};
export function createP3REngine({ page, data: D, language, base }) {
  const K = "save",
    L = language;
  let S = D.saves[K];
  const LGS = [
    "en",
    "de",
    "es",
    "fr",
    "it",
    "ja",
    "ko",
    "pl",
    "pt-BR",
    "ru",
    "tr",
    "zh",
  ];
  const asset = (file) => base + "/" + file,
    MX = Object.fromEntries(Object.entries(D.x).map(([k, v]) => [k, asset(v)])),
    PV = Object.fromEntries(
      Object.entries(D.pv).map(([k, v]) => [k, v.map(asset)])
    );
  const LOC = () => (L === "zh" ? "zh-CN" : L);
  const tr = (en) => D.tr[en] || en;
  const t = (en, pt) =>
    L === "en" ? en : L === "pt-BR" ? pt || D.br[en] || en : tr(en);
  const tf = (en, pt, v) => t(en, pt).replace(/\{(\w+)\}/g, (_, k) => v[k]);
  const GEN = { Arsene: "Arsène", "Loki A": "Loki" };
  const g = (en) => {
    if (L === "en") return GEN[en] || en;
    return D.gs[en] || en;
  };
  const md = (m, d) =>
    ["en", "ja", "ko", "zh"].includes(L)
      ? m + "/" + d
      : ["de", "pl", "ru", "tr"].includes(L)
        ? d + "." + m + "."
        : d + "/" + m;
  const LVA = {
    de: "St.",
    es: "Nv.",
    fr: "Niv.",
    it: "Liv",
    pl: "Poz.",
    "pt-BR": "Nv.",
    ru: "Ур.",
    tr: "Sv.",
  };
  const lvT = () => LVA[L] || "Lv";
  const DFL = ["de", "es", "fr", "it", "pl", "pt-BR", "ru", "tr"];
  const SPK = (k) => (D.spl[L] && D.spl[L][k]) || D.sp[k];
  const esc = (s) =>
    String(s == null ? "" : s).replace(
      /[&<>"]/g,
      (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]
    );
  const n = (v) => Number(v).toLocaleString(LOC());
  const tips = new Map();
  let tid = 0;
  function tip(h) {
    if (!h) return "";
    const id = "t" + tid++;
    tips.set(id, h);
    return ' data-tip="' + id + '" tabindex="0"';
  }
  function spr(k, h, cls, st) {
    const s = SPK(k);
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
    const s = SPK(k);
    if (!s) return "";
    return spr(k, +((s[4] * w) / s[3]).toFixed(1), cls, st);
  }
  function dig(str, set, h, cls) {
    return (
      '<span class="dg ' +
      (cls || "") +
      '">' +
      [...String(str)]
        .map((c) =>
          /\d/.test(c) && D.sp[set + ":" + c]
            ? spr(set + ":" + c, h)
            : '<b class="sep" style="font-size:' +
              (h * 0.7).toFixed(1) +
              'px">' +
              esc(c) +
              "</b>"
        )
        .join("") +
      "</span>"
    );
  }
  function row(a, b) {
    return '<div class="row"><span>' + a + "</span><b>" + b + "</b></div>";
  }
  function pt2(s) {
    const h = Math.floor(s / 3600),
      m = Math.floor((s % 3600) / 60);
    return h + ":" + String(m).padStart(2, "0");
  }
  const WK = {
    Sun: ["Sunday", "Domingo"],
    Mon: ["Monday", "Segunda"],
    Tue: ["Tuesday", "Terça"],
    Wed: ["Wednesday", "Quarta"],
    Thu: ["Thursday", "Quinta"],
    Fri: ["Friday", "Sexta"],
    Sat: ["Saturday", "Sábado"],
  };
  const WKS = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
  const TZN = {
    em: ["Early Morning", "Madrugada"],
    mo: ["Morning", "Manhã"],
    lt: ["Lunch Time", "Almoço"],
    af: ["Afternoon", "Tarde"],
    as: ["After School", "Depois da aula"],
    ev: ["Evening", "Noite"],
    ln: ["Late Night", "Tarde da noite"],
    dt: ["Daytime", "Dia"],
    dh: ["Dark Hour", "Hora Sombria"],
  };
  const ARC_PT = {
    Fool: "Louco",
    Magician: "Mago",
    Priestess: "Sacerdotisa",
    Empress: "Imperatriz",
    Emperor: "Imperador",
    Hierophant: "Hierofante",
    Lovers: "Amantes",
    Chariot: "Carruagem",
    Justice: "Justiça",
    Hermit: "Eremita",
    Fortune: "Fortuna",
    Strength: "Força",
    Hanged: "Enforcado",
    Death: "Morte",
    Temperance: "Temperança",
    Devil: "Diabo",
    Tower: "Torre",
    Star: "Estrela",
    Moon: "Lua",
    Sun: "Sol",
    Judgement: "Julgamento",
    Aeon: "Éon",
  };
  const SOC_PT = {
    Academics: "Acadêmico",
    Charm: "Charme",
    Courage: "Coragem",
  };
  const DIF_PT = {
    Peaceful: "Pacífico",
    Easy: "Fácil",
    Normal: "Normal",
    Hard: "Difícil",
    Merciless: "Impiedoso",
  };
  const gk = (k) => (L !== "en" && D.gs["s:" + k] ? g("s:" + k) : g(k));
  const an = (a) => (L === "pt-BR" && !D.gs[a] && ARC_PT[a] ? ARC_PT[a] : g(a));
  const wkName = (w) =>
    L === "en" || L === "pt-BR"
      ? t(...WK[w])
      : new Intl.DateTimeFormat(LOC(), { weekday: "long" }).format(
          new Date(2024, 0, 7 + WKS.indexOf(w))
        );
  const wkShort = (w) =>
    new Intl.DateTimeFormat(LOC(), { weekday: "short" })
      .format(new Date(2024, 0, 7 + WKS.indexOf(w)))
      .replace(/^./, (c) => c.toUpperCase());
  const wkN = (i) =>
    L === "en" || L === "pt-BR"
      ? t("SMTWTFS")[i]
      : new Intl.DateTimeFormat(LOC(), { weekday: "narrow" }).format(
          new Date(2024, 0, 7 + i)
        );
  const tzName = (k) =>
    L === "en" || L === "pt-BR" ? esc(t(...TZN[k])) : spr("tz:" + k, 13, "tsp");
  const SOCC = { Academics: "Brain", Charm: "Charm", Courage: "Courage" };
  const rk = (s) => {
    if (L === "en") return s.rank;
    return D.gs["rank:" + SOCC[s.name] + ":" + s.lv] || s.rank;
  };
  const dif = (x) => t(x, DIF_PT[x] || x);
  const hero = () => (S.ax ? g("Aigis") : S.first + " " + S.last);
  const pname = (p) => (p.id === 1 ? hero() : g(p.name));
  const moonIdx = (a) => (a + 29) % 30;
  function moonOn(d) {
    if (S.age == null) return null;
    return (((S.age + (d - S.day)) % 30) + 30) % 30;
  }
  function nextFull() {
    if (S.age == null) return null;
    return (((15 - S.age) % 30) + 30) % 30;
  }

  const rnd = (i, k, sd) => {
    const v =
      Math.sin((i + 1) * 12.9898 + (k + 1) * 78.233 + sd * 3.71) * 43758.5453;
    return v - Math.floor(v);
  };
  function bub(n, sd, burst) {
    let o = "";
    for (let i = 0; i < n; i++) {
      const r = (k) => rnd(i, k, sd);
      o +=
        '<b style="--x:' +
        (burst ? 30 + r(1) * 55 : r(1) * 100).toFixed(0) +
        "%;--s:" +
        (burst ? 3 + r(2) * 9 : 2.5 + r(2) * 6).toFixed(1) +
        "px;--d:" +
        (burst ? 0.42 + r(3) * 0.5 : -r(3) * 9).toFixed(2) +
        "s;--t:" +
        (burst ? 0.9 + r(4) * 0.7 : 5 + r(4) * 5).toFixed(2) +
        "s;--dx:" +
        ((r(5) - 0.5) * 40).toFixed(0) +
        'px"></b>';
    }
    return o;
  }

  const LI = () => LGS.indexOf(L);
  const lx = (r) => (r ? r[LI()] || r[0] : "");
  const slb = (a, b, c) =>
    '<div class="k4h"><i></i><b data-mw="' +
    (c || 210) +
    '">' +
    a +
    "</b>" +
    (b ? "<span>" + b + "</span>" : "") +
    "</div>";
  const kt = (c, h, x) =>
    '<div class="k4 ' + c + '">' + shd(x || 5, c.length + 3) + h + "</div>";
  const DFN = D.dfw;
  function wHero() {
    const d = S.diff,
      nm = esc(hero());
    return (
      '<div class="tl s31 hero hero3' +
      (S.ax ? " ax3" : "") +
      '"><video class="mvW" muted loop playsinline preload="auto"></video>' +
      '<span class="mk"><video class="mvS" muted playsinline preload="auto"></video><video class="mvL" muted loop playsinline preload="auto"></video></span>' +
      '<div class="hm4"><div class="hw4 hn4"><span data-mw="206"><b>' +
      nm +
      "</b><i><b>" +
      nm +
      "</b></i></span></div>" +
      '<div class="hr4 ha4"><div class="hw4 hl4"><em>' +
      esc(lvT()) +
      "</em>" +
      dig(S.lv, "bl", 44) +
      "</div>" +
      '<div class="hw4 hd4"><em data-mw="176">' +
      esc(lx(DFN[d]) || dif(d)) +
      "</em></div></div>" +
      '<div class="hr4 hb4" data-mw="' +
      338 +
      '"><div class="hw4 hc4" role="img" aria-label="' +
      esc(t("Money") + " \u00a5" + n(S.money)) +
      '"><em>\u00a5</em>' +
      dig(n(S.money), "bl", 27) +
      "</div>" +
      '<div class="hw4 hp4" role="img" aria-label="' +
      esc(t("Play time") + " " + pt2(S.seconds)) +
      '">' +
      dig(pt2(S.seconds), "bl", 27) +
      "</div></div></div></div>"
    );
  }
  function wComp() {
    const c = S.comp,
      T = S.compTotal,
      p = c / T,
      seg = 22,
      on = Math.round(p * seg);
    const ar = c
      ? [...new Set(S.arcana)].slice(0, 3).map((a) => D.arc.indexOf(a))
      : ["b", "b", "b"];
    const cards = ar
      .map((k, i) =>
        D.sp["tc:" + k]
          ? '<span class="ccd" style="--i:' +
            i +
            ";--n:" +
            ar.length +
            '">' +
            spr("tc:" + k, 118) +
            "</span>"
          : ""
      )
      .join("");
    return (
      '<div class="tl comp comp2' +
      (c ? "" : " e0") +
      '"><i class="vbg"></i><div class="ccs">' +
      cards +
      '</div><span class="clb">' +
      esc(t("Compendium")) +
      '</span><div class="cv">' +
      dig(c, "wn", c > 99 ? 34 : 40) +
      "<i>/" +
      T +
      "</i></div>" +
      (c
        ? '<div class="cbar">' +
          Array.from(
            { length: seg },
            (_, i) => '<i class="' + (i < on ? "on" : "") + '"></i>'
          ).join("") +
          '</div><span class="cpc">' +
          Math.round(p * 100) +
          "%</span>"
        : '<div class="cem" data-mw="148">' +
          esc(t("None registered yet")) +
          "</div>") +
      "</div>"
    );
  }
  const ICAT = {
    Items: ["Items", "Itens"],
    Costumes: ["Costumes", "Trajes"],
    Weapons: ["Weapons", "Armas"],
    Armor: ["Armor", "Armaduras"],
    Footwear: ["Footwear", "Calçados"],
    Accessories: ["Accessories", "Acessórios"],
    Consumables: ["Consumables", "Consumíveis"],
    Materials: ["Materials", "Materiais"],
    "Key Items": ["Key items", "Itens-chave"],
    "Event Items": ["Key items", "Itens-chave"],
    Skill: ["Skill cards", "Cartas de skill"],
    "Skill Cards": ["Skill cards", "Cartas de skill"],
  };
  const icat = (c) => (ICAT[c] ? t(...ICAT[c]) : c);
  function wItems() {
    const I = S.inv,
      tot = I.reduce((a, c) => a + c[1], 0);
    if (!tot)
      return (
        '<div class="tl items items2 e0"><i class="ibg"></i><span class="ih">' +
        spr("h:item", 24) +
        '</span><div class="ie">' +
        ["Items", "Accessories", "Materials"]
          .map(
            (k, i) =>
              '<span style="--i:' + i + '">' + spr("ic:" + k, 30) + "</span>"
          )
          .join("") +
        '</div><span class="ien">' +
        spr("no:none", 26) +
        '</span><div class="iet" data-mw="148">' +
        esc(t("The bag is empty.")) +
        "</div></div>"
      );
    const tt = (c) => {
      const M = new Map();
      c[2].forEach((x) => {
        const k = g(x[0]);
        M.set(k, (M.get(k) || 0) + x[1]);
      });
      const Q = [...M];
      return kt(
        "ki4",
        slb(
          (D.sp["ic:" + c[0]] ? spr("ic:" + c[0], 20) : "") + esc(icat(c[0])),
          dig(n(c[1]), "pn", 17),
          165
        ) +
          '<div class="k4l">' +
          Q.slice(0, 8)
            .map(
              (x) =>
                "<span>" +
                (D.sp["ic:" + c[0]] ? spr("ic:" + c[0], 13) : "") +
                "<b>" +
                esc(x[0]) +
                "</b><em>×" +
                x[1] +
                "</em></span>"
            )
            .join("") +
          (c[3] > 8
            ? '<span class="mr"><b>+' + (c[3] - 8) + "</b></span>"
            : "") +
          "</div>",
        3
      );
    };
    const rows = I.slice(0, 4)
      .map(
        (c, i) =>
          '<div class="ir" style="--i:' +
          i +
          '"' +
          tip(tt(c)) +
          '><span class="iic">' +
          (D.sp["ic:" + c[0]] ? spr("ic:" + c[0], 22) : "") +
          "</span><b>" +
          n(c[1]) +
          "</b></div>"
      )
      .join("");
    return (
      '<div class="tl items items2"><i class="ibg"></i><span class="ih">' +
      spr("h:item", 24) +
      '</span><div class="il">' +
      rows +
      '</div><div class="it"><b>' +
      n(tot) +
      "</b> " +
      esc(t("owned")) +
      "</div></div>"
    );
  }
  const PCO = {
    1: "#1b6fd0",
    2: "#c22fb4",
    3: "#2a36d6",
    4: "#7f8aa2",
    5: "#d01436",
    6: "#0f9a6c",
    7: "#c79a00",
    8: "#8f8a6a",
    9: "#ef7412",
    10: "#a5142f",
    11: "#6b5a78",
    12: "#c9ae1f",
  };
  const AMK = { w: "w", r: "r", n: "n", p: "p", d: "d", "-": "o" };
  function weakI(af, h) {
    const w = [...(af || "")]
      .map((c, i) => (c === "w" ? i : -1))
      .filter((i) => i >= 0);
    return w.length
      ? '<span class="wki">' +
          spr("aw:w", h * 0.62) +
          w.map((i) => spr("el:" + i, h)).join("") +
          "</span>"
      : "";
  }
  function affR(af, h) {
    return (
      '<div class="afr">' +
      [...af]
        .map(
          (c, i) =>
            '<span class="af-' +
            (c === "-" ? "o" : c) +
            (i === 3 ? " gp" : "") +
            '">' +
            spr("el:" + i, h) +
            "<em>" +
            spr(
              "am:" + AMK[c],
              c === "-" ? 5 : c === "w" ? h * 0.9 : h * 0.72
            ) +
            "</em></span>"
        )
        .join("") +
      "</div>"
    );
  }
  function stR(st, h) {
    return (
      '<div class="str">' +
      st
        .map(
          (v, j) =>
            "<span>" +
            spr("ps:" + j, h, "sn") +
            dig(v, "pn", h) +
            '<u style="--v:' +
            v +
            '"></u></span>'
        )
        .join("") +
      "</div>"
    );
  }
  function memTip(p, solo) {
    if (!p.p) return "";
    return (
      '<div class="mt5" style="--c:' +
      PCO[p.id] +
      '">' +
      shd(6, p.id) +
      '<div class="mth"><span class="mtq" data-mw="214"><span class="mta">' +
      esc(an(p.a)) +
      '</span><b class="mtn">' +
      esc(g(p.p)) +
      '</b></span><span class="mtl"><em>' +
      esc(lvT()) +
      "</em>" +
      dig(p.pl, "pn", 17) +
      '</span></div><div class="mto"><i></i><b data-mw="150">' +
      esc(pname(p)) +
      "</b>" +
      "</div>" +
      (solo || !p.af ? "" : affR(p.af, 24)) +
      '<div class="mtg"><div class="mts">' +
      p.sk
        .map(
          (k) =>
            "<span>" +
            spr("sk:" + k[1], 13) +
            '<b data-mw="126">' +
            esc(gk(k[0])) +
            "</b></span>"
        )
        .join("") +
      "</div>" +
      '<div class="mtr">' +
      stR(p.st, 12) +
      '<span class="k4c">' +
      spr("tc:" + D.arc.indexOf(p.a), 92) +
      "</span></div></div>" +
      (p.wp && p.role !== "navi" && (p.id > 10 || D.sp["wi:" + p.id])
        ? '<div class="mtw">' +
          spr("wi:" + (p.id === 12 ? 7 : p.id), 16) +
          '<b data-mw="232">' +
          esc(g(p.wp)) +
          "</b></div>"
        : "") +
      "</div>"
    );
  }
  function ptr(id, cx, ey, hh, gx) {
    const q = D.pt[id],
      H = hh / q[3],
      W = H * q[0],
      x = cx - q[1] * W,
      y = ey - q[2] * H,
      b = (c, dx, dy) =>
        '<i class="' +
        c +
        '" style="left:' +
        (x + dx).toFixed(1) +
        "px;top:" +
        (y + dy).toFixed(1) +
        "px;width:" +
        W.toFixed(1) +
        "px;height:" +
        H.toFixed(1) +
        "px;--p:var(--pt" +
        id +
        ')"></i>';
    return (
      b("pgh", -gx, gx * 0.16) +
      b("pim", 0, 0).replace("<i ", '<i data-p="' + id + '" ')
    );
  }
  const EYE = {
    1: [
      [36.5, 31.3, 5.5, 3.1, 0],
      [20.6, 36.8, 2.6, 3, 0],
    ],
    2: [
      [45.5, 36.1, 6.2, 3.4, 12],
      [28, 27.4, 3.2, 4, 8],
    ],
    3: [
      [60.8, 26.7, 5.4, 3.1, 4],
      [44.7, 27.8, 3.6, 2.9, 4],
    ],
    4: [
      [41, 34, 5.2, 2.9, 8],
      [60.4, 33.8, 6, 3, -8],
    ],
    5: [[33.4, 37.7, 2.8, 2.7, 18]],
    6: [
      [62.6, 35.2, 5.6, 4.2, 0],
      [80.6, 37.6, 3.9, 4.1, -16],
    ],
    7: [
      [75, 33.1, 4.9, 3.5, 8],
      [86.6, 40.3, 3.2, 3, 14],
    ],
    8: [[50, 21.4, 3.2, 2.8, -35]],
    9: [
      [67, 32.3, 5.8, 4.1, 12],
      [81, 41.1, 4.4, 3.1, -18],
    ],
    10: [[80.4, 36.6, 3.5, 2, 24]],
    11: [
      [40, 39.9, 5.2, 3.1, 6],
      [20.6, 37.6, 2.8, 3, 0],
    ],
    12: [
      [72.4, 33, 4.6, 3.4, 10],
      [83.4, 40.7, 2.9, 3.2, 20],
    ],
  };
  const GV =
    "attribute vec2 a;varying vec2 u;void main(){u=vec2(a.x*.5+.5,.5-a.y*.5);gl_Position=vec4(a,0.,1.);}";
  const GF = `precision highp float;varying vec2 u;uniform sampler2D s;uniform float t,A,H,b;uniform vec2 F;uniform vec4 e0,e1;uniform vec2 g;
vec2 lid(vec2 p,vec4 e,float a){if(e.z<=0.||b<=0.)return p;float c=cos(a),q=sin(a);vec2 d=p-e.xy;vec2 l=vec2(d.x*c+d.y*q,d.y*c-d.x*q);float w=1.-smoothstep(.72,1.18,abs(l.x)/e.z);if(w<=0.)return p;float k=b*w*.95,h=e.w,R=h*1.42,lo=h*.72,up=-h;if(l.y<=-R||l.y>=lo)return p;float ln=lo-(lo-up)*(1.-k);if(l.y>ln)l.y=lo-(lo-l.y)/(1.-k);else l.y=-R+(l.y+R)*(up+R)/(ln+R);return e.xy+vec2(l.x*c-l.y*q,l.y*c+l.x*q);}
void main(){vec2 p=vec2(u.x*A,u.y);float ch=F.y+H*.52;
float body=smoothstep(ch-.04,ch+.24,p.y),br=sin(t*1.35);
p.y+=.0062*br*(1.-.45*body);p.x-=(p.x-F.x)*.007*br*body;
vec2 n=vec2(F.x+H*.1,ch+.03);float an=.017*sin(t*.62)+.006*sin(t*1.17),hw=1.-smoothstep(ch-.03,ch+.12,p.y);an*=hw;vec2 d=p-n;p=n+vec2(d.x*cos(an)-d.y*sin(an),d.x*sin(an)+d.y*cos(an));
vec2 o=(p-F-vec2(0.,H*.08))/H;float m=smoothstep(.40,.98,length(o*vec2(1.05,.94)));
p.x+=m*(.0125*sin(t*1.75+p.y*8.+p.x*3.)+.0055*sin(t*3.05+p.y*19.));p.y+=m*.0045*sin(t*1.45+p.x*9.);
p=lid(p,e0,g.x);p=lid(p,e1,g.y);vec2 v=vec2(p.x/A,p.y);if(v.x<0.||v.x>1.||v.y<0.||v.y>1.){gl_FragColor=vec4(0.);return;}gl_FragColor=texture2D(s,v);}`;
  let GL8 = null;
  const GT = {};
  function gInit() {
    if (GL8 !== null) return GL8;
    GL8 = false;
    try {
      const c = document.createElement("canvas"),
        x = c.getContext("webgl", {
          premultipliedAlpha: true,
          preserveDrawingBuffer: true,
          antialias: false,
        });
      if (!x) return GL8;
      const P = x.createProgram();
      for (const [k, z] of [
        [x.VERTEX_SHADER, GV],
        [x.FRAGMENT_SHADER, GF],
      ]) {
        const h = x.createShader(k);
        x.shaderSource(h, z);
        x.compileShader(h);
        if (!x.getShaderParameter(h, x.COMPILE_STATUS))
          throw new Error(x.getShaderInfoLog(h));
        x.attachShader(P, h);
      }
      x.linkProgram(P);
      x.useProgram(P);
      x.bindBuffer(x.ARRAY_BUFFER, x.createBuffer());
      x.bufferData(
        x.ARRAY_BUFFER,
        new Float32Array([-1, -1, 3, -1, -1, 3]),
        x.STATIC_DRAW
      );
      const a = x.getAttribLocation(P, "a");
      x.enableVertexAttribArray(a);
      x.vertexAttribPointer(a, 2, x.FLOAT, false, 0, 0);
      const U = {};
      ["t", "A", "H", "b", "F", "e0", "e1", "g"].forEach(
        (k) => (U[k] = x.getUniformLocation(P, k))
      );
      GL8 = { c, x, U };
      page.signal.addEventListener("abort", () =>
        x.getExtension("WEBGL_lose_context")?.loseContext()
      );
    } catch {
      GL8 = false;
    }
    return GL8;
  }
  function gTex(id, cb) {
    if (GT[id]) return GT[id].ok ? cb() : GT[id].w.push(cb);
    const o = (GT[id] = { w: [cb] }),
      m = asset("img/pt" + id + ".webp"),
      im = new Image();
    im.crossOrigin = "anonymous";
    im.onload = () => {
      const x = GL8.x;
      o.x = x.createTexture();
      x.bindTexture(x.TEXTURE_2D, o.x);
      x.pixelStorei(x.UNPACK_PREMULTIPLY_ALPHA_WEBGL, true);
      x.texImage2D(x.TEXTURE_2D, 0, x.RGBA, x.RGBA, x.UNSIGNED_BYTE, im);
      for (const [k, v] of [
        [x.TEXTURE_WRAP_S, x.CLAMP_TO_EDGE],
        [x.TEXTURE_WRAP_T, x.CLAMP_TO_EDGE],
        [x.TEXTURE_MIN_FILTER, x.LINEAR],
        [x.TEXTURE_MAG_FILTER, x.LINEAR],
      ])
        x.texParameteri(x.TEXTURE_2D, k, v);
      o.ok = 1;
      o.w.forEach((f) => f());
      o.w = [];
    };
    im.src = m;
  }
  function gDraw(q, T) {
    const { c, x, U } = GL8,
      id = q.id,
      pt = D.pt[id],
      W = q.v.width,
      H = q.v.height;
    if (c.width < W || c.height < H) {
      c.width = Math.max(c.width, W);
      c.height = Math.max(c.height, H);
    }
    x.viewport(0, c.height - H, W, H);
    x.scissor(0, c.height - H, W, H);
    x.enable(x.SCISSOR_TEST);
    x.clearColor(0, 0, 0, 0);
    x.clear(x.COLOR_BUFFER_BIT);
    x.bindTexture(x.TEXTURE_2D, GT[id].x);
    let b = 0;
    if (T > q.n) {
      const f = (T - q.n) / 0.19;
      if (f >= 1) {
        q.n = T + (q.dbl ? 2.2 + Math.random() * 4.2 : 0.12);
        q.dbl = q.dbl || Math.random() > 0.22;
        if (!q.dbl) q.dbl = 1;
        else q.dbl = Math.random() > 0.2;
      } else b = f < 0.42 ? f / 0.42 : f < 0.55 ? 1 : 1 - (f - 0.55) / 0.45;
    }
    const A = pt[0],
      E = EYE[id] || [],
      e = (i) =>
        E[i]
          ? [
              (E[i][0] / 100) * A,
              E[i][1] / 100,
              (E[i][2] / 100) * A,
              E[i][3] / 100,
            ]
          : [0, 0, 0, 0];
    x.uniform1f(U.t, T + q.o);
    x.uniform1f(U.A, A);
    x.uniform1f(U.H, pt[3]);
    x.uniform1f(U.b, q.fb != null ? q.fb : b);
    x.uniform2f(U.F, pt[1] * A, pt[2]);
    x.uniform4fv(U.e0, e(0));
    x.uniform4fv(U.e1, e(1));
    x.uniform2f(
      U.g,
      ((E[0] ? E[0][4] : 0) * Math.PI) / 180,
      ((E[1] ? E[1][4] : 0) * Math.PI) / 180
    );
    x.drawArrays(x.TRIANGLES, 0, 3);
    q.k.clearRect(0, 0, W, H);
    q.k.drawImage(c, 0, 0, W, H, 0, 0, W, H);
  }
  let LV = 0;
  function pLive() {
    const my = ++LV,
      T0 = page.query("#pf .party3");
    if (
      !T0 ||
      matchMedia("(prefers-reduced-motion: reduce)").matches ||
      !gInit()
    )
      return;
    const dp = Math.min(2, devicePixelRatio || 1),
      Q = [...page.queryAll(".party3 .pim[data-p]")].map((el, i) => {
        const v = document.createElement("canvas"),
          w = parseFloat(el.style.width),
          h = parseFloat(el.style.height);
        v.width = Math.round(w * dp);
        v.height = Math.round(h * dp);
        const q = {
          id: +el.dataset.p,
          v,
          k: v.getContext("2d"),
          o: i * 1.9 + 3,
          n: 1.4 + i * 0.83 + Math.random() * 2,
          dbl: 1,
          el,
          on: 0,
        };
        gTex(q.id, () => {
          if (my !== LV) return;
          gDraw(q, performance.now() / 1e3);
          el.style.background = "none";
          el.append(v);
          q.on = 1;
        });
        return q;
      });
    const base = performance.now() / 1e3;
    Q.forEach((q) => (q.n += base));
    let vis = new Set(),
      last = 0,
      go = 0;
    const lp = (ts) => {
      if (page.signal.aborted || my !== LV || !vis.size) {
        go = 0;
        return;
      }
      requestAnimationFrame(lp);
      if (ts - last < 31) return;
      last = ts;
      Q.forEach((q) => {
        if (q.on && vis.has(q.t)) gDraw(q, ts / 1e3);
      });
    };
    Q.forEach((q) => (q.t = q.el.closest(".tl")));
    const st = () => {
      if (!go && vis.size) {
        go = 1;
        requestAnimationFrame(lp);
      }
    };
    {
      const io = new IntersectionObserver((es) => {
        if (my !== LV) {
          io.disconnect();
          return;
        }
        es.forEach((e) =>
          e.isIntersecting ? vis.add(e.target) : vis.delete(e.target)
        );
        st();
      });
      new Set(Q.map((q) => q.t)).forEach((x) => io.observe(x));
      page.signal.addEventListener(
        "abort",
        () => {
          io.disconnect();
          vis.clear();
        },
        { once: true }
      );
    }
  }
  function wParty() {
    const P = S.party.slice(0, 5),
      N = P.length;
    const hs = (p, h) =>
      p.hp == null
        ? ""
        : '<span class="q-hp">' +
          spr("lb:hp", h * 0.55) +
          dig(p.hp, "wn", h) +
          '<u></u></span><span class="q-sp">' +
          spr("lb:sp", h * 0.55) +
          dig(p.sp, "wn", h) +
          "<u></u></span>";
    if (N === 1) {
      const p = P[0];
      return (
        '<div class="tl s22 party party3 solo" style="--c:' +
        PCO[p.id] +
        '"' +
        tip(memTip(p, 1)) +
        '><i class="pbg"></i><i class="wtr"></i>' +
        shd(6, 3) +
        '<i class="pgs"></i><div class="spt">' +
        ptr(p.id, 232, 104, 170, 52) +
        '</div><span class="stg">' +
        spr("tg:leader", 26) +
        "</span>" +
        '<div class="ssl"><i></i><div class="s1"><b data-mw="120">' +
        esc(pname(p)) +
        '</b><span class="slv"><em>' +
        esc(lvT()) +
        "</em>" +
        dig(p.lv, "wn", 20) +
        "</span>" +
        hs(p, 18) +
        "</div>" +
        (p.p
          ? '<div class="s2"><b data-mw="150">' +
            esc(an(p.a)) +
            '</b><span data-mw="150">' +
            esc(g(p.p)) +
            '</span><span class="s2l"><em>' +
            esc(lvT()) +
            "</em>" +
            dig(p.pl, "pn", 17) +
            "</span></div>"
          : '<div class="s2"><span data-mw="310">' +
            esc(t("No Personas in stock yet.")) +
            "</span></div>") +
        '</div><div class="saf">' +
        (p.p && !p.af ? "" : affR(p.af || "---------", 28)) +
        "</div></div>"
      );
    }
    const y0 = 30,
      h = (348 - y0) / N,
      z = N > 3 ? 1 : N === 3 ? 1.08 : 1.24,
      pw = N === 2 ? 240 : 214,
      hh =
        N > 4 ? h * 1.42 : N === 4 ? h * 1.34 : N === 3 ? h * 1.24 : h * 1.06,
      cx = N > 2 ? 92 : 104;
    const rows = P.map((p, i) => {
      const ld = p.role === "leader";
      return (
        '<div class="pr3 r-' +
        p.role +
        '" style="top:' +
        (y0 + i * h).toFixed(1) +
        "px;height:" +
        h.toFixed(1) +
        "px;z-index:" +
        (i + 1) +
        ";--i:" +
        i +
        ";--w:" +
        pw +
        "px;--c:" +
        PCO[p.id] +
        '"' +
        tip(memTip(p)) +
        '><i class="pbk3"></i><div class="pwi"><div>' +
        ptr(p.id, cx, (h - 3) * 0.46 - cx * 0.0875, hh, N > 3 ? 34 : 46) +
        '</div></div><i class="ppl"></i>' +
        '<div class="pin" style="--z:' +
        z +
        '"><div class="l1"><b data-mw="108">' +
        esc(pname(p)) +
        '</b><i></i><span class="plv">' +
        spr("lb:lv", 9) +
        dig(p.lv, "wn", 17) +
        "</span></div>" +
        '<div class="l2" data-mw="178">' +
        spr("tg:" + p.role, 15) +
        (p.hp != null
          ? hs(p, 16)
          : p.p
            ? '<span class="ppn" data-mw="104">' + esc(g(p.p)) + "</span>"
            : "") +
        "</div>" +
        (N < 5 && p.p
          ? '<div class="l3">' +
            (p.hp != null
              ? '<span class="ppn" data-mw="96">' + esc(g(p.p)) + "</span>"
              : "") +
            weakI(p.af, 17) +
            "</div>"
          : "") +
        (N < 4 && p.p
          ? '<div class="l4" data-mw="' +
            (N === 2 ? 166 : 158) +
            '">' +
            stR(p.st, 9) +
            "</div>"
          : "") +
        "</div></div>"
      );
    }).join("");
    return (
      '<div class="tl s22 party party3 n' +
      N +
      '"><i class="pbg"></i><i class="wtr"></i>' +
      shd(5, 3) +
      rows +
      "</div>"
    );
  }
  function shd(k, sd) {
    const C = ["#ff3ec8", "#ff8a1e", "#46e4ff", "#2b5bff", "#e8132a"];
    let o = "";
    for (let i = 0; i < k; i++) {
      const r = (q) => rnd(i, q, sd);
      o +=
        '<b style="--x:' +
        (6 + r(1) * 88).toFixed(0) +
        "%;--y:" +
        (18 + r(2) * 78).toFixed(0) +
        "%;--s:" +
        (6 + r(3) * 11).toFixed(0) +
        "px;--c:" +
        C[i % 5] +
        ";--a:" +
        (r(4) * 360).toFixed(0) +
        "deg;--t:" +
        (13 + r(5) * 9).toFixed(1) +
        "s;--d:-" +
        (r(6) * 20).toFixed(1) +
        's"></b>';
    }
    return '<div class="shd">' + o + "</div>";
  }
  let PI = {};
  const pOrd = () => [...S.stock].sort((a, b) => (b.eq || 0) - (a.eq || 0));
  function tPers(p) {
    const h = D.ph[p.name];
    return h
      ? kt(
          "kp4",
          '<span class="k4c">' +
            spr("tc:" + D.arc.indexOf(p.arcana), 132) +
            "</span>" +
            slb(esc(g(p.name)), "", 168) +
            "<p>" +
            esc(h) +
            "</p>"
        )
      : "";
  }
  function tSkill(k, ic) {
    const h = D.sh[k];
    return h
      ? kt(
          "ks4",
          slb((ic ? spr("sk:" + ic, 17) : "") + esc(gk(k)), "", 200) +
            "<p>" +
            esc(h) +
            "</p>",
          3
        )
      : "";
  }
  function pInfo(p) {
    const sk = p.skills || [],
      cell = (i) =>
        sk[i]
          ? '<span class="on"' +
            tip(tSkill(sk[i], (p.sk || [])[i])) +
            ">" +
            spr("sk:" + (p.sk || [])[i], 14) +
            '<b data-mw="103">' +
            esc(gk(sk[i])) +
            "</b></span>"
          : "<span><u></u>" + spr("no:none", 9) + "<u></u></span>";
    return (
      '<div class="p4f">' +
      (p.af ? affR(p.af, 27) : "") +
      '</div><div class="p4k">' +
      [0, 1, 2, 3, 4, 5, 6, 7].map(cell).join("") +
      '</div><div class="p4s">' +
      p.stats
        .map(
          (v, j) =>
            '<div style="--v:' +
            v +
            ";--i:" +
            j +
            '">' +
            spr("ps:" + j, 13) +
            dig(v, "pn", 14) +
            "<u></u></div>"
        )
        .join("") +
      "</div>"
    );
  }
  function pFig(p) {
    const v = PV[p.name];
    return (
      (v
        ? '<video class="p4v" muted loop playsinline preload="auto"' +
          (v[1] ? ' poster="' + v[1] + '"' : "") +
          "></video>"
        : '<span class="p4t">' +
          spr("tc:" + D.arc.indexOf(p.arcana), 196) +
          "</span>") +
      '<span class="p4w">' +
      (SPK("phr:" + p.arcana) ? sprFit("phr:" + p.arcana, 86, 150) : "") +
      "</span>"
    );
  }
  function pPlay() {
    page.queryAll("#pf .p4v").forEach(pPl1);
  }
  function watch(v, seen) {
    const o = new IntersectionObserver((es) => {
      if (v.isConnected) seen(es[es.length - 1].isIntersecting);
      else o.disconnect();
    });
    o.observe(v);
    page.signal.addEventListener("abort", () => o.disconnect(), { once: true });
  }
  function pPl1(v) {
    const p = pOrd()[PI[K] || 0],
      q = PV[p.name];
    const rm = matchMedia("(prefers-reduced-motion: reduce)").matches;
    if (!q || (rm && q[1])) return;
    const u = q[0];
    if (!u.startsWith("data:") && !VB[u]) {
      fetch(u)
        .then((r) => (r.ok ? r.blob() : Promise.reject()))
        .then((b) => {
          VB[u] = URL.createObjectURL(b);
        })
        .catch(() => {
          VB[u] = u;
        })
        .then(() => {
          if (v.isConnected) pPl1(v);
        })
        .catch(() => {});
      return;
    }
    v.src = vb(u);
    if (rm) return;
    watch(v, (on) => {
      if (on) v.play().catch(() => {});
      else v.pause();
    });
  }
  function pSel(i, f) {
    const A = page.board.getRootNode().activeElement,
      Q = [...page.queryAll("#pf .pers4")],
      st = pOrd();
    if (!Q.length || i < 0 || i >= st.length || i === (PI[K] || 0)) return;
    PI[K] = i;
    Q.forEach((T) => {
      const f0 = f && (Q.length < 2 || T.contains(A));
      T.querySelectorAll(".p4l button").forEach((b, j) => {
        b.classList.toggle("on", j === i);
        b.setAttribute("aria-pressed", j === i);
        b.tabIndex = j === i ? 0 : -1;
        if (f0 && j === i) b.focus({ preventScroll: true });
      });
      T.querySelector(".p4g").innerHTML = pFig(st[i]);
      T.querySelector(".p4i").innerHTML = pInfo(st[i]);
      fitW(T.querySelectorAll(".p4i [data-mw]"));
    });
    pPlay();
  }
  page.listen("click", (e) => {
    const b = e.target.closest("#pf .p4l button");
    if (b) pSel(+b.dataset.i);
  });
  page.listen("keydown", (e) => {
    const b = e.target.closest("#pf .p4l button");
    if (b && (e.key === "ArrowDown" || e.key === "ArrowUp")) {
      e.preventDefault();
      pSel(+b.dataset.i + (e.key === "ArrowDown" ? 1 : -1), 1);
    }
  });
  function wPersona() {
    const st = pOrd().slice(0, 12),
      N = st.length,
      bg =
        '<i class="p4a"></i><i class="p4c"></i><i class="p4d"></i>' +
        shd(9, 17) +
        '<span class="p4h">' +
        spr("pwd", 45) +
        "</span>";
    if (!N)
      return (
        '<div class="tl s23 pers4 e0">' +
        bg +
        '<div class="p4e">' +
        [0, 1, 2, 3, 4, 5, 6]
          .map((i) => '<i style="--i:' + i + '"></i>')
          .join("") +
        '</div><span class="p4q">' +
        spr("tc:b", 190) +
        '</span><div class="p4i"><div class="p4k">' +
        Array(8)
          .fill("<span><u></u>" + spr("no:none", 9) + "<u></u></span>")
          .join("") +
        "</div></div>" +
        ePl(t("No Personas in stock yet."), 300) +
        "</div>"
      );
    const i0 = Math.min(PI[K] || 0, N - 1),
      h = N > 10 ? 20 : N > 7 ? 22 : 25;
    PI[K] = i0;
    return (
      '<div class="tl s23 pers4" style="--h:' +
      h +
      'px">' +
      bg +
      '<div class="p4g">' +
      pFig(st[i0]) +
      '</div><div class="p4l">' +
      st
        .map(
          (p, i) =>
            '<button type="button" data-i="' +
            i +
            '"' +
            (i === i0
              ? ' class="on" aria-pressed="true"'
              : ' aria-pressed="false" tabindex="-1"') +
            ' style="--i:' +
            i +
            '"' +
            tip(tPers(p)).replace(' tabindex="0"', "") +
            '><span class="p4x"><span data-mw="54">' +
            spr("pa:" + p.arcana, 12) +
            "</span></span><em>" +
            esc(lvT()) +
            "</em>" +
            dig(p.lv, "pd", 17) +
            '<b data-mw="96">' +
            esc(g(p.name)) +
            "</b></button>"
        )
        .join("") +
      '</div><div class="p4i">' +
      pInfo(st[i0]) +
      "</div></div>"
    );
  }
  function ePl(x, mw) {
    return '<div class="epl"><b data-mw="' + mw + '">' + esc(x) + "</b></div>";
  }
  function tMoon() {
    const nf = nextFull(),
      dt = new Date(S.year, S.month - 1, S.day + nf),
      q =
        nf > 6
          ? [
              0,
              Math.round(nf * 0.25),
              Math.round(nf * 0.5),
              Math.round(nf * 0.75),
              nf,
            ]
          : Array.from({ length: nf + 1 }, (_, i) => i);
    return kt(
      "km4",
      slb(
        esc(wkName(WKS[dt.getDay()])),
        md(dt.getMonth() + 1, dt.getDate()),
        190
      ) +
        '<div class="k4m">' +
        q
          .map(
            (o, i) =>
              "<span" +
              (o === nf ? ' class="on"' : "") +
              ">" +
              spr(
                "mg:" + moonIdx((((S.age + o) % 30) + 30) % 30),
                o === nf ? 54 : 34
              ) +
              "<em>" +
              (o === 0
                ? esc(t("TODAY"))
                : md(
                    new Date(S.year, S.month - 1, S.day + o).getMonth() + 1,
                    new Date(S.year, S.month - 1, S.day + o).getDate()
                  )) +
              "</em></span>"
          )
          .join("") +
        "</div>" +
        row(t("Moon age"), S.age + " / 29")
    );
  }
  function wFull() {
    const nf = nextFull(),
      ti =
        '<b class="ft4"><span data-mw="150">' +
        esc(t("Next full moon")) +
        "</span></b>";
    if (nf == null)
      return (
        '<div class="tl full full2 e0"><i class="fbg"></i><span class="fmn">' +
        spr("mn:" + moonIdx(0), 96) +
        '</span><div class="fet" data-mw="148">' +
        esc(t("No full moon ahead.")) +
        "</div></div>"
      );
    return (
      '<div class="tl full full2"' +
      tip(tMoon()) +
      '><i class="fbg"></i>' +
      ti +
      '<span class="fmn">' +
      spr("mg:" + moonIdx(15), 110) +
      "</span>" +
      '<div class="fl4">' +
      (nf === 0
        ? '<b data-mw="140">' + esc(t("Tonight")) + "</b>"
        : dig(nf, "ly", 58) +
          "<em>" +
          esc(t(nf === 1 ? "day" : "days", nf === 1 ? "dia" : "dias")) +
          "</em>") +
      "</div></div>"
    );
  }
  function fitW(q) {
    q.forEach((el) => {
      el.style.transform = "";
      const mw = +el.dataset.mw,
        w = el.scrollWidth;
      if (w > mw) el.style.transform = "scale(" + (mw / w).toFixed(3) + ")";
    });
  }
  function fitAll() {
    fitW(page.queryAll(".pf [data-mw]"));
    page.queryAll(".pf [data-mh]").forEach((el) => {
      el.style.transform = "";
      const mh = +el.dataset.mh,
        h = el.scrollHeight;
      if (h > mh) el.style.transform = "scale(" + (mh / h).toFixed(3) + ")";
    });
    page.queryAll(".pf .fit").forEach((el) => {
      el.style.fontSize = "";
      let fs = parseFloat(getComputedStyle(el).fontSize);
      while (el.scrollWidth > el.clientWidth + 1 && fs > 7) {
        fs -= 0.5;
        el.style.fontSize = fs + "px";
      }
    });
  }
  const vb = (u) => VB[u] || u;
  function heroVid(R) {
    const q = (c) =>
        R ? R.querySelector("." + c) : page.query("#pf .hero ." + c),
      S1 = q("mvS"),
      L1 = q("mvL"),
      W1 = q("mvW");
    if (!S1 || !L1 || !W1 || !MX.vS) return;
    const w4 = S1.closest(".v41"),
      uS = S.ax ? (w4 ? MX.vSw : MX.vSx) : w4 ? MX.vSm : MX.vS,
      uL = S.ax ? MX.vLx : MX.vL,
      uW = S.ax ? MX.vWx : MX.vW,
      nd = [uS, uL, uW].filter((u) => !u.startsWith("data:") && !VB[u]);
    if (S.ax && nd.length) {
      Promise.all(
        nd.map((u) =>
          fetch(u)
            .then((r) => (r.ok ? r.blob() : Promise.reject()))
            .then((b) => {
              VB[u] = URL.createObjectURL(b);
            })
            .catch(() => {
              VB[u] = u;
            })
        )
      )
        .then(() => {
          if (S1.isConnected) heroVid(R);
        })
        .catch(() => {});
      return;
    }
    const go = (v) => v.play().catch(() => {});
    W1.src = vb(uW);
    L1.src = vb(uL);
    const rm = matchMedia("(prefers-reduced-motion: reduce)").matches;
    const go4 = () => {
      const h = S1.closest(".hero") || L1.closest(".hero");
      if (h) h.classList.add("go4");
    };
    if (rm) {
      go4();
      S1.remove();
      L1.classList.add("on");
      return;
    }
    let cur = S1;
    const sw = () => {
      cur = L1;
      L1.currentTime = 0;
      let dn = 0;
      const r = () => {
        if (dn) return;
        dn = 1;
        L1.classList.add("on");
        S1.classList.add("off");
      };
      setTimeout(r, 400);
      L1.play().then(
        () =>
          L1.requestVideoFrameCallback
            ? L1.requestVideoFrameCallback(r)
            : requestAnimationFrame(() => requestAnimationFrame(r)),
        r
      );
    };
    S1.addEventListener("playing", go4, { once: true });
    setTimeout(go4, 1600);
    S1.src = vb(uS);
    S1.addEventListener("ended", sw, { once: true });
    go(W1);
    S1.play().catch(sw);
    watch(W1, (on) => {
      [W1, cur].forEach((v) => (on ? v.ended || go(v) : v.pause()));
    });
  }
  page.listen("click", (e) => {
    const cb = e.target.closest("[data-cm]");
    if (cb) {
      const nx = CM + +cb.dataset.cm;
      CM = nx < 1 ? 12 : nx > 12 ? 1 : nx;
      const el = cb.closest(".cal2"),
        f = cb.dataset.cm;
      el.outerHTML = wCal();
      fitAll();
      {
        const nc = page.query("#pf .cal2");
        nc.style.setProperty("--i", el.style.getPropertyValue("--i"));
        nc.style.setProperty("--dx", f > 0 ? "22px" : "-22px");
        nc.style.animation = "none";
        nc.classList.add("cin");
      }
      const ne =
        page.query('#pf .cal2 [data-cm="' + f + '"]') ||
        page.query("#pf .cal2 [data-cm]");
      if (ne) ne.focus();
      return;
    }
  });
  const cOrd = (m, d) => (m >= 4 ? m - 4 : m + 8) * 40 + d;
  function cInfo(m, d) {
    const c = D.cday[m + "-" + d];
    return c ? { age: c[0], hol: c[1], pub: c[2], red: c[3] } : null;
  }
  function cEvents(m, d) {
    const o = cOrd(m, d);
    return (D.cev || []).filter((e) => {
      const a = cOrd(e[0], e[1]),
        b = cOrd(e[2], e[3]);
      return o >= a && o <= b;
    });
  }
  const evn = (e) => {
    if (L === "en") return e[5];
    const i = D.gl.indexOf(L);
    return (e[6] && e[6][i]) || e[5];
  };
  const evd = (e) =>
    e[0] === e[2] && e[1] === e[3]
      ? md(e[0], e[1])
      : md(e[0], e[1]) + "–" + md(e[2], e[3]);
  function moonKind(a) {
    return a === 15
      ? "full"
      : a === 0
        ? "new"
        : a === 7
          ? "fq"
          : a === 22
            ? "lq"
            : "";
  }
  const MOONN = {
    full: ["Full moon", "Lua cheia"],
    new: ["New moon", "Lua nova"],
    fq: ["First quarter", "Quarto crescente"],
    lq: ["Last quarter", "Quarto minguante"],
  };
  function wDate() {
    const s = S,
      ci = s.ax ? null : cInfo(s.month, s.day),
      age = s.age != null ? s.age : ci ? ci.age : null,
      mi = age == null ? null : moonIdx(age);
    const wi = s.week ? WKS.indexOf(s.week) : -1,
      rd = (cInfo(s.month, s.day) || {}).hol,
      kind =
        ci && ci.pub ? "holiday" : wi === 0 || wi === 6 ? "weekend" : "weekday";
    const nf = nextFull(),
      ev = s.ax ? [] : cEvents(s.month, s.day);
    const tp =
      age == null && !ev.length
        ? ""
        : kt(
            "kd4",
            (age != null
              ? '<span class="k4o">' + spr("mg:" + mi, 92) + "</span>"
              : "") +
              slb(esc(t("Moon age")), age != null ? age + " / 29" : "", 150) +
              (nf != null
                ? "<p>" +
                  esc(
                    nf === 0
                      ? t("Full moon tonight.")
                      : tf("Full moon in {n} days.", "Lua cheia em {n} dias.", {
                          n: nf,
                        })
                  ) +
                  "</p>"
                : "") +
              evL(ev)
          );
    const dh = s.tz === "dh",
      nt = s.tz === "ev" || s.tz === "ln";
    const wv = (c, y0, a, y1) => {
      let d = "M0 " + y0;
      for (let i = 0; i < 12; i++) d += " q43.5 " + (i % 2 ? a : -a) + " 87 0";
      return (
        '<svg class="' +
        c +
        '" viewBox="0 0 1044 168" preserveAspectRatio="none"><path d="' +
        d +
        " V" +
        y1 +
        ' H0 Z"/></svg>'
      );
    };
    const D1 = dig(String(s.day), "ld", 50),
      M1 = spr("ms:" + s.month, 50);
    return (
      '<div class="tl s21 date4' +
      (dh ? " dh" : nt ? " nt" : "") +
      (s.ax ? " ax4" : "") +
      '"' +
      tip(tp) +
      '><span class="dw4">' +
      sprW("dw:" + (dh ? "darkhour" : kind), 332) +
      "</span>" +
      wv("w4a", 52, 22, 168) +
      wv("w4b", 72, -20, 118) +
      '<i class="d4f"></i>' +
      '<div class="d4d"><div class="d4m" data-mw="' +
      (s.week ? 118 : 160) +
      '">' +
      (DFL.includes(L) ? D1 + M1 : M1 + D1) +
      "</div>" +
      (s.week
        ? '<div class="d4w' +
          (rd ? " rd" : "") +
          '"><i></i>' +
          spr("fw:" + s.week, 52) +
          "</div>"
        : "") +
      "</div>" +
      (s.tz
        ? '<div class="d4t"><span data-mw="166">' +
          spr("tz:" + s.tz, 22) +
          "</span></div>"
        : "") +
      (nf != null
        ? '<span class="d4l">' +
          spr("lim", 14) +
          '</span><span class="d4n">' +
          (nf === 0 ? spr("mw:full", 22) : dig(nf, "ld", 34)) +
          "</span>"
        : "") +
      (mi != null
        ? '<span class="d4o">' + spr("mg:" + mi, 133) + "</span>"
        : "") +
      "</div>"
    );
  }

  const h9 = (x) => lx(x).split("{h}").join(hero());
  const SEE = () => {
    if (S.fin) return "0105";
    const o = cOrd(S.month, S.day);
    return ["0100", "0101", "0102", "0103", "0104", "0105"][
      [
        [6, 9],
        [7, 22],
        [8, 9],
        [9, 1],
        [9, 3],
      ].filter((d) => o >= cOrd(...d)).length
    ];
  };
  const buK = (l) =>
    l.num === 0
      ? SEE()
      : l.num === 20
        ? "2100"
        : String(l.num + 1).padStart(2, "0") + "00";
  function tLink(l) {
    const jn = D.lj[l.num + ":" + l.rank],
      pf = D.lp[l.name],
      bu = "bu:" + buK(l),
      ro = lx(D.lr[l.num]),
      nm = g(l.name);
    return (
      '<div class="kl5">' +
      shd(6, 9) +
      '<i class="wt5"></i><span class="bu5">' +
      spr(bu, 252) +
      '</span><span class="bu5 s5">' +
      spr(bu, 252) +
      "</span>" +
      '<div class="pl5"><div class="ro5"><span data-mw="196">' +
      esc(ro) +
      '</span></div><div class="ac5"><span class="tg5">' +
      spr("ar", 10) +
      '</span><span class="an5">' +
      sprFit("pa:" + l.arcana, 20, 74) +
      '</span><span class="rk5">' +
      spr("rk", 9) +
      '</span><span class="rs5' +
      (l.lover ? " hr5" : "") +
      '">' +
      Array.from(
        { length: 10 },
        (_, i) =>
          '<i class="' +
          (i < l.rank ? "on" : "") +
          '" style="--i:' +
          i +
          '">' +
          spr(l.lover ? "hrt" : "stv", 11) +
          "</i>"
      ).join("") +
      '</span></div><span class="dg5">' +
      dig(l.rank, "bl", l.rank > 9 ? 35 : 50) +
      "</span></div>" +
      (jn ? '<p class="jn5">' + esc(h9(jn)) + "</p>" : "") +
      (pf || nm !== ro
        ? '<div class="nm5"><i></i><b data-mw="206">' +
          esc(nm) +
          "</b>" +
          (pf ? "<p>" + esc(h9(pf)) + "</p>" : "") +
          "</div>"
        : "") +
      "</div>"
    );
  }
  function wLinks() {
    const F = S.links.filter((l) => l.rank > 0),
      nn = F.length,
      maxed = F.filter((l) => l.rank >= 10).length,
      mx = Math.max(0, ...F.map((l) => l.rank)),
      one = F.filter((l) => l.rank === mx).length === 1 && mx < 10;
    const W = 508,
      H = 262;
    let best = { r: 1, c: 1, h: 150 };
    if (nn) {
      best = null;
      for (let r = 1; r <= 3; r++) {
        const c = Math.ceil(nn / r),
          h = Math.min(
            (H - (r - 1) * 12) / r,
            (W - (c - 1) * 8) / c / 0.709,
            170
          );
        if (!best || h > best.h + 0.5) best = { r, c, h };
      }
    }
    if (!nn)
      return (
        '<div class="tl s32 links bl e0"><i class="spl"></i><i class="sw"></i><span class="lt">' +
        spr("sl:title", 46) +
        '</span><span class="lb">0/22</span><div class="lfn">' +
        [-3, -2, -1, 0, 1, 2, 3]
          .map(
            (k) =>
              '<span style="--k:' +
              k +
              ";--m:" +
              Math.abs(k) +
              '">' +
              spr("tc:b", 170) +
              "</span>"
          )
          .join("") +
        "</div>" +
        ePl(t("No links formed yet."), 420) +
        "</div>"
      );
    const ch = Math.floor(best.h),
      cw = Math.round(ch * 0.709);
    const cards = F.map((l, i) => {
      const tp = tLink(l);
      return (
        '<div class="lc' +
        (one && l.rank === mx ? " top" : "") +
        (l.rank >= 10 ? " mx" : "") +
        '" style="--i:' +
        i +
        ";width:" +
        cw +
        "px;height:" +
        ch +
        'px"' +
        tip(tp) +
        '><span class="lci">' +
        spr("tc:" + l.num, ch) +
        '<i class="lsh"></i></span></div>'
      );
    }).join("");
    return (
      '<div class="tl s32 links bl"><i class="spl"></i><i class="sw"></i><span class="lt">' +
      spr("sl:title", 46) +
      '</span><span class="lb">' +
      nn +
      "/22 · MAX " +
      maxed +
      '</span><div class="lcs" style="grid-template-columns:repeat(' +
      best.c +
      "," +
      cw +
      'px)">' +
      cards +
      "</div>" +
      "</div>"
    );
  }
  let CM = null,
    CK = null;
  const evL = (ev) =>
    ev
      .map(
        (e) =>
          '<div class="k4v"><em>' +
          esc(evd(e)) +
          "</em><b>" +
          esc(evn(e)) +
          "</b></div>"
      )
      .join("");
  const mName = (m) =>
    new Intl.DateTimeFormat(LOC(), { month: "long", year: "numeric" }).format(
      new Date(m >= 4 ? 2009 : 2010, m - 1, 1)
    );
  const mOrd = (m) => (m >= 4 ? m - 4 : m + 8);
  function wCal() {
    if (CK !== K) {
      CK = K;
      CM = S.month;
    }
    const m = CM,
      yr = m >= 4 ? 2009 : 2010,
      len = new Date(yr, m, 0).getDate(),
      off = new Date(yr, m - 1, 1).getDay(),
      now = cOrd(S.month, S.day),
      cur = m === S.month;
    const rows = Math.ceil((off + len) / 7),
      X0 = 10,
      CW = (348 - 20) / 7,
      Y0 = 104,
      RH = Math.min(34, (348 - Y0 - 48) / rows);
    const pos = (d) => {
      const k = off + d - 1;
      return [X0 + (k % 7) * CW, Y0 + Math.floor(k / 7) * RH];
    };
    let cells = "",
      lines = "";
    for (let d = 1; d <= len; d++) {
      const [x, y] = pos(d),
        wd = (off + d - 1) % 7,
        ci = cInfo(m, d) || {},
        ev = cEvents(m, d),
        mk = moonKind(ci.age),
        today = cur && d === S.day,
        past = cOrd(m, d) < now;
      const red = wd === 0 || ci.red || ci.pub,
        sat = wd === 6 && !red,
        single = ev.filter((e) => e[0] === e[2] && e[1] === e[3]);
      const tp =
        !mk && !ev.length
          ? ""
          : kt(
              "kc4",
              (ci.age != null
                ? '<span class="k4o">' +
                  spr("mg:" + moonIdx(ci.age), 74) +
                  "</span>"
                : "") +
                slb(md(m, d), esc(wkName(WKS[wd])), 90) +
                (mk ? "<p>" + esc(t(...MOONN[mk])) + "</p>" : "") +
                evL(ev),
              3
            );
      cells +=
        '<span class="cc2' +
        (red ? " rd" : sat ? " sa" : "") +
        (past ? " ps" : "") +
        (today ? " td" : "") +
        (mk ? " m-" + mk : "") +
        '" style="--r:' +
        Math.floor((off + d - 1) / 7) +
        ";left:" +
        x.toFixed(1) +
        "px;top:" +
        y.toFixed(1) +
        "px;width:" +
        CW.toFixed(1) +
        "px;height:" +
        RH.toFixed(1) +
        'px"' +
        tip(tp) +
        ">" +
        (mk ? '<i class="cmk"></i>' : "") +
        (today
          ? '<i class="ctri"></i><em class="ctdl">' + t("TODAY") + "</em>"
          : "") +
        "<b>" +
        d +
        "</b>" +
        (single.length ? '<i class="cdot"></i>' : "") +
        "</span>";
    }
    (D.cev || [])
      .filter((e) => e[0] !== e[2] || e[1] !== e[3])
      .forEach((e) => {
        let a = e[0] === m ? e[1] : cOrd(e[0], e[1]) < cOrd(m, 1) ? 1 : 0,
          b = e[2] === m ? e[3] : cOrd(e[2], e[3]) > cOrd(m, len) ? len : 0;
        if (!a || !b || a > b) return;
        for (let d = a; d <= b;) {
          const k = off + d - 1,
            rowEnd = Math.min(b, d + (6 - (k % 7)));
          const [x1, y] = pos(d),
            [x2] = pos(rowEnd);
          lines +=
            '<i class="crg' +
            (cOrd(m, rowEnd) < now ? " ps" : "") +
            '" style="left:' +
            (x1 + CW * 0.5).toFixed(1) +
            "px;width:" +
            (x2 - x1).toFixed(1) +
            "px;top:" +
            (y + RH - 5).toFixed(1) +
            'px"' +
            "></i>";
          d = rowEnd + 1;
        }
      });
    const m0 = cOrd(m, 1),
      m1 = cOrd(m, len),
      from = cur ? now : m0,
      up = (D.cev || [])
        .filter((e) => cOrd(e[2], e[3]) >= from && cOrd(e[0], e[1]) <= m1)
        .sort(
          (p, q) =>
            Math.max(cOrd(p[0], p[1]), from) -
              Math.max(cOrd(q[0], q[1]), from) ||
            cOrd(p[0], p[1]) - cOrd(q[0], q[1])
        )[0];
    const pm = m === 1 ? 12 : m - 1,
      nm = m === 12 ? 1 : m + 1,
      hasP = mOrd(m) > 0,
      hasN = mOrd(m) < 11;
    const wh = (i) =>
      L === "en" || L === "pt-BR"
        ? t(
            ["SUN", "MON", "TUE", "WED", "THU", "FRI", "SAT"][i],
            ["DOM", "SEG", "TER", "QUA", "QUI", "SEX", "SÁB"][i]
          )
        : new Intl.DateTimeFormat(LOC(), { weekday: "short" })
            .format(new Date(2024, 0, 7 + i))
            .replace(".", "")
            .toUpperCase();
    return (
      '<div class="tl s22 cal cal2 bl' +
      (cur ? "" : " oth") +
      '"><i class="spl"></i><span class="cbig" aria-live="polite">' +
      m +
      "</span>" +
      (hasP
        ? '<button class="cpm" data-cm="-1" aria-label="' +
          esc(mName(pm)) +
          '">' +
          pm +
          "<i>‹</i></button>"
        : "") +
      (hasN
        ? '<button class="cnm" data-cm="1" aria-label="' +
          esc(mName(nm)) +
          '"><i>›</i>' +
          nm +
          "</button>"
        : "") +
      '<span class="ct">' +
      spr("c:title", 30) +
      "<em>" +
      yr +
      "</em></span>" +
      '<div class="ch2">' +
      WKS.map(
        (w, i) =>
          '<span class="' +
          (i === 0 ? "su" : i === 6 ? "sa" : "") +
          '">' +
          esc(wh(i)) +
          "</span>"
      ).join("") +
      "</div>" +
      lines +
      cells +
      (up
        ? '<div class="cnx"><span>' +
          esc(evd(up)) +
          '</span><b class="fit">' +
          esc(evn(up)) +
          "</b></div>"
        : "") +
      "</div>"
    );
  }
  function sprFit(k, h, mw, cls) {
    const s = SPK(k);
    if (!s) return "";
    return (s[3] * h) / s[4] > mw ? sprW(k, mw, cls) : spr(k, h, cls);
  }
  const SRN = D.srn;
  function wSocial() {
    const P = { Charm: [214, 130], Courage: [124, 228], Academics: [252, 246] };
    const cs = S.social
      .map((s, i) => {
        const [x, y] = P[s.name] || [174, 174],
          r = Math.round(52 + s.lv * 7),
          nm = g(s.name),
          mx = s.lv >= 6;
        if (S.ax)
          return (
            '<div class="vc n-' +
            s.name +
            '" style="left:' +
            (x - 82) +
            "px;top:" +
            (y - 82) +
            "px;width:164px;height:164px;--i:" +
            i +
            '"><i class="vrp"></i><i class="vrp v2"></i><span><i></i></span></div>'
          );
        const TH = {
            Academics: [0, 20, 55, 100, 155, 230],
            Charm: [0, 15, 30, 45, 70, 100],
            Courage: [0, 15, 30, 45, 60, 80],
          }[s.name],
          a = TH[s.lv - 1],
          z = TH[s.lv],
          nx =
            z != null
              ? rk({ name: s.name, lv: s.lv + 1, rank: SRN[s.name][s.lv] })
              : "";
        const tp = kt(
          "kv4",
          slb(spr("sb:" + s.name, 20) + esc(nm), dig(n(s.pts), "pn", 18), 170) +
            (z != null
              ? '<div class="k4u"><i style="width:' +
                Math.max(
                  4,
                  Math.min(100, ((s.pts - a) / (z - a)) * 100)
                ).toFixed(0) +
                '%"></i></div><p><em>' +
                esc(t("Next rank")) +
                "</em> <b>" +
                esc(nx) +
                "</b><u>+" +
                (z - s.pts) +
                "</u></p>"
              : ""),
          4
        );
        return (
          '<div class="vc n-' +
          s.name +
          (mx ? " mx" : "") +
          '" style="left:' +
          (x - r) +
          "px;top:" +
          (y - r) +
          "px;width:" +
          2 * r +
          "px;height:" +
          2 * r +
          "px;--i:" +
          i +
          '"' +
          tip(tp) +
          '><i class="vrp"></i><i class="vrp v2"></i><span><i></i></span></div>'
        );
      })
      .join("");
    const C = S.social.map((s) => P[s.name] || [174, 174]),
      cx = C.reduce((a, c) => a + c[0], 0) / C.length,
      cy = C.reduce((a, c) => a + c[1], 0) / C.length;
    const tri = C.map(
      (c) =>
        (cx + (c[0] - cx) * 0.3).toFixed(1) +
        "," +
        (cy + (c[1] - cy) * 0.3).toFixed(1)
    ).join(" ");
    const G = {
      Charm: [152, 55, 190, 0],
      Courage: [4, 160, 196, 1],
      Academics: [150, 232, 198, 0],
    };
    const lb = S.social
      .map((s, i) => {
        const mx = s.lv >= 6,
          [gx, gy, gw, rt] = G[s.name] || [10, 10, 180, 0],
          num = S.ax
            ? ""
            : '<span class="vnum">' + spr("sn:" + s.lv, 48) + "</span>",
          name = spr("sx:" + s.name, 30);
        const st =
          '<span class="vst">' +
          (mx ? '<i class="vmx">' + spr("sx:max", 9) + "</i>" : "") +
          name +
          "</span>";
        return (
          '<div class="vg g-' +
          s.name +
          (rt ? " rt" : "") +
          '" style="left:' +
          gx +
          "px;top:" +
          gy +
          "px;width:" +
          gw +
          "px;--i:" +
          i +
          '"><div class="vl" data-mw="' +
          gw +
          '">' +
          (rt ? st + num : num + st) +
          '</div><div class="vr">' +
          spr("sb:" + s.name, 22) +
          '<b class="fit">' +
          esc(S.ax ? lx(D.z.ab.so[s.name]) : rk(s)) +
          "</b></div></div>"
        );
      })
      .join("");
    return (
      '<div class="tl s22 soc soc2"><i class="vcw"></i><div class="vsea"><i></i><i class="s2"></i></div><i class="vln"></i>' +
      shd(14, 11) +
      '<span class="vtt"><small>' +
      esc(hero()) +
      "</small><span>" +
      (L === "en" ? spr("h:social", 22) : "") +
      spr("h:stats", 22) +
      '</span></span><div class="vw">' +
      cs +
      '</div><svg class="vtri" width="352" height="352"><polygon points="' +
      tri +
      '"/></svg>' +
      lb +
      "</div>"
    );
  }
  const NS = 20,
    IX8 = {},
    PQ8 = {},
    IM8 = {},
    TN8 = {};
  let EM8 = 0,
    RF8 = 0,
    TO8 = null,
    FK8 = -1;
  const LP8 = {
    en: 1660,
    ja: 1609,
    ko: 1609,
    zh: 1609,
    de: 1593,
    es: 1593,
    fr: 1593,
    it: 1593,
    pl: 1593,
    "pt-BR": 1593,
    ru: 1593,
    tr: 1593,
  };
  const DSL = () => !["en", "ja", "ko", "zh"].includes(L);
  const placeName = (s) => (D.sv.pl[L] || {})[s.p] || s.p || "";
  const sl8 = (k) => (EM8 ? null : D.sv.sv[K][k + 1]);
  const FT8 = () =>
    L === "ja"
      ? '"Yu Gothic UI","Yu Gothic","Meiryo"'
      : L === "ko"
        ? '"Malgun Gothic"'
        : L === "zh"
          ? '"Microsoft YaHei"'
          : '"Segoe UI"';
  const fn8 = (z, i) =>
    (i ? "italic " : "") + "500 " + z + "px Amr," + FT8() + ",sans-serif";
  function im8(a) {
    if (!IM8[a]) {
      const m = (IM8[a] = new Image());
      m.onload = () => dr8();
      m.src = asset(D.sv.at[a][0]);
    }
    return IM8[a];
  }
  function sp8(k) {
    const a = D.sv.at.c[1][k] ? "c" : D.sv.at.a[1][k] ? "a" : L,
      m = im8(a);
    return m.complete && m.naturalWidth ? [m, D.sv.at[a][1][k], a] : null;
  }
  function tn8(k, c) {
    const r = sp8(k);
    if (!r) return null;
    const id = r[2] + k + c;
    if (!TN8[id]) {
      const [x, y, w, h] = r[1],
        o = document.createElement("canvas");
      o.width = w;
      o.height = h;
      const g = o.getContext("2d");
      g.drawImage(r[0], x, y, w, h, 0, 0, w, h);
      if (c) {
        g.globalCompositeOperation = "source-in";
        g.fillStyle = c;
        g.fillRect(0, 0, w, h);
      }
      TN8[id] = o;
    }
    return TN8[id];
  }
  function im(x, k, c, a, b, s, al) {
    const o = tn8(k, c);
    if (!o) return 0;
    s = s || 1;
    const w = o.width * s,
      h = o.height * s;
    x.drawImage(
      o,
      al === "c" ? a - w / 2 : al === "r" ? a - w : a,
      al === "c" ? b - h / 2 : b,
      w,
      h
    );
    return w;
  }
  function tx8(x, s, c, a, b, z, mw, it) {
    x.font = fn8(z, it);
    if ("letterSpacing" in x)
      x.letterSpacing =
        (/[\u3000-\u9fff\uac00-\ud7af]/.test(s) ? 0 : z * 0.035).toFixed(2) +
        "px";
    x.fillStyle = c;
    const w = x.measureText(s).width;
    x.save();
    x.translate(a, b);
    if (w > mw) x.scale(mw / w, 1);
    x.fillText(s, 0, 0);
    x.restore();
  }
  function dt8(x, s, cx, cy, z, c) {
    const q = String(s.d).split(""),
      W = 42,
      o = [];
    let p = 0;
    if (DSL()) {
      q.forEach((v) => {
        o.push([60 + +v, p]);
        p += v === "1" ? 37 : 46;
      });
      o.push([40 + s.m, p + 2]);
      p += s.m > 9 || (L !== "it" && L !== "pt-BR") ? 126 : 88;
    } else {
      const pad = s.m > 9 ? 22 : 46;
      o.push([40 + s.m, -pad]);
      p = 130 - pad + 4;
      q.forEach((v) => {
        o.push([60 + +v, p]);
        p += v === "1" ? 37 : 46;
      });
    }
    p += 4;
    o.forEach(([k, u]) => im(x, k, c, cx + (u - p / 2) * z, cy - 36 * z, z));
  }
  function pt8(x, s, r, y, z, c, o) {
    const h = Math.floor(s / 3600),
      m = String(Math.floor((s % 3600) / 60)).padStart(2, "0");
    let p = r;
    [...(h + ":" + m)].reverse().forEach((v) => {
      if (v === ":") {
        p -= 13 * z;
        x.fillStyle = c;
        x.fillRect(p + 3 * z, y + 15 * z, 7 * z, 7 * z);
        x.fillRect(p + 3 * z, y + 27 * z, 7 * z, 7 * z);
      } else {
        p -= 27 * z;
        im(x, 10 + +v, c, p - 1, y, z);
      }
    });
    if (h < 100) {
      p -= 27 * z;
      im(x, 10, o, p - 1, y, z);
    }
    return p;
  }
  function lv8(x, s, a, y, z, c, tc, mw) {
    const w = im(x, 30, c, a, y + 4 * z, z),
      o = tn8(30, c),
      lw = o ? o.width : 40;
    let p = a + Math.min(lw, 52) * z;
    [...String(s.lv)].forEach((v) => {
      im(x, 20 + +v, c, p, y, z);
      p += (v === "1" ? 20 : 24) * z;
    });
    tx8(x, s.n, tc, p + 22 * z, y + 31 * z, 39 * z, mw - (p + 22 * z - a), 1);
  }
  const GD8 = (x, s, G) => {
    if (!s.g) return;
    if (s.x) {
      im(x, "x154", null, 254, -1);
      return;
    }
    x.save();
    x.beginPath();
    x.rect(0, 0, G.rw, 120);
    x.clip();
    im(x, "x139", "#535353", 0, -2);
    im(x, "x140", "#535353", 510, -2);
    im(x, "x141", "#535353", 942, -2);
    x.restore();
  };
  const GF8 = (x, s, G) => {
    if (!s.g) return;
    if (s.x) {
      im(x, "x151", null, 0, 0);
      return;
    }
    const m = tn8("xsk", "#e0e0e0");
    if (!m) return;
    const n = RM8() ? 0 : performance.now() / 1e3;
    x.save();
    x.beginPath();
    x.moveTo(722, 0);
    x.lineTo(G.sw, 0);
    x.lineTo(G.sw, 170);
    x.lineTo(462, 170);
    x.closePath();
    x.clip();
    [
      [690, 150, 300, 0.03],
      [985, 24, 270, 0.1],
      [1290, 96, 340, 0.05],
    ].forEach(([a, b, z, v], i) => {
      x.save();
      x.translate(a, b);
      x.rotate(i * 0.7 + n * v);
      x.drawImage(m, -z / 2, -z / 2, z, z);
      x.restore();
    });
    x.restore();
  };
  const RM8 = () => matchMedia("(prefers-reduced-motion:reduce)").matches;
  let AF8 = 0;
  function af8() {
    if (AF8) return;
    AF8 = setTimeout(() => {
      AF8 = 0;
      if (page.signal.aborted) return;
      const o = PQ8[K],
        s = o && o.p >= 0 && sl8(o.p);
      if (!s || !s.g || s.x || RM8() || document.hidden) return;
      if (!TO8) {
        const c = page.query("#pf .sv8:not(.e8) .cv8");
        if (!c) return;
        dr8();
      } else af8();
    }, 84);
  }
  function mn8(x, s, cx, cy, z) {
    im(x, 100, "#eae600", cx, cy, z, "c");
    im(x, 70 + s.a, "#060606", cx, cy, z, "c");
  }
  function nb8(x, k, c) {
    const q = String(k + 1),
      z = q.length > 1 ? 0.66 : 0.82;
    [...q].forEach((v, i) =>
      im(x, 10 + +v, c, (q.length > 1 ? 6 : 16) + i * 19, 3, z)
    );
  }
  const LY8 = () => ({ x0: 198, rw: 1400, sx: 138, sw: 1400, bw: 738 });
  function rowA(x, k, G, pk) {
    const s = sl8(k),
      Z = pk ? "#d8045a" : "#2b3170",
      B = pk ? "#ff9fc9" : "#7ab0ff",
      N = pk ? "#fd005b" : "#1d1f5c";
    x.fillStyle = N;
    x.fillRect(0, 0, G.rw, 120);
    if (s) GD8(x, s, G);
    im(x, 8, B, 0, 0);
    nb8(x, k, N);
    if (!s) {
      im(x, 2, B, 62, 22);
      return;
    }
    if (s.c) {
      im(x, 1, B, 68, 22);
      const c = tn8(1, B),
        a = 68 + (c ? c.width : 600) * 0.98 + 30;
      {
        lv8(x, s, Math.max(a, 760), 42, 0.9, B, B, 1110 - Math.max(a, 760));
        pt8(x, s.s, 1372, 42, 0.95, B, Z);
      }
      return;
    }
    dt8(x, s, s.m > 9 || s.d > 9 ? 149 : 133, 62, 0.8, B);
    im(x, 38, B, 277, 64, 0.68, "c");
    im(x, 31 + s.w, N, 277, 56, 0.54, "c");
    im(x, s.z, B, 381, 62, 0.94, "c");
    if (!s.x) im(x, 70 + s.a, B, 488, 61, 0.6, "c");
    tx8(x, placeName(s), B, 584, 71, 41, 480);
    lv8(x, { lv: s.lv, n: "" }, 1080, 45, 1, B, B, 130);
    pt8(x, s.s, 1369, 45, 1.04, B, Z);
  }
  function rowB(x, k, G, al) {
    const s = sl8(k),
      W = "#ffffff",
      U = "#055bff";
    x.save();
    x.globalAlpha = al;
    if (!s) {
      im(x, 2, W, 128, 45);
      x.restore();
      return;
    }
    if (s.c) {
      im(x, 3, null, 0, 0);
      {
        lv8(x, s, 690, 113, 1, "#060606", "#060606", 405);
        const p = pt8(x, s.s, 1378, 113, 1, "#060606", "#999");
        im(x, 7, "#a8a8a8", p - 10, 122, 0.86, "r");
      }
      x.restore();
      return;
    }
    if (s.g) {
      GF8(x, s, G);
      af8();
    }
    if (s.x) {
      dt8(x, s, 186, 81, 1, W);
      im(x, 38, W, 340, 86, 1, "c");
      im(x, 31 + s.w, U, 340, 73, 0.8, "c");
      im(x, s.z, W, 439, 82, 1, "c");
    } else {
      dt8(x, s, 178, 81, 1, W);
      im(x, 38, W, 336, 86, 1, "c");
      im(x, 31 + s.w, U, 336, 73, 0.8, "c");
      im(x, s.z, W, 435, 82, 1, "c");
      mn8(x, s, 548, 83, 1);
    }
    x.fillStyle = "#060606";
    x.fillRect(626, 31, G.bw, 50);
    tx8(x, placeName(s), W, 643, 69, 38, G.bw - 34);
    im(x, s.x && s.df > 3 ? "x125" : 121 + s.df, null, G.sw - 156, 77);
    lv8(x, s, 644, 97, 1, "#060606", "#060606", G.bw - 200 + -90);
    {
      const p = pt8(x, s.s, 1378, 95, 1, "#060606", "#999");
      im(x, 7, "#a8a8a8", p - 10, 101, 0.96, "r");
    }
    x.restore();
  }
  const vis8 = () => 6;
  function dr8(z) {
    const a = page.query("#pf .sv8:not(.e8) .cv8"),
      b = !z && page.query("#pf .e8 .cv8");
    if (a && PQ8[K]) pn8(a, PQ8[K]);
    if (b) {
      EM8 = 1;
      try {
        pn8(b, { p: -1, s: 0 });
      } finally {
        EM8 = 0;
      }
    }
  }
  function pn8(c, o) {
    const H = 944,
      Wd = 1920,
      z = 0.36875 * Math.min(2, Math.max(1, devicePixelRatio || 1)),
      w = Math.round(Wd * z),
      hh = Math.round(H * z);
    if (c.width !== w || c.height !== hh) {
      c.width = w;
      c.height = hh;
    }
    const x = c.getContext("2d");
    x.setTransform(z, 0, 0, z, 0, 0);
    x.clearRect(0, 0, Wd, H);
    x.imageSmoothingQuality = "high";
    x.textBaseline = "alphabetic";
    const P = Math.round(o.p),
      S = Math.max(0, Math.min(NS - vis8(), Math.round(o.s))),
      g = o.g == null ? P : o.g,
      G = LY8(),
      y0 = 144,
      Y = y0 + (P - S) * 130 - 25,
      R = y0 + (g - S) * 130 - 35;
    const rows = (pk) => {
      for (let k = Math.max(0, S - 1); k < Math.min(NS, S + vis8()); k++) {
        const y = y0 + (k - S) * 130;
        if (k === P || y < 100 || y > H) continue;
        x.save();
        x.translate(G.x0, y);
        rowA(x, k, G, pk);
        x.restore();
      }
    };
    rows(0);
    if (P < 0) return;
    x.save();
    x.beginPath();
    x.rect(G.sx + 10, R, G.sw, 170);
    x.clip();
    x.fillStyle = "#fd005b";
    x.fillRect(G.sx + 10, R, G.sw, 170);
    if (g !== P) rows(1);
    x.restore();
    x.save();
    x.translate(G.sx, Y);
    x.fillStyle = "#ffffff";
    x.fillRect(0, 0, G.sw, 170);
    x.fillStyle = "#055bff";
    x.beginPath();
    x.moveTo(0, 0);
    x.lineTo(722, 0);
    x.lineTo(462, 170);
    x.lineTo(0, 170);
    x.fill();
    x.beginPath();
    x.rect(0, 0, G.sw, 170);
    x.clip();
    rowB(x, P, G, 1);
    im(x, 8, "#ffffff", 0, 0);
    nb8(x, P, "#055bff");
    x.restore();
  }
  function sy8() {
    const e = page.query("#pf .sv8");
    if (e) {
      const i = IX8[K];
      e.setAttribute("aria-valuenow", i + 1);
      e.setAttribute("aria-valuetext", ar8(i));
      e.querySelector(".tk8").style.setProperty(
        "--i8",
        PQ8[K].s / (NS - vis8())
      );
    }
  }
  function scr8(s) {
    s = Math.max(0, Math.min(NS - vis8(), s));
    const o = PQ8[K];
    if (s === o.s) return;
    TO8 = null;
    FK8 = -1;
    PQ8[K] = { p: -1, s };
    sy8();
    dr8();
  }
  function foc8(i, f) {
    const o = PQ8[K];
    if (!o || (i === o.p && !f)) return;
    FK8 = i;
    const g = o.g == null ? o.p : o.g;
    if (i >= 0 && i !== IX8[K]) {
      IX8[K] = i;
      sy8();
    }
    if (
      i < 0 ||
      o.p < 0 ||
      g === i ||
      matchMedia("(prefers-reduced-motion:reduce)").matches
    ) {
      TO8 = null;
      PQ8[K] = { p: i, s: o.s };
      dr8();
      return;
    }
    PQ8[K] = { p: i, s: o.s, g };
    TO8 = { k: K, g0: g, g1: i, t: performance.now(), d: 140 };
    dr8(1);
    if (!RF8) RF8 = requestAnimationFrame(st8);
  }
  function go8(i) {
    i = Math.max(0, Math.min(NS - 1, i));
    const v = vis8(),
      o = PQ8[K];
    let s = o.s;
    if (i - s > v - 2) s = i - v + 2;
    if (i - s < 1) s = i - 1;
    s = Math.max(0, Math.min(NS - v, s));
    const f = s !== o.s;
    if (f)
      PQ8[K] = {
        p: o.p,
        s,
        g: o.p < 0 ? null : (o.g == null ? o.p : o.g) - o.s + s,
      };
    foc8(i, f);
    sy8();
  }
  function st8(n) {
    RF8 = 0;
    const o = TO8;
    if (!o || o.k !== K) return;
    const f = Math.max(0, Math.min(1, (n - o.t) / o.d)),
      q = PQ8[K];
    q.g = f < 1 ? o.g0 + (o.g1 - o.g0) * (1 - Math.pow(1 - f, 3)) : null;
    dr8(1);
    if (f < 1) RF8 = requestAnimationFrame(st8);
    else {
      TO8 = null;
      dr8();
    }
  }
  function hit8(e) {
    const c = page.query("#pf .cv8");
    if (!c) return -1;
    const r = c.getBoundingClientRect(),
      x = ((e.clientX - r.left) / r.width) * 1920,
      y = ((e.clientY - r.top) / r.height) * 944,
      G = LY8(),
      { p, s } = PQ8[K],
      Y = 119 + (p - s) * 130;
    if (p >= 0 && x >= G.sx && x <= G.sx + G.sw && y >= Y && y <= Y + 170)
      return p;
    if (x < G.x0 || x > G.x0 + G.rw || y < 104) return -1;
    const k = Math.floor((y - 144) / 130 + s);
    return k >= s && k < NS && k < s + vis8() ? k : -1;
  }
  function ar8(i) {
    const s = sl8(i),
      n = t("Slot") + " " + (i + 1) + ": ";
    if (!s) return n + t("Empty");
    return (
      n +
      md(s.m, s.d) +
      ", " +
      (s.c ? t("Clear data") : placeName(s)) +
      ", " +
      lvT() +
      " " +
      s.lv +
      ", " +
      s.n +
      ", " +
      t("Play time") +
      " " +
      pt2(s.s)
    );
  }
  function sv8(em) {
    if (!em && IX8[K] == null) {
      let b = 0;
      for (let i = 0; i < NS; i++)
        if (sl8(i) && (!sl8(b) || sl8(i).s > sl8(b).s)) b = i;
      IX8[K] = b;
    }
    if (!em) {
      const i = IX8[K],
        s = Math.max(0, Math.min(NS - vis8(), i - 1));
      const o = PQ8[K];
      TO8 = null;
      FK8 = -1;
      PQ8[K] = { p: -1, s: o ? Math.min(NS - vis8(), o.s) : s };
    }
    const k = L === "ko" || L === "zh" ? "ja" : L,
      i = em ? 0 : IX8[K],
      d = D.sv.ld[k];
    return (
      (em
        ? '<div class="tl sv8 e8" role="img" aria-label="' +
          esc(t("No saves yet.")) +
          '">'
        : '<div class="tl sv8' +
          (D.saves[K].ax ? " ax8" : "") +
          '" tabindex="0" role="slider" aria-orientation="vertical" aria-valuemin="1" aria-valuemax="' +
          NS +
          '" aria-valuenow="' +
          (i + 1) +
          '" aria-valuetext="' +
          esc(ar8(i)) +
          '" aria-label="' +
          esc(t("Saves")) +
          '">') +
      '<div class="ld8"><svg class="bs8" viewBox="0 0 1920 1200"><path fill="#fff" d="M0 0H1920V585L0 21Z"/><path fill="#030d68" d="M1520 0H1920V117Z"/><g class="lg8" fill-rule="evenodd"><path transform="translate(1362 224) rotate(16.5)" fill="#d8d7da" d="' +
      d +
      '"/><path transform="translate(1362 180) rotate(16.5)" fill="none" stroke="#d2d2d2" stroke-width="7" d="' +
      d +
      '"/></g></svg><span class="tr8"><i class="tk8" style="--i8:' +
      (em ? 0 : PQ8[K].s / (NS - vis8())) +
      '"></i></span></div><canvas class="cv8"></canvas><span class="pm8">' +
      pm8() +
      "</span>" +
      (em
        ? ePl(t("No saves yet."), 520)
        : '<button class="ab8 up" data-v8="-1" tabindex="-1" aria-label="' +
          esc(t("Previous")) +
          '"></button><button class="ab8 dn" data-v8="1" tabindex="-1" aria-label="' +
          esc(t("Next")) +
          '"></button>') +
      "</div>"
    );
  }
  function pm8() {
    const [u, q] = D.sv.at[L],
      r = q[129],
      m = asset(u);
    return (
      '<i style="left:' +
      (LP8[L] > 1605 ? LP8[L] - 10 : 1600) +
      "px;transform:scale(" +
      (LP8[L] > 1605 ? 1 : 0.95) +
      ");width:" +
      r[2] +
      "px;height:" +
      r[3] +
      "px;background:url(" +
      m +
      ") -" +
      r[0] +
      "px -" +
      r[1] +
      'px"></i>'
    );
  }
  page.onResize(() => dr8());
  page.listen("click", (e) => {
    const c = e.target.closest(".sv8:not(.e8)");
    if (!c) return;
    const b = e.target.closest("[data-v8]");
    if (b) {
      scr8(PQ8[K].s + 3 * b.dataset.v8);
      return;
    }
    const h = hit8(e);
    if (h >= 0) foc8(h);
  });
  page.listen("keydown", (e) => {
    const c = e.target.closest(".sv8:not(.e8)");
    if (!c) return;
    const v = { ArrowDown: 1, ArrowUp: -1 }[e.key];
    if (v) {
      e.preventDefault();
      go8(FK8 < 0 ? IX8[K] : IX8[K] + v);
    } else if (e.key === "Home" || e.key === "End") {
      e.preventDefault();
      go8(e.key === "Home" ? 0 : NS - 1);
    }
  });
  const RI = {},
    RT = {},
    VR = 6,
    RH = 25;
  let FK6 = -1;
  const ELZ = () =>
    ({ ja: "エリザベス", ko: "엘리자베스", ru: "Элизабет", zh: "伊莉莎白" })[
      L
    ] || "Elizabeth";
  const zS = () => D.z.s[K],
    zQ = () => (S.ax ? D.z.qx : D.z.q);
  const rqL = () => {
    const l = zS().l;
    return [
      ...l.filter((x) => x[1] !== "c").sort((a, b) => b[0] - a[0]),
      ...l.filter((x) => x[1] === "c").sort((a, b) => b[0] - a[0]),
    ];
  };
  const svgP = (p, x) => "<path " + (x || "") + ' d="' + p[2] + '"/>';
  const stN = (s) => (s === "c" ? t("Done") : t("In progress"));
  function tReq(q, s) {
    const bf =
      '<span class="bf6">' +
      [0, 1, 2, 3, 4]
        .map((i) => spr("bf:" + (i < q.d ? "c" : "w"), 15, i < q.d ? "" : "o"))
        .join("") +
      "</span>";
    const rw =
      typeof q.r === "number"
        ? "¥" + n(q.r)
        : q.r
          ? esc(lx(q.r[2])) + (q.r[1] > 1 ? " ×" + q.r[1] : "")
          : "";
    return kt(
      "kq6",
      slb('<span class="q6t">' + spr("qx:task", 19) + "</span>", bf, 130) +
        "<p>" +
        esc(lx(q.k)) +
        "</p>" +
        (rw
          ? '<div class="rw6">' +
            sprFit("rw:" + L, 30, 84) +
            "<b>" +
            rw +
            "</b>" +
            (s === "c" ? sprFit("qx:earn", 30, 78, "er6") : "") +
            "</div>"
          : "") +
        (q.e
          ? '<div class="dl6">' +
            sprFit("qx:dl", 11, 92) +
            "<b>" +
            md(q.e[0], q.e[1]) +
            "</b></div>"
          : "")
    );
  }
  function talk6(q) {
    return '<p data-mh="' + 68 + '">' + esc(q) + "</p>";
  }
  function row6(x, i, c) {
    const q = zQ()[x[0]];
    return (
      '<button class="r6 ' +
      x[1] +
      '" role="option" tabindex="-1" aria-selected="' +
      (i === c) +
      '" data-r6="' +
      i +
      '" aria-label="' +
      esc(x[0] + ". " + lx(q.t) + ", " + stN(x[1])) +
      '"' +
      tip(tReq(q, x[1])).replace(' tabindex="0"', "") +
      '><span class="n6">' +
      [...String(x[0])].map((c) => spr("qd:" + c, 17)).join("") +
      '</span><b><span data-mw="' +
      292 +
      '">' +
      esc(lx(q.t)) +
      '</span></b><span class="d6">' +
      (q.e ? md(q.e[0], q.e[1]) : "<i></i>") +
      '</span><span class="p6">' +
      sprFit("qx:" + x[1], 13, 68) +
      "</span></button>"
    );
  }
  function wReq(em) {
    const Q = zS(),
      E = em || !Q.l.length,
      l = E ? [] : rqL(),
      N = l.length;
    if (!E && RI[K] == null) {
      RI[K] = 0;
      RT[K] = 0;
    }
    if (!em) FK6 = -1;
    const c = E ? 0 : RI[K],
      w = D.z.rq[L],
      z = Math.min(0.27, 206 / w[0], 42 / w[1]);
    return (
      '<div class="tl s42 req6' +
      (E ? " e6" : "") +
      '"' +
      (E
        ? ' role="img" aria-label="' + esc(t("No requests yet.")) + '"'
        : ' tabindex="0" role="listbox" aria-label="' +
          esc(ELZ() + ", " + t("Requests") + ", " + Q.c + "/" + Q.t) +
          '"') +
      ">" +
      '<svg class="bd6" viewBox="0 0 708 348" aria-hidden="true"><defs><clipPath id="cw6' +
      (em ? "e" : "") +
      '"><path d="M138 30L320 0H540L166 62Z"/></clipPath><clipPath id="cp6' +
      (em ? "e" : "") +
      '"><path d="M166 62L540 0H648L764 560H288Z"/></clipPath></defs>' +
      '<path d="M130 31L317 0H540L166 62L288 560H274L116 58Z" fill="#fff"/><path d="M648 0H676L792 560H764Z" fill="#0a12a0" opacity=".75"/><path d="M166 62L540 0H648L764 560H288Z" fill="#14186c"/>' +
      '<g clip-path="url(#cp6' +
      (em ? "e" : "") +
      ')"><g transform="translate(182 -76) rotate(-9.4) scale(.42)" fill="#0a0c46">' +
      svgP(D.z.grid) +
      "</g></g>" +
      ["w", "p"]
        .map(
          (k) =>
            '<g clip-path="url(#c' +
            k +
            "6" +
            (em ? "e" : "") +
            ')"><g transform="translate(' +
            174 +
            " " +
            (68 - w[1] * z).toFixed(1) +
            ") rotate(-9.4) scale(" +
            z.toFixed(3) +
            ')" fill="' +
            (k === "w" ? "#b3b4ba" : "#0d1058") +
            '">' +
            svgP(w) +
            "</g></g>"
        )
        .join("") +
      "</svg>" +
      '<div class="ez6" aria-hidden="true">' +
      spr("el:b", 232, "eb6") +
      spr("el:h", 232, "eh6") +
      spr("el:c", 232, "ec6") +
      "</div>" +
      (E
        ? ePl(t("No requests yet."), 330)
        : '<div class="ct6"' +
          tip("") +
          "><b>" +
          [...String(Q.c)].map((c) => spr("qd:" + c, 27)).join("") +
          "</b><i></i><span>" +
          [...String(Q.t)].map((c) => spr("qd:" + c, 17)).join("") +
          "</span></div>" +
          '<div class="hd6" aria-hidden="true"><span>' +
          sprFit("qx:no", 10, 32) +
          "</span><span>" +
          sprFit("qx:quest", 12, 120) +
          "</span><span>" +
          sprFit("qx:dl", 10.5, 66) +
          "</span><span>" +
          sprFit("qx:st", 10.5, 74) +
          "</span></div>" +
          '<div class="vw6"><div class="ls6" style="transform:translateY(' +
          -RT[K] * RH +
          'px)">' +
          l.map((x, i) => row6(x, i, c)).join("") +
          "</div></div>" +
          (N > VR
            ? '<span class="sb6"><i style="height:' +
              Math.max(16, (VR / N) * VR * RH).toFixed(1) +
              "px;top:" +
              sbT(N) +
              'px"></i></span><button class="ar6 up" data-a6="-1" tabindex="-1" aria-label="' +
              esc(t("Previous")) +
              '"></button><button class="ar6 dn" data-a6="1" tabindex="-1" aria-label="' +
              esc(t("Next")) +
              '"></button>'
            : "") +
          '<div class="tb6"><i class="tk6"></i><div class="nm6"><b data-mw="66">' +
          ELZ() +
          '</b></div><div class="tx6" aria-live="polite">' +
          talk6(lx(zQ()[l[c][0]].h)) +
          '</div><i class="nx6"></i></div>') +
      "</div>"
    );
  }
  const sbT = (N) => {
    const h = VR * RH,
      b = Math.max(16, (VR / N) * h);
    return (((h - b) * RT[K]) / Math.max(1, N - VR)).toFixed(1);
  };
  function scr6(s) {
    const e = page.query("#pf .req6"),
      N = rqL().length;
    if (!e || !N) return;
    s = Math.max(0, Math.min(Math.max(0, N - VR), s));
    if (s === RT[K]) return;
    RT[K] = s;
    e.querySelector(".ls6").style.transform = "translateY(" + -s * RH + "px)";
    const b = e.querySelector(".sb6 i");
    if (b) b.style.top = sbT(N) + "px";
  }
  function foc6(i) {
    FK6 = i;
    const e = page.query("#pf .req6");
    if (e)
      e.querySelectorAll(".r6").forEach((r, k) =>
        r.classList.toggle("on", k === i)
      );
  }
  function go6(i, k) {
    const e = page.query("#pf .req6"),
      l = rqL(),
      N = l.length;
    if (!e || !N) return;
    i = Math.max(0, Math.min(N - 1, i));
    if (k) {
      const s = RT[K];
      scr6(i > s + VR - 1 ? i - VR + 1 : Math.min(i, s));
      foc6(i);
    }
    if (i === RI[K]) return;
    RI[K] = i;
    e.querySelectorAll(".r6").forEach((r, k) =>
      r.setAttribute("aria-selected", k === i)
    );
    const x = e.querySelector(".tx6");
    x.innerHTML = talk6(lx(zQ()[l[i][0]].h));
    fitAll();
  }
  page.listen("click", (e) => {
    const a = e.target.closest("#pf [data-a6]");
    if (a) {
      scr6(RT[K] + 3 * a.dataset.a6);
      return;
    }
    const r = e.target.closest("#pf [data-r6]");
    if (r) {
      go6(+r.dataset.r6);
      foc6(+r.dataset.r6);
    }
  });
  page.listen("keydown", (e) => {
    const c = e.target.closest("#pf .req6:not(.e6)");
    if (!c) return;
    const v = { ArrowDown: 1, ArrowUp: -1, PageDown: VR, PageUp: -VR }[e.key];
    if (v) {
      e.preventDefault();
      go6(FK6 < 0 ? RI[K] : RI[K] + v, 1);
    } else if (e.key === "Home" || e.key === "End") {
      e.preventDefault();
      go6(e.key === "Home" ? 0 : rqL().length - 1, 1);
    }
  });

  const TBK = [1, 23, 70, 119, 173, 227];
  const tBlk = (f) => {
    let b = 0;
    TBK.forEach((x, i) => {
      if (f >= x) b = i + 1;
    });
    return b;
  };
  const TR7 = [
    ["Highest floor", "Andar mais alto"],
    ["Shadows defeated", "Sombras derrotadas"],
    ["All-Out Attacks", "Ataques Totais"],
    ["Advantage battles", "Batalhas com vantagem"],
    ["Treasure chests", "Baús abertos"],
    ["Major Arcana cards", "Cartas de Arcanos Maiores"],
    ["Personas fused", "Personas fundidas"],
  ];
  const TNM = () =>
    ({ ja: "タルタロス", ko: "타르타로스", zh: "塔尔塔罗斯", ru: "Тартар" })[
      L
    ] || "Tartarus";
  const TWY = [1181, 1150, 922, 690, 480, 250, 0];
  const DUP = () => ["es", "it", "pt-BR"];
  const ABC = [
    ["#1f7f96", "#0b2f52"],
    ["#7a2f9e", "#33104f"],
    ["#a8842f", "#5a2314"],
    ["#28407e", "#0e1638"],
    ["#2f7a86", "#142a4a"],
    ["#8e2436", "#33091c"],
    ["#c9a75a", "#6b4a24"],
    ["#b98a3a", "#4a2316"],
    ["#a33a2a", "#2a0d18"],
  ];
  const abA = (f) => {
    const Z = D.z.ab,
      i = Math.max(
        0,
        Z.ab.findIndex((a) => f >= a[0] && f <= a[1])
      ),
      d = Z.dt.find((a) => a[2] > 0 && f >= a[0] && f <= a[1]);
    return {
      i,
      nm: lx(Z.ab[i][2]).replace(/^.+[ \u3000](?=[^ \u3000]+$)/, (m) =>
        ["ja", "ko", "zh"].includes(L) ? "" : m
      ),
      b: i > 6 ? 0 : f - Z.ab[i][0] + 1,
      m: d ? d[2] : 5,
    };
  };
  function tarText(r) {
    if (!r.some((v) => v > 0)) return t("Not explored yet.");
    const A = S.ax ? abA(r[0]) : null,
      floor = A
        ? [t("Deepest floor") + " " + A.nm + (A.b ? " B" + A.b : "")]
        : [],
      rows = r.map((v, i) => [v, i]).filter((x) => x[0] > 0 && (!A || x[1]));
    return [...floor, ...rows.map((x) => t(...TR7[x[1]]) + " " + n(x[0]))].join(
      ", "
    );
  }
  function wAby(em) {
    const r = em ? [] : zS().r,
      E = !r.some((v) => v > 0),
      A = E ? { i: 0, m: 1 } : abA(r[0]),
      W = D.z.ab.tw[L] || D.z.ab.tw.en,
      rows = r.map((v, i) => [v, i]).filter((x) => x[0] > 0 && x[1]),
      z = 0.4,
      C = ABC[A.i];
    return (
      '<div class="tl s42 tar7 ab7' +
      (E ? " e7" : "") +
      '" style="--a1:' +
      C[0] +
      ";--a2:" +
      C[1] +
      '" role="img" aria-label="' +
      esc(t("Abyss of Time") + ": " + tarText(r)) +
      '">' +
      '<i class="ca7"></i><svg class="dg7" viewBox="0 0 708 348" preserveAspectRatio="none" aria-hidden="true"><path d="M336 0H756L545 348H125Z"/></svg>' +
      '<svg class="wd7" width="' +
      W[0] +
      '" height="' +
      W[1] +
      '" viewBox="0 0 ' +
      W[0] +
      " " +
      W[1] +
      '" aria-hidden="true"><path d="' +
      W[2] +
      '"/></svg>' +
      (E
        ? ""
        : '<div class="mp7">' +
          spr("mp:" + A.m, 216) +
          '<i class="mk7 st7"></i>' +
          spr("mi:dwn", 12, "mk7 dw7") +
          spr("mi:arw", 17, "mk7 aw7") +
          "</div>") +
      (E
        ? ""
        : '<div class="pa7"><i></i>' +
          rows
            .map(
              (x) =>
                '<div class="rw7"><span data-mw="150">' +
                esc(t(...TR7[x[1]])) +
                "</span><b>" +
                [...String(x[0])].map((c) => spr("mb:" + c, 19)).join("") +
                "</b></div>"
            )
            .join("") +
          "</div>") +
      spr("mi:pin", 78, "pi7") +
      '<div class="ti7"><b data-mw="250">' +
      esc(t("Abyss of Time")) +
      "</b></div>" +
      (E
        ? ePl(t("Not explored yet."), 420)
        : '<div class="ba7"><small data-mw="96">' +
          esc(t("Deepest floor")) +
          '</small><b data-mw="' +
          (A.b ? 110 : 160) +
          '">' +
          esc(A.nm) +
          "</b>" +
          (A.b
            ? "<span>" +
              spr("mb:B", 14) +
              [...String(A.b)].map((c) => spr("mb:" + c, 26)).join("") +
              "</span>"
            : "") +
          "</div>") +
      "</div>"
    );
  }
  function wTar(em) {
    if (S.ax) return wAby(em);
    const r = em ? [0, 0, 0, 0, 0, 0] : zS().r,
      E = !r.some((v) => v > 0),
      b = E ? 0 : tBlk(r[0]),
      W = D.z.tw[L],
      vn = W[6 + b],
      on = b ? W[b - 1] : null,
      rows = r.map((v, i) => [v, i]).filter((x) => x[0] > 0);
    const ds = (v, h) => [...String(v)].map((c) => spr("tf:" + c, h)).join("");
    const vz = 348 / vn[1];
    return (
      '<div class="tl s42 tar7' +
      (E ? " e7" : "") +
      '" role="img" aria-label="' +
      esc(TNM() + ": " + tarText(r)) +
      '">' +
      '<i class="sk7"></i><i class="mn7">' +
      spr("tw:moon", 250) +
      '</i><i class="c7 a">' +
      spr("tw:cb0", 104) +
      '</i><i class="c7 b">' +
      spr("tw:cb1", 96) +
      '</i><i class="fl7">' +
      spr("tw:fl", 300) +
      "</i>" +
      (b < 2 ? '<i class="tn7">' + spr("tw:town", 44) + "</i>" : "") +
      '<div class="tv7"><div class="tw7" style="--y:' +
      -TWY[b] +
      'px">' +
      spr("tw:s", 2549 * 0.6) +
      "</div>" +
      (b < 6 ? '<i class="fg7"></i>' : "") +
      "</div>" +
      '<svg class="vn7" viewBox="0 0 ' +
      vn[0] +
      " " +
      vn[1] +
      '" preserveAspectRatio="none"><path d="' +
      vn[2] +
      '"/></svg>' +
      (E
        ? ""
        : '<div class="pn7"><div class="pr7">' +
          rows
            .map(
              (x, i) =>
                '<div class="rw7"><span data-mw="124">' +
                esc(t(...TR7[x[1]])) +
                "</span><b>" +
                ds(x[0], 22) +
                (x[1] ? "" : spr("tm:F", 14, "f7")) +
                "</b></div>"
            )
            .join("") +
          "</div></div>") +
      '<div class="tt7">' +
      spr("tm:icon", 76) +
      '<b data-mw="176">' +
      TNM() +
      "</b></div>" +
      '<div class="bk7">' +
      (on
        ? '<svg class="or7 o1" viewBox="0 0 ' +
          on[0] +
          " " +
          on[1] +
          '"><path d="' +
          on[2] +
          '"/></svg>' +
          '<span class="bl7' +
          (DUP().includes(L) ? " up" : "") +
          '" style="--l:' +
          (20 + (on[0] * 78) / on[1]).toFixed(0) +
          'px">' +
          sprFit("tm:block", 26, 118) +
          "</span>"
        : "") +
      '<div class="br7">' +
      (on
        ? '<svg class="or7 o2" viewBox="0 0 ' +
          on[0] +
          " " +
          on[1] +
          '"><path d="' +
          on[2] +
          '"/></svg>'
        : "") +
      '<svg class="vn7 v2" viewBox="0 0 ' +
      vn[0] +
      " " +
      vn[1] +
      '" preserveAspectRatio="none"><path d="' +
      vn[2] +
      '"/></svg><span>' +
      sprFit(b ? "tb:" + b : "tb:ent", 31, 142) +
      "</span></div></div>" +
      (E ? ePl(t("Not explored yet."), 420) : "") +
      "</div>"
    );
  }
  function txt9(e) {
    return e ? e.innerText.replace(/\s+/g, " ").trim() : "";
  }
  const vertBar = (e, tr, th, g) => {
    const R = e.querySelector(tr).getBoundingClientRect(),
      T = e.querySelector(th).getBoundingClientRect();
    if (!R.height || !T.height) return null;
    const x = T.left + T.width / 2,
      h = T.height / 2;
    return {
      a: [x, R.top + g * R.height + h],
      b: [x, R.bottom - g * R.height - h],
      h,
      w: Math.max(T.width, R.width) / 2 + 5,
    };
  };
  const drags = [
    {
      selector: ".sv8:not(.e8)",
      track: (e) => vertBar(e, ".tr8", ".tk8", 3 / 361),
      value: () => PQ8[K].s / (NS - vis8()),
      go: (f) => scr8(Math.round(f * (NS - vis8()))),
      set: (e, f) => e.querySelector(".tk8").style.setProperty("--i8", f),
    },
    {
      selector: ".req6:not(.e6)",
      track: (e) =>
        e.querySelector(".sb6") ? vertBar(e, ".sb6", ".sb6 i", 0) : null,
      value: () => RT[K] / Math.max(1, rqL().length - VR),
      go: (f) => scr6(Math.round(f * (rqL().length - VR))),
      set: (e, f) => {
        const i = e.querySelector(".sb6 i");
        i.style.top =
          ((VR * RH - parseFloat(i.style.height)) * f).toFixed(1) + "px";
      },
    },
  ];
  const rwF = (k) => (e) => {
    const r = e.target.closest("[data-" + k + "]");
    return r ? +r.getAttribute("data-" + k) : -1;
  };
  const hovers = [
    {
      selector: ".req6:not(.e6)",
      ignore: "[data-a6]",
      hit: rwF("r6"),
      get: () => FK6,
      set: (i) => {
        if (i >= 0) go6(i);
        foc6(i);
      },
    },
    {
      selector: ".sv8:not(.e8)",
      ignore: "[data-v8]",
      pointer: true,
      hit: (e) => hit8(e),
      get: () => FK8,
      set: (i) => foc8(i),
    },
  ];
  const zR = (h, a, b) => h.replace(a, b);
  const zHero = (z) =>
    zR(
      zR(wHero(), "tl s31 hero", "tl s" + z.replace("x", "") + " hero"),
      /(hb4") data-mw="\d+"/,
      "$1"
    );
  const zToday = () => zR(wDate(), "tl s21 date4", "tl date4");
  const zMoon = () => {
    const nf = nextFull(),
      h = wFull();
    if (nf == null) return zR(h, "tl full", "tl s21 full");
    const a = S.age != null ? S.age : (cInfo(S.month, S.day) || {}).age;
    let q = "";
    if (a != null && nf > 1) {
      const k = Math.min(6, nf + 1);
      for (let i = 0; i < k; i++) {
        const d = Math.round((i * nf) / (k - 1));
        q +=
          '<span style="--k:' +
          i +
          '"' +
          (i === k - 1 ? ' class="on"' : "") +
          ">" +
          spr("mg:" + moonIdx((a + d) % 30), 24) +
          "</span>";
      }
    }
    return zR(h, "tl full", "tl s21 full").replace(
      /<\/div>$/,
      (q ? '<div class="zm4">' + q + "</div>" : "") + "</div>"
    );
  };
  function zLinks(z) {
    const F = S.links.filter((l) => l.rank > 0),
      nn = F.length;
    if (!nn)
      return zR(
        wLinks(),
        "tl s32 links",
        "tl s" + z.replace("x", "") + " links"
      );
    const w4 = z === "4x2",
      W = w4 ? 688 : 328,
      H = w4 ? 270 : 276,
      gx = w4 ? 10 : 6,
      gy = w4 ? 12 : 8,
      maxed = F.filter((l) => l.rank >= 10).length,
      mx = Math.max(0, ...F.map((l) => l.rank)),
      one = F.filter((l) => l.rank === mx).length === 1 && mx < 10;
    let B = null;
    for (let r = 1; r <= (w4 ? 3 : 4); r++) {
      const c = Math.ceil(nn / r),
        h = Math.min(
          (H - (r - 1) * gy) / r,
          (W - (c - 1) * gx) / c / 0.709,
          w4 ? 190 : 160
        );
      if (!B || h > B.h * 1.06) B = { r, c, h };
    }
    const ch = Math.floor(B.h),
      cw = Math.round(ch * 0.709);
    return (
      '<div class="tl s' +
      (w4 ? 42 : 22) +
      ' links bl"><i class="spl"></i><i class="sw"></i><span class="lt">' +
      spr("sl:title", w4 ? 46 : 32) +
      '</span><span class="lb">' +
      nn +
      "/22 · MAX " +
      maxed +
      '</span><div class="lcs" style="gap:' +
      gy +
      "px " +
      gx +
      "px;grid-template-columns:repeat(" +
      B.c +
      "," +
      cw +
      'px)">' +
      F.map(
        (l, i) =>
          '<div class="lc' +
          (one && l.rank === mx ? " top" : "") +
          (l.rank >= 10 ? " mx" : "") +
          '" style="--i:' +
          i +
          ";width:" +
          cw +
          "px;height:" +
          ch +
          'px"' +
          tip(tLink(l)) +
          '><span class="lci">' +
          spr("tc:" + l.num, ch) +
          '<i class="lsh"></i></span></div>'
      ).join("") +
      "</div></div>"
    );
  }
  function zSoc() {
    let h = zR(wSocial(), "tl s22 soc", "tl s31 soc");
    const P = { Academics: [130, 102], Charm: [288, 98], Courage: [446, 102] };
    S.social.forEach((s) => {
      const [x, y] = P[s.name],
        r = S.ax ? 62 : Math.round(40 + s.lv * 4.5);
      h = h
        .replace(
          new RegExp('(class="vc n-' + s.name + '[^"]*" style=")[^"]*?(--i)'),
          "$1left:" +
            (x - r) +
            "px;top:" +
            (y - r) +
            "px;width:" +
            2 * r +
            "px;height:" +
            2 * r +
            "px;$2"
        )
        .replace(
          new RegExp('(class="vg g-' + s.name + ')[^"]*(" style=")[^"]*?(--i)'),
          "$1$2left:" +
            ((x - 78) / 0.86).toFixed(1) +
            "px;top:" +
            ((y - 30) / 0.86).toFixed(1) +
            "px;width:190px;$3"
        );
    });
    h = h
      .replace(
        /<div class="vl"([^>]*)>(<span class="vst">[\s\S]*?)(<span class="vnum">[\s\S]*?<\/i><\/span>)<\/div>/g,
        '<div class="vl"$1>$3$2</div>'
      )
      .replace(/data-mw="\d+">(?=<span class="vnum">)/g, 'data-mw="186">');
    return h.replace(/<svg class="vtri"[\s\S]*?<\/svg>/, "");
  }
  function zParty() {
    const P = S.party.slice(0, 5),
      N = P.length;
    if (N === 1)
      return zR(
        wParty(),
        "tl s22 party party3 solo",
        "tl s32 party party3 solo"
      ).replace(
        /<div class="spt">[\s\S]*?<\/div>/,
        '<div class="spt">' + ptr(P[0].id, 372, 104, 170, 52) + "</div>"
      );
    const y0 = 50,
      h = (348 - y0) / N,
      z = N > 3 ? 1 : N === 3 ? 1.12 : 1.3,
      pw = N > 3 ? 330 : 316,
      hh =
        N > 4 ? h * 1.42 : N === 4 ? h * 1.34 : N === 3 ? h * 1.24 : h * 1.06,
      cx = N > 2 ? 132 : 140;
    const hs = (p, q) =>
      p.hp == null
        ? ""
        : '<span class="q-hp">' +
          spr("lb:hp", q * 0.55) +
          dig(p.hp, "wn", q) +
          '<u></u></span><span class="q-sp">' +
          spr("lb:sp", q * 0.55) +
          dig(p.sp, "wn", q) +
          "<u></u></span>";
    return (
      '<div class="tl s32 party party3 n' +
      N +
      '"><i class="pbg"></i><i class="wtr"></i>' +
      shd(8, 3) +
      P.map(
        (p, i) =>
          '<div class="pr3 r-' +
          p.role +
          '" style="top:' +
          (y0 + i * h).toFixed(1) +
          "px;height:" +
          h.toFixed(1) +
          "px;z-index:" +
          (i + 1) +
          ";--i:" +
          i +
          ";--w:" +
          pw +
          "px;--c:" +
          PCO[p.id] +
          '"' +
          tip(memTip(p)) +
          '><i class="pbk3"></i><div class="pwi"><div>' +
          ptr(p.id, cx, (h - 3) * 0.46 - cx * 0.0875, hh, N > 3 ? 34 : 46) +
          '</div></div><i class="ppl"></i>' +
          '<div class="pin" style="--z:' +
          z +
          '"><div class="l1"><b data-mw="118">' +
          esc(pname(p)) +
          '</b><i></i><span class="plv">' +
          spr("lb:lv", 9) +
          dig(p.lv, "wn", 17) +
          "</span>" +
          (p.p
            ? '<span class="ppn" data-mw="108">' + esc(g(p.p)) + "</span>"
            : "") +
          "</div>" +
          '<div class="l2">' +
          spr("tg:" + p.role, 15) +
          hs(p, 16) +
          (p.p ? weakI(p.af, 17) : "") +
          "</div>" +
          (N < 4 && p.p
            ? '<div class="l4" data-mw="200">' + stR(p.st, 10) + "</div>"
            : "") +
          "</div></div>"
      ).join("") +
      "</div>"
    );
  }
  const zPers = () => zR(wPersona(), "tl s23 pers4", "tl s42 pers4");
  function zItems() {
    const I = S.inv,
      h = wItems();
    if (!I.reduce((a, c) => a + c[1], 0))
      return zR(h, "tl items", "tl s21 items");
    const M = Math.min(8, I.length);
    let i = 0;
    const all = I.slice(0, M);
    S.inv = all;
    const k = wItems();
    S.inv = I;
    let o = zR(k, "tl items", "tl s21 items");
    if (M > 4) {
      const sv = S.inv;
      S.inv = I.slice(4, M)
        .concat(I.slice(0, 4))
        .slice(0, M - 4);
      const m = /<div class="il">([\s\S]*?)<\/div><div class="it">/.exec(
        wItems()
      );
      S.inv = sv;
      o = o.replace('</div><div class="it">', m[1] + '</div><div class="it">');
    }
    const tb = /<div class="it">[\s\S]*$/.exec(h);
    o = o.replace(/<div class="it">[\s\S]*$/, () => tb[0]);
    return o
      .replace(
        /(<span class="iic">[\s\S]*?<\/span>)(<b>)/g,
        (m, a, b) =>
          a +
          '<em class="zi4" data-mw="' +
          (all[i][1] > 9999
            ? 35
            : all[i][1] > 999
              ? 47
              : all[i][1] > 99
                ? 58
                : 66) +
          '">' +
          esc(icat(all[i++][0])) +
          "</em>" +
          b
      )
      .replace(
        '<div class="il">',
        '<div class="il" style="--r:' + Math.ceil(M / 2) + '">'
      );
  }
  function zComp() {
    const c = S.comp,
      h = zR(wComp(), "tl comp", "tl s21 comp"),
      ar = c
        ? [...new Set(S.arcana)].slice(0, 7).map((a) => D.arc.indexOf(a))
        : ["b", "b", "b", "b", "b"];
    return h.replace(
      /<div class="ccs">[\s\S]*?<\/div>/,
      '<div class="ccs">' +
        ar
          .map((k, i) =>
            D.sp["tc:" + k]
              ? '<span class="ccd" style="--i:' +
                i +
                ";--n:" +
                ar.length +
                '">' +
                spr("tc:" + k, 118) +
                "</span>"
              : ""
          )
          .join("") +
        "</div>"
    );
  }

  const tiles = {
    hero: {
      mode: "fill",
      summary: () =>
        hero() +
        ", Lv " +
        S.lv +
        ", " +
        (DFN[S.diff] || [])[LGS.indexOf(L)] +
        ", ¥" +
        n(S.money) +
        ", " +
        pt2(S.seconds),
      sizes: {
        "2x1": () => zHero("2x1"),
        "3x1": wHero,
        "4x1": () => zHero("4x1"),
      },
      base: "3x1",
    },
    today: {
      mode: "fill",
      summary: () => md(S.month, S.day),
      sizes: { "1x1": zToday, "2x1": wDate },
      base: "2x1",
    },
    "full-moon": {
      mode: "fill",
      summary: () => nextFull() + " " + t("days"),
      sizes: { "1x1": wFull, "2x1": zMoon },
      base: "1x1",
    },
    "social-links": {
      mode: "fill",
      summary: () => S.links.filter((l) => l.rank > 0).length + "/22",
      sizes: {
        "2x2": () => zLinks("2x2"),
        "3x2": wLinks,
        "4x2": () => zLinks("4x2"),
      },
      base: "3x2",
    },
    "social-stats": {
      mode: "fill",
      summary: () =>
        S.social
          .map((x) =>
            S.ax
              ? g(x.name) + " " + lx(D.z.ab.so[x.name])
              : g(x.name) + " " + x.lv + " " + rk(x)
          )
          .join(", "),
      sizes: { "2x2": wSocial, "3x1": zSoc },
      base: "2x2",
    },
    party: {
      mode: "fill",
      summary: () =>
        S.party.map((p) => (p.name || hero()) + " Lv " + p.lv).join(", "),
      sizes: { "2x2": wParty, "3x2": zParty },
      base: "2x2",
    },
    persona: {
      mode: "fill",
      summary: () => S.stock.map((p) => g(p.name) + " Lv " + p.lv).join(", "),
      sizes: { "2x3": wPersona, "4x2": zPers },
      base: "2x3",
    },
    compendium: {
      mode: "fill",
      summary: () => S.comp + "/" + S.compTotal,
      sizes: { "1x1": wComp, "2x1": zComp },
      base: "1x1",
    },
    items: {
      mode: "fill",
      summary: () =>
        S.inv
          .map((q) => g(q[0]) + " " + (typeof q[1] === "number" ? q[1] : q[2]))
          .join(", "),
      sizes: { "1x1": wItems, "2x1": zItems },
      base: "1x1",
    },
    calendar: {
      mode: "fill",
      summary: () => mName(CM),
      sizes: { "2x2": wCal },
      base: "2x2",
    },
    saves: {
      mode: "center",
      summary: () => txt9(page.query("#pf .sv8")),
      sizes: { "4x2": () => sv8(Object.keys(D.sv.sv[K]).length ? 0 : 1) },
      base: "4x2",
    },
    requests: {
      mode: "center",
      summary: () => ELZ() + ", " + zS().c + "/" + zS().t,
      sizes: { "4x2": () => wReq() },
      base: "4x2",
    },
    tartarus: {
      mode: "center",
      summary: () => tarText(zS().r),
      sizes: { "4x2": () => wTar() },
      base: "4x2",
    },
  };
  const fitHero = (e) => {
    const parts = [...e.querySelectorAll(".ha4,.hb4")];
    if (e.matches(".v21.ax3"))
      parts.forEach((x) => {
        x.style.top = x.style.scale = "";
        const w = x.offsetLeft + x.offsetWidth - 172;
        if (w <= 282) return;
        const k = (282 - x.offsetLeft + 172) / x.offsetWidth;
        x.style.scale = k.toFixed(3);
        if (x.matches(".hb4"))
          x.style.top =
            x.offsetTop - Math.round(x.offsetHeight * (1 - k) * 0.6) + "px";
        else x.style.transformOrigin = "0 100%";
      });
    else if (e.matches(".v21")) {
      const h = e.querySelector(".hm4"),
        w = Math.max(...parts.map((x) => x.offsetLeft + x.offsetWidth - 172));
      h.style.scale = w > 262 ? ((0.82 * 262) / w).toFixed(3) : "";
    }
  };
  const fitText = () => {
    fitAll();
    page.board.querySelectorAll(".hero").forEach(fitHero);
    dr8();
  };
  return {
    tiles,
    tips,
    drags,
    hovers,
    fitText,
    onMount: () => {
      const e = page.query("#pf .hero");
      if (e) heroVid(e);
      pPlay();
      pLive();
    },
    decorateTip: (el) => {
      fitW(el.querySelectorAll("[data-mw]"));
      el.insertAdjacentHTML("afterbegin", '<i class="tca"></i>');
    },
    tipLeft: (el) => {
      const box = el.closest(".p4l")?.getBoundingClientRect();
      return box ? box.left + box.width * 0.94 : null;
    },
  };
}
