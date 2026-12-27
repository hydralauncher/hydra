#version 460
// Jobs that take a word of a buffer and write it to another place, plus one, after a while. Whoever
// reads that place without waiting for the job finds the word that was there before.
layout(set = 0, binding = 0) buffer Words { uint words[]; };
layout(push_constant) uniform Push {
    uint from, to, rounds;
    bool early;  // the vertex shader reads the word, not the fragment shader
};
uint job(uint word) {
    uint x = word;
    for (uint i = 0; i < rounds; ++i) x = x * 1664525 + (x >> 7) + i;
    return word + (x == 0x12345678 ? 2 : 1);  // Metal has to run the loop for it
}
#if STAGE == 0
layout(local_size_x = 1) in;
void main() { words[to] = job(words[from]); }
#elif STAGE == 1
layout(location = 0) flat out uint word;
void main() {
    word = early ? words[from] : 0;
    gl_Position = vec4(gl_VertexIndex == 1 ? 3 : -1, gl_VertexIndex == 2 ? 3 : -1, 0, 1);
}
#else
layout(location = 0) flat in uint word;
layout(location = 0) out vec4 color;
void main() {
    words[to] = job(early ? word : words[from]);
    color = vec4(1);
}
#endif
