#version 450

layout(set = 0, binding = 0) uniform texture2D overlay_texture;
layout(set = 0, binding = 1) uniform sampler overlay_sampler;
layout(location = 0) in vec2 uv;
layout(location = 0) out vec4 color;

void main() {
    color = texture(sampler2D(overlay_texture, overlay_sampler), uv);
}
