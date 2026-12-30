#version 450

layout(lines) in;
layout(line_strip, max_vertices = 2) out;

#define v_vtxPos v_vtxPos0

layout(location = 0) flat in vec4 v_vtxD0[];
layout(location = 1) flat in vec4 v_vtxD1[];
layout(location = 2) flat in vec4 v_vtxB0[];
layout(location = 3) flat in vec4 v_vtxB1[];
layout(location = 4) in float v_vtxFog[];
layout(location = 5) in vec4 v_vtxT0[];
layout(location = 6) in vec4 v_vtxT1[];
layout(location = 7) in vec4 v_vtxT2[];
layout(location = 8) in vec4 v_vtxT3[];
layout(location = 9) flat in vec4 v_vtxPos0[];
layout(location = 10) flat in vec4 v_vtxPos1[];
layout(location = 11) flat in vec4 v_vtxPos2[];
layout(location = 12) flat in float v_triMZ[];
layout(location = 0) flat out vec4 vtxD0;
layout(location = 1) flat out vec4 vtxD1;
layout(location = 2) flat out vec4 vtxB0;
layout(location = 3) flat out vec4 vtxB1;
layout(location = 4) out float vtxFog;
layout(location = 5) out vec4 vtxT0;
layout(location = 6) out vec4 vtxT1;
layout(location = 7) out vec4 vtxT2;
layout(location = 8) out vec4 vtxT3;
layout(location = 9) flat out vec4 vtxPos0;
layout(location = 10) flat out vec4 vtxPos1;
layout(location = 11) flat out vec4 vtxPos2;
layout(location = 12) flat out float triMZ;
void emit_vertex(int index, mat4 pz) {
  gl_Position = gl_in[index].gl_Position;
  gl_PointSize = gl_in[index].gl_PointSize;
  vtxD0 = v_vtxD0[1];
  vtxD1 = v_vtxD1[1];
  vtxB0 = v_vtxB0[1];
  vtxB1 = v_vtxB1[1];
  vtxFog = v_vtxFog[index];
  vtxT0 = v_vtxT0[index];
  vtxT1 = v_vtxT1[index];
  vtxT2 = v_vtxT2[index];
  vtxT3 = v_vtxT3[index];
  vtxPos0 = pz[0];
  vtxPos1 = pz[1];
  vtxPos2 = pz[2];
  triMZ = (isnan(pz[3].x) || isinf(pz[3].x)) ? 0.0 : pz[3].x;
  EmitVertex();
}
void emit_line(int i0, int i1, float dz) {
  if (v_vtxPos[i0].xy == v_vtxPos[i1].xy) {
    return;
  }
  vec2 delta = v_vtxPos[i1].xy - v_vtxPos[i0].xy;
  vec2 v2 = vec2(-delta.y, delta.x) + v_vtxPos[i0].xy;
  mat4 pz = mat4(v_vtxPos[i0], v_vtxPos[i1], v2, v_vtxPos[i0].zw, dz, vec3(0.0));
  emit_vertex(i0, pz);
  emit_vertex(i1, pz);
  EndPrimitive();
}

void main() {
  emit_line(0, 1, 0.0);
}
