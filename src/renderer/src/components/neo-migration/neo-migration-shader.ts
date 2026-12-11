const VERTEX_SHADER =
  "#version 300 es\nin vec2 a;void main(){gl_Position=vec4(a,0.,1.);}";

const FRAGMENT_SHADER = `#version 300 es
precision highp float;
uniform vec2 R,C;uniform float S,Q,T,D,N,K,P,G,B,Rv,F;uniform vec3 Su,V;
out vec4 o;const float TAU=6.2831853;
float h(float n){return fract(sin(n*127.1)*43758.5453);}
void main(){
 vec2 p=(gl_FragCoord.xy-.5*R-C)/S;float r=length(p);float depth=-log(max(r,1e-5));
 float px=r*S;float s=atan(p.y,p.x)/TAU-sin(D*.9)*.04-.045*sin(depth*1.2+D*.5);
 float cell=floor(s*N);float sp=TAU*px/N;float near=smoothstep(.55,1.25,r);
 float w=.775*Q*(1.+near*1.2);float soft=Q*(.55+near*.9);float tight=Q*2.4*(1.+near);float wide=tight*4.5;
 float lines=0.;vec3 glow=vec3(0.);float L=.336;
 for(int k=-3;k<=3;k++){
  float i=cell+float(k);float id=mod(i,N);float h1=h(id),h2=h(id+17.),h3=h(id+41.),h4=h(id+73.);
  float c=(i+.5+(h1-.5)*.55)/N;c+=.12*sin(depth*(.8+h2*.9)+D*(.4+h3*.5)+h4*TAU)/N;
  float d=abs(s-c)*TAU*px;float sh=1.+(h3-.5)*.9;float reach=smoothstep(sp*2.4,sp*1.4,d);
  lines+=smoothstep(w+soft,w-soft,d)*sh;
  float x=depth*.4-T*P*(.55+h2*.6)+h4*7.;float lead=-(fract(x)-.5)/.4;
  float lit=step(h(id*3.7+floor(x)*13.1),K);float lim=1.25;
  float hd=exp(-pow(max(-lead,0.)/(L*.212),2.))*smoothstep(-lim,-lim*.8,lead);
  float tl=exp(-max(lead,0.)/(L*.92))*smoothstep(lim,lim*.55,lead);
  float pu=(lead<0.?hd:tl)*lit;pu=max(pu,Su.y*exp(-pow((depth-Su.x)/Su.z,2.)));
  float hot=pu*(lead<0.?1.:exp(-max(lead,0.)/(L*.32)));
  float core=1.5*w+.35*Q;float st=smoothstep(core+soft,core-soft,d);
  float bl=(exp(-d/tight)*.7+exp(-d/wide)*.18)*G*reach;
  glow+=mix(vec3(1.),vec3(1.),hot*.55)*pu*(st*1.5+bl)*sh;
 }
 float lod=smoothstep(4.,1.2,sp);float avg=min(2.*w/max(sp,.001),1.);
 lines=mix(lines,avg,lod);glow=mix(glow,vec3(avg*.6*K),lod);
 float rr=r*.25;float fade=smoothstep(0.,.5,rr)*smoothstep(2.,1.1,rr)*smoothstep(Rv-.6,Rv,depth);
 vec3 l=(vec3(lines*.12)+glow)*B*fade;vec3 m=1.-exp(-l*1.4);
 vec3 bg=vec3(8./255.);vec3 col=m+bg*(1.-max(m.r,max(m.g,m.b)));
 float u=gl_FragCoord.x/R.x;float g=u<V.y?mix(0.,.82,smoothstep(V.x,V.y,u)):mix(.82,.96,smoothstep(V.y,V.z,u));
 float veil=1.-(1.-.25)*(1.-mix(g,.82,step(V.z,0.)));col=mix(col,bg,veil);
 float n=fract(52.9829189*fract(dot(gl_FragCoord.xy,vec2(.06711056,.00583715))));
 o=vec4(col+(n-.5)/255.,1.);
}`;

export const PORTAL_X = 333 / 1280;
export const PORTAL_Y = 373 / 800;

interface Knobs {
  speed: number;
  pulse: number;
  dens: number;
  bright: number;
  glow: number;
}

const knobsFor = (intensity: number): Knobs => ({
  speed: 0.05 + 0.05 * intensity,
  pulse: 1 + intensity,
  dens: 0.3 + 0.25 * intensity,
  bright: 0.9 + 0.5 * intensity,
  glow: 1 + 0.4 * intensity,
});

export interface TunnelHandle {
  setIntensity: (intensity: number) => void;
  surge: () => void;
  dispose: () => void;
}

export function startTunnel(canvas: HTMLCanvasElement): TunnelHandle | null {
  const gl = canvas.getContext("webgl2", {
    alpha: true,
    premultipliedAlpha: true,
    antialias: false,
  });
  if (!gl || gl.isContextLost()) return null;

  const compile = (type: number, source: string) => {
    const shader = gl.createShader(type)!;
    gl.shaderSource(shader, source);
    gl.compileShader(shader);
    return shader;
  };

  const program = gl.createProgram()!;
  gl.attachShader(program, compile(gl.VERTEX_SHADER, VERTEX_SHADER));
  gl.attachShader(program, compile(gl.FRAGMENT_SHADER, FRAGMENT_SHADER));
  gl.bindAttribLocation(program, 0, "a");
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
    gl.deleteProgram(program);
    return null;
  }

  gl.useProgram(program);
  const uniforms: Record<string, WebGLUniformLocation | null> = {};
  const uniformCount = gl.getProgramParameter(program, gl.ACTIVE_UNIFORMS);
  for (let i = 0; i < uniformCount; i++) {
    const name = gl.getActiveUniform(program, i)!.name;
    uniforms[name] = gl.getUniformLocation(program, name);
  }

  const buffer = gl.createBuffer();
  gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
  gl.bufferData(
    gl.ARRAY_BUFFER,
    new Float32Array([-1, -1, 3, -1, -1, 3]),
    gl.STATIC_DRAW
  );
  gl.enableVertexAttribArray(0);
  gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);

  const reduceMotion = matchMedia("(prefers-reduced-motion: reduce)").matches;
  const target = knobsFor(0);
  const current = { ...target };
  let time = 0;
  let drift = 0;
  let reveal = reduceMotion ? 1 : 0;
  let last = 0;
  let surge = 10;
  let frameId = 0;

  const frame = (now: number) => {
    frameId = requestAnimationFrame(frame);

    const dpr = Math.min(devicePixelRatio || 1, 2);
    const width = Math.round(canvas.clientWidth * dpr);
    const height = Math.round(canvas.clientHeight * dpr);
    if (!width || !height) return;
    if (canvas.width !== width || canvas.height !== height) {
      canvas.width = width;
      canvas.height = height;
    }

    const dt = last
      ? Math.min(Math.max((now - last) / 1000, 0.0005), 0.05)
      : 1 / 60;
    last = now;
    const ease = 1 - Math.exp(-dt / 0.5);
    for (const key of Object.keys(target) as (keyof Knobs)[]) {
      current[key] += (target[key] - current[key]) * ease;
    }
    const motion = reduceMotion ? 0 : 1;
    time += dt * current.speed * motion;
    drift += dt * (current.speed + 0.2) * motion;
    surge += dt;
    if (reveal < 1) reveal = Math.min(1, reveal + dt / 1.8);
    const eased = reveal * reveal * (3 - 2 * reveal);
    const minSide = Math.min(width, height);
    const surgeDepth = -0.6 + surge * 2.6;
    const surgeLevel =
      surge < 2.4 ? Math.min(1, surge / 0.12) * Math.exp(-surge * 1.1) : 0;

    gl.viewport(0, 0, width, height);
    gl.uniform2f(uniforms.R, width, height);
    gl.uniform2f(
      uniforms.C,
      width * PORTAL_X - width / 2,
      height / 2 - height * PORTAL_Y
    );
    gl.uniform1f(uniforms.S, minSide * 0.5 * 1.15);
    gl.uniform1f(uniforms.Q, dpr);
    gl.uniform1f(uniforms.T, time);
    gl.uniform1f(uniforms.D, drift);
    gl.uniform1f(uniforms.N, 56);
    gl.uniform1f(uniforms.K, current.dens);
    gl.uniform1f(uniforms.P, current.pulse * 4);
    gl.uniform1f(uniforms.G, current.glow);
    gl.uniform1f(uniforms.B, current.bright);
    gl.uniform1f(uniforms.Rv, 1.7 - eased * 3.6);
    gl.uniform3f(uniforms.Su, surgeDepth, surgeLevel, 0.22);
    const cssWidth = canvas.clientWidth;
    if (cssWidth <= 720) gl.uniform3f(uniforms.V, 0, 0, -1);
    else if (cssWidth <= 960) gl.uniform3f(uniforms.V, 0, 0.45, 1);
    else gl.uniform3f(uniforms.V, 0.3, 0.56, 1);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
  };

  frameId = requestAnimationFrame(frame);

  return {
    setIntensity: (intensity) => Object.assign(target, knobsFor(intensity)),
    surge: () => {
      surge = 0;
    },
    dispose: () => {
      cancelAnimationFrame(frameId);
      gl.deleteBuffer(buffer);
      gl.deleteProgram(program);
    },
  };
}
