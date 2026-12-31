import { isRecord } from "../slot-game/slot-section";

export interface SmokeSource {
  fs: string;
  tex: [string, number, number, number][];
}

const VERTEX =
  "#version 300 es\nout vec4 v5;void main(){vec2 p=vec2(gl_VertexID&1,gl_VertexID>>1)*2.;v5=vec4(p.x,p.y*10.44,1.,1.);gl_Position=vec4(p*2.-1.,0.,1.);}";

const MAX_PIXEL_RATIO = 2;
const RELEASE_DELAY_MS = 200;

export const isSmokeSource = (value: unknown): value is SmokeSource =>
  isRecord(value) &&
  typeof value.fs === "string" &&
  Array.isArray(value.tex) &&
  value.tex.every((tex) => Array.isArray(tex) && typeof tex[0] === "string");

export function startSmoke(canvas: HTMLCanvasElement, source: SmokeSource) {
  const gl = canvas.getContext("webgl2", {
    premultipliedAlpha: true,
    antialias: false,
  });
  if (!gl) return () => undefined;
  const release = () => gl.getExtension("WEBGL_lose_context")?.loseContext();
  const program = gl.createProgram()!;
  const attach = (type: number, code: string) => {
    const shader = gl.createShader(type)!;
    gl.shaderSource(shader, code);
    gl.compileShader(shader);
    gl.attachShader(program, shader);
  };
  attach(gl.VERTEX_SHADER, VERTEX);
  attach(gl.FRAGMENT_SHADER, source.fs);
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) return release;
  gl.useProgram(program);
  const time = gl.getUniformLocation(program, "T");

  let waiting = source.tex.length;
  let visible = false;
  let frame = 0;
  let stopped = false;

  source.tex.forEach(([url, clampX, clampY, srgb], index) => {
    gl.uniform1i(gl.getUniformLocation(program, `t${index}`), index);
    const image = new Image();
    image.crossOrigin = "anonymous";
    image.onload = () => {
      if (stopped) return;
      gl.activeTexture(gl.TEXTURE0 + index);
      gl.bindTexture(gl.TEXTURE_2D, gl.createTexture());
      gl.pixelStorei(gl.UNPACK_COLORSPACE_CONVERSION_WEBGL, gl.NONE);
      gl.texImage2D(
        gl.TEXTURE_2D,
        0,
        srgb ? gl.SRGB8_ALPHA8 : gl.RGBA8,
        gl.RGBA,
        gl.UNSIGNED_BYTE,
        image
      );
      gl.generateMipmap(gl.TEXTURE_2D);
      gl.texParameteri(
        gl.TEXTURE_2D,
        gl.TEXTURE_MIN_FILTER,
        gl.LINEAR_MIPMAP_LINEAR
      );
      gl.texParameteri(
        gl.TEXTURE_2D,
        gl.TEXTURE_WRAP_S,
        clampX ? gl.CLAMP_TO_EDGE : gl.REPEAT
      );
      gl.texParameteri(
        gl.TEXTURE_2D,
        gl.TEXTURE_WRAP_T,
        clampY ? gl.CLAMP_TO_EDGE : gl.REPEAT
      );
      waiting -= 1;
    };
    image.onerror = stop;
    image.src = url;
  });

  const step = (now: number) => {
    frame = 0;
    if (stopped || !visible || gl.isContextLost()) return;
    if (!waiting) {
      const ratio = Math.min(MAX_PIXEL_RATIO, window.devicePixelRatio || 1);
      const width = Math.round(canvas.offsetWidth * ratio);
      const height = Math.round(canvas.offsetHeight * ratio);
      if (canvas.width !== width || canvas.height !== height) {
        canvas.width = width;
        canvas.height = height;
      }
      gl.viewport(0, 0, width, height);
      gl.uniform1f(time, now / 1000);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
    }
    frame = requestAnimationFrame(step);
  };

  const observer = new IntersectionObserver((entries) => {
    visible = entries.some((entry) => entry.isIntersecting);
    if (visible && !frame) frame = requestAnimationFrame(step);
  });
  observer.observe(canvas);

  function stop() {
    if (stopped) return;
    stopped = true;
    observer.disconnect();
    if (frame) cancelAnimationFrame(frame);
    window.setTimeout(release, RELEASE_DELAY_MS);
  }
  return stop;
}
