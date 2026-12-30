export function createMetaphorEngine({ page, data: D, language, base }) {
  const K = "save",
    L = language;
  const S = D.saves[K];
  const asset = (file) => base + "/" + file;
  const LOC = () => (L === "zh" ? "zh-CN" : L);
  const g = (en) => (L === "en" || en == null ? en : D.gs[en] || null);

  const t = (en, pt) =>
    L === "en" ? en : g(en) || (L === "pt-BR" && pt) || D.tr[en] || en;
  const gx = (en) => g(en) || en;
  const md = (m, d) =>
    ["en", "ja", "ko", "zh"].includes(L)
      ? m + "/" + d
      : ["de", "ru"].includes(L)
        ? d + "." + m + "."
        : d + "/" + m;
  const esc = (s) =>
    String(s == null ? "" : s).replace(
      /[&<>"]/g,
      (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]
    );
  const n = (v) => Number(v).toLocaleString(LOC());
  const tips = new Map();
  let tid = 0;
  const HB = " data-hb";
  function tip(h) {
    if (!h) return "";
    const id = "t" + tid++;
    tips.set(id, h);
    return ' data-tip="' + id + '" tabindex="0"';
  }
  function spr(k, h, cls, st) {
    if (L !== "en" && D.sp[k + "@" + L]) k = k + "@" + L;
    const s = D.sp[k];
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
    const s = D.sp[k];
    if (!s) return "";
    return spr(k, +((s[4] * w) / s[3]).toFixed(1), cls, st);
  }
  function sprB(k, w, h, cls, st) {
    const s = D.sp[k];
    if (!s) return "";
    const z = Math.min(w / s[3], h / s[4]);
    return spr(k, +(s[4] * z).toFixed(1), cls, st);
  }
  function dig(str, set, h, cls) {
    return (
      '<span class="dg ' +
      (cls || "") +
      '">' +
      [...String(str)]
        .map((c) =>
          /\d/.test(c)
            ? spr(set + ":" + c, h)
            : '<b class="sep" style="font-size:' +
              (h * 0.62).toFixed(1) +
              'px">' +
              esc(c) +
              "</b>"
        )
        .join("") +
      "</span>"
    );
  }
  function word(w, h, cls) {
    return (
      '<span class="wd ' + (cls || "") + '">' + spr("w:" + w, h) + "</span>"
    );
  }
  function row(a, b) {
    return '<div class="row"><span>' + a + "</span><b>" + b + "</b></div>";
  }
  function pt2(s) {
    const h = Math.floor(s / 3600),
      m = Math.floor((s % 3600) / 60);
    return String(h).padStart(3, "0") + ":" + String(m).padStart(2, "0");
  }

  const WDS = ["Flamesday", "Watersday", "Arboursday", "Metalsday", "Idlesday"];
  const VICON = {
    Courage: "courage",
    Wisdom: "knowledge",
    Tolerance: "people",
    Eloquence: "talk",
    Imagination: "moral",
  };
  const an = gx;
  const pname = (p) => (p.id === 1 ? S.name : gx(p.name));
  function digFit(str, set, maxw, maxh) {
    let w = 0;
    for (const c of String(str)) {
      const q = D.sp[set + ":" + c];
      w += q ? q[3] / q[4] : 0.4;
    }
    return dig(str, set, Math.min(maxh, Math.floor(maxw / w)));
  }
  function monthStart(m) {
    let i = 0,
      mm = 6,
      dd = 1;
    const ds = D.days;
    while (mm !== m) {
      i += ds[mm - 1];
      mm++;
      if (mm > 12) return -1;
    }
    return i;
  }
  function bar(v, mx, cls) {
    return (
      '<i class="bar ' +
      cls +
      '"><i style="width:' +
      Math.max(0, Math.min(100, (v / Math.max(1, mx)) * 100)).toFixed(1) +
      '%"></i></i>'
    );
  }

  function boil(keys, h, cls, bd, st) {
    const f = D.sp[keys[0]];
    if (!f) return "";
    const w = ((f[3] * h) / f[4]).toFixed(1);
    return (
      '<span class="boil b' +
      keys.length +
      " " +
      (cls || "") +
      '" style="width:' +
      w +
      "px;height:" +
      h +
      "px;--bd:" +
      (bd || 0.13) +
      "s;" +
      (st || "") +
      '">' +
      keys
        .map((k, i) =>
          spr(k, h, "bf", "animation-delay:calc(var(--bd)*-" + i + ")")
        )
        .join("") +
      "</span>"
    );
  }
  const SPL = ["br:m1", "br:m2", "br:m3", "br:m4"];
  function scrib(k, h, cls, dl) {
    return spr(
      k,
      h,
      "scr " + (cls || ""),
      "animation-delay:" + (dl || 0) + "s"
    );
  }
  const lx = (a) => (a ? a[1] || a[0] : "");
  const k6 = (cls, ttl, val, art, body) =>
    '<div class="k6 ' +
    cls +
    '"><i class="k6b"></i>' +
    (art ? '<span class="k6a">' + art + "</span>" : "") +
    '<div class="k6h">' +
    spr("k:win", 52) +
    "<h4>" +
    ttl +
    "</h4>" +
    (val ? '<span class="k6v">' + val + "</span>" : "") +
    '</div><div class="k6c">' +
    body +
    "</div>" +
    spr("k:sek", 8, "k6s") +
    "</div>";
  const k6r = (r, mx) =>
    '<i class="k6r">' +
    sl9("l:rank", 44, 8) +
    "</i>" +
    dig(r, "rn", 20) +
    (mx ? '<i class="k6m">/' + mx + "</i>" : "");
  const k6p = (v, a, b) =>
    '<i class="k6p"><i style="width:' +
    Math.max(0, Math.min(100, ((v - a) / Math.max(1, b - a)) * 100)).toFixed(
      1
    ) +
    '%"></i></i>';
  const k6x = (h, a, b) =>
    '<div class="k6x"><i>' +
    esc(h) +
    "</i>" +
    (a ? "<b>" + a + "</b>" : "") +
    "<p>" +
    esc(b) +
    "</p></div>";
  const hm = (p) =>
    '<div class="k6q"><span class="hp"><i>HP</i><b>' +
    p.hp +
    "</b><small>/" +
    p.hpMax +
    "</small>" +
    bar(p.hp, p.hpMax, "g") +
    '</span><span class="mp"><i>MP</i><b>' +
    p.mp +
    "</b><small>/" +
    p.mpMax +
    "</small>" +
    bar(p.mp, p.mpMax, "b") +
    "</span></div>";
  const gic = (x, i) =>
    i
      ? ["", "clothes", "glove", "ring"][i]
      : D.sp["i:" + D.wt[x]]
        ? D.wt[x]
        : "ssword";
  const inh = (x) => {
    const e = lx(D.ef[x]),
      h = lx(D.ih[x]);
    return (
      (h && h !== e ? "<em>" + esc(h.replace(/[\[\]]/g, "")) + "</em>" : "") +
      (e ? "<p>" + esc(e) + "</p>" : "")
    );
  };
  function tCamp(p) {
    const a = p.arch.find((x) => x[0] === p.cur);
    return p.cur
      ? k6(
          "ka",
          esc(an(p.curName)),
          a ? k6r(a[1], 20) : "",
          spr("a:" + p.cur, 150),
          hm(p) + "<p>" + esc(lx(D.ah[p.cur])) + "</p>"
        )
      : k6("", esc(S.name), "", "", hm(p));
  }
  function tFol(f) {
    const A = D.fa[f.id] || [],
      nx = A.find((a) => a[0] > f.rank),
      q = nx || A[A.length - 1];
    return k6(
      "kf",
      esc(gx(f.name)),
      k6r(f.rank),
      spr("b:" + f.bust, 176),
      '<div class="k6f"><span class="k6n">' +
        (f.arch ? spr("a:" + f.arch, 24) : "") +
        "<b>" +
        esc(an(f.archName)) +
        "</b></span><p>" +
        esc(lx(D.fh[f.id]).replace("{h}", S.name)) +
        "</p></div>" +
        (q
          ? '<div class="k6x">' +
            oct(q[0], 38) +
            "<div><i>" +
            esc(nx ? t("Next ability") : t("Final ability")) +
            (nx ? " · " + esc(t("Rank")) + " " + q[0] : "") +
            "</i><b>" +
            esc(lx(q[1])) +
            "</b><p>" +
            esc(lx(q[2])) +
            "</p></div></div>"
          : "")
    );
  }
  function tMem(p) {
    const a = p.arch.find((x) => x[0] === p.cur),
      N = ["St", "Ma", "En", "Ag", "Lu"];
    return k6(
      "km",
      esc(pname(p)),
      spr("l:lv", 11) + dig(p.lv, "rn", 20),
      p.cur ? spr("a:" + p.cur, 150) : "",
      (p.cur
        ? '<span class="k6n">' +
          spr("a:" + p.cur, 24) +
          "<b>" +
          esc(an(p.curName)) +
          "</b>" +
          (a ? k6r(a[1], 20) : "") +
          "</span><p>" +
          esc(lx(D.ah[p.cur])) +
          "</p>"
        : "") +
        (p.stats
          ? '<div class="k6t">' +
            p.stats
              .map((v, i) => "<span><i>" + N[i] + "</i><b>" + v + "</b></span>")
              .join("") +
            "</div>"
          : "") +
        '<div class="k6l">' +
        p.equip
          .map((x, i) =>
            x && gx(x)
              ? "<span>" +
                spr("i:" + gic(x, i), 17) +
                "<b>" +
                esc(gx(x)) +
                "</b></span>"
              : ""
          )
          .join("") +
        "</div>"
    );
  }
  function tArch(id, a, cur) {
    return a
      ? k6(
          "ka",
          esc(an(a[1])),
          k6r(a[2], 20),
          spr("a:" + id, 150),
          k6p(a[2], 0, 20) +
            '<div class="k6e"><i>EXP</i><b>' +
            n(a[3]) +
            "</b></div><p>" +
            esc(lx(D.ah[id])) +
            "</p>"
        )
      : k6(
          "ka lk",
          esc(t("Not awakened yet.")),
          "",
          spr("unk", 110),
          "<p>" + esc(lx(D.ah[id])) + "</p>"
        );
  }
  function tVirt(v, i) {
    const T = D.thr[i],
      nm = gx(v.name),
      TT = D.vt[i],
      a = T[v.lv - 1] || 0,
      b = v.next || v.pts;
    return k6(
      "kv",
      esc(nm),
      n(v.pts) + (v.next ? '<i class="k6m">/' + v.next + "</i>" : ""),
      spr("v:" + VICON[v.name], 120),
      k6p(v.next ? v.pts : 1, v.next ? a : 0, v.next ? b : 1) +
        "<ol>" +
        TT.map(
          (x, k) =>
            '<li class="' +
            (k + 1 < v.lv ? "ps" : k + 1 === v.lv ? "on" : "") +
            '"><i>' +
            (k + 1) +
            "</i><b>" +
            esc(gx(x)) +
            "</b>" +
            (k === v.lv && v.next
              ? "<em>+" + (v.next - v.pts) + "</em>"
              : "<em>" + n(T[k]) + "</em>") +
            "</li>"
        ).join("") +
        "</ol>"
    );
  }
  function tGear(x, i, lb) {
    return k6(
      "kg",
      esc(gx(x)),
      "",
      spr("i:" + gic(x, i), 110),
      '<i class="k6g">' + esc(lb) + "</i>" + inh(x)
    );
  }
  function tBag(c) {
    const Q = c[2];
    return k6(
      "kb",
      esc(t(ICAT_N[c[0]] || c[0])),
      dig(c[1], "rn", 20),
      spr("i:" + c[0], 120),
      '<div class="k6i">' +
        Q.slice(0, 5)
          .map(
            (x) =>
              "<div>" +
              spr("i:" + c[0], 15) +
              "<span><b>" +
              esc(gx(x[0])) +
              "</b><small>" +
              esc(lx(D.ih[x[0]])) +
              "</small></span><em>×" +
              x[1] +
              "</em></div>"
          )
          .join("") +
        (c[3] > 5 ? '<div class="mr"><em>+' + (c[3] - 5) + "</em></div>" : "") +
        "</div>"
    );
  }
  function tStat(i, nm, v) {
    const P = S.party.filter((p) => p.stats),
      mx = Math.max(...P.map((p) => p.stats[i]), 1);
    return k6(
      "ks",
      esc(nm),
      dig(v, "rn", 20),
      "",
      P.length > 1
        ? '<div class="k6u">' +
            P.slice()
              .sort((a, b) => b.stats[i] - a.stats[i])
              .map(
                (p) =>
                  '<div class="' +
                  (p.id === 1 ? "on" : "") +
                  '"><b>' +
                  esc(pname(p)) +
                  "</b>" +
                  k6p(p.stats[i], 0, mx) +
                  "<em>" +
                  p.stats[i] +
                  "</em></div>"
              )
              .join("") +
            "</div>"
        : ""
    );
  }
  const dif9 = () => {
    const ss = (D.sv.sv[K] || {})[S.slot];
    return ss ? tx8().df[ss.df] : "";
  };
  const cl9 = (v, a, b) => Math.max(a, Math.min(b, v));
  const HT = { 1: 166, 2: 350 };
  const tl = (cls, W, r) =>
    '<div class="tl r' + r + " " + cls + '" style="--w:' + W + 'px"';
  const sw9 = (k, h) => {
    const s = D.sp[L !== "en" && D.sp[k + "@" + L] ? k + "@" + L : k];
    return s ? (s[3] * h) / s[4] : 0;
  };
  function wCamp(W, big) {
    const p = S.party[0],
      cur = p.cur,
      df = dif9(),
      k = big ? cl9(W / 820, 0.74, 1) : cl9(W / 606, 0.72, 1),
      fh = Math.round(big ? cl9(W * 0.27, 150, 248) : cl9(W * 0.34, 134, 206)),
      fw = (fh * 490) / 300,
      z = fh / 300,
      E = D.eye.map((v) => (v * z).toFixed(1));
    const eye =
      '<span class="ceye" style="left:' +
      E[0] +
      "px;top:" +
      E[1] +
      "px;width:" +
      E[2] +
      "px;height:" +
      E[3] +
      'px"><span class="eo">' +
      boil(["ey:01", "ey:01_02", "ey:01_03"], +E[3], "", 0.15) +
      "</span>" +
      spr("ey:02", +E[3], "eb eb2") +
      spr("ey:03", +E[3], "eb eb3") +
      "</span>";
    return (
      tl("camp bgp", W, 1) +
      tip(tCamp(p)) +
      '><i class="gr"></i>' +
      boil(SPL, Math.round(cl9(W * 0.3, 190, 250)), "cbr", 0.13) +
      scrib("br:d4", 120, "cs1", 1.2) +
      '<span class="cface">' +
      boil(["top", "fa2", "fa3"], fh, "fbl", 0.15) +
      eye +
      "</span>" +
      '<div class="cwho" style="zoom:' +
      k.toFixed(3) +
      '"><div class="cnm" style="max-width:' +
      Math.floor((W - fw * 0.6) / k) +
      'px">' +
      esc(S.name) +
      '</div><div class="clv" data-mw="' +
      Math.floor((W - 30) / k) +
      '">' +
      spr("l:lv", 14) +
      dig(p.lv, "rn", 32) +
      '<span class="cpt"><i>' +
      t("Playtime") +
      "</i><b>" +
      pt2(S.seconds) +
      "</b></span>" +
      (df
        ? '<span class="cpt"><i>' +
          esc(t("Difficulty")) +
          '</i><b data-mw="' +
          (big ? 150 : 104) +
          '">' +
          esc(df) +
          "</b></span>"
        : "") +
      "</div></div>" +
      '<div class="cmx" style="zoom:' +
      Math.max(0.86, k).toFixed(3) +
      '">' +
      [
        ["cmon", S.money, t("Money")],
        ["cmag", S.mag, "MAG"],
      ]
        .map(
          (q) =>
            '<span role="img" aria-label="' +
            esc(q[2] + " " + n(q[1])) +
            '">' +
            spr(q[0], 14) +
            "<b>" +
            n(q[1]) +
            "</b></span>"
        )
        .join("") +
      "</div>" +
      '<div class="hud" style="zoom:' +
      k.toFixed(3) +
      ";width:" +
      Math.round((W - fw * (big ? 0.72 : 0.66)) / k) +
      'px">' +
      (cur ? '<span class="hem">' + spr("a:" + cur, 46) + "</span>" : "") +
      '<div class="hb"><b class="hcl">' +
      esc(an(p.curName || "")) +
      "</b>" +
      '<div class="hr"><i class="hl">HP</i><b>' +
      p.hp +
      "</b>" +
      bar(p.hp, p.hpMax, "g") +
      '</div><div class="hr"><i class="hl">MP</i><b>' +
      p.mp +
      "</b>" +
      bar(p.mp, p.mpMax, "b") +
      "</div></div></div></div>"
    );
  }
  const dix9 = (mm, d) => monthStart(mm) + d - 1;
  const evt9 = () => {
    const si = dix9(S.month, S.dom);
    return {
      EV: [
        ...new Set(
          D.cev
            .filter((e) => e[0] === S.month && e[1] === S.dom)
            .map((e) => e[2])
            .concat(
              D.crg
                .filter((r) => si >= dix9(r[0], r[1]) && si <= dix9(r[2], r[3]))
                .map((r) => r[4])
            )
        ),
      ],
      NE: D.cev
        .filter((e) => dix9(e[0], e[1]) > si && e[0] >= 6)
        .sort((a, b) => dix9(a[0], a[1]) - dix9(b[0], b[1]))[0],
    };
  };
  function hud9(big, sc) {
    const M = ["en", "ja", "ko", "zh"].includes(L),
      mo = String(S.month),
      dd = String(S.dom).padStart(2, "0"),
      ra = (k) => D.sp[k][3] / D.sp[k][4],
      dh = big ? 60 : 40,
      mh = big ? 35 : 23,
      z = Math.min(
        1,
        (big ? 252 : 150) /
          ([...dd].reduce((a, c) => a + ra("fd:" + c), 0) * dh +
            ra("fm:" + mo) * mh +
            (big ? 9 : 5))
      ),
      X = tx8(),
      W = D.wx?.[K],
      A =
        '<span class="dbd">' + dig(dd, "fd", +(dh * z).toFixed(1)) + "</span>",
      B =
        '<span class="dbm">' +
        spr("fm:" + mo, +(mh * z).toFixed(1)) +
        "</span>",
      C = '<span class="dsl">' + spr("wx:sl", big ? 46 : 30) + "</span>",
      wi = big ? 42 : 33;
    return (
      '<div class="dhd' +
      (big ? " big" : "") +
      (W || X.tm[S.phase] ? "" : " nb") +
      '"' +
      (sc ? ' style="scale:' + sc.toFixed(3) + '"' : "") +
      '><span class="dci">' +
      spr("wx:ci", big ? 138 : 88) +
      '</span><span class="dvl">' +
      spr("wx:vl", big ? 212 : 188) +
      '</span><span class="dhl">' +
      spr("wx:ln", big ? 13 : 9) +
      '</span><span class="dhl d2">' +
      spr("wx:ln", big ? 13 : 9) +
      "</span>" +
      '<div class="dbg' +
      (M ? " m1" : "") +
      '">' +
      (M ? B + C + A : A + C + B) +
      '</div><div class="dpw"><span data-mw="' +
      (big ? 126 : 80) +
      '">' +
      esc(X.wd[S.wday]) +
      "</span></div>" +
      (X.tm[S.phase]
        ? '<div class="dpt"><span data-mw="' +
          (big ? 116 : 84) +
          '">' +
          esc(X.tm[S.phase]) +
          "</span></div>"
        : "") +
      (W
        ? '<div class="dwt"><span class="dwi">' +
          sprB("ww:" + W[0], wi, wi) +
          "</span>" +
          (W[1] < 0 ? spr("wx:mn", big ? 6 : 4, "dmn") : "") +
          dig(Math.abs(W[1]), "fd", big ? 21 : 15) +
          spr("wx:dg", big ? 12 : 9, "ddg") +
          "</div>"
        : "") +
      "</div>"
    );
  }
  function wDate(W) {
    const { EV, NE } = evt9();
    const tp = k6(
      "kd",
      esc(t("Days in Euchronia")),
      dig(S.day + 1, "rn", 20),
      "",
      EV.map(
        (e) =>
          '<div class="cev">' +
          spr("ce:event", 14) +
          "<span>" +
          esc(gx(e)) +
          "</span></div>"
      ).join("") +
        (NE
          ? '<div class="cev nx">' +
            spr("ce:event", 14) +
            "<b>" +
            md(NE[0], NE[1]) +
            "</b><span>" +
            esc(gx(NE[2])) +
            "</span></div>"
          : "")
    );
    return (
      tl("date bgp", W, 1) +
      tip(tp) +
      '><i class="gr"></i>' +
      hud9(
        W >= 240,
        W >= 240 ? Math.min(1.02, W / 288) : W < 176 ? W / 176 : 0
      ) +
      "</div>"
    );
  }
  function wDay(W) {
    const { EV, NE } = evt9(),
      big = W >= 480;
    return (
      tl("date bgp two" + (big ? " big2" : ""), W, 1) +
      '><i class="gr"></i>' +
      hud9(big) +
      '<div class="zd0"><div class="zd1"><i data-mw="' +
      (W - (big ? 430 : 262)) +
      '">' +
      esc(t("Days in Euchronia")) +
      "</i>" +
      digFit(S.day + 1, "rn", big ? 84 : 46, big ? 36 : 24) +
      '</div><div class="zd2" data-mh="' +
      (big ? 94 : 100) +
      '">' +
      EV.slice(0, 2)
        .map(
          (e) =>
            '<div class="cev">' +
            spr("ce:event", big ? 19 : 14) +
            "<span>" +
            esc(gx(e)) +
            "</span></div>"
        )
        .join("") +
      (NE
        ? '<div class="cev nx">' +
          spr("ce:event", big ? 19 : 14) +
          "<span><b>" +
          md(NE[0], NE[1]) +
          "</b> " +
          esc(gx(NE[2])) +
          "</span></div>"
        : "") +
      "</div></div></div>"
    );
  }
  function wVirt(W, two) {
    const H = two ? 350 : 166,
      st = two || W < 640,
      z = two ? cl9(W / 606, 0.72, 1) : 1,
      cx = W / 2,
      cy = two ? 356 : 192,
      mw = Math.round(two ? W * 0.62 : st ? W * 0.5 : W * 0.4),
      mt = two ? Math.round(350 - (mw * 328) / 380 / 1.32) : st ? 114 : 82,
      R = mw / 2,
      Ry = cy - mt,
      bx = R * 0.5,
      dx = R * 0.13,
      by = Ry * 0.6,
      dy = Ry * 0.12,
      A = [156, 123, 90, 57, 24].map((a) => (a * Math.PI) / 180),
      P = two
        ? [
            [-0.37, 0.64],
            [-0.29, 0.27],
            [0, 0.1],
            [0.29, 0.27],
            [0.37, 0.64],
          ]
        : st
          ? [
              [-0.39, 0.34],
              [-0.2, 0.19],
              [0, 0.155],
              [0.2, 0.19],
              [0.39, 0.34],
            ]
          : [
              [-0.32, 0.8],
              [-0.2, 0.44],
              [0, 0.155],
              [0.2, 0.44],
              [0.32, 0.8],
            ],
      bw = Math.floor(two ? Math.min(W * 0.26, 158) : W * 0.19),
      c0 = two ? Math.round(50 * z) : st ? 36 : 42;
    let rings = "",
      lines = "",
      ics = "";
    for (let l = 1; l <= 5; l++)
      rings +=
        '<ellipse cx="' +
        cx +
        '" cy="' +
        cy +
        '" rx="' +
        (bx + l * dx).toFixed(1) +
        '" ry="' +
        (by + l * dy).toFixed(1) +
        '" class="rg' +
        (l === 5 ? " r5" : "") +
        '"/>';
    const pts = [];
    S.virtues.forEach((v, i) => {
      const a = A[i],
        lv = v.lv,
        tx = cx + Math.cos(a) * (bx + lv * dx),
        ty = cy - Math.sin(a) * (by + lv * dy),
        a0 = a + (i === 0 ? 0.36 : 0.3),
        a1 = a - (i === 4 ? 0.36 : 0.3),
        ix = Math.round(cx + P[i][0] * W),
        iy = Math.round(P[i][1] * H);
      pts.push(
        [cx + Math.cos(a0) * bx, cy - Math.sin(a0) * by],
        [tx, ty],
        [cx + Math.cos(a1) * bx, cy - Math.sin(a1) * by]
      );
      const q = c0 / 2 + (st ? (two ? 46 * z : 32) : 0),
        X = st ? ix : ix + (i < 2 ? c0 / 2 : i > 2 ? -c0 / 2 : 0),
        Y = i === 2 || st ? iy + q : iy;
      if (Y < ty - 4)
        lines +=
          '<line x1="' +
          tx.toFixed(1) +
          '" y1="' +
          ty.toFixed(1) +
          '" x2="' +
          X.toFixed(1) +
          '" y2="' +
          Y.toFixed(1) +
          '" class="vl"/>';
      lines +=
        '<circle cx="' +
        tx.toFixed(1) +
        '" cy="' +
        ty.toFixed(1) +
        '" r="' +
        (two ? 4 : 3) +
        '" class="vd"/>';
      const left = i < 2,
        room = Math.floor(
          left
            ? ix - c0 / 2 - 16
            : i === 2
              ? W * 0.2 - c0 - 18
              : W - ix - c0 / 2 - 16
        ),
        vc =
          '<span class="vc" style="width:' +
          c0 +
          "px;height:" +
          c0 +
          'px">' +
          spr("v:base", Math.round(c0 * 0.75), "vb") +
          spr("v:" + VICON[v.name], Math.round(c0 * 0.65), "vic") +
          "</span>",
        nm = "<b>" + esc(gx(v.name)) + "</b><i>" + esc(gx(v.title)) + "</i>";
      ics += st
        ? '<div class="vi st" style="left:' +
          (ix - bw / 2).toFixed(0) +
          "px;top:" +
          (iy - c0 / 2).toFixed(0) +
          "px;width:" +
          bw +
          'px"' +
          tip(tVirt(v, i)) +
          '><span class="vr">' +
          vc +
          dig(lv, "rn", Math.round(c0 * 0.72)) +
          '</span><b data-mw="' +
          bw +
          '">' +
          esc(gx(v.name)) +
          '</b><i data-mw="' +
          bw +
          '">' +
          esc(gx(v.title)) +
          "</i></div>"
        : '<div class="vi' +
          (left ? " lf" : "") +
          '" style="' +
          (left ? "right:" + (W - ix - c0 / 2) : "left:" + (ix - c0 / 2)) +
          "px;top:" +
          (iy - c0 / 2) +
          'px"' +
          tip(tVirt(v, i)) +
          ">" +
          vc +
          '<span class="vt" data-mw="' +
          room +
          '">' +
          dig(lv, "rn", 32) +
          '<span class="vn">' +
          nm +
          "</span></span></div>";
    });
    return (
      tl("virt bgd" + (two ? " two" : st ? " sm" : ""), W, two ? 2 : 1) +
      '><i class="gr"></i><span class="moon" style="left:' +
      (cx - R).toFixed(0) +
      "px;top:" +
      mt +
      'px">' +
      sprW("moon", mw) +
      '</span><svg class="vs" width="' +
      W +
      '" height="' +
      H +
      '" viewBox="0 0 ' +
      W +
      " " +
      H +
      '">' +
      rings +
      '<polygon points="' +
      pts.map((p) => p[0].toFixed(1) + "," + p[1].toFixed(1)).join(" ") +
      '" class="crown"/>' +
      lines +
      "</svg>" +
      ics +
      '<span class="lb" data-mw="' +
      Math.floor(two ? W * 0.32 : st ? W * 0.3 : W * 0.24) +
      '">' +
      t("Royal Virtues") +
      "</span></div>"
    );
  }
  const ePl = (en, mw) =>
    '<div class="epl">' +
    boil(SPL, 46, "epb", 0.13) +
    '<b data-mw="' +
    mw +
    '">' +
    esc(t(en)) +
    "</b></div>";
  const dash9 = (sz) =>
    '<span class="fb" style="width:' +
    sz +
    "px;height:" +
    sz +
    'px"></span><span class="fn"><b class="edash"></b></span>';
  function wFol(W, two) {
    const F = S.followers,
      M = F.filter((f) => f.rank > 0).sort(
        (a, b) => b.rank - a.rank || a.id - b.id
      ),
      m = W >= 760 ? 3 : W >= 570 ? 2 : 1,
      E = !M.length,
      top = M[0],
      rest = M.slice(1),
      N = E ? 6 : Math.max(rest.length, 4),
      lanes = N > 3 ? 2 : 1,
      per = Math.ceil(N / lanes),
      PL = m === 3 ? 312 : m === 2 ? 200 : 0,
      y0 = m === 1 ? 10 : 14,
      ah = m === 3 ? 262 : m === 2 ? 276 : 212,
      rh = Math.min(92, ah / per),
      sl = m === 1 ? 2 : Math.min(9, 34 / per),
      gp = m === 1 ? 10 : 18,
      x0 = PL + 8,
      lw = (W - x0 - 12 - (per - 1) * sl - (lanes - 1) * gp) / lanes,
      bd = m < 3 && rh > 46,
      os = Math.round(cl9(rh * (bd ? 0.44 : 0.62), 24, 48)),
      tall = rh > 46,
      fs = cl9(rh * 0.27, 14.5, m === 1 ? 17 : 21),
      ay = lw > 220 || tall,
      by = Math.round(rh - 6),
      wh = m === 3 ? 62 : m === 2 ? 44 : 40,
      bh = m === 3 ? 212 : m === 2 ? 176 : 122,
      rs = m === 3 ? 96 : m === 2 ? 78 : 66,
      sum = F.reduce((a, f) => a + f.rank, 0);
    const rows = Array.from({ length: N }, (_, i) => {
      const f = rest[i],
        ln = Math.floor(i / per),
        r = i - ln * per,
        st =
          'style="left:' +
          (x0 + ln * (lw + gp) + (per - 1 - r) * sl).toFixed(0) +
          "px;top:" +
          (y0 + r * rh).toFixed(0) +
          "px;width:" +
          lw.toFixed(0) +
          "px;height:" +
          by +
          "px;--i:" +
          i +
          ";--fs:" +
          fs.toFixed(1) +
          "px;--ol:" +
          Math.round((m === 2 ? Math.min(72, by - 4) : by - 4) - os * 0.72) +
          'px"';
      return f
        ? '<div class="fr' +
            (tall ? " tall" : "") +
            '" ' +
            st.replace("--fs:", "--nf:") +
            tip(tFol(f)) +
            '><span class="fb">' +
            spr("b:" + f.bust, Math.round(rh * 2)) +
            '</span><span class="fn"><b data-fw>' +
            esc(gx(f.name)) +
            "</b>" +
            (ay ? "<i>" + esc(an(f.archName)) + "</i>" : "") +
            "</span>" +
            oct(f.rank, os) +
            "</div>"
        : '<div class="fr no" ' +
            st.replace("--fs:", "--nf:") +
            ">" +
            dash9(by) +
            oct(0, os) +
            "</div>";
    }).join("");
    const sel = E
      ? '<div class="eoc">' +
        oct(0, m === 3 ? 168 : m === 2 ? 128 : 84) +
        "<span>" +
        spr("unk", m === 3 ? 64 : m === 2 ? 48 : 32) +
        "</span></div>" +
        ePl("No followers met yet.", m === 1 ? W - 150 : PL - 34)
      : '<div class="fsel"' +
        tip(tFol(top)) +
        ">" +
        boil(SPL, m === 3 ? 170 : 120, "fsm", 0.13, "") +
        '<span class="fsb">' +
        spr("b:" + top.bust, bh) +
        '</span><span class="fsn"><b data-fw>' +
        esc(gx(top.name)) +
        "</b><i>" +
        esc(an(top.archName)) +
        '</i></span><span class="fso">' +
        oct(top.rank, rs) +
        '<span class="fsr"><u>' +
        sl9("l:rank", rs * 0.52, rs * 0.115) +
        "</u>" +
        spr("gr:" + top.rank, Math.round(rs * 0.37)) +
        "</span></span></div>";
    return (
      tl("fol bgd f" + m + (bd ? " bd" : "") + (E ? " e0" : ""), W, 2) +
      '><i class="gr"></i><i class="fdiag"></i><i class="fline"></i><span class="fw" data-mw="' +
      (m === 3 ? W - 190 : W - 24) +
      '">' +
      word("follower", wh) +
      "</span>" +
      rows +
      sel +
      (E
        ? ""
        : '<span class="lb">' +
          M.length +
          "/14 \u00b7 " +
          t("Bonds") +
          " " +
          sum +
          "/112</span>") +
      "</div>"
    );
  }
  const emi9 = (a, h) =>
    '<div class="eic">' +
    a
      .map(
        (k, i) => '<span style="--i:' + i + '">' + spr("i:" + k, h) + "</span>"
      )
      .join("") +
    "</div>";
  function wBag(W, two) {
    const I = S.inv,
      tot = I.reduce((a, c) => a + c[1], 0),
      hd =
        '><i class="gr"></i><span class="bw" data-mw="' +
        (two ? Math.floor(W * 0.64) : W - 22) +
        '">' +
        word("item", 32) +
        "</span>";
    if (!tot)
      return (
        tl("bag bgd e0" + (two ? " two" : ""), W, 1) +
        hd +
        emi9(["medicine", "material", "info", "water"], W < 240 ? 26 : 42) +
        ePl("The bag is empty.", W - 40) +
        "</div>"
      );
    const A = I.slice(0, two ? 8 : 4),
      r = two ? Math.max(3, Math.ceil(A.length / 2)) : 4,
      ih = two && W > 480 ? 22 : 19;
    return (
      tl("bag bgd" + (two ? " two" : "") + (W < 240 ? " sm" : ""), W, 1) +
      hd +
      '<div class="bl" style="--r:' +
      r +
      '">' +
      A.map(
        (c) =>
          '<div class="br"' +
          tip(tBag(c)) +
          "><u>" +
          sprB("i:" + c[0], 29, ih) +
          "</u><span data-fw>" +
          esc(t(ICAT_N[c[0]] || c[0])) +
          "</span><b>" +
          c[1] +
          "</b></div>"
      ).join("") +
      '</div><div class="bt"' +
      (two ? ' data-mw="' + Math.floor(W * 0.3) + '"' : "") +
      ">" +
      n(tot) +
      " " +
      t("carried") +
      "</div></div>"
    );
  }
  function wGear(W) {
    const e = S.equip,
      ic = [S.wicon || "ssword", "clothes", "glove", "ring"],
      lb = [t("Weapon"), t("Armour"), t("Gear"), t("Accessory")],
      hd =
        '><i class="gr"></i><span class="gw" data-mw="' +
        (W - 22) +
        '">' +
        word("equip", 24) +
        "</span>";
    if (!e.some((x) => x && gx(x)))
      return (
        tl("gear bgp e0", W, 1) +
        hd +
        emi9(ic, W < 240 ? 26 : 40) +
        ePl("Nothing equipped.", W - 40) +
        "</div>"
      );
    return (
      tl("gear bgp" + (W < 240 ? " sm" : ""), W, 1) +
      hd +
      '<div class="gl">' +
      e
        .map(
          (x, i) =>
            '<div class="gi"' +
            (x && gx(x) ? tip(tGear(x, i, lb[i])) : HB) +
            "><u>" +
            sprB("i:" + ic[i], 28, 23) +
            '</u><span data-mh="29">' +
            esc(gx(x) || "\u2014") +
            "</span></div>"
        )
        .join("") +
      "</div></div>"
    );
  }
  function wStats(W) {
    const st = S.stats,
      N = ["St", "Ma", "En", "Ag", "Lu"],
      F = [t("Strength"), t("Magic"), t("Endurance"), t("Agility"), t("Luck")],
      mx = Math.max(20, ...st);
    return (
      tl("stat bgd", W, 1) +
      '><i class="gr"></i><span class="lb2" data-mw="' +
      (W - 24) +
      '">' +
      t("Parameters") +
      '</span><div class="sl">' +
      st
        .map(
          (v, i) =>
            '<div class="si"' +
            tip(tStat(i, F[i], v)) +
            "><i>" +
            N[i] +
            "</i><b>" +
            v +
            '</b><span class="sb"><i style="width:' +
            ((v / mx) * 100).toFixed(1) +
            '%"></i></span></div>'
        )
        .join("") +
      "</div></div>"
    );
  }
  function wArch(W, two) {
    const A = S.arch.filter((a) => !ROYAL.includes(a[0])),
      cur = S.party[0].cur,
      have = {};
    A.forEach((a) => (have[a[0]] = a));
    const ids = Object.keys(D.arch)
        .map(Number)
        .filter((i) => !ROYAL.includes(i))
        .sort((a, b) => a - b),
      N = A.length,
      mx = A.filter((a) => a[2] >= 20).length,
      c = two ? (W < 480 ? 8 : 10) : W < 700 ? 14 : 20,
      r = Math.ceil(ids.length / c),
      gh = (two ? 350 - 62 : 166 - 46) / r,
      gw = (W - 20) / c,
      nh = two ? 17 : r > 2 ? 11 : 15,
      ih = Math.floor(Math.min(gh - nh - 3, gw * 0.86, 50));
    const ic = ids
      .map((id) => {
        const a = have[id];
        if (!a)
          return (
            '<span class="ai lk"' +
            tip(tArch(id)) +
            ">" +
            spr("unk", Math.round(ih * 0.66)) +
            "</span>"
          );
        return (
          '<span class="ai' +
          (id === cur ? " cur" : "") +
          (a[2] >= 20 ? " mx" : "") +
          '"' +
          tip(tArch(id, a, cur)) +
          ">" +
          (id === cur ? spr("br:d3", Math.round(ih * 1.35), "abr") : "") +
          sprB("a:" + id, gw - 2, ih) +
          "<b>" +
          (a[2] >= 20 ? "MAX" : a[2]) +
          "</b></span>"
        );
      })
      .join("");
    return (
      tl(
        "arch bgp" +
          (two ? " two" : "") +
          (r > 2 && !two ? " sm" : "") +
          (N ? "" : " e0"),
        W,
        two ? 2 : 1
      ) +
      '><i class="gr"></i><div class="ah" data-mw="' +
      (W - 28) +
      '"><b>' +
      N +
      "</b><i>/ " +
      ids.length +
      "</i><span>" +
      t("Archetypes awakened") +
      "</span>" +
      (mx ? "<em>" + mx + " " + t("mastered") + "</em>" : "") +
      (cur
        ? "<em>" + t("Equipped") + ": " + esc(an(D.arch[cur])) + "</em>"
        : "") +
      '</div><div class="ag" style="--c:' +
      c +
      ";--r:" +
      r +
      '">' +
      ic +
      "</div>" +
      (N ? "" : ePl("No archetypes awakened yet.", W - 90)) +
      "</div>"
    );
  }
  function wRnk(W, one) {
    const R0 = D.qs.rr[K] || [],
      R = !R0[0] && R0[1] ? [R0[1], ...R0.slice(1)] : R0,
      E = !R[0],
      up = !E && R[1] > R[0],
      kh = one ? (W < 240 ? 88 : 112) : W < 380 ? 118 : W < 480 ? 140 : 160,
      nh = one ? (W < 240 ? 34 : 46) : W < 480 ? 56 : 86,
      nw = one ? W - 26 : W < 480 ? W * 0.52 : W - 256,
      no = one ? (W < 240 ? 13 : 19) : W < 480 ? 18 : 26;
    const tp = E
      ? ""
      : tip(
          k6(
            "kr9",
            esc(qx("pop")),
            "",
            boil(KF9, 96, "", 0.16),
            '<div class="k6i">' +
              RL9.map((a, i) => [a, R[2 + i]])
                .filter((a) => a[1])
                .map(
                  (a) =>
                    '<div class="r8"><span><b>' +
                    esc(t(a[0])) +
                    "</b></span><em>" +
                    a[1][0] +
                    "<small>/" +
                    a[1][1] +
                    "</small></em></div>"
                )
                .join("") +
              "</div>"
          )
        );
    return (
      tl(
        "rnk bgp" +
          (one ? " one" : W < 480 ? " nr" : "") +
          (W < 240 ? " sm" : "") +
          (E ? " e0" : ""),
        W,
        1
      ) +
      tp +
      ' role="img" aria-label="' +
      esc(
        qx("pop") +
          (E
            ? ": " + t("Not ranked yet.")
            : " " +
              n(R[0]) +
              (up ? ", " + t("Previous rank") + " " + n(R[1]) : ""))
      ) +
      '"><i class="gr"></i><span class="kc9">' +
      spr("q:kc", Math.round(kh * 1.3)) +
      '</span><span class="kc9 b">' +
      spr("q:kc", Math.round(kh * 1.75)) +
      '</span><span class="kf9">' +
      boil(KF9, kh, "", 0.16) +
      "</span>" +
      '<span class="kl9">' +
      spr("q:brush", one ? 24 : 28) +
      '<b data-mw="' +
      Math.floor(one ? W * 0.42 : W * 0.4) +
      '">' +
      esc(qx("pop")) +
      "</b></span>" +
      (E
        ? ePl("Not ranked yet.", one ? W - 40 : 200)
        : '<div class="kn9"><span class="nr9">' +
          spr("l:no", no) +
          "</span>" +
          digFit(R[0], "rn", nw - sw9("l:no", no) - 6, nh) +
          "</div>" +
          (up
            ? '<div class="kp9"><i></i>' +
              dig(R[1], "rn", one ? 17 : W < 480 ? 20 : 26) +
              "</div>"
            : "")) +
      "</div>"
    );
  }
  const CH0 = { 1: 175, 2: 190, 3: 185, 4: 435, 5: 170, 6: 203, 8: 210 };
  function wPty(W) {
    const P = S.party.slice(0, 4),
      N = P.length,
      nav = NAV0(),
      rows = N + (nav ? 1 : 0),
      m = W >= 760 ? 3 : W >= 460 ? 2 : 1,
      z = W / 606,
      lz =
        m === 3
          ? 1.14
          : m === 2
            ? cl9(0.84 * z, 0.74, 0.84)
            : Math.min(
                1,
                (W - 30) / 290,
                (rows > 4 ? 162 : 150) / (43 * Math.max(rows, 2))
              ),
      lx = m === 3 ? 27 : 15,
      pr = lx + (N > 3 ? 287 : 273) * lz + (m === 1 ? 6 : 12),
      yb = m === 1 ? 334 - (43 * rows + 7) * lz : 0,
      f =
        m === 3
          ? 1.24
          : m === 2
            ? (N > 2 ? 0.84 : 0.96) * cl9(z, 0.83, 1)
            : (yb - 56) / 200,
      hh = (p) => ((D.sp["pc:" + p.id]?.[4] || 0) / 2) * f,
      dy = (p) => (PF0[p.id]?.[0] || 0) * f,
      T0 =
        m === 3
          ? -10
          : Math.max(0, 350 - Math.min(...P.map((p) => dy(p) + hh(p)))),
      top0 = (p) => (m === 1 ? yb - 12 - (CH0[p.id] || 190) * f : T0 + dy(p)),
      x0 = m === 1 ? 14 : pr,
      bh = Math.min(...P.slice(-2).map((p) => top0(p) + hh(p))) - yb,
      X = PX0[N] || PX0[1],
      hw = 204 * f,
      room = W - x0 - hw - (m === 1 ? 10 : 0),
      last = P[N - 1],
      s0 = last && D.sp["pc:" + last.id],
      lw = s0 ? (s0[3] / 2 - (PF0[last.id]?.[1] || 0)) * f : 0,
      sp =
        m === 3 && N > 1
          ? cl9((W - x0 - lw + 14) / (X[N - 1] - X[0]), 0.5 * f, 1.5 * f)
          : 0,
      step = N > 1 ? Math.min(room / (N - 1), 170 * f) : 0,
      ox =
        m === 3
          ? N > 1
            ? 0
            : Math.max(0, (W - x0 - lw) / 2)
          : Math.max(0, (room - step * (N - 1)) / 2),
      at = (i) => x0 + ox + (m === 3 ? (X[i] - X[0]) * sp : i * step);
    const F = P.map((p, i) => {
      const c = PF0[p.id],
        s = D.sp["pc:" + p.id];
      if (!c || !s) return "";
      return (
        '<span class="f0 q' +
        i +
        " c" +
        p.id +
        '" style="--i:' +
        i +
        ";left:" +
        (at(i) - c[1] * f).toFixed(1) +
        "px;top:" +
        top0(p).toFixed(1) +
        'px">' +
        spr("pc:" + p.id, +hh(p).toFixed(1)) +
        "</span>"
      );
    }).join("");
    const lab = m === 3 || N < 2 ? 64 : cl9(step - 8, 30, 64);
    let tn = -99;
    const T = P.map((p, i) => {
      tn =
        m === 3
          ? Math.min(
              Math.max(tn + 100, at(i) + (N > 1 ? 30 : 60) * f),
              W - 74 - 100 * (N - 1 - i)
            )
          : at(i) +
            (N > 1
              ? Math.max(4, Math.min(step, hw) / 2 - lab / 2)
              : hw / 2 - 32);
      return (
        '<span class="t0" style="--i:' +
        i +
        ";left:" +
        tn.toFixed(0) +
        'px"><u></u>' +
        spr("pl:fp", 40, "fp0") +
        sl9(i > 2 ? "w:back" : "w:front", lab, 15) +
        "</span>"
      );
    }).join("");
    return (
      tl("party bgp p" + m + (N < 2 ? " e0 lone" : ""), W, 2) +
      '><i class="gr"></i><span class="pw">' +
      sl9(
        "w:party",
        Math.min(W * (m === 1 ? 0.72 : 0.66), 600),
        m === 3 ? 66 : m === 2 ? 54 : 34
      ) +
      '</span><i class="ln0"></i><div class="fs0" style="--x:' +
      Math.round(m === 1 ? -6 : x0 - 16) +
      "px;--yb:" +
      yb.toFixed(0) +
      'px"><div class="fi0"' +
      (m === 1
        ? ' style="' +
          ["-webkit-mask", "mask"]
            .map(
              (k) =>
                k +
                ":linear-gradient(#000,#000) 0 0/100% " +
                yb.toFixed(0) +
                "px no-repeat,radial-gradient(100% 100% at 100% 0,#000 35%,transparent) " +
                pr.toFixed(0) +
                "px " +
                yb.toFixed(0) +
                "px/" +
                (W - pr).toFixed(0) +
                "px " +
                bh.toFixed(0) +
                "px no-repeat"
            )
            .join(";") +
          '"'
        : "") +
      ">" +
      F +
      '</div><span class="sh0"></span>' +
      '<span class="fl0">' +
      sprW("pl:fl", 440).repeat(2) +
      '</span><div class="fi0">' +
      T +
      "</div>" +
      (m === 1
        ? ""
        : '<span class="mb0">' +
          sl9("w:member", Math.min(300, W - x0 - 20), m === 3 ? 27 : 23) +
          "</span>") +
      '</div><div class="ls0" style="zoom:' +
      lz.toFixed(3) +
      ";left:" +
      (lx / lz).toFixed(1) +
      'px">' +
      P.map((p, i) => row0(p, i)).join("") +
      (nav ? row0(null, N, nav) : "") +
      "</div>" +
      (N < 2
        ? ePl(
            "No one else has joined yet.",
            m === 1 ? 190 : m === 3 ? 330 : 210
          )
        : "") +
      "</div>"
    );
  }
  function wBat(W, two) {
    const B = D.bt[K],
      E = !B || !B.r[0],
      r = E ? [0, 0, 0, 0] : B.r.slice(0, 4),
      top = E ? null : B.e[0],
      sm = W < 480,
      row = !two && !sm,
      x0 = sm ? (two ? 84 : 76) : row ? 104 : 128,
      c2 = W - (two ? 14 : 8),
      c1 = x0 + (c2 - x0) * 0.47,
      cw = Math.floor(two ? (c2 - x0) / 2 - 10 : (c2 - x0) / (row ? 4 : 2) - 8),
      cx = (i) =>
        two ? (i % 2 ? c2 : c1) - cw : x0 + 4 + (row ? i : i % 2) * (cw + 8),
      nz = Math.min(
        ...r.map(
          (v) =>
            (60 * (cw - 8)) /
            [...String(v)].reduce(
              (a, c, i) =>
                a +
                (D.sp["nr:" + c][3] / D.sp["nr:" + c][4]) * (i ? 0.7 : 1) * 60 -
                (i ? 3 : 0),
              0
            )
        )
      ),
      nh = sm ? (two ? 31 : 36) : two ? 42 : Math.min(60, nz * 1.25),
      gy = row ? 0 : sm ? 54 : 64,
      sh = Math.round((Math.max(W * 1.04, two ? 620 : 0) * 347) / 719);
    const tp =
      E || two
        ? ""
        : tip(
            k6(
              "kb0",
              esc(t("Most defeated")),
              "",
              "",
              '<div class="k6i">' +
                B.e
                  .slice(1, 5)
                  .map(
                    (x) =>
                      '<div class="r8"><span><b>' +
                      esc(lx(x[1])) +
                      "</b></span><em>\u00d7" +
                      x[0] +
                      "</em></div>"
                  )
                  .join("") +
                '</div><div class="k6i x0">' +
                BX0.map(
                  (a) =>
                    '<div class="r8"><span><b>' +
                    esc(t(a[0])) +
                    "</b></span><em>" +
                    n(a[1] < 0 ? B.n : B.r[a[1]]) +
                    "</em></div>"
                ).join("") +
                "</div>"
            )
          );
    const al = E
      ? t("No battles fought yet.")
      : BL0.map((a, i) => t(a) + " " + n(r[i])).join(", ") +
        ", " +
        t("Most defeated") +
        " " +
        lx(top[1]) +
        " " +
        top[0];
    const Q = two
      ? '<div class="zb2">' +
        BX0.map(
          (a) =>
            '<div><b data-mh="29">' +
            esc(t(a[0])) +
            "</b>" +
            digFit(E ? 0 : a[1] < 0 ? B.n : B.r[a[1]], "rn", 56, 17) +
            "</div>"
        ).join("") +
        "</div>"
      : "";
    return (
      tl(
        "bat bgp" +
          (two ? " two" : row ? " row" : " grd") +
          (sm ? " sm" : "") +
          (E ? " e0" : ""),
        W,
        two ? 2 : 1
      ) +
      tp +
      ' role="img" aria-label="' +
      esc(al) +
      '"><i class="gr"></i><span class="sw0" style="top:' +
      (two ? -30 : -Math.round((sh - 166) * 0.48)) +
      'px">' +
      spr("rs:sw", sh) +
      '</span><span class="ik0">' +
      spr("rs:ink", Math.round((W * (two ? 0.98 : 0.72) * 407) / 579)) +
      '</span><span class="rs0">' +
      sl9("w:result", sm ? 150 : 172, sm ? 38 : 44) +
      "</span>" +
      r
        .map(
          (v, i) =>
            '<div class="st0 p' +
            i +
            '" style="--i:' +
            i +
            ";width:" +
            cw +
            "px;left:" +
            cx(i).toFixed(0) +
            "px;top:" +
            ((row ? 14 : 6) + (i > 1 ? gy : 0)) +
            'px">' +
            spr("rs:ac", 84, "ac0") +
            num0(v, nh, cw - 8) +
            "<b " +
            (row ? 'data-mh="32"' : 'data-mw="' + (cw - 2) + '"') +
            ">" +
            esc(t(BL0[i])) +
            "</b></div>"
        )
        .join("") +
      (E
        ? ePl("No battles fought yet.", W - 80)
        : two
          ? '<div class="zb1"><i>' +
            esc(t("Most defeated")) +
            "</i>" +
            B.e
              .slice(0, 5)
              .map(
                (x) =>
                  '<div><b data-mw="' +
                  (W - 130) +
                  '">' +
                  esc(lx(x[1])) +
                  "</b><em>\u00d7</em>" +
                  dig(x[0], "rn", 15) +
                  "</div>"
              )
              .join("") +
            "</div>"
          : '<div class="sp0"><i data-mw="' +
            Math.floor(W * (row ? 0.27 : 0.5)) +
            '">' +
            esc(t("Most defeated")) +
            '</i><span><b data-mw="' +
            Math.floor(W * (sm ? 0.6 : 0.44)) +
            '">' +
            esc(lx(top[1])) +
            "</b><em>\u00d7</em>" +
            dig(top[0], "rn", row ? 22 : 17) +
            "</span></div>") +
      Q +
      "</div>"
    );
  }
  function oct(rank, sz) {
    let w = "";
    const c = sz / 2,
      r = (sz / 2) * 0.92;
    for (let i = 0; i < rank; i++) {
      const a0 = ((-112.5 + i * 45) * Math.PI) / 180,
        a1 = ((-112.5 + (i + 1) * 45) * Math.PI) / 180;
      w +=
        '<polygon points="' +
        c +
        "," +
        c +
        " " +
        (c + Math.cos(a0) * r).toFixed(1) +
        "," +
        (c + Math.sin(a0) * r).toFixed(1) +
        " " +
        (c + Math.cos(a1) * r).toFixed(1) +
        "," +
        (c + Math.sin(a1) * r).toFixed(1) +
        '"/>';
    }
    return (
      '<span class="oc" style="width:' +
      sz +
      "px;height:" +
      sz +
      'px">' +
      spr("octb", sz * 0.94, "ob") +
      '<svg width="' +
      sz +
      '" height="' +
      sz +
      '" viewBox="0 0 ' +
      sz +
      " " +
      sz +
      '">' +
      w +
      "</svg>" +
      spr("oct", sz, "oo") +
      "</span>"
    );
  }
  function fitT() {
    page.queryAll(".pf [data-fw]").forEach((e) => {
      e.style.fontSize = "";
      let f = parseFloat(getComputedStyle(e).fontSize);
      while (e.scrollWidth > e.clientWidth && f > 8) {
        f -= 0.5;
        e.style.fontSize = f + "px";
      }
    });
    page.queryAll(".pf [data-mh]").forEach((e) => {
      e.style.fontSize = "";
      const mh = +e.dataset.mh;
      let f = parseFloat(getComputedStyle(e).fontSize);
      while (e.scrollHeight > mh + 1 && f > 7) {
        f -= 0.5;
        e.style.fontSize = f + "px";
      }
    });
    page.queryAll(".pf [data-mw]").forEach((e) => {
      e.style.scale = "";
      const mw = +e.dataset.mw,
        w = e.scrollWidth;
      if (w > mw) e.style.scale = (mw / w).toFixed(3);
    });
  }
  let CMx = null,
    CKx = null;
  const MOx = [6, 7, 8, 9, 10, 11, 12];
  let CAN = 0;
  function wCal(W) {
    if (CKx !== K) {
      CKx = K;
      CMx = S.month;
    }
    const m = CMx,
      cur = m === S.month,
      sx = monthStart(S.month) + S.dom - 1,
      len = D.days[m - 1] || 30,
      st = monthStart(m),
      off = ((st % 5) + 5) % 5;
    const ix = (mm, d) => monthStart(mm) + d - 1,
      evs = (d) => D.cev.filter((e) => e[0] === m && e[1] === d),
      rgs = (idx) =>
        D.crg.filter((r) => idx >= ix(r[0], r[1]) && idx <= ix(r[2], r[3]));
    const cells = [];
    for (let i = 0; i < off; i++) cells.push('<span class="cc e"></span>');
    for (let d = 1; d <= len; d++) {
      const idx = st + d - 1,
        wd = idx % 5,
        today = cur && d === S.dom,
        past = idx < sx,
        E = evs(d),
        G = rgs(idx);
      let bar = "";
      if (G.length) {
        const r = G[0],
          a = ix(r[0], r[1]),
          z = ix(r[2], r[3]);
        bar =
          '<span class="cbar' +
          (idx === a ? " s" : idx === z ? " z" : "") +
          '">' +
          spr("cs:" + (idx === a ? "start" : idx === z ? "end" : "middle"), 9) +
          "</span>";
      }
      const tp = k6(
        "kc",
        md(String(m).padStart(2, "0"), String(d).padStart(2, "0")),
        esc(t(WDS[wd])),
        "",
        E.map(
          (e) =>
            '<div class="cev">' +
            spr("ce:event", 14) +
            "<span>" +
            esc(gx(e[2])) +
            "</span></div>"
        ).join("") +
          G.filter((r) => !E.some((e) => e[2] === r[4]))
            .map(
              (r) =>
                '<div class="cev rg">' +
                spr("cs:middle", 6) +
                "<span>" +
                esc(gx(r[4])) +
                " <small>" +
                md(r[0], r[1]) +
                "–" +
                md(r[2], r[3]) +
                "</small></span></div>"
            )
            .join("")
      );
      cells.push(
        '<span class="cc' +
          (wd === 4 ? " id" : "") +
          (past ? " ps" : "") +
          (today ? " td" : "") +
          (E.length ? " ev" : "") +
          '" style="--k:' +
          (off + d - 1) +
          '"' +
          (E.length || G.length ? tip(tp) : HB) +
          ">" +
          bar +
          (E.length ? spr("ce:event", 13, "cei") : "") +
          (today ? boil(SPL, 40, "cfl", 0.13) + spr("l:today", 9, "tdl") : "") +
          "<b>" +
          d +
          "</b></span>"
      );
    }
    const ME = D.cev.filter((e) => e[0] === m),
      nx = (cur ? ME.find((e) => e[1] >= S.dom) : null) || ME[0];
    const nxt = nx
      ? '<div class="cnx"><span class="cnd">' +
        spr("ce:event", 13) +
        "<b>" +
        md(String(nx[0]).padStart(2, "0"), String(nx[1]).padStart(2, "0")) +
        '</b></span><span class="cnn"><u data-mw="' +
        Math.floor(
          W - (W < 480 ? Math.max(W * 0.5, 194) : Math.max(W * 0.34, 210)) - 16
        ) +
        '">' +
        esc(gx(nx[2])) +
        "</u></span></div>"
      : "";
    const hdr = WDS.map(
      (w, i) =>
        "<span" +
        (i === 4 ? ' class="id"' : "") +
        '><em data-mw="' +
        Math.floor((W - 24) / 5 - 8) +
        '">' +
        esc(gx(w)) +
        "</em></span>"
    ).join("");
    return (
      '<div class="tl r2 cal bgd' +
      (W < 480 ? " nw" : "") +
      (CAN ? " cin" : "") +
      '" style="--w:' +
      W +
      "px" +
      (CAN ? ";--dx:" + CAN : "") +
      '"><i class="gr"></i>' +
      (CAN ? '<span class="cbr">' + spr("br:m2", 120) + "</span>" : "") +
      '<span class="ct" data-mw="' +
      (W - 24) +
      '">' +
      spr("l:calt", 58) +
      '</span><div class="cm">' +
      t("Month") +
      ":" +
      dig(String(m).padStart(2, "0"), "rn", 30) +
      '<span class="cmv">' +
      [-1, 1]
        .map((v) => {
          const j = MOx.indexOf(m) + v;
          return (
            '<button class="' +
            (v < 0 ? "p" : "n") +
            '" data-mm="' +
            v +
            '" aria-label="' +
            (j >= 0 && j < MOx.length ? String(MOx[j]).padStart(2, "0") : "") +
            '"' +
            (j < 0 || j >= MOx.length ? " hidden" : "") +
            "><i></i></button>"
          );
        })
        .join("") +
      "</span></div>" +
      nxt +
      '<div class="ch">' +
      hdr +
      '</div><div class="cg">' +
      cells.join("") +
      "</div></div>"
    );
  }
  const ROYAL = [12, 18, 33, 49, 53, 57];
  const ICAT_N = {
    medicine: "Medicine",
    water: "Holy water",
    growth: "Growth",
    material: "Ingredients",
    food: "Food",
    jewel: "Valuables",
    info: "Rumours",
    scenario: "Key items",
    recipe: "Recipes",
    follower: "Gifts",
    money: "Trade goods",
    bath: "Bath",
    fishing: "Fish",
    seed: "Seeds",
    persona: "Summons",
    cooking: "Dishes",
    tool: "Other",
  };
  let hbEl = null;
  function hbOff() {
    if (hbEl) {
      const b = hbEl.querySelector(":scope>.hbr");
      if (b) b.remove();
      hbEl.classList.remove("hbh");
      hbEl = null;
    }
  }
  function hbOn(el) {
    if (el === hbEl) return;
    hbOff();
    if (!el || el.classList.contains("tl") || el.closest(".camp")) return;
    const r = el.getBoundingClientRect(),
      hh = Math.max(44, Math.min(130, r.height * 2.3)),
      f = D.sp[SPL[0]],
      w = (f[3] * hh) / f[4],
      sx = Math.max(0.9, Math.min(5, (r.width * 1.3) / w));
    if (getComputedStyle(el).position === "static")
      el.style.position = "relative";
    el.classList.add("hbh");
    el.insertAdjacentHTML(
      "afterbegin",
      boil(SPL, Math.round(hh), "hbr", 0.13).replace(
        'style="',
        'style="--sx:' + sx.toFixed(2) + ";"
      )
    );
    hbEl = el;
  }
  const NS = 21,
    IX8 = {},
    PQ8 = {},
    IM8 = {},
    TN8 = {};
  let EM8 = 0,
    FK8 = -1,
    RF8 = 0,
    TO8 = null;
  const sl8 = (k) => (EM8 ? null : D.sv.sv[K][k]),
    tx8 = () => D.sv.tx,
    ld8 = () => D.sv.ld[L] || D.sv.ld.en;
  const FT8 = () =>
    L === "ja"
      ? '"Yu Mincho","Yu Gothic","MS PMincho"'
      : L === "ko"
        ? '"Batang","Malgun Gothic"'
        : L === "zh"
          ? '"SimSun","Microsoft YaHei"'
          : '"Times New Roman"';
  function im8(u) {
    if (!IM8[u]) {
      const m = (IM8[u] = new Image());
      m.onload = () => dr8();
      m.src = u;
    }
    return IM8[u];
  }
  function tn8(k, c) {
    const m = im8(asset(D.sv.at[0]));
    if (!m.complete || !m.naturalWidth) return null;
    const id = k + c;
    if (!TN8[id]) {
      const [x, y, w, h] = D.sv.at[1][k],
        o = document.createElement("canvas");
      o.width = w;
      o.height = h;
      const g = o.getContext("2d");
      g.drawImage(m, x, y, w, h, 0, 0, w, h);
      g.globalCompositeOperation = "source-in";
      g.fillStyle = c;
      g.fillRect(0, 0, w, h);
      TN8[id] = o;
    }
    return TN8[id];
  }
  function im(x, k, c, a, b, w, h) {
    const o = tn8(k, c);
    if (o) x.drawImage(o, a, b, w || o.width, h || o.height);
  }
  function ds8(x, s, c, a, b, h, r) {
    let W = 0;
    const q = [...s].map((v) => {
      const w =
        v === "/"
          ? h * 0.86
          : v === ":"
            ? h * 0.42
            : (D.sv.at[1][v][2] / 64) * h;
      const o = [v, W, w];
      W += w * (v === "/" ? 0.72 : v === ":" ? 1 : 0.985);
      return o;
    });
    const p = r ? a - W : a;
    q.forEach(([v, u, w]) => {
      if (v === "/")
        im(x, "sl", c, p + u - h * 0.1, b - h * 0.04, h * 0.82, h * 1.1);
      else if (v === ":") {
        x.fillStyle = c;
        for (const y of [0.32, 0.74]) {
          x.beginPath();
          x.arc(p + u + w / 2, b + h * y, h * 0.115, 0, 7);
          x.fill();
        }
      } else im(x, v, c, p + u, b, w, h);
    });
    return W;
  }
  function tt8(x, s, c, a, b, z, mw, al) {
    x.font = z + "px MxC," + FT8() + ",serif";
    x.fillStyle = c;
    const w = x.measureText(s).width,
      f = Math.min(1, mw / w);
    x.save();
    x.translate(al === "c" ? a - (w * f) / 2 : al === "r" ? a - w * f : a, b);
    x.scale(f, 1);
    x.fillText(s, 0, 0);
    x.restore();
    return w * f;
  }
  let SW = 918;
  const cm8 = () => SW < 640,
    wd8 = () => (cm8() ? 1200 : 1920),
    ht8 = () => (350 * wd8()) / SW,
    LY8 = () =>
      cm8() ? { x: 14, w: 1140, ph: 1 } : { x: 523, w: 1262, ph: 0 };
  const CU8 = () => {
      const m =
        IM8.cu ||
        (IM8.cu = Object.assign(new Image(), {
          onload: () => dr8(),
          src: asset(D.sv.cu.u),
        }));
      return m.complete && m.naturalWidth ? m : null;
    },
    cu8 = (x, i, Y, G) => {
      const m = CU8(),
        q = D.sv.cu;
      if (m)
        x.drawImage(
          m,
          0,
          i * (q.h + 1),
          q.w,
          q.h,
          G.ph ? G.x - 126 : 340,
          Y - 45,
          G.ph ? 1330 : 1578,
          200
        );
    };
  function row8(x, k, G, sel) {
    const s = sl8(k),
      W = "#ffffff",
      I = "#4d4b4a",
      ph = G.ph,
      R = G.w,
      N8 = Math.round(R * 0.65);
    if (sel < 1) {
      x.fillStyle = "rgba(8,16,17," + (0.42 - 0.42 * sel) + ")";
      x.fillRect(140, 0, R - 146, 129);
    }
    im(x, "ld", W, 139, -1, R - 80, 3);
    im(x, "ld", "rgba(255,255,255,.75)", 150, 127, R - 90, 2);
    if (sel > 0) {
      x.save();
      x.globalAlpha *= sel;
      im(x, "lf", W, 0, 127, R + 4, 7);
      x.restore();
    }
    im(x, "tb", k ? W : "#5b7b8f", 0, 1, 150, 130);
    if (k) {
      im(x, "no", "#5f5c5b", 4, 70, 41, 12);
      ds8(x, String(k).padStart(2, "0"), "#5f5c5b", 43, 46, 37);
    } else {
      im(x, "au", W, 36, 24, 64, 64);
      tt8(x, tx8().au, W, 68, 110, 18, 122, "c");
    }
    if (!s) {
      im(x, "ld", "rgba(255,255,255,.4)", 168, 52, R - 200, 1.5);
      im(x, "nn", "rgba(255,255,255,.42)", ph ? 300 : 268, 76, 214, 38);
      return;
    }
    im(x, "ln", "rgba(255,255,255,.85)", 169, 52, ph ? 560 : 652, 2);
    tt8(x, D.sv.pl[s.p] || s.p || "", W, 169, 45, 27.5, ph ? 560 : 636);
    const dy = 62;
    if (s.m) {
      ds8(
        x,
        String(s.m).padStart(2, "0") + "/" + String(s.d).padStart(2, "0"),
        W,
        165,
        dy + 2,
        46
      );
      im(x, "dp", W, 411, dy + 7, 167, 32);
      tt8(x, tx8().wd[s.w], I, 494, dy + 31, 25, 146, "c");
      x.fillStyle = W;
      const y = dy + 12;
      [
        [588, 1],
        [0, -1],
      ].forEach(([a, d], i) => {
        const e = i ? 608 + tw8 : a;
        x.beginPath();
        if (d > 0) {
          x.moveTo(e + 8, y);
          x.lineTo(e, y);
          x.lineTo(e, y + 22);
          x.lineTo(e + 8, y + 22);
          x.quadraticCurveTo(e + 2, y + 11, e + 8, y);
        } else {
          x.moveTo(e, y);
          x.lineTo(e + 8, y);
          x.lineTo(e + 8, y + 22);
          x.lineTo(e, y + 22);
          x.quadraticCurveTo(e + 6, y + 11, e, y);
        }
        x.fill();
        if (!i)
          tw8 = tt8(x, tx8().tm[s.z], W, 602, dy + 31, 25, ph ? 130 : 200);
      });
    }
    im(x, "df", W, N8 - 9, 3, ph ? 354 : 417, 24);
    tt8(x, tx8().df[s.df], "#2c2a29", N8 + 7, 22, 23, ph ? 230 : 270);
    const pr = R - 45;
    im(
      x,
      "ln",
      "rgba(255,255,255,.8)",
      ph ? R - 270 : R - 338,
      52,
      ph ? 222 : 290,
      2
    );
    const w = ds8(x, pt2(s.s), W, pr, 27, 25, 1);
    if (!ph) tt8(x, tx8().pt, W, pr - w - 7, 52, 20.5, 120, "r");
    im(x, "hn", W, N8 + 9, dy + 1, ph ? 200 : 246, 49);
    tt8(
      x,
      s.n,
      "#6b6867",
      N8 + 9 + (ph ? 100 : 125),
      dy + 35,
      27,
      ph ? 178 : 226,
      "c"
    );
    const lw = ds8(x, String(s.lv).padStart(2, "0"), W, pr, dy + 6, 40, 1);
    im(x, "lv", W, ph ? pr - lw - 36 : N8 + 261, dy + 34, 32, 12);
  }
  let tw8 = 0;
  const vis8 = () => Math.max(1, Math.floor((ht8() - 190) / 167.5));
  function dr8(z) {
    const a = page.query("#pf .sv8:not(.e8) .cv8"),
      b = !z && page.query("#pf .e8 .cv8"),
      q = TO8;
    if (a && PQ8[K]) pn8(a, PQ8[K]);
    if (b) {
      EM8 = 1;
      TO8 = null;
      try {
        pn8(b, { p: -9, s: 0 });
      } finally {
        EM8 = 0;
        TO8 = q;
      }
    }
  }
  function pn8(c, o) {
    const Wd = wd8(),
      H = ht8(),
      G = LY8(),
      z = (SW / Wd) * Math.min(2, Math.max(1, devicePixelRatio || 1)),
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
    const { p: P, s: S } = o,
      y0 = 194,
      yk = (k) => y0 + (k - S) * 167.5,
      T = performance.now(),
      q = D.sv.cu,
      rm = RM8.matches,
      em = EM8;
    if (!em) {
      if (!rm && CU8())
        OL8 = OL8.filter((v) => {
          const f = (T - v.t) / 67;
          if (f >= 1 || v.k === P) return false;
          const y = yk(v.k);
          if (y < 150 || y > H) return false;
          const l = G.ph ? G.x - 126 : 340,
            e = l + 220 + f * f * (G.ph ? 900 : 1500),
            r = G.ph ? 1250 : 1918;
          x.save();
          x.beginPath();
          x.rect(l, y - 45, e - l, 200);
          x.clip();
          x.globalAlpha = 0.5 * (1 - f);
          cu8(x, q.e, y, G);
          x.restore();
          x.save();
          x.beginPath();
          x.rect(e, y - 45, r - e, 200);
          x.clip();
          cu8(x, q.e, y, G);
          x.restore();
          return true;
        });
      if (P >= 0) {
        const a = T - NT8,
          i = rm
            ? q.e
            : a < 33
              ? 0
              : a < 58
                ? 1
                : a < 92
                  ? 2
                  : q.e + (Math.floor((a - 92) / 100) % q.n),
          y = yk(P);
        if (y > 120 && y < H) cu8(x, i, y, G);
      }
    }
    for (
      let k = Math.max(0, Math.floor(S) - 1);
      k < Math.min(NS, Math.ceil(S) + vis8() + 2);
      k++
    ) {
      const y = y0 + (k - S) * 167.5,
        a = Math.max(0, Math.min(1, (y - 90) / 90));
      if (a <= 0 || y > H) continue;
      x.save();
      x.globalAlpha = a;
      x.translate(G.x, y);
      row8(x, k, G, k === P ? 1 : 0);
      x.restore();
    }
  }
  function sy8() {
    const e = page.query("#pf .sv8");
    if (e) {
      const i = IX8[K];
      e.setAttribute("aria-valuenow", i + 1);
      e.setAttribute("aria-valuetext", ar8(i));
      e.querySelector(".tk8").style.setProperty(
        "--i8",
        (TO8 ? TO8.s1 : PQ8[K].s) / (NS - vis8())
      );
    }
  }
  const RM8 = matchMedia("(prefers-reduced-motion:reduce)");
  let OL8 = [],
    NT8 = 0;
  const kk8 = () => {
    if (!RF8) RF8 = requestAnimationFrame(st8);
  };
  const mv8 = (p, s) => {
    const o = PQ8[K],
      n = performance.now();
    if (o.p !== p) {
      if (o.p >= 0) OL8.push({ k: o.p, t: n });
      o.p = p;
      NT8 = n;
    }
    if (RM8.matches || o.s === s) {
      TO8 = null;
      PQ8[K] = { p, s };
      if (RM8.matches) {
        OL8 = [];
        dr8();
        return;
      }
      dr8(1);
    } else
      TO8 = {
        k: K,
        s0: o.s,
        s1: s,
        t: n,
        d: Math.min(260, 150 + Math.abs(s - o.s) * 22),
      };
    kk8();
  };
  const se8 = () => (TO8 && TO8.k === K ? TO8.s1 : PQ8[K].s);
  function scr8(s) {
    s = Math.max(0, Math.min(NS - vis8(), s));
    if (s === se8()) return;
    FK8 = -1;
    mv8(-9, s);
    sy8();
  }
  function foc8(i) {
    if (!PQ8[K]) return;
    FK8 = i;
    if (i >= 0) IX8[K] = i;
    mv8(i < 0 ? -9 : i, se8());
    sy8();
  }
  function go8(i) {
    i = Math.max(0, Math.min(NS - 1, i));
    const v = vis8();
    let s = se8();
    if (i - s > v - 1) s = i - v + 1;
    if (i - s < 1) s = i - 1;
    s = Math.max(0, Math.min(NS - v, s));
    FK8 = IX8[K] = i;
    mv8(i, s);
    sy8();
  }
  let LT8 = -1;
  function st8(n) {
    RF8 = 0;
    if (page.signal.aborted) return;
    const o = TO8,
      q = PQ8[K];
    if (o && o.k !== K) {
      TO8 = null;
      OL8 = [];
      dr8();
      return;
    }
    if (o) {
      const f = Math.max(0, Math.min(1, (n - o.t) / o.d));
      q.s = o.s0 + (o.s1 - o.s0) * (1 - Math.pow(1 - f, 3));
      if (f >= 1) {
        q.s = o.s1;
        TO8 = null;
      }
    }
    const a = performance.now() - NT8,
      t = a < 92 ? -a : Math.floor((a - 92) / 100),
      e = page.query("#pf .sv8:not(.e8)");
    if (o || OL8.length || t !== LT8) {
      LT8 = t;
      dr8(1);
    }
    if (TO8 || OL8.length || (q.p >= 0 && e && !e.classList.contains("zz")))
      kk8();
  }
  function hit8(e) {
    const c = page.query("#pf .cv8");
    if (!c) return -1;
    const r = c.getBoundingClientRect(),
      x = ((e.clientX - r.left) / r.width) * wd8(),
      y = ((e.clientY - r.top) / r.height) * ht8(),
      G = LY8(),
      s = PQ8[K].s;
    if (x < G.x || x > G.x + G.w || y < 190) return -1;
    const f = (y - 194) / 167.5 + s,
      k = Math.floor(f);
    return (f - k) * 167.5 < 134 && k >= 0 && k < NS ? k : -1;
  }
  function ar8(i) {
    const s = sl8(i),
      X = tx8(),
      n = (i ? t("Slot") + " " + i : X.au) + ": ";
    if (!s) return n + t("Empty");
    return (
      n +
      [
        s.m
          ? String(s.m).padStart(2, "0") +
            "/" +
            String(s.d).padStart(2, "0") +
            ", " +
            X.wd[s.w] +
            ", " +
            X.tm[s.z]
          : "",
        D.sv.pl[s.p] || s.p,
        X.df[s.df],
        "Lv " + s.lv,
        s.n,
        X.pt + " " + pt2(s.s),
      ]
        .filter(Boolean)
        .join(", ")
    );
  }
  function sv8(W, em) {
    SW = W;
    if (!em && IX8[K] == null) IX8[K] = S.slot;
    if (!em) {
      const i = IX8[K];
      const o = PQ8[K];
      TO8 = null;
      OL8 = [];
      FK8 = -1;
      PQ8[K] = {
        p: -9,
        s: o
          ? Math.min(NS - vis8(), Math.round(o.s))
          : Math.max(0, Math.min(NS - vis8(), i - 2)),
      };
    }
    const i = em ? 0 : IX8[K],
      l = ld8(),
      z = SW / wd8(),
      H = ht8(),
      cm = cm8() ? " cm" : "",
      tx = cm8() ? 1176 : 1844,
      th = H - 262 - 96,
      kh = Math.round(th * 0.27),
      vs = ' style="--w:' + W + 'px"',
      ab = (y) =>
        ' style="left:' +
        Math.min(W - 21, tx * z - 9).toFixed(1) +
        "px;top:" +
        y.toFixed(1) +
        'px"';
    return (
      (em
        ? '<div class="tl r2 sv8 e8' +
          cm +
          '"' +
          vs +
          ' role="img" aria-label="' +
          esc(t("No saves yet.")) +
          '">'
        : '<div class="tl r2 sv8' +
          cm +
          '"' +
          vs +
          ' tabindex="0" role="slider" aria-orientation="vertical" aria-valuemin="1" aria-valuemax="' +
          NS +
          '" aria-valuenow="' +
          (i + 1) +
          '" aria-valuetext="' +
          esc(ar8(i)) +
          '" aria-label="' +
          esc(t("Saves")) +
          '">') +
      '<canvas class="cv8"></canvas><div class="ld8" style="transform:scale(' +
      z.toFixed(5) +
      ')"><i class="lt8" style="--k:' +
      Math.min(1, 1168 / l[1]) +
      ";width:" +
      l[1] +
      "px;height:" +
      l[2] +
      "px;background-image:url(" +
      asset(l[0]) +
      ')"></i><span class="qm8">' +
      esc(tx8().q) +
      '</span><span class="tr8" style="left:' +
      tx +
      "px;height:" +
      th.toFixed(0) +
      "px;--th:" +
      kh +
      "px;--tt:" +
      (th - kh).toFixed(0) +
      'px"><i class="tk8" style="--i8:' +
      (em ? 0 : PQ8[K].s / (NS - vis8())) +
      '"></i></span></div>' +
      (em
        ? ePl("No saves yet.", 420)
        : '<button class="ab8 up"' +
          ab(262 * z - 24) +
          ' data-v8="-1" tabindex="-1" aria-label="' +
          esc(t("Previous")) +
          '"></button><button class="ab8 dn"' +
          ab((262 + th) * z + 4) +
          ' data-v8="1" tabindex="-1" aria-label="' +
          esc(t("Next")) +
          '"></button>') +
      "</div>"
    );
  }

  page.listen("click", (e) => {
    const c = e.target.closest(".sv8:not(.e8)");
    if (!c) return;
    const b = e.target.closest("[data-v8]");
    if (b) {
      scr8(se8() + 3 * b.dataset.v8);
      return;
    }
    const h = hit8(e);
    if (h >= 0 && h !== FK8) foc8(h);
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
  let FK9 = -1,
    QG = { m: 3 };
  const qg9 = (W) => {
    const m = W >= 700 ? 3 : W >= 480 ? 2 : 1,
      dw = Math.round(W * (m === 3 ? 0.66 : m === 2 ? 0.615 : 1)),
      qz = m === 3 ? 1 : m === 2 ? cl9((dw - 16) / 388, 0.72, 1) : 0.78;
    return {
      W,
      m,
      dw,
      lw: m === 1 ? W - 40 : W - dw - (m === 3 ? 42 : 30),
      qz,
    };
  };
  const QI9 = {},
    QT9 = {},
    QN9 = () => (QG.m === 1 ? 3 : 8),
    QR9 = () => (QG.m === 1 ? 32 : 36);
  const qx = (k) => lx(D.qs.s[k]);
  const qL9 = () => {
    const l = D.qs.sv[K] || [],
      o = [1, 0, 2, 3];
    return l
      .slice()
      .sort(
        (a, b) =>
          o.indexOf(a[1]) - o.indexOf(b[1]) ||
          b[3] * 40 + b[4] - (a[3] * 40 + a[4]) ||
          b[0] - a[0]
      );
  };
  const rt9 = (s) =>
    esc(s).replace(/\{(\d)([^}]*)\}/g, '<em class="c$1">$2</em>');
  const sl9 = (k, w, h) => {
    const s = D.sp[L !== "en" && D.sp[k + "@" + L] ? k + "@" + L : k],
      z = Math.min(w / s[3], h / s[4]);
    return spr(k, +(s[4] * z).toFixed(1));
  };
  const QK9 = ["prog", "rep", "done", "exp"];
  const qSt = (s) => qx(["acc", "rep", "done", "exp"][s]);
  function left9(m, d) {
    let a = S.month,
      b = S.dom,
      c = 0;
    if (m * 40 + d < a * 40 + b) return -1;
    while ((a !== m || b !== d) && c < 400) {
      b++;
      c++;
      if (b > (D.days[a - 1] || 30)) {
        b = 1;
        a = a === 12 ? 1 : a + 1;
      }
    }
    return c;
  }
  const dz9 = (v, k, h) => {
    const s = String(v).padStart(k, "0"),
      i = s.length - String(v).length;
    return [...s]
      .map(
        (c, j) =>
          "<span" +
          (j < i ? ' class="z9"' : "") +
          ">" +
          spr("rn:" + c, h) +
          "</span>"
      )
      .join("");
  };
  function mon9(v) {
    const s = String(v).padStart(7, "0"),
      i = 7 - String(v).length;
    return [...s]
      .map(
        (c, j) =>
          "<span" +
          (j < i ? ' class="z9"' : "") +
          ">" +
          spr("rn:" + c, 15) +
          (j === 0 || j === 3 ? "<b>,</b>" : "") +
          "</span>"
      )
      .join("");
  }
  const VK9 = ["Courage", "Wisdom", "Tolerance", "Eloquence", "Imagination"];
  function rew9(q, cl) {
    const r = [];
    if (q.i) {
      const I = D.qs.it[q.i[0]],
        d = lx(I[2]);
      r.push(
        '<div class="i9"' +
          (d
            ? tip(
                k6(
                  "kq",
                  esc(lx(I[1])),
                  "",
                  spr("i:" + I[0], 110),
                  "<p>" + esc(d) + "</p>"
                )
              )
            : "") +
          ">" +
          spr("i:" + I[0], 15, "ic9") +
          '<b data-mw="' +
          iw9(I[0]) +
          '">' +
          esc(lx(I[1])) +
          '</b><span class="x9">×' +
          dz9(q.i[1], 2, 14) +
          "</span></div>"
      );
    }
    if (q.v != null)
      r.push(
        '<div class="i9 v">' +
          spr(vk9(q.v), 17, "ic9") +
          '<b data-mw="138">' +
          esc(lx(D.qs.s.inc[0])).replace(
            "{}",
            "<em>" + esc(gx(VK9[q.v])) + "</em>"
          ) +
          "</b></div>"
      );
    if (q.m)
      r.push(
        '<div class="i9 m">' +
          spr("cmon", 14, "ic9") +
          '<span class="dg">' +
          mon9(q.m) +
          "</span></div>"
      );
    return r.length
      ? '<div class="rw9">' +
          spr("q:chest", 62, "ch9") +
          '<span class="rl9">' +
          sl9(cl ? "q:get" : "q:reward", 128, 18) +
          '</span><i class="gl9"></i><i class="gd9"></i><div class="ri9">' +
          r.join("") +
          "</div></div>"
      : "";
  }
  const iw9 = (k) => {
    const s = D.sp["i:" + k];
    return Math.round(105 - (15 * s[3]) / s[4]);
  };
  const vk9 = (i) => "v:" + VICON[VK9[i]];
  function det9(x) {
    const q = D.qs.q[x[0]],
      cl = x[1] === 2,
      dl = q.d && !cl ? left9(q.d[0], q.d[1]) : -1;
    return (
      '<div class="tb9">' +
      spr("q:brush", QG.m === 3 ? 28 : 24, "br9") +
      spr(q.c === 5 ? "q:cats" : "q:cat", QG.m === 3 ? 28 : 24, "ct9") +
      '<span class="cn9"><b data-mw="' +
      (QG.m === 3 ? 78 : 62) +
      '">' +
      esc(lx(D.qs.s.cat[q.c])) +
      '</b></span><b class="tn9" data-mw="' +
      Math.floor(
        QG.m === 3 ? QG.dw - 156 - 146 : QG.dw - (QG.m === 2 ? 116 : 130)
      ) +
      '">' +
      esc(lx(q.n)) +
      "</b></div>" +
      '<div class="bd9" data-mh="' +
      (QG.m === 3 ? (cl ? 112 : 92) : QG.m === 2 ? (cl ? 110 : 88) : 62) +
      '">' +
      rt9(lx(q.t[x[2]])) +
      "</div>" +
      '<div class="bx9' +
      (cl ? " c" : "") +
      '">' +
      (cl
        ? ""
        : '<div class="dl9"><span>' +
          sl9("q:limit", 110, 12) +
          "</span>" +
          (q.d
            ? '<div class="dd9">' +
              dig(
                String(q.d[0]).padStart(2, "0") +
                  "/" +
                  String(q.d[1]).padStart(2, "0"),
                "rn",
                24
              ) +
              "</div>" +
              (dl >= 0
                ? '<div class="lf9"><b data-mw="78">' +
                  esc(qx("dl")) +
                  "</b>" +
                  dz9(dl, 3, 12) +
                  "</div>"
                : "")
            : "<p>" + esc(qx("nd")) + "</p>") +
          "</div>") +
      '<div class="rk9" role="img" aria-label="' +
      esc(t("Rank")) +
      " " +
      q.r +
      '/10"><span>' +
      sl9("q:rankw", 110, 12) +
      '</span><div class="rf9">' +
      spr("q:rank", 45) +
      Array.from(
        { length: q.r },
        (_, i) =>
          '<i style="--n:' + i + '">' + spr(cl ? "q:rw" : "q:rg", 17) + "</i>"
      ).join("") +
      "</div></div></div>" +
      rew9(q, cl)
    );
  }
  const wd9 = (c) =>
    '<span class="wk9">' +
    (() => {
      const k = c ? "q:clear" : "q:start",
        s = D.sp[L !== "en" && D.sp[k + "@" + L] ? k + "@" + L : k],
        w = Math.min(
          QG.m === 3
            ? 440
            : QG.m === 2
              ? QG.dw - 30
              : Math.min(232, QG.W - 180),
          s[3] * 0.63,
          ((QG.m === 1 ? 40 : 74) * s[3]) / s[4]
        );
      return spr(k, +((s[4] * w) / s[3]).toFixed(1));
    })() +
    "</span>";
  function row9(x, i, c) {
    const q = D.qs.q[x[0]];
    return (
      '<button class="r9 s' +
      x[1] +
      '" role="option" tabindex="-1" aria-selected="' +
      (i === c) +
      '" data-r9="' +
      i +
      '" aria-label="' +
      esc(lx(q.n) + ", " + qSt(x[1])) +
      '"><span class="ik9">' +
      spr("q:" + QK9[x[1]], 14) +
      '</span><span class="nm9" data-mh="33">' +
      esc(lx(q.n)) +
      "</span></button>"
    );
  }
  const sb9 = (N) => {
    const h = QN9() * QR9(),
      b = Math.max(18, (QN9() / N) * h);
    return [b, ((h - b) * QT9[K]) / Math.max(1, N - QN9())];
  };
  function wQst(W) {
    QG = qg9(W);
    if (!qL9().length) QG.dw = W;
    const l = qL9(),
      N = l.length,
      E = !N;
    if (!E && QI9[K] == null) {
      QI9[K] = 0;
      QT9[K] = 0;
    }
    FK9 = -1;
    const c = E ? 0 : QI9[K],
      cl = !E && l[c][1] === 2;
    if (!E) QT9[K] = Math.max(0, Math.min(Math.max(0, N - QN9()), QT9[K]));
    const n9 = (s) => l.filter((x) => x[1] === s).length;
    return (
      '<div class="tl r2 qs9 q' +
      QG.m +
      (cl ? " clr" : "") +
      (E ? " e9" : "") +
      '" style="--w:' +
      W +
      "px;--dw:" +
      QG.dw +
      "px;--lw:" +
      QG.lw +
      "px;--rn:" +
      QN9() +
      ";--rh:" +
      QR9() +
      "px;--qz:" +
      QG.qz.toFixed(3) +
      '"' +
      (E
        ? ' role="img" aria-label="' + esc(qx("none")) + '"'
        : ' tabindex="0" role="listbox" aria-label="' +
          esc(t("Quests")) +
          '"') +
      '><i class="gr"></i><i class="sh9"></i>' +
      '<div class="ar9"><span class="k0">' +
      spr("q:ink0", QG.m === 3 ? 400 : 311) +
      '</span><span class="k1">' +
      spr("q:ink1", QG.m === 3 ? 400 : 311) +
      '</span><span class="cc9">' +
      spr("q:circ", QG.m === 3 ? 310 : 255) +
      '</span></div><i class="sl9"></i><i class="hl9"></i><span class="ac9">' +
      spr("q:arc", 416) +
      "</span>" +
      '<div class="wd9">' +
      (E
        ? '<span class="wk9 q">' +
          word("quest", QG.m === 3 ? 66 : QG.m === 2 ? 50 : 34) +
          "</span>"
        : wd9(cl)) +
      "</div>" +
      (E
        ? '<div class="epl">' +
          boil(SPL, 46, "epb", 0.13) +
          '<b data-mw="' +
          Math.min(420, W - 80) +
          '">' +
          esc(qx("none")) +
          "</b></div>"
        : '<span class="sp9">' +
          spr("q:plate", QG.m === 3 ? 17 : 15) +
          '<b data-mw="96">' +
          esc(qSt(l[c][1])) +
          '</b></span><div class="dt9" aria-live="polite">' +
          det9(l[c]) +
          "</div>" +
          '<div class="hd9">' +
          [1, 0, 2, 3]
            .map((s) => [s, n9(s)])
            .filter((a) => a[1])
            .map(
              (a) =>
                '<span role="img" aria-label="' +
                esc(qSt(a[0]) + " " + a[1]) +
                '">' +
                spr("q:" + QK9[a[0]], 14) +
                dig(a[1], "rn", 17) +
                "</span>"
            )
            .join("") +
          "</div>" +
          '<div class="vw9"><div class="ls9" style="transform:translateY(' +
          -QT9[K] * QR9() +
          'px)"><span class="cu9" hidden style="transform:translateY(' +
          c * QR9() +
          'px)">' +
          boil(
            SPL,
            QG.m === 1 ? 44 : 50,
            "cb9",
            0.13,
            "--sx:" +
              (
                (QG.lw + 26) /
                ((D.sp[SPL[0]][3] * 50) / D.sp[SPL[0]][4])
              ).toFixed(2)
          ) +
          "</span>" +
          l.map((x, i) => row9(x, i, c)).join("") +
          "</div></div>" +
          (N > QN9()
            ? '<span class="sb9"><i style="height:' +
              sb9(N)[0].toFixed(1) +
              "px;top:" +
              sb9(N)[1].toFixed(1) +
              'px"></i></span><button class="ab9 up" data-a9="-1" tabindex="-1" aria-label="' +
              esc(t("Previous")) +
              '"></button><button class="ab9 dn" data-a9="1" tabindex="-1" aria-label="' +
              esc(t("Next")) +
              '"></button>'
            : "")) +
      "</div>"
    );
  }
  function scr9(s) {
    const e = page.query("#pf .qs9"),
      N = qL9().length;
    if (!e || !N) return;
    s = Math.max(0, Math.min(Math.max(0, N - QN9()), s));
    if (s === QT9[K]) return;
    QT9[K] = s;
    e.querySelector(".ls9").style.transform =
      "translateY(" + -s * QR9() + "px)";
    const b = e.querySelector(".sb9 i");
    if (b) b.style.top = sb9(N)[1].toFixed(1) + "px";
  }
  function foc9(i) {
    const e = page.query("#pf .qs9"),
      o = FK9;
    FK9 = i;
    if (!e) return;
    const c = e.querySelector(".cu9");
    if (!c) return;
    e.querySelectorAll(".r9").forEach((r, k) =>
      r.classList.toggle("on", k === i)
    );
    c.hidden = i < 0;
    if (i < 0) return;
    if (o < 0) c.style.transition = "none";
    c.style.transform = "translateY(" + i * QR9() + "px)";
    if (o < 0) {
      void c.offsetWidth;
      c.style.transition = "";
    }
  }
  function go9(i, k) {
    const e = page.query("#pf .qs9"),
      l = qL9(),
      N = l.length;
    if (!e || !N) return;
    i = Math.max(0, Math.min(N - 1, i));
    if (k) {
      const s = QT9[K],
        v = QN9();
      scr9(i > s + v - 1 ? i - v + 1 : Math.min(i, s));
      foc9(i);
    }
    if (i === QI9[K]) return;
    const o = l[QI9[K]][1] === 2,
      c = l[i][1] === 2;
    QI9[K] = i;
    e.querySelectorAll(".r9").forEach((r, k) =>
      r.setAttribute("aria-selected", k === i)
    );
    if (o !== c) {
      e.classList.toggle("clr", c);
      e.querySelector(".wd9").innerHTML = wd9(c);
    }
    const p = e.querySelector(".sp9 b");
    p.textContent = qSt(l[i][1]);
    const d = e.querySelector(".dt9");
    d.innerHTML = det9(l[i]);
    d.classList.remove("go");
    void d.offsetWidth;
    d.classList.add("go");
    fitT();
  }
  page.listen("click", (e) => {
    const a = e.target.closest("#pf [data-a9]");
    if (a) {
      scr9(QT9[K] + 3 * a.dataset.a9);
      return;
    }
    const r = e.target.closest("#pf [data-r9]");
    if (r) {
      go9(+r.dataset.r9);
      foc9(+r.dataset.r9);
    }
  });
  page.listen("keydown", (e) => {
    const c = e.target.closest("#pf .qs9:not(.e9)");
    if (!c) return;
    const v = { ArrowDown: 1, ArrowUp: -1, PageDown: QN9(), PageUp: -QN9() }[
      e.key
    ];
    if (v) {
      e.preventDefault();
      go9(FK9 < 0 ? QI9[K] : QI9[K] + v, 1);
    } else if (e.key === "Home" || e.key === "End") {
      e.preventDefault();
      go9(e.key === "Home" ? 0 : qL9().length - 1, 1);
    }
  });

  const KF9 = ["q:kf1", "q:kf2", "q:kf3", "q:kf4"];
  const RL9 = ["Debates won", "Duels won", "Coliseum ranks", "Relics found"];
  const PX0 = {
      1: [400],
      2: [312, 448],
      3: [286, 365, 466],
      4: [288, 371, 455, 521],
    },
    PF0 = {
      1: [106, 0],
      2: [55, 44],
      3: [20, 18],
      4: [-132.6, 7],
      5: [72, 0],
      6: [84, 2],
      8: [20, 1],
    };
  const NAV0 = () => {
    const f = S.followers.find((x) => x.name === "Gallica");
    return f && f.rank > 0 ? gx(f.name) : "";
  };
  const br0 = (v, m) =>
    '<i style="width:' +
    Math.max(0, Math.min(100, (v / Math.max(1, m)) * 100)).toFixed(1) +
    '%"></i>';
  function row0(p, i, nav) {
    const st = ' style="--i:' + i + '"',
      ro = sl9(nav ? "w:guide" : i ? "w:pty" : "w:leader", 42, 12),
      b = i > 2;
    const base =
      '<span class="bg0">' +
      spr("pl:bg", 43) +
      '</span><span class="br0">' +
      boil(["cu:1", "cu:2", "cu:3", "cu:4"], 64, "", 0.13) +
      "</span>" +
      spr("pl:fg", 43, "fg0") +
      '<span class="ro0">' +
      ro +
      "</span>";
    if (nav)
      return (
        '<div class="r0 nv"' +
        st +
        ">" +
        base +
        '<b class="n0" data-mw="205">' +
        esc(nav) +
        "</b></div>"
      );
    return (
      '<div class="r0 q' +
      i +
      (i ? "" : " d") +
      (b ? " bk" : "") +
      '"' +
      st +
      tip(tMem(p)) +
      ">" +
      spr("pl:tri", 38, "tr0") +
      base +
      '<b class="n0" data-mw="' +
      (p.lv > 99 ? 130 : 150) +
      '">' +
      esc(pname(p)) +
      "</b>" +
      '<span class="h0 hp" role="img" aria-label="HP ' +
      p.hp +
      "/" +
      p.hpMax +
      '">' +
      dig(p.hp, "gh", 10) +
      "<u>" +
      br0(p.hp, p.hpMax) +
      '</u></span><span class="h0 mp" role="img" aria-label="MP ' +
      p.mp +
      "/" +
      p.mpMax +
      '">' +
      dig(p.mp, "gm", 10) +
      "<u>" +
      br0(p.mp, p.mpMax) +
      "</u></span>" +
      '<span class="lv0" role="img" aria-label="Lv ' +
      p.lv +
      '">' +
      spr("l:lv", 7.5) +
      dig(String(p.lv).padStart(2, "0"), "rn", 14) +
      "</span>" +
      (p.cur ? '<span class="em0">' + spr("a:" + p.cur, 36) + "</span>" : "") +
      "</div>"
    );
  }
  const BL0 = [
    "Enemies defeated",
    "Weaknesses exploited",
    "One-turn kills",
    "Ailments inflicted",
  ];
  const BX0 = [
    ["Enemy types defeated", -1],
    ["Bounties defeated", 4],
    ["Synthesis skills used", 6],
    ["Knockouts suffered", 8],
  ];
  function num0(v, h, mw) {
    const s = String(v);
    let w = 0;
    [...s].forEach((c, i) => {
      const q = D.sp["nr:" + c];
      w += (q[3] / q[4]) * (i ? 0.7 : 1) * h - (i ? 3 : 0);
    });
    const z = Math.min(1, mw / w) * h;
    return (
      '<span class="nm0">' +
      [...s]
        .map((c, i) => spr("nr:" + c, +(z * (i ? 0.7 : 1)).toFixed(1)))
        .join("") +
      "</span>"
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
      track: (e) => vertBar(e, ".tr8", ".tk8", 0),
      value: () => se8() / (NS - vis8()),
      go: (f) => scr8(Math.round(f * (NS - vis8()))),
      set: (e, f) => e.querySelector(".tk8").style.setProperty("--i8", f),
    },
    {
      selector: ".qs9:not(.e9)",
      track: (e) =>
        e.querySelector(".sb9") ? vertBar(e, ".sb9", ".sb9 i", 0) : null,
      value: () => QT9[K] / Math.max(1, qL9().length - QN9()),
      go: (f) => scr9(Math.round(f * (qL9().length - QN9()))),
      set: (e, f) => {
        const i = e.querySelector(".sb9 i");
        i.style.top =
          ((QN9() * QR9() - parseFloat(i.style.height)) * f).toFixed(1) + "px";
      },
    },
  ];
  const rwF = (k) => (e) => {
    const r = e.target.closest("[data-" + k + "]");
    return r ? +r.getAttribute("data-" + k) : -1;
  };
  const hovers = [
    {
      selector: ".qs9:not(.e9)",
      ignore: "[data-a9]",
      hit: rwF("r9"),
      get: () => FK9,
      set: (i) => {
        if (i >= 0) go9(i);
        foc9(i);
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

  page.listen("mouseover", (e) => {
    const hz = e.target.closest("[data-tip],[data-hb]");
    hbOn(hz && hz.closest(".tl") ? hz : null);
  });
  page.element.addEventListener("mouseleave", hbOff);
  page.listen("focusout", hbOff);
  page.listen("click", (e) => {
    const mm = e.target.closest("[data-mm]");
    if (!mm) return;
    const j = MOx.indexOf(CMx) + +mm.dataset.mm;
    if (j < 0 || j >= MOx.length) return;
    CMx = MOx[j];
    CAN = +mm.dataset.mm;
    const old = mm.closest(".cal");
    old.outerHTML = wCal(parseInt(old.style.getPropertyValue("--w")));
    CAN = 0;
    const nt = page.query("#pf .cal");
    nt.style.animation = "none";
    fitT();
    const f =
      nt.querySelector('[data-mm="' + mm.dataset.mm + '"]:not([hidden])') ||
      nt.querySelector("[data-mm]:not([hidden])");
    if (f) f.focus();
  });
  let tipEl = null;
  const noise = page.query("#wob feTurbulence"),
    seeds = [1, 4, 7, 2],
    BRUSHED = ".tl:not(.zz) :is(.scr,.cbr,.fsm,.cfl,.hbr,.cu9,.epb)";
  let seed = 0;
  const redraw = setInterval(() => {
    if (document.hidden || RM8.matches) return;
    const tipOn = tipEl?.classList.contains("on");
    if (!tipOn && !page.board.querySelector(BRUSHED)) return;
    seed = (seed + 1) % 4;
    noise.setAttribute("seed", seeds[seed]);
    if (tipOn)
      tipEl
        .getRootNode()
        .querySelector("#wob feTurbulence")
        .setAttribute("seed", seeds[seed]);
  }, 130);
  page.signal.addEventListener("abort", () => {
    clearInterval(redraw);
    cancelAnimationFrame(RF8);
  });
  let shown = null;
  const widthOf = (size) => {
      const { clientWidth, clientHeight } = page.element,
        rows = +size[2];
      return clientWidth && clientHeight
        ? Math.floor((clientWidth * HT[rows]) / clientHeight)
        : size[0] * 312 - 18;
    },
    paint = (size, draw) => {
      const width = widthOf(size);
      shown = { size, draw, width };
      return draw(width);
    },
    tileSizes = (draws) =>
      Object.fromEntries(
        Object.entries(draws).map(([size, draw]) => [
          size,
          () => paint(size, draw),
        ])
      );
  page.onResize(() => {
    if (
      !shown ||
      !page.element.clientWidth ||
      widthOf(shown.size) === shown.width
    )
      return;
    const hadFocus = page.board.contains(
      page.element.getRootNode().activeElement
    );
    hbOff();
    tips.clear();
    page.board.innerHTML = paint(shown.size, shown.draw);
    fitText();
    if (hadFocus) page.query(".tl[tabindex], .tl [tabindex]")?.focus();
  });
  const tiles = {
    camp: {
      mode: "fill",
      summary: () =>
        S.name +
        ", Lv " +
        S.lv +
        ", " +
        pt2(S.seconds) +
        ", " +
        n(S.money) +
        ", " +
        n(S.mag) +
        " MAG",
      sizes: tileSizes({ "2x1": (W) => wCamp(W), "3x1": (W) => wCamp(W, 1) }),
      base: "3x1",
    },
    date: {
      mode: "fill",
      summary: () =>
        md(S.month, S.dom) +
        ", " +
        D.sv.tx.wd[S.wday] +
        ", " +
        (D.sv.tx.tm[S.phase] || "") +
        (D.wx?.[K] ? ", " + D.wx?.[K][1] + " °C" : ""),
      sizes: tileSizes({ "1x1": (W) => wDate(W), "2x1": (W) => wDay(W) }),
      base: "1x1",
    },
    virtues: {
      mode: "fill",
      summary: () => txt9(page.query("#pf .virt")),
      sizes: tileSizes({ "2x2": (W) => wVirt(W, 1), "3x1": (W) => wVirt(W) }),
      base: "3x1",
    },
    followers: {
      mode: "fill",
      summary: () => txt9(page.query("#pf .fol")),
      sizes: tileSizes({ "2x2": (W) => wFol(W, 1), "3x2": (W) => wFol(W) }),
      base: "3x2",
    },
    items: {
      mode: "fill",
      summary: () => txt9(page.query("#pf .bag")),
      sizes: tileSizes({ "1x1": (W) => wBag(W), "2x1": (W) => wBag(W, 1) }),
      base: "1x1",
    },
    party: {
      mode: "fill",
      summary: () => txt9(page.query("#pf .party")),
      sizes: tileSizes({ "2x2": (W) => wPty(W), "3x2": (W) => wPty(W) }),
      base: "3x2",
    },
    calendar: {
      mode: "fill",
      summary: () => md(S.month, S.dom),
      sizes: tileSizes({ "2x2": (W) => wCal(W) }),
      base: "2x2",
    },
    archetypes: {
      mode: "fill",
      summary: () => txt9(page.query("#pf .arch")),
      sizes: tileSizes({ "2x2": (W) => wArch(W, 1), "3x1": (W) => wArch(W) }),
      base: "3x1",
    },
    equipment: {
      mode: "fill",
      summary: () => txt9(page.query("#pf .gear")),
      sizes: tileSizes({ "1x1": (W) => wGear(W) }),
      base: "1x1",
    },
    parameters: {
      mode: "fill",
      summary: () => txt9(page.query("#pf .stat")),
      sizes: tileSizes({ "1x1": (W) => wStats(W) }),
      base: "1x1",
    },
    saves: {
      mode: "fill",
      summary: () => txt9(page.query("#pf .sv8")),
      sizes: tileSizes({
        "3x2": (W) => sv8(W, !Object.keys(D.sv.sv[K]).length),
      }),
      base: "3x2",
    },
    quests: {
      mode: "fill",
      summary: () =>
        txt9(page.query("#pf .qs9 .hd9")) +
        " " +
        txt9(page.query("#pf .qs9 .tn9")),
      sizes: tileSizes({ "3x2": (W) => wQst(W) }),
      base: "3x2",
    },
    ranking: {
      mode: "fill",
      summary: () => n((D.qs.rr[K] || [0])[0]),
      sizes: tileSizes({ "1x1": (W) => wRnk(W, 1), "2x1": (W) => wRnk(W) }),
      base: "2x1",
    },
    "battle-stats": {
      mode: "fill",
      summary: () => page.query("#pf .bat").getAttribute("aria-label"),
      sizes: tileSizes({ "2x1": (W) => wBat(W), "2x2": (W) => wBat(W, 1) }),
      base: "2x1",
    },
  };
  const fitText = () => {
    fitT();
    dr8();
  };
  return {
    tiles,
    tips,
    drags,
    hovers,
    fitText,
    decorateTip: (el) => {
      tipEl = el;
      el.insertAdjacentHTML("afterbegin", boil(SPL, 58, "tbr", 0.13));
      const h = el.querySelector(".k6h h4");
      if (!h) return;
      h.style.scale = "";
      const v = el.querySelector(".k6v"),
        mw = 276 - (v ? v.offsetWidth + 10 : 0);
      if (h.scrollWidth > mw) h.style.scale = (mw / h.scrollWidth).toFixed(3);
    },
  };
}
