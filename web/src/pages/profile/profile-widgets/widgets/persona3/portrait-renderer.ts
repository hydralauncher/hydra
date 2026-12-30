const FIRST_BLINK_S = 1.4;
const BLINK_STAGGER_S = 0.83;
const BLINK_S = 0.19;
const BLINK_PAUSE_S = 2.2;
const BLINK_PAUSE_SPREAD_S = 4.2;
const DOUBLE_BLINK_GAP_S = 0.12;
const SINGLE_AFTER_DOUBLE = 0.22;
const SINGLE_BLINK = 0.2;
const EYES_SHUT_AT = 0.42;
const EYES_OPEN_AT = 0.55;

const EYES: Readonly<Record<number, readonly (readonly number[])[]>> = {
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

const VERTEX =
  "attribute vec2 a;varying vec2 u;void main(){u=vec2(a.x*.5+.5,.5-a.y*.5);gl_Position=vec4(a,0.,1.);}";

const FRAGMENT = `precision highp float;varying vec2 u;uniform sampler2D s;uniform float t,A,H,b;uniform vec2 F;uniform vec4 e0,e1;uniform vec2 g;
vec2 lid(vec2 p,vec4 e,float a){if(e.z<=0.||b<=0.)return p;float c=cos(a),q=sin(a);vec2 d=p-e.xy;vec2 l=vec2(d.x*c+d.y*q,d.y*c-d.x*q);float w=1.-smoothstep(.72,1.18,abs(l.x)/e.z);if(w<=0.)return p;float k=b*w*.95,h=e.w,R=h*1.42,lo=h*.72,up=-h;if(l.y<=-R||l.y>=lo)return p;float ln=lo-(lo-up)*(1.-k);if(l.y>ln)l.y=lo-(lo-l.y)/(1.-k);else l.y=-R+(l.y+R)*(up+R)/(ln+R);return e.xy+vec2(l.x*c-l.y*q,l.y*c+l.x*q);}
void main(){vec2 p=vec2(u.x*A,u.y);float ch=F.y+H*.52;
float body=smoothstep(ch-.04,ch+.24,p.y),br=sin(t*1.35);
p.y+=.0062*br*(1.-.45*body);p.x-=(p.x-F.x)*.007*br*body;
vec2 n=vec2(F.x+H*.1,ch+.03);float an=.017*sin(t*.62)+.006*sin(t*1.17),hw=1.-smoothstep(ch-.03,ch+.12,p.y);an*=hw;vec2 d=p-n;p=n+vec2(d.x*cos(an)-d.y*sin(an),d.x*sin(an)+d.y*cos(an));
vec2 o=(p-F-vec2(0.,H*.08))/H;float m=smoothstep(.40,.98,length(o*vec2(1.05,.94)));
p.x+=m*(.0125*sin(t*1.75+p.y*8.+p.x*3.)+.0055*sin(t*3.05+p.y*19.));p.y+=m*.0045*sin(t*1.45+p.x*9.);
p=lid(p,e0,g.x);p=lid(p,e1,g.y);vec2 v=vec2(p.x/A,p.y);if(v.x<0.||v.x>1.||v.y<0.||v.y>1.){gl_FragColor=vec4(0.);return;}gl_FragColor=texture2D(s,v);}`;

const UNIFORMS = ["t", "A", "H", "b", "F", "e0", "e1", "g"] as const;
const FRAME_MS = 31;

interface Gl {
  canvas: HTMLCanvasElement;
  context: WebGLRenderingContext;
  uniforms: Record<string, WebGLUniformLocation | null>;
}

let gl: Gl | null | undefined;
const textures = new Map<string, Promise<WebGLTexture | null>>();

function createGl(): Gl | null {
  const canvas = document.createElement("canvas");
  const context = canvas.getContext("webgl", {
    premultipliedAlpha: true,
    preserveDrawingBuffer: true,
    antialias: false,
  });
  if (!context) return null;
  const program = context.createProgram();
  if (!program) return null;
  for (const [kind, source] of [
    [context.VERTEX_SHADER, VERTEX],
    [context.FRAGMENT_SHADER, FRAGMENT],
  ] as const) {
    const shader = context.createShader(kind);
    if (!shader) return null;
    context.shaderSource(shader, source);
    context.compileShader(shader);
    if (!context.getShaderParameter(shader, context.COMPILE_STATUS)) {
      return null;
    }
    context.attachShader(program, shader);
  }
  context.linkProgram(program);
  context.useProgram(program);
  context.bindBuffer(context.ARRAY_BUFFER, context.createBuffer());
  context.bufferData(
    context.ARRAY_BUFFER,
    new Float32Array([-1, -1, 3, -1, -1, 3]),
    context.STATIC_DRAW
  );
  const position = context.getAttribLocation(program, "a");
  context.enableVertexAttribArray(position);
  context.vertexAttribPointer(position, 2, context.FLOAT, false, 0, 0);
  const uniforms = Object.fromEntries(
    UNIFORMS.map((name) => [name, context.getUniformLocation(program, name)])
  );
  return { canvas, context, uniforms };
}

function loadTexture(shared: Gl, url: string) {
  const cached = textures.get(url);
  if (cached) return cached;
  const promise = new Promise<WebGLTexture | null>((resolve) => {
    const image = new Image();
    image.crossOrigin = "anonymous";
    image.onerror = () => resolve(null);
    image.onload = () => {
      const { context } = shared;
      const texture = context.createTexture();
      context.bindTexture(context.TEXTURE_2D, texture);
      context.pixelStorei(context.UNPACK_PREMULTIPLY_ALPHA_WEBGL, true);
      context.texImage2D(
        context.TEXTURE_2D,
        0,
        context.RGBA,
        context.RGBA,
        context.UNSIGNED_BYTE,
        image
      );
      for (const [key, value] of [
        [context.TEXTURE_WRAP_S, context.CLAMP_TO_EDGE],
        [context.TEXTURE_WRAP_T, context.CLAMP_TO_EDGE],
        [context.TEXTURE_MIN_FILTER, context.LINEAR],
        [context.TEXTURE_MAG_FILTER, context.LINEAR],
      ]) {
        context.texParameteri(context.TEXTURE_2D, key, value);
      }
      resolve(texture);
    };
    image.src = url;
  });
  textures.set(url, promise);
  return promise;
}

export function animatePortrait(
  target: HTMLCanvasElement,
  url: string,
  member: number,
  shape: readonly number[],
  order: number
): () => void {
  if (gl === undefined) gl = createGl();
  const shared = gl;
  const output = target.getContext("2d");
  if (!shared || !output) return () => undefined;
  let frame = 0;
  let last = 0;
  let visible = true;
  let stopped = false;
  let nextBlink =
    performance.now() / 1000 + FIRST_BLINK_S + order * BLINK_STAGGER_S;
  let double = true;

  const observer = new IntersectionObserver((entries) => {
    visible = entries[entries.length - 1].isIntersecting;
  });
  observer.observe(target);

  const draw = (texture: WebGLTexture, time: number) => {
    const { canvas, context, uniforms } = shared;
    const { width, height } = target;
    if (canvas.width < width || canvas.height < height) {
      canvas.width = Math.max(canvas.width, width);
      canvas.height = Math.max(canvas.height, height);
    }
    context.viewport(0, canvas.height - height, width, height);
    context.scissor(0, canvas.height - height, width, height);
    context.enable(context.SCISSOR_TEST);
    context.clearColor(0, 0, 0, 0);
    context.clear(context.COLOR_BUFFER_BIT);
    context.bindTexture(context.TEXTURE_2D, texture);
    let blink = 0;
    if (time > nextBlink) {
      const phase = (time - nextBlink) / BLINK_S;
      if (phase >= 1) {
        nextBlink =
          time +
          (double
            ? BLINK_PAUSE_S + Math.random() * BLINK_PAUSE_SPREAD_S
            : DOUBLE_BLINK_GAP_S);
        double =
          double || Math.random() > SINGLE_AFTER_DOUBLE
            ? Math.random() > SINGLE_BLINK
            : true;
      } else if (phase < EYES_SHUT_AT) blink = phase / EYES_SHUT_AT;
      else if (phase < EYES_OPEN_AT) blink = 1;
      else blink = 1 - (phase - EYES_OPEN_AT) / (1 - EYES_OPEN_AT);
    }
    const [aspect, faceX, faceY, faceHeight] = shape;
    const eyes = EYES[member] ?? [];
    const eye = (index: number): [number, number, number, number] => {
      const found = eyes[index];
      return found
        ? [
            (found[0] / 100) * aspect,
            found[1] / 100,
            (found[2] / 100) * aspect,
            found[3] / 100,
          ]
        : [0, 0, 0, 0];
    };
    context.uniform1f(uniforms.t, time + order * 1.9 + 3);
    context.uniform1f(uniforms.A, aspect);
    context.uniform1f(uniforms.H, faceHeight);
    context.uniform1f(uniforms.b, blink);
    context.uniform2f(uniforms.F, faceX * aspect, faceY);
    context.uniform4fv(uniforms.e0, eye(0));
    context.uniform4fv(uniforms.e1, eye(1));
    context.uniform2f(
      uniforms.g,
      ((eyes[0]?.[4] ?? 0) * Math.PI) / 180,
      ((eyes[1]?.[4] ?? 0) * Math.PI) / 180
    );
    context.drawArrays(context.TRIANGLES, 0, 3);
    output.clearRect(0, 0, width, height);
    output.drawImage(canvas, 0, 0, width, height, 0, 0, width, height);
  };

  loadTexture(shared, url)
    .then((texture) => {
      if (!texture || stopped) return;
      const loop = (stamp: number) => {
        frame = requestAnimationFrame(loop);
        if (!visible || stamp - last < FRAME_MS) return;
        last = stamp;
        draw(texture, stamp / 1000);
        target.dataset.ready = "true";
        if (target.parentElement) {
          target.parentElement.style.background = "none";
        }
      };
      frame = requestAnimationFrame(loop);
    })
    .catch(() => undefined);

  return () => {
    stopped = true;
    cancelAnimationFrame(frame);
    observer.disconnect();
  };
}
