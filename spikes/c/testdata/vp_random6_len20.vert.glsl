#version 450

layout(binding = 0, std140) uniform VshUniforms {
vec4 c[192];
vec4 clipRange;
vec2 fogParam;
vec3 lightInfiniteDirection[8];
vec3 lightInfiniteHalfVector[8];
vec3 lightLocalAttenuation[8];
vec3 lightLocalPosition[8];
vec4 ltc1[20];
vec4 ltctxa[26];
vec4 ltctxb[52];
float pointParams[8];
vec3 specularParams;
vec3 specularParamsBack;
vec2 surfaceSize;
vec4 vshCarryFog;
};

#define fogPlane c[0x39]
#define texMat0 mat4(c[0x44], c[0x44+1], c[0x44+2], c[0x44+3])
#define texMat1 mat4(c[0x4c], c[0x4c+1], c[0x4c+2], c[0x4c+3])
#define texMat2 mat4(c[0x54], c[0x54+1], c[0x54+2], c[0x54+3])
#define texMat3 mat4(c[0x5c], c[0x5c+1], c[0x5c+2], c[0x5c+3])

#define FLOAT_MAX uintBitsToFloat(0x7F7FFFFFu)

vec4 oPos = vec4(0.0,0.0,0.0,1.0);
vec4 oD0 = vec4(0.0,0.0,0.0,1.0);
vec4 oD1 = vec4(0.0,0.0,0.0,1.0);
vec4 oB0 = vec4(0.0,0.0,0.0,1.0);
vec4 oB1 = vec4(0.0,0.0,0.0,1.0);
vec4 oPts = vec4(0.0,0.0,0.0,1.0);
vec4 oFog = vec4(0.0,0.0,0.0,1.0);
vec4 oT0 = vec4(0.0,0.0,0.0,1.0);
vec4 oT1 = vec4(0.0,0.0,0.0,1.0);
vec4 oT2 = vec4(0.0,0.0,0.0,1.0);
vec4 oT3 = vec4(0.0,0.0,0.0,1.0);

vec4 decompress_11_11_10(int cmp) {
    float x = float(bitfieldExtract(cmp, 0,  11)) / 1023.0;
    float y = float(bitfieldExtract(cmp, 11, 11)) / 1023.0;
    float z = float(bitfieldExtract(cmp, 22, 10)) / 511.0;
    return vec4(x, y, z, 1);
}

float clampAwayZeroInf(float t) {
  if (t > 0.0 || floatBitsToUint(t) == 0) {
    t = clamp(t, uintBitsToFloat(0x1F800000), uintBitsToFloat(0x5F800000));
  } else {
    t = clamp(t, uintBitsToFloat(0xDF800000), uintBitsToFloat(0x9F800000));
  }
  return t;
}

vec4 NaNToOne(vec4 src) {
  return mix(src, vec4(1.0), isnan(src));
}
vec4 NaNToValue(vec4 src, float replacement) {
  return mix(src, vec4(replacement), isnan(src));
}

vec2 roundScreenCoords(vec2 pos) {
  return trunc(pos * 16.0f) / 16.0f;
}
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

layout(location = 0) in vec4 v0;
layout(location = 1) in vec4 v1;
layout(location = 2) in vec4 v2;
layout(location = 3) in vec4 v3;
layout(location = 4) in vec4 v4;
layout(location = 5) in vec4 v5;
layout(location = 6) in vec4 v6;
layout(location = 7) in vec4 v7;
layout(location = 8) in vec4 v8;
layout(location = 9) in vec4 v9;
layout(location = 10) in vec4 v10;
layout(location = 11) in vec4 v11;
layout(location = 12) in vec4 v12;
layout(location = 13) in vec4 v13;
layout(location = 14) in vec4 v14;
layout(location = 15) in vec4 v15;


int A0 = 0;

vec4 R0 = vec4(0.0,0.0,0.0,0.0);
vec4 R1 = vec4(0.0,0.0,0.0,0.0);
vec4 R2 = vec4(0.0,0.0,0.0,0.0);
vec4 R3 = vec4(0.0,0.0,0.0,0.0);
vec4 R4 = vec4(0.0,0.0,0.0,0.0);
vec4 R5 = vec4(0.0,0.0,0.0,0.0);
vec4 R6 = vec4(0.0,0.0,0.0,0.0);
vec4 R7 = vec4(0.0,0.0,0.0,0.0);
vec4 R8 = vec4(0.0,0.0,0.0,0.0);
vec4 R9 = vec4(0.0,0.0,0.0,0.0);
vec4 R10 = vec4(0.0,0.0,0.0,0.0);
vec4 R11 = vec4(0.0,0.0,0.0,0.0);
#define R12 oPos

vec4 _temp_vec;
int _temp_addr;
vec4 _temp_r12;

/* Converts the input to vec4, pads with last component */
vec4 _in(float v) { return vec4(v); }
vec4 _in(vec2 v) { return v.xyyy; }
vec4 _in(vec3 v) { return v.xyzz; }
vec4 _in(vec4 v) { return v.xyzw; }

#define INFINITY (1.0 / 0.0)

#define MOV(dest, mask, src) dest.mask = _MOV(_in(src)).mask
vec4 _MOV(vec4 src)
{
  return src;
}

#define MUL(dest, mask, src0, src1) dest.mask = _MUL(_in(src0), _in(src1)).mask
vec4 _MUL(vec4 src0, vec4 src1)
{
  vec4 zero_components = sign(NaNToOne(src0)) * sign(NaNToOne(src1));
  vec4 ret = src0 * src1;
  if (zero_components.x == 0.0) { ret.x = 0.0; }
  if (zero_components.y == 0.0) { ret.y = 0.0; }
  if (zero_components.z == 0.0) { ret.z = 0.0; }
  if (zero_components.w == 0.0) { ret.w = 0.0; }
  return ret;
}

#define ADD(dest, mask, src0, src1) dest.mask = _ADD(_in(src0), _in(src1)).mask
vec4 _ADD(vec4 src0, vec4 src1)
{
  return src0 + src1;
}

#define MAD(dest, mask, src0, src1, src2) dest.mask = _MAD(_in(src0), _in(src1), _in(src2)).mask
vec4 _MAD(vec4 src0, vec4 src1, vec4 src2)
{
  return _MUL(src0, src1) + src2;
}

#define DP3(dest, mask, src0, src1) dest.mask = _DP3(_in(src0), _in(src1)).mask
vec4 _DP3(vec4 src0, vec4 src1)
{
  return vec4(dot(src0.xyz, src1.xyz));
}

#define DPH(dest, mask, src0, src1) dest.mask = _DPH(_in(src0), _in(src1)).mask
vec4 _DPH(vec4 src0, vec4 src1)
{
  return vec4(dot(vec4(src0.xyz, 1.0), src1));
}

#define DP4(dest, mask, src0, src1) dest.mask = _DP4(_in(src0), _in(src1)).mask
vec4 _DP4(vec4 src0, vec4 src1)
{
  return vec4(dot(src0, src1));
}

#define DST(dest, mask, src0, src1) dest.mask = _DST(_in(src0), _in(src1)).mask
vec4 _DST(vec4 src0, vec4 src1)
{
  return vec4(1.0,
              src0.y * src1.y,
              src0.z,
              src1.w);
}

#define MIN(dest, mask, src0, src1) dest.mask = _MIN(_in(src0), _in(src1)).mask
vec4 _MIN(vec4 src0, vec4 src1)
{
  return min(src0, src1);
}

#define MAX(dest, mask, src0, src1) dest.mask = _MAX(_in(src0), _in(src1)).mask
vec4 _MAX(vec4 src0, vec4 src1)
{
  return max(src0, src1);
}

#define SLT(dest, mask, src0, src1) dest.mask = _SLT(_in(src0), _in(src1)).mask
vec4 _SLT(vec4 src0, vec4 src1)
{
  return vec4(lessThan(src0, src1));
}

#define ARL(dest, src) dest = _ARL(_in(src).x)
int _ARL(float src)
{
  /* Xbox GPU does specify rounding, OpenGL doesn't; so we need a bias.
   * Example: We probably want to floor 16.99.. to 17, not 16.
   * Source of error (why we get 16.99.. instead of 17.0) is typically
   * vertex-attributes being normalized from a byte value to float:
   *   17 / 255 = 0.06666.. so is this 0.06667 (ceil) or 0.06666 (floor)?
   * Which value we get depends on the host GPU.
   * If we multiply these rounded values by 255 later, we get:
   *   17.00 (ARL result = 17) or 16.99 (ARL result = 16).
   * We assume the intend was to get 17, so we add our bias to fix it. */
  return int(floor(src + 0.001));
}

#define SGE(dest, mask, src0, src1) dest.mask = _SGE(_in(src0), _in(src1)).mask
vec4 _SGE(vec4 src0, vec4 src1)
{
  return vec4(greaterThanEqual(src0, src1));
}

float rcpRoundTowardsZero(float src)
{
  precise float r = 1.0 / src;
  if (isinf(r) || isnan(r) || r == 0.0) {
    return r;
  }
  precise float res = fma(abs(r), abs(src), -1.0);
  if (res > 0.0) {
    return uintBitsToFloat(floatBitsToUint(r) - 1u);
  }
  return r;
}

#define RCP(dest, mask, src) dest.mask = _RCP(_in(src).x).mask
vec4 _RCP(float src)
{
  return vec4(rcpRoundTowardsZero(src));
}

#define RCC(dest, mask, src) dest.mask = _RCC(_in(src).x).mask
vec4 _RCC(float src)
{
  float t = clampAwayZeroInf(rcpRoundTowardsZero(src));
  return vec4(t);
}

#define RSQ(dest, mask, src) dest.mask = _RSQ(_in(src).x).mask
vec4 _RSQ(float src)
{
  if (src == 0.0) { return vec4(INFINITY); }
  if (isinf(src)) { return vec4(0.0); }
  return vec4(inversesqrt(abs(src)));
}

#define EXP(dest, mask, src) dest.mask = _EXP(_in(src).x).mask
vec4 _EXP(float src)
{
  vec4 result;
  result.x = exp2(floor(src));
  result.y = src - floor(src);
  result.z = exp2(src);
  result.w = 1.0;
  return result;
}

#define LOG(dest, mask, src) dest.mask = _LOG(_in(src).x).mask
vec4 _LOG(float src)
{
  float tmp = abs(src);
  if (tmp == 0.0) { return vec4(-INFINITY, 1.0f, -INFINITY, 1.0f); }
  vec4 result;
  result.x = floor(log2(tmp));
  result.y = tmp / exp2(floor(log2(tmp)));
  result.z = log2(tmp);
  result.w = 1.0;
  return result;
}

#define LIT(dest, mask, src) dest.mask = _LIT(_in(src)).mask
vec4 _LIT(vec4 src)
{
  vec4 s = src;
  float epsilon = 1.0 / 256.0;
  s.w = clamp(s.w, -(128.0 - epsilon), 128.0 - epsilon);
  s.x = max(s.x, 0.0);
  s.y = max(s.y, 0.0);
  vec4 t = vec4(1.0, 0.0, 0.0, 1.0);
  t.y = s.x;
  t.z = (s.x > 0.0) ? exp2(s.w * log2(s.y)) : 0.0;
  return t;
}
void main() {
  oFog = vshCarryFog;
  /* Slot 0: 0x00000000 0x00655F6B 0x9A72156C 0x5E900802 */
    ADD(R9,xyz, -v15.yzzw, -R1.yyzw);

  /* Slot 1: 0x00000000 0x00A0781B 0xA676B04C 0x99700800 */
    DP3(R7,xw, R10, -v12.xwzw);

  /* Slot 2: 0x00000000 0x00708199 0x3F77486C 0x77600800 */
    ADD(R6,yzw, -c[132].zyzy, c[132]);

  /* Slot 3: 0x00000000 0x0231482F 0x79A6D66D 0x2F940800 */
    MOV(_temp_vec,xyzw, v4.xzw);
  MOV(R1,y, -v4.zyzw);
  R9.xyzw = _temp_vec.xyzw;

  /* Slot 4: 0x00000000 0x004005DD 0xB4B69DAE 0x35900800 */
    MUL(R9,yw, -R11.wywy, c[0].yyzw);

  /* Slot 5: 0x00000000 0x0D20615B 0x26315F4C 0x97637862 */
    MIN(oT3,yzw, -R2.yyzw, -c[A0+3].xyzx);
  MIN(_temp_vec,yzw, -R2.yyzw, -c[A0+3].xyzx);
  LOG(R1,zw, -R2.w);
  R6.yzw = _temp_vec.yzw;

  /* Slot 6: 0x00000000 0x00AAB01B 0x545F6E2C 0xFE500802 */
    DP3(R5,xyz, R5, R11.xzw);

  /* Slot 7: 0x00000000 0x098C5519 0x563910CC 0xF1510802 */
    SGE(_temp_vec,w, -R5.xyzy, -v10.xywx);
  RSQ(R1,w, c[A0+98].x);
  R5.w = _temp_vec.w;

  /* Slot 8: 0x00000000 0x0D68681B 0x59362C5C 0x63620800 */
    SLT(_temp_vec,zw, v4, R1.zyzw);
  LOG(R1,z, -v4.x);
  R6.zw = _temp_vec.zw;

  /* Slot 9: 0x00000000 0x0E2F583B 0xA6B6ED58 0xAF920800 */
    MOV(_temp_vec,xyzw, R10.xwzw);
  LIT(R1,z, -v12.yyyz);
  R9.xyzw = _temp_vec.xyzw;

  /* Slot 10: 0x00000000 0x0C0AE7AB 0x2C34AF63 0x10BB7804 */
    LOG(_temp_r12,yzw, -R12.w);
  LOG(R11,xzw, -R12.w);
  oPos.yzw = _temp_r12.yzw;

  /* Slot 11: 0x00000000 0x06019D3B 0x8636ECA0 0x207B0800 */
    RCC(R7,xzw, -v14.x);

  /* Slot 12: 0x00000000 0x0194E022 0xCC7F190D 0x1EA00800 */
    SGE(R10,xyz, c[167].xzxz, c[167].xw);

  /* Slot 13: 0x00000000 0x0150EE1C 0x2C16CCAE 0xE1B00800 */
    MAX(R11,w, c[135].xywx, R6.xxzw);

  /* Slot 14: 0x00000000 0x0B01163F 0x3C37686C 0x9A0D0802 */
    DST(_temp_vec,xz, c[A0+8].xw, R11);
  EXP(R1,xyw, R2.x);
  R0.xz = _temp_vec.xz;

  /* Slot 15: 0x00000000 0x0796E214 0x6A2E5F78 0x582E0800 */
    SGE(_temp_vec,x, v1.xyyx, -c[183].xyyw);
  RCC(R1,xyz, -R1.w);
  R2.x = _temp_vec.x;

  /* Slot 16: 0x00000000 0x0183761B 0xBC578CCE 0x5D700800 */
    SGE(R7,xyw, c[27], R12.xzzw);

  /* Slot 17: 0x00000000 0x09AFC1DB 0xAFBEA86C 0xB06C0802 */
    ARL(_temp_addr, -c[A0+126].wyzw);
  RSQ(R1,xy, c[A0+126].x);
  A0 = _temp_addr;

  /* Slot 18: 0x00000000 0x0AD6B11D 0x064EFE6D 0x6C87A83A */
    DPH(oB0,xz, -R0.xywy, -c[A0+181].xzyw);
  DPH(_temp_vec,xy, -R0.xywy, -c[A0+181].xzyw);
  EXP(R1,yzw, -v8.z);
  R8.xy = _temp_vec.xy;

  /* Slot 19: 0x00000000 0x00EC001B 0x0836186C 0x1000F801 */
    DP4(oPos,xyzw, v0, c[96]);

  oPos.xy = roundScreenCoords(oPos.xy);
  oPos.w = clampAwayZeroInf(oPos.w);
  vec4 vtxPos = oPos;
  oPos.xy = (2.0f * oPos.xy - surfaceSize) / surfaceSize;
  oPos.z = oPos.z / clipRange.y;
  oPos.xyz *= oPos.w;
  oPts.x = 1.000000 * 1;
  oFog = vec4(1.0);

  vtxD0 = clamp(NaNToOne(oD0), 0.0, 1.0);
  vtxB0 = clamp(NaNToOne(oB0), 0.0, 1.0);
  vtxFog = oFog.x;
  vtxT0 = oT0;
  vtxT1 = oT1;
  vtxT2 = oT2;
  vtxT3 = oT3;
  vtxPos0 = vtxPos;
  vtxPos1 = vtxPos;
  vtxPos2 = vtxPos;
  triMZ = 0.0;
  gl_PointSize = oPts.x;
  vtxD1 = clamp(NaNToOne(oD1), 0.0, 1.0);
  vtxB1 = clamp(NaNToOne(oB1), 0.0, 1.0);
  gl_Position = oPos;
}
