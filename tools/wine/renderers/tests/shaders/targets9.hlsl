// For selfread.cpp and aliased.cpp: Direct3D 9 passes that read what they are drawing over.
float4 place : register(c0); // the half-pixel offset and the depth, or a shift of the vertices
float4 reach : register(c1); // xy scales the texture coordinate, zw moves it
float4 k : register(c0);
sampler2D s0 : register(s0);
sampler2D s1 : register(s1);

struct quad { float4 p : POSITION; float2 uv : TEXCOORD0; };
quad vs_quad(float2 c : POSITION) {
  quad o;
  o.p = float4(c * float2(2, -2) + float2(-1, 1) + place.xy, place.z, 1);
  o.uv = c * reach.xy + reach.zw;
  return o;
}
float4 ps_noise(quad i) : COLOR { return frac(sin(dot(i.uv, float2(1271.9, 3117.3)) + k.x * 7) * float4(437.5, 291.3, 613.7, 1)); }
float4 ps_soften(quad i) : COLOR { return float4(tex2D(s0, i.uv).xyz * .5 + .25, 1); }
float4 ps_copy(quad i) : COLOR { return tex2Dlod(s0, float4(i.uv, 0, 0)); }
float4 ps_light(quad i) : COLOR { return float4(tex2D(s0, i.uv).x * k.x, k.y, 0, k.z); }
float4 ps_differ(quad i) : COLOR { return float4(any(abs(tex2D(s0, i.uv) - tex2D(s1, i.uv)) > .002) ? 1 : 0, 0, 0, 1); }

struct mesh { float4 p : POSITION; float4 c : TEXCOORD0; };
mesh vs_mesh(float4 v : POSITION) { mesh o; o.p = float4(v.xy + place.xy, v.z, 1); o.c = v.w; return o; }
struct three { float4 a : COLOR0, b : COLOR1, c : COLOR2; };
three ps_three(mesh i) { three o; o.a = i.c; o.b = i.c * .5; o.c = 1 - i.c; return o; }
