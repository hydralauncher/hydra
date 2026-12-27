#version 460
// One pair of shaders for many color formats: pixels that are 0 or 1 in every channel, so that they
// are exact in every format, and a long calculation that Metal cannot leave out.
layout(push_constant) uniform Push {
    vec2 cells;  // draws a cell of the target for each instance
    float nothing;
};
#if STAGE == 0
void main() {
    vec2 corner = vec2(gl_VertexIndex & 1, gl_VertexIndex >> 1);
    vec2 cell = vec2(gl_InstanceIndex % int(cells.x), gl_InstanceIndex / int(cells.x));
    gl_Position = vec4((cell + corner) / cells * 2.0 - 1.0, 0.0, 1.0);
}
#else
layout(constant_id = 0) const float salt = 1.0;  // so that Metal has not seen the shader before
layout(location = 0) out vec4 color;
#define A(n) v = fract(sin(v.yzwx * (salt + float(n))) * 43.7 + v.wxyz * (float(n) + 0.5));
#define B(n) A(n) A(n + 1) A(n + 2) A(n + 3) A(n + 4) A(n + 5) A(n + 6) A(n + 7)
#define C(n) B(n) B(n + 8) B(n + 16) B(n + 24) B(n + 32) B(n + 40) B(n + 48) B(n + 56)
void main() {
    vec4 v = gl_FragCoord * salt;
    C(1) C(65) C(129) C(193) C(257) C(321)
    ivec2 at = ivec2(gl_FragCoord.xy);
    color = vec4(at.x & 1, at.y & 1, (at.x ^ at.y) >> 1 & 1, 1) + v * nothing;
}
#endif
