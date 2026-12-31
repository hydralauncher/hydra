const LV_FRAG =
  "#version 300 es\nprecision highp float;\nuniform vec2 uRes; uniform float uTime, uFrame, uMode, uAngle, uFlow, uBands, uSilk, uGrain, uProgress, uSeed, uHover; uniform vec3 uAccent;\nout vec4 o;\nfloat h21(vec2 p){ vec3 q=fract(vec3(p.xyx)*.1031); q+=dot(q,q.yzx+33.33); return fract((q.x+q.y)*q.z); }\nfloat vnoise(vec2 p){ vec2 i=floor(p), f=fract(p), u=f*f*(3.-2.*f); return mix(mix(h21(i),h21(i+vec2(1,0)),u.x),mix(h21(i+vec2(0,1)),h21(i+vec2(1,1)),u.x),u.y); }\nvec2 warp(vec2 p,float t){ vec2 a=vec2(vnoise(p*1.1+vec2(t*.11,t*.07)),vnoise(p*1.1+vec2(4.1,1.7)-t*.09)); vec2 b=vec2(vnoise(p*2.+a*1.8+vec2(1.3,7.1)+t*.05),vnoise(p*2.+a*1.8+vec2(6.4,2.2)-t*.06)); return (a-.5)*1.1+(b-.5)*.55; }\nvec3 ramp(float s0){ float s=clamp(s0,0.,1.)*3.; vec3 c0=vec3(.003), c1=uAccent*.16, c2=uAccent, c3=mix(uAccent,vec3(1),.55);\n  if(s<1.) return mix(c0,c1,smoothstep(0.,1.,s)); if(s<2.) return mix(c1,c2,smoothstep(0.,1.,s-1.)); return mix(c2,c3,smoothstep(0.,1.,s-2.)); }\nfloat field(vec2 p,float aspect){\n  vec2 w=p+warp(p*1.3+uSeed,uTime)*uFlow*.32*(1.+uHover*.5); float s;\n  if(uMode<.5){ vec2 d=vec2(sin(uAngle),cos(uAngle)); s=(dot(w,d)/(abs(d.x)*aspect+abs(d.y))+.5)*.86; }\n  else if(uMode<1.5){ s=.82-length(w*vec2(.85,1.25))*1.25; }\n  else if(uMode<2.5){ vec2 e=w/vec2(aspect,1.)*2.; s=smoothstep(.55,1.3,length(e*e*e)+length(e)*.35)*.74; }\n  else { float x=w.x/aspect+.5; float fr=smoothstep(uProgress+.03,uProgress-.03,x); s=mix(.05,.28+.42*x/max(uProgress,.02),fr)+exp(-pow((x-uProgress)*22.,2.))*.3; }\n  if(uBands>1.){ float b=s*uBands, c=floor(b), f=fract(b); if(mod(c,2.)>.5) f=1.-f; s=f; }\n  return s; }\nvoid main(){\n  float aspect=uRes.x/uRes.y; vec2 uv=gl_FragCoord.xy/uRes; vec2 p=(uv-.5)*vec2(aspect,1.);\n  float s=field(p,aspect); vec3 col=ramp(s);\n  if(uSilk>0.){ float e=.006; vec2 g=vec2(field(p+vec2(e,0.),aspect)-s,field(p+vec2(0.,e),aspect)-s)/e; vec3 n=normalize(vec3(-g*uSilk*.25,1.)); vec3 l=normalize(vec3(-.5,.7,1.2)); col*=1.+(dot(n,l)-l.z)*1.4*uSilk; }\n  col*=1.+uHover*.12;\n  float luma=dot(col,vec3(.2126,.7152,.0722)); vec2 px=gl_FragCoord.xy+uFrame*vec2(17.,59.);\n  col+=(h21(px)+h21(px+7.13)-1.)*uGrain*(.45+2.2*luma*(1.-luma));\n  col=clamp(col,0.,1.);\n  o=vec4(mix(col*12.92,1.055*pow(col,vec3(1./2.4))-.055,step(.0031308,col)),1.);\n}";

const LV_VERT =
  "#version 300 es\nvoid main(){ vec2 p=vec2(float((gl_VertexID<<1)&2),float(gl_VertexID&2)); gl_Position=vec4(p*2.-1.,0.,1.); }";

const LV_SILK = {
  mode: 0,
  angle: 0.96,
  flow: 0.8,
  bands: 1,
  silk: 0.35,
  grain: 0,
  seed: 0,
};

const UNIFORMS = [
  "uRes",
  "uTime",
  "uFrame",
  "uMode",
  "uAngle",
  "uFlow",
  "uBands",
  "uSilk",
  "uGrain",
  "uProgress",
  "uSeed",
  "uHover",
  "uAccent",
] as const;

type Uniform = (typeof UNIFORMS)[number];

const BAYER = [
  [0, 8, 2, 10],
  [12, 4, 14, 6],
  [3, 11, 1, 9],
  [15, 7, 13, 5],
];

export const hexMix = (a: string, b: string, k: number) => {
  const parse = (h: string) =>
    [1, 3, 5].map((j) => Number.parseInt(h.slice(j, j + 2), 16));
  const x = parse(a);
  const y = parse(b);
  return `#${x
    .map((v, j) =>
      Math.round(v + (y[j] - v) * k)
        .toString(16)
        .padStart(2, "0")
    )
    .join("")}`;
};

export const linearRgb = (hex: string) =>
  [1, 3, 5].map((j) => {
    const c = Number.parseInt(hex.slice(j, j + 2), 16) / 255;
    return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  });

export const linearLuminance = (hex: string) => {
  const [r, g, b] = linearRgb(hex);
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
};

export interface BarRect {
  x: number;
  y: number;
  w: number;
  h: number;
  c: string;
}

const INK_LUMINANCE = 0.45;

const linearChannel = (hex: string, at: number) => {
  const c = parseInt(hex.slice(at, at + 2), 16) / 255;
  return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
};

export const needsInk = (hex: string) =>
  0.2126 * linearChannel(hex, 1) +
    0.7152 * linearChannel(hex, 3) +
    0.0722 * linearChannel(hex, 5) >
  INK_LUMINANCE;

export function levelBar(pct: number, hl: string, flat = false): BarRect[] {
  const w = 240;
  const fw = Math.round(w * pct);
  const out: BarRect[] = [{ x: 0, y: 0, w, h: 4, c: "rgba(255,255,255,.12)" }];
  const steps = 12;
  const deep = hexMix(hl, "#141414", 0.45);
  const pale = hexMix(hl, "#ffffff", 0.45);
  const tone = (f: number) =>
    flat
      ? hl
      : f < 0.55
        ? hexMix(deep, hl, f / 0.55)
        : hexMix(hl, pale, (f - 0.55) / 0.45);
  for (let k = 0; k < steps; k++) {
    const x0 = Math.round((fw * k) / steps);
    const x1 = Math.round((fw * (k + 1)) / steps);
    if (x1 > x0)
      out.push({ x: x0, y: 0, w: x1 - x0, h: 4, c: tone((k + 0.5) / steps) });
  }
  const reach = 52;
  const cs = 2;
  if (pct < 1) {
    for (let x = fw; x < Math.min(w, fw + reach); x += cs) {
      for (let y = 0; y < 4; y += cs) {
        if (
          BAYER[(y / cs) % 4][Math.floor(x / cs) % 4] <
          (1 - (x - fw) / reach) * 16 * 0.9
        ) {
          out.push({ x, y, w: cs, h: cs, c: flat ? hl : pale });
        }
      }
    }
  }
  return out;
}

interface LevelGl {
  gl: WebGL2RenderingContext;
  program: WebGLProgram;
  uniforms: Record<Uniform, WebGLUniformLocation | null>;
  vao: WebGLVertexArrayObject | null;
}

function createLevelGl(canvas: HTMLCanvasElement): LevelGl | null {
  const gl = canvas.getContext("webgl2", {
    antialias: false,
    alpha: false,
    depth: false,
    stencil: false,
  });
  if (!gl) return null;
  const shader = (type: number, src: string) => {
    const s = gl.createShader(type);
    if (!s) return null;
    gl.shaderSource(s, src);
    gl.compileShader(s);
    return gl.getShaderParameter(s, gl.COMPILE_STATUS) ? s : null;
  };
  const v = shader(gl.VERTEX_SHADER, LV_VERT);
  const f = shader(gl.FRAGMENT_SHADER, LV_FRAG);
  if (!v || !f) return null;
  const program = gl.createProgram();
  if (!program) return null;
  gl.attachShader(program, v);
  gl.attachShader(program, f);
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) return null;
  const uniforms = Object.fromEntries(
    UNIFORMS.map((name) => [name, gl.getUniformLocation(program, name)])
  ) as Record<Uniform, WebGLUniformLocation | null>;
  return { gl, program, uniforms, vao: gl.createVertexArray() };
}

const MAX_PIXEL_RATIO = 2;
const MAX_FRAME_SECONDS = 0.05;
const FALLBACK_FRAME_SECONDS = 1 / 60;
const FLOW_SPEED = 0.16;
const TIME_OFFSET = 3;

export function mountLevelGradient(
  canvas: HTMLCanvasElement,
  readAccent: () => string
) {
  const ctx = createLevelGl(canvas);
  if (!ctx) return { redraw: () => {}, dispose: () => {} };
  const reduce = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  let time = 0;
  let last = 0;
  let raf = 0;
  let alive = true;
  const fit = () => {
    const r = canvas.getBoundingClientRect();
    const d = Math.min(MAX_PIXEL_RATIO, window.devicePixelRatio || 1);
    const w = Math.max(1, Math.round(r.width * d));
    const h = Math.max(1, Math.round(r.height * d));
    if (canvas.width !== w || canvas.height !== h) {
      canvas.width = w;
      canvas.height = h;
    }
  };
  const draw = () => {
    const { gl, program, uniforms: u, vao } = ctx;
    const c = LV_SILK;
    const acc = linearRgb(readAccent());
    fit();
    gl.viewport(0, 0, canvas.width, canvas.height);
    gl.useProgram(program);
    gl.bindVertexArray(vao);
    gl.uniform2f(u.uRes, canvas.width, canvas.height);
    gl.uniform1f(u.uTime, time + TIME_OFFSET);
    gl.uniform1f(u.uFrame, 0);
    gl.uniform1f(u.uMode, c.mode);
    gl.uniform1f(u.uAngle, c.angle);
    gl.uniform1f(u.uFlow, c.flow);
    gl.uniform1f(u.uBands, c.bands);
    gl.uniform1f(u.uSilk, c.silk);
    gl.uniform1f(u.uGrain, c.grain);
    gl.uniform1f(u.uProgress, 0);
    gl.uniform1f(u.uSeed, c.seed);
    gl.uniform1f(u.uHover, 0);
    gl.uniform3f(u.uAccent, acc[0], acc[1], acc[2]);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
  };
  const tick = (now: number) => {
    if (!alive) return;
    const dt = last
      ? Math.min(MAX_FRAME_SECONDS, (now - last) / 1000)
      : FALLBACK_FRAME_SECONDS;
    last = now;
    if (!document.hidden) {
      time += dt * FLOW_SPEED;
      draw();
    }
    raf = requestAnimationFrame(tick);
  };
  const observer =
    typeof ResizeObserver === "function" ? new ResizeObserver(draw) : null;
  observer?.observe(canvas);
  draw();
  if (!reduce) raf = requestAnimationFrame(tick);
  return {
    redraw: draw,
    dispose: () => {
      alive = false;
      cancelAnimationFrame(raf);
      observer?.disconnect();
    },
  };
}
