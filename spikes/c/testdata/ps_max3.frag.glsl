#version 450

layout(location = 0) in vec4 vtxD0;
layout(location = 1) in vec4 vtxD1;
layout(location = 2) in vec4 vtxB0;
layout(location = 3) in vec4 vtxB1;
layout(location = 4) in float vtxFog;
layout(location = 5) in vec4 vtxT0;
layout(location = 6) in vec4 vtxT1;
layout(location = 7) in vec4 vtxT2;
layout(location = 8) in vec4 vtxT3;
layout(location = 9) flat in vec4 vtxPos0;
layout(location = 10) flat in vec4 vtxPos1;
layout(location = 11) flat in vec4 vtxPos2;
layout(location = 12) flat in float triMZ;
layout(location = 0) out vec4 fragColor;
layout(binding = 1, std140) uniform PshUniforms {
int alphaRef;
mat2 bumpMat[4];
float bumpOffset[4];
float bumpScale[4];
vec4 clipRange;
ivec4 clipRegion[8];
uint colorKey[4];
uint colorKeyMask[4];
vec4 consts[18];
float depthFactor;
float depthOffset;
vec4 fogColor;
ivec2 surfaceScale;
float texScale[4];
#define c0_0 consts[0]
#define c1_0 consts[1]
#define c0_1 consts[2]
#define c1_1 consts[3]
#define c0_2 consts[4]
#define c1_2 consts[5]
#define c0_3 consts[6]
#define c1_3 consts[7]
#define c0_4 consts[8]
#define c1_4 consts[9]
#define c0_5 consts[10]
#define c1_5 consts[11]
#define c0_6 consts[12]
#define c1_6 consts[13]
#define c0_7 consts[14]
#define c1_7 consts[15]
#define c0_8 consts[16]
#define c1_8 consts[17]
};
float sign1(float x) {
    x *= 255.0;
    return (x-128.0)/127.0;
}
float sign2(float x) {
    x *= 255.0;
    if (x >= 128.0) return (x-255.5)/127.5;
               else return (x+0.5)/127.5;
}
float sign3(float x) {
    x *= 255.0;
    if (x >= 128.0) return (x-256.0)/127.0;
               else return (x)/127.0;
}
float sign3_to_0_to_1(float x) {
    if (x >= 0) return x/2;
           else return 1+x/2;
}
vec3 dotmap_zero_to_one(vec4 col) {
    return col.rgb;
}
vec3 dotmap_minus1_to_1_d3d(vec4 col) {
    return vec3(sign1(col.r),sign1(col.g),sign1(col.b));
}
vec3 dotmap_minus1_to_1_gl(vec4 col) {
    return vec3(sign2(col.r),sign2(col.g),sign2(col.b));
}
vec3 dotmap_minus1_to_1(vec4 col) {
    return vec3(sign3(col.r),sign3(col.g),sign3(col.b));
}
uint round_half_up(float v) {
    return uint(floor(v + 0.5));
}
vec3 dotmap_hilo_1(vec4 col) {
    uint hi_i = round_half_up(col.a * 255.0) << 8
              | round_half_up(col.r * 255.0);
    uint lo_i = round_half_up(col.g * 255.0) << 8
              | round_half_up(col.b * 255.0);
    return vec3(float(hi_i) / 65535.0, float(lo_i) / 65535.0, 1.0);
}
vec4 yb16ya16_to_rgba(vec2 ya_yb) {
    uint ya = round_half_up(ya_yb.x * 65535.0);
    uint yb = round_half_up(ya_yb.y * 65535.0);
    return vec4(float(yb & 0xFFu), float(ya >> 8u), float(ya & 0xFFu),
                float(yb >> 8u)) / 255.0;
}
vec3 dotmap_hilo_hemisphere_d3d(vec4 col) {
    return col.rgb;
}
vec3 dotmap_hilo_hemisphere_gl(vec4 col) {
    return col.rgb;
}
vec3 dotmap_hilo_hemisphere(vec4 col) {
    return col.rgb;
}
float kahan_det(vec2 a, vec2 b) {
    precise float cd = a.y*b.x;
    precise float err = fma(-a.y, b.x, cd);
    precise float res = fma(a.x, b.y, -cd) + err;
    return res;
}
float area(vec2 a, vec2 b, vec2 c) {
    return kahan_det(b - a, c - a);
}
const float[9] gaussian3x3 = float[9](
    1.0/16.0, 2.0/16.0, 1.0/16.0,
    2.0/16.0, 4.0/16.0, 2.0/16.0,
    1.0/16.0, 2.0/16.0, 1.0/16.0);
const vec2[9] convolution3x3 = vec2[9](
    vec2(-1.0,-1.0),vec2(0.0,-1.0),vec2(1.0,-1.0),
    vec2(-1.0, 0.0),vec2(0.0, 0.0),vec2(1.0, 0.0),
    vec2(-1.0, 1.0),vec2(0.0, 1.0),vec2(1.0, 1.0));
vec2 remapCubeTo2D(vec3 texCoord) {
    vec2 uv;
    vec3 absTexCoord = abs(texCoord);
    if (absTexCoord.x > absTexCoord.y && absTexCoord.x > absTexCoord.z) {
        if (texCoord.x > 0.0) {
            // +X: Right
            uv = vec2(-texCoord.z, texCoord.y);
        } else {
            // -X: Left
            uv = vec2(texCoord.z, texCoord.y);
        }
        uv /= absTexCoord.x;
    }
    else if (absTexCoord.y > absTexCoord.x && absTexCoord.y > absTexCoord.z) {
        if (texCoord.y > 0.0) {
            // +Y: Top
            uv = vec2(texCoord.x, -texCoord.z);
        } else {
            // -Y: Bottom
            uv = vec2(texCoord.x, texCoord.z);
        }
        uv /= absTexCoord.y;
    }
    else {
        if (texCoord.z > 0.0) {
            // +Z: Front
            uv = vec2(texCoord.x, texCoord.y);
        } else {
            // -Z: Back
            uv = vec2(-texCoord.x, texCoord.y);
        }
        uv /= absTexCoord.z;
    }
    return uv;
}

vec3 remap2DToCube(vec3 texCoord2DProjective) {
    vec2 st = (texCoord2DProjective.xy / texCoord2DProjective.z);    return normalize(vec3(1.0, st.y, -st.x));}
layout(binding = 2) uniform sampler2D texSamp0;
bool check_color_key(vec4 texel, uint color_key, uint color_key_mask) {
    uvec4 c = uvec4(texel * 255.0 + 0.5);
    uint color = (c.a << 24) | (c.r << 16) | (c.g << 8) | c.b;
    return (color & color_key_mask) == (color_key & color_key_mask);
}
vec2 norm0(vec2 coord) {
    return coord / (textureSize(texSamp0, 0) / texScale[0]);
}
vec3 norm0(vec3 coord) {
    return vec3(norm0(coord.xy), coord.z);
}
vec4 norm0(vec4 coord) {
    return vec4(norm0(coord.xy), 0, coord.w);
}
layout(binding = 3) uniform sampler2D texSamp1;
vec2 norm1(vec2 coord) {
    return coord / (textureSize(texSamp1, 0) / texScale[1]);
}
vec3 norm1(vec3 coord) {
    return vec3(norm1(coord.xy), coord.z);
}
vec4 norm1(vec4 coord) {
    return vec4(norm1(coord.xy), 0, coord.w);
}
layout(binding = 4) uniform sampler2D texSamp2;
vec2 norm2(vec2 coord) {
    return coord / (textureSize(texSamp2, 0) / texScale[2]);
}
vec3 norm2(vec3 coord) {
    return vec3(norm2(coord.xy), coord.z);
}
vec4 norm2(vec4 coord) {
    return vec4(norm2(coord.xy), 0, coord.w);
}
layout(binding = 5) uniform sampler2D texSamp3;
vec2 norm3(vec2 coord) {
    return coord / (textureSize(texSamp3, 0) / texScale[3]);
}
vec3 norm3(vec3 coord) {
    return vec3(norm3(coord.xy), coord.z);
}
vec4 norm3(vec4 coord) {
    return vec4(norm3(coord.xy), 0, coord.w);
}
void main() {
/*  Window-clip (Inclusive) */
bool clipContained = false;
vec2 coord = gl_FragCoord.xy - 0.5;
for (int i = 0; i < 8; i++) {
  bool outside = any(bvec4(
      lessThan(coord, vec2(clipRegion[i].xy)),
      greaterThanEqual(coord, vec2(clipRegion[i].zw))));
  if (!outside) {
    clipContained = true;
    break;
  }
}
if (!clipContained) {
  discard;
}
vec2 unscaled_xy = gl_FragCoord.xy / surfaceScale;
precise float bc0 = area(unscaled_xy, vtxPos1.xy, vtxPos2.xy);
precise float bc1 = area(unscaled_xy, vtxPos2.xy, vtxPos0.xy);
precise float bc2 = area(unscaled_xy, vtxPos0.xy, vtxPos1.xy);
bc0 /= vtxPos0.w;
bc1 /= vtxPos1.w;
bc2 /= vtxPos2.w;
float inv_bcsum = 1.0 / (bc0 + bc1 + bc2);
if (isinf(inv_bcsum)) {
  inv_bcsum = 0.0;
}
bc1 *= inv_bcsum;
bc2 *= inv_bcsum;
precise float zvalue = vtxPos0.w + (bc1*(vtxPos1.w - vtxPos0.w) + bc2*(vtxPos2.w - vtxPos0.w));
if (zvalue > 0.0) {
  float zslopeofs = depthFactor*triMZ*zvalue*zvalue;
  zvalue += depthOffset;
  zvalue += zslopeofs;
} else {
  zvalue = uintBitsToFloat(0x7F7FFFFFu);
}
if (isnan(zvalue)) {
  zvalue = uintBitsToFloat(0x7F7FFFFFu);
}
if (zvalue < clipRange.z || clipRange.w < zvalue) {
  discard;
}
vec4 pD0 = gl_FrontFacing ? vtxD0 : vtxB0;
vec4 pD1 = gl_FrontFacing ? vtxD1 : vtxB1;
vec4 pB0 = vtxB0;
vec4 pB1 = vtxB1;
vec4 pFog = vec4(fogColor.rgb, clamp(vtxFog, 0.0, 1.0));
vec4 pT0 = vtxT0;
vec4 pT1 = vtxT1;
vec4 pT2 = vtxT2;
vec4 pT3 = vtxT3;

vec4 v0 = pD0;
vec4 v1 = pD1;
vec4 ab;
vec4 cd;
vec4 mux_sum;
vec4 t0 = vec4(0.0);
for (int i = 0; i < 9; i++) {
    vec3 texCoordDelta = vec3(convolution3x3[i], 0);
    texCoordDelta.xy /= textureSize(texSamp0, 0);
    t0 += textureProj(texSamp0, norm0(pT0.xyw) + texCoordDelta) * gaussian3x3[i];
}
if (t0.a == 0.0) { discard; };
if (check_color_key(t0, colorKey[0], colorKeyMask[0])) {
  t0.a = 0.0;
}
vec4 t1 = vec4(0.0);
for (int i = 0; i < 9; i++) {
    vec3 texCoordDelta = vec3(convolution3x3[i], 0);
    texCoordDelta.xy /= textureSize(texSamp1, 0);
    t1 += textureProj(texSamp1, norm1(pT1.xyw) + texCoordDelta) * gaussian3x3[i];
}
if (t1.a == 0.0) { discard; };
if (check_color_key(t1, colorKey[1], colorKeyMask[1])) {
  t1.a = 0.0;
}
vec4 t2 = vec4(0.0);
for (int i = 0; i < 9; i++) {
    vec3 texCoordDelta = vec3(convolution3x3[i], 0);
    texCoordDelta.xy /= textureSize(texSamp2, 0);
    t2 += textureProj(texSamp2, norm2(pT2.xyw) + texCoordDelta) * gaussian3x3[i];
}
if (t2.a == 0.0) { discard; };
if (check_color_key(t2, colorKey[2], colorKeyMask[2])) {
  t2.a = 0.0;
}
vec4 t3 = vec4(0.0);
for (int i = 0; i < 9; i++) {
    vec3 texCoordDelta = vec3(convolution3x3[i], 0);
    texCoordDelta.xy /= textureSize(texSamp3, 0);
    t3 += textureProj(texSamp3, norm3(pT3.xyw) + texCoordDelta) * gaussian3x3[i];
}
if (t3.a == 0.0) { discard; };
if (check_color_key(t3, colorKey[3], colorKeyMask[3])) {
  t3.a = 0.0;
}
vec4 r1 = vec4(0);
vec4 r0 = vec4(0);
r0.a = t0.a;
// Stage 0
ab.rgb = clamp(vec3(((c0_0.aaa * max(r1.rgb, 0.0)) * 4.0)), -1.0, 1.0);
cd.rgb = clamp(vec3((((max(t0.aaa, 0.0) - 0.5) * (-max(t1.aaa, 0.0) + 0.5)) * 4.0)), -1.0, 1.0);
mux_sum.rgb = clamp(vec3(((((uint(r0.a * 255.0) & 1u) == 1u) ? vec3(((max(t0.aaa, 0.0) - 0.5) * (-max(t1.aaa, 0.0) + 0.5))) : vec3((c0_0.aaa * max(r1.rgb, 0.0)))) * 4.0)), -1.0, 1.0);
ab.a = clamp(((max(c0_0.b, 0.0) * (max(c0_0.a, 0.0) - 0.5))), -1.0, 1.0);
cd.a = clamp(((r1.a * max(t1.a, 0.0))), -1.0, 1.0);
mux_sum.a = clamp(((((uint(r0.a * 255.0) & 1u) == 1u) ? ((r1.a * max(t1.a, 0.0))) : ((max(c0_0.b, 0.0) * (max(c0_0.a, 0.0) - 0.5))))), -1.0, 1.0);
r0.rgb = ab.rgb;
t2.rgb = cd.rgb;
t0.rgb = mux_sum.rgb;
v0.a = ab.a;
t2.a = cd.a;
t1.a = mux_sum.a;
// Stage 1
ab.rgb = clamp(vec3(((max(pFog.aaa, 0.0) * (-2.0 * max(t2.aaa, 0.0) + 1.0)) - 0.5)), -1.0, 1.0);
cd.rgb = clamp(vec3((((-max(v1.rgb, 0.0) + 0.5) * (-max(t2.aaa, 0.0) + 0.5)) - 0.5)), -1.0, 1.0);
mux_sum.rgb = clamp(vec3((((max(pFog.aaa, 0.0) * (-2.0 * max(t2.aaa, 0.0) + 1.0)) + ((-max(v1.rgb, 0.0) + 0.5) * (-max(t2.aaa, 0.0) + 0.5))) - 0.5)), -1.0, 1.0);
ab.a = clamp(((((-2.0 * max(r1.a, 0.0) + 1.0) * r0.b) - 0.5)), -1.0, 1.0);
cd.a = clamp((((-c1_1.b * (1.0 - clamp(pFog.b, 0.0, 1.0))) - 0.5)), -1.0, 1.0);
v0.rgb = ab.rgb;
v0.a = ab.b;
r0.rgb = cd.rgb;
r0.rgb = mux_sum.rgb;
v0.a = ab.a;
t1.a = cd.a;
// Stage 2
ab.rgb = clamp(vec3(((vec4(0.0).aaa * max(c0_2.rgb, 0.0)) - 0.5)), -1.0, 1.0);
cd.rgb = clamp(vec3((((-2.0 * max(r0.aaa, 0.0) + 1.0) * t0.rgb) - 0.5)), -1.0, 1.0);
mux_sum.rgb = clamp(vec3(((((uint(r0.a * 255.0) & 1u) == 1u) ? vec3(((-2.0 * max(r0.aaa, 0.0) + 1.0) * t0.rgb)) : vec3((vec4(0.0).aaa * max(c0_2.rgb, 0.0)))) - 0.5)), -1.0, 1.0);
ab.a = clamp(((((-max(t3.a, 0.0) + 0.5) * (-max(t3.b, 0.0) + 0.5)) * 2.0)), -1.0, 1.0);
cd.a = clamp(((((1.0 - clamp(t1.a, 0.0, 1.0)) * max(t1.b, 0.0)) * 2.0)), -1.0, 1.0);
mux_sum.a = clamp((((((-max(t3.a, 0.0) + 0.5) * (-max(t3.b, 0.0) + 0.5)) + ((1.0 - clamp(t1.a, 0.0, 1.0)) * max(t1.b, 0.0))) * 2.0)), -1.0, 1.0);
r0.rgb = ab.rgb;
r0.a = ab.b;
t2.rgb = cd.rgb;
t1.rgb = mux_sum.rgb;
r0.a = ab.a;
r0.a = cd.a;
t1.a = mux_sum.a;
// Stage 3
ab.rgb = clamp(vec3((-v0.rgb * max(r0.rgb, 0.0))), -1.0, 1.0);
cd.rgb = clamp(vec3(((-2.0 * max(vec4(0.0).aaa, 0.0) + 1.0) * max(c1_3.rgb, 0.0))), -1.0, 1.0);
mux_sum.rgb = clamp(vec3(((-v0.rgb * max(r0.rgb, 0.0)) + ((-2.0 * max(vec4(0.0).aaa, 0.0) + 1.0) * max(c1_3.rgb, 0.0)))), -1.0, 1.0);
ab.a = clamp((((-v0.a * (-2.0 * max(t3.b, 0.0) + 1.0)) * 4.0)), -1.0, 1.0);
mux_sum.a = clamp(((((-v0.a * (-2.0 * max(t3.b, 0.0) + 1.0)) + ((-2.0 * max(r0.b, 0.0) + 1.0) * max(t2.b, 0.0))) * 4.0)), -1.0, 1.0);
v0.rgb = ab.rgb;
t2.rgb = cd.rgb;
t2.a = cd.b;
v0.rgb = mux_sum.rgb;
r1.a = ab.a;
t2.a = mux_sum.a;
// Stage 4
ab.rgb = clamp(vec3((((max(v0.rgb, 0.0) - 0.5) * (max(c0_4.aaa, 0.0) - 0.5)) * 4.0)), -1.0, 1.0);
cd.rgb = clamp(vec3((((-max(v0.aaa, 0.0) + 0.5) * (-2.0 * max(r1.aaa, 0.0) + 1.0)) * 4.0)), -1.0, 1.0);
ab.a = clamp(((((2.0 * max(t3.b, 0.0) - 1.0) * (-max(r0.a, 0.0) + 0.5)) - 0.5)), -1.0, 1.0);
mux_sum.a = clamp((((((uint(r0.a * 255.0) & 1u) == 1u) ? ((-c1_4.a * (2.0 * max(pFog.b, 0.0) - 1.0))) : (((2.0 * max(t3.b, 0.0) - 1.0) * (-max(r0.a, 0.0) + 0.5)))) - 0.5)), -1.0, 1.0);
v0.rgb = ab.rgb;
v0.a = ab.b;
t2.rgb = cd.rgb;
t2.a = cd.b;
r1.a = ab.a;
t2.a = mux_sum.a;
// Stage 5
ab.rgb = clamp(vec3((((max(v1.aaa, 0.0) - 0.5) * (-2.0 * max(c1_5.rgb, 0.0) + 1.0)) / 2.0)), -1.0, 1.0);
cd.rgb = clamp(vec3((((max(c1_5.rgb, 0.0) - 0.5) * (-max(r1.rgb, 0.0) + 0.5)) / 2.0)), -1.0, 1.0);
mux_sum.rgb = clamp(vec3(((((max(v1.aaa, 0.0) - 0.5) * (-2.0 * max(c1_5.rgb, 0.0) + 1.0)) + ((max(c1_5.rgb, 0.0) - 0.5) * (-max(r1.rgb, 0.0) + 0.5))) / 2.0)), -1.0, 1.0);
ab.a = clamp(((((2.0 * max(t1.b, 0.0) - 1.0) * (-max(r1.a, 0.0) + 0.5)) - 0.5)), -1.0, 1.0);
cd.a = clamp(((((1.0 - clamp(v0.b, 0.0, 1.0)) * -t0.a) - 0.5)), -1.0, 1.0);
v0.rgb = ab.rgb;
v0.a = ab.b;
v1.rgb = cd.rgb;
v1.a = cd.b;
t1.rgb = mux_sum.rgb;
r1.a = ab.a;
t2.a = cd.a;
// Stage 6
ab.rgb = clamp(vec3((((max(c1_6.rgb, 0.0) - 0.5) * max(t2.aaa, 0.0)) - 0.5)), -1.0, 1.0);
cd.rgb = clamp(vec3((dot((2.0 * max(vec4(0.0).rgb, 0.0) - 1.0), (max(r1.aaa, 0.0) - 0.5)) - 0.5)), -1.0, 1.0);
ab.a = clamp((((max(vec4(0.0).b, 0.0) * -c0_6.b) * 2.0)), -1.0, 1.0);
cd.a = clamp(((((-2.0 * max(t0.b, 0.0) + 1.0) * (1.0 - clamp(t0.a, 0.0, 1.0))) * 2.0)), -1.0, 1.0);
mux_sum.a = clamp(((((max(vec4(0.0).b, 0.0) * -c0_6.b) + ((-2.0 * max(t0.b, 0.0) + 1.0) * (1.0 - clamp(t0.a, 0.0, 1.0)))) * 2.0)), -1.0, 1.0);
r1.rgb = ab.rgb;
t1.rgb = cd.rgb;
r1.a = ab.a;
t0.a = cd.a;
r1.a = mux_sum.a;
// Stage 7
cd.rgb = clamp(vec3((((-max(t1.aaa, 0.0) + 0.5) * (1.0 - clamp(c0_7.rgb, 0.0, 1.0))) * 4.0)), -1.0, 1.0);
ab.a = clamp((((((-max(pFog.a, 0.0) + 0.5) * (1.0 - clamp(v1.a, 0.0, 1.0))) - 0.5) * 2.0)), -1.0, 1.0);
cd.a = clamp((((((-2.0 * max(v1.a, 0.0) + 1.0) * (-max(t0.b, 0.0) + 0.5)) - 0.5) * 2.0)), -1.0, 1.0);
mux_sum.a = clamp(((((((-max(pFog.a, 0.0) + 0.5) * (1.0 - clamp(v1.a, 0.0, 1.0))) + ((-2.0 * max(v1.a, 0.0) + 1.0) * (-max(t0.b, 0.0) + 0.5))) - 0.5) * 2.0)), -1.0, 1.0);
r1.rgb = cd.rgb;
r1.a = cd.b;
t1.a = ab.a;
t0.a = cd.a;
t0.a = mux_sum.a;
// Final Combiner
fragColor.rgb = max(clamp(vec4((1.0 - v1).rgb + (1.0 - r0).rgb, 0.0), 0.0, 1.0).rgb, 0.0) + mix(vec3((1.0 - clamp(pFog.rgb, 0.0, 1.0))), vec3(max(vec4(max(t0.rgb, 0.0) * max(c0_8.rgb, 0.0), 0.0).rgb, 0.0)), vec3(max(pFog.aaa, 0.0)));
fragColor.a = max(r0.a, 0.0);
int fragAlpha = int(round(fragColor.a * 255.0));
if (!(fragAlpha >= alphaRef)) discard;
gl_FragDepth = uintBitsToFloat(floatBitsToUint(floor(zvalue) / 16777216.0) + 1u);
}
