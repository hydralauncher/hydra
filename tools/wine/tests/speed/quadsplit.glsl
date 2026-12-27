#version 460
#extension GL_EXT_nonuniform_qualifier : require
// One sample with implicit derivatives whose sampler is picked for each pixel: a plain one or a
// special one (min reduction or custom border), in patterns that put both in one 2x2 pixel quad.
// KIND: 0 2D, 1 2D array, 2 cube on the +X face, 3 depth with a comparing sampler, 4 cube on -Y.
// INDEX(i) marks the index as non-uniform or does not. With LOOP the index comes out of a loop
// that pixels leave at different turns: the same inside the loop, different after it.
layout(push_constant) uniform Push {
    uint pattern;  // 0 plain everywhere, 1 special everywhere, 2 by column, 3 by row, 4 chequered
    float step;    // texture coordinate for each pixel
    float depth;   // KIND 3: what the wanted mip level holds
};
#if STAGE == 0
void main() { gl_Position = vec4(gl_VertexIndex == 1 ? 3 : -1, gl_VertexIndex == 2 ? 3 : -1, 0, 1); }
#else
#if KIND == 1
layout(set = 0, binding = 0) uniform texture2DArray picture;
#elif KIND == 2 || KIND == 4
layout(set = 0, binding = 0) uniform textureCube picture;
#else
layout(set = 0, binding = 0) uniform texture2D picture;
#endif
#if KIND == 3
layout(set = 0, binding = 1) uniform samplerShadow samplers[2];
#else
layout(set = 0, binding = 1) uniform sampler samplers[2];
#endif
layout(location = 0) out vec4 color;
void main() {
    uvec2 p = uvec2(gl_FragCoord.xy);
    uint want = pattern == 0 ? 0 : pattern == 1 ? 1 : pattern == 2 ? p.x & 1 : pattern == 3 ? p.y & 1 : (p.x ^ p.y) & 1;
#ifdef LOOP
    uint i = 0;
    for (uint turn = 0; turn < 2; turn++) {
        i = turn;
        if (turn >= want) break;
    }
#else
    uint i = want;
#endif
    vec2 uv = gl_FragCoord.xy * step;
#if KIND == 0
    color = texture(sampler2D(picture, samplers[INDEX(i)]), uv);
#elif KIND == 1
    color = texture(sampler2DArray(picture, samplers[INDEX(i)]), vec3(uv, 1));
#elif KIND == 2
    color = texture(samplerCube(picture, samplers[INDEX(i)]), vec3(1, 1 - 2 * uv.y, 1 - 2 * uv.x));
#elif KIND == 4
    color = texture(samplerCube(picture, samplers[INDEX(i)]), vec3(2 * uv.x - 1, -1, 2 * uv.y - 1));
#else
    // 1 where the level read is the wanted one or a smaller picture, then where it is smaller still
    color = vec4(texture(sampler2DShadow(picture, samplers[INDEX(i)]), vec3(uv, depth - 0.05)),
                 texture(sampler2DShadow(picture, samplers[INDEX(i)]), vec3(uv, depth + 0.05)), 0, 1);
#endif
}
#endif
