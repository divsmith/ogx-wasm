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
layout(location = 0) out vec4 vtxD0;
layout(location = 1) out vec4 vtxD1;
layout(location = 2) out vec4 vtxB0;
layout(location = 3) out vec4 vtxB1;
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
  /* Slot 0: 0x00000000 0x0046A61A 0x883798EC 0x93800800 */
    MUL(R8,zw, v3.xyz, c[53]);

  /* Slot 1: 0x00000000 0x0C8DA813 0x2E377C2E 0x3A850800 */
    MAD(_temp_vec,xz, c[109].xyxw, -c[109], -c[109].x);
  LOG(R1,yw, -c[109].x);
  R8.xz = _temp_vec.xz;

  /* Slot 2: 0x00000000 0x090FB406 0xA436385C 0x24B20800 */
    DST(_temp_vec,y, R10.xxyz, c[125]);
  RSQ(R1,z, v10.x);
  R11.y = _temp_vec.y;

  /* Slot 3: 0x00000000 0x01721F37 0x9F302E64 0x15A00800 */
    SLT(R10,yw, -c[144].xwyw, -R1.zyzx);

  /* Slot 4: 0x00000000 0x0166A017 0x7D391963 0x39300802 */
    SLT(R3,xw, c[A0+53].xyyw, c[A0+53].zywx);

  /* Slot 5: 0x00000000 0x0F2C400B 0x5C7028A4 0xE1910800 */
    MIN(_temp_vec,w, c[98].xxzw, R1.xwzx);
  LIT(R1,w, v0.xzzy);
  R9.w = _temp_vec.w;

  /* Slot 6: 0x00000000 0x05635F9F 0x5AB79C29 0x370CB864 */
    SLT(_temp_vec,yzw, -v15.zyw, -c[26].yyzw);
  RCP(oT3,xzw, -c[26].x);
  RCP(R1,xy, -c[26].x);
  R0.yzw = _temp_vec.yzw;

  /* Slot 7: 0x00000000 0x00B67CDB 0xAE97937E 0x7F100800 */
    DP3(R1,xyzw, c[179].wyzw, -v14.yxzw);

  /* Slot 8: 0x00000000 0x0CCF90CC 0x253718AE 0x1E0D0800 */
    DPH(_temp_vec,xyz, R2.wxwx, c[124].zyzw);
  LOG(R1,xyw, R8.x);
  R0.xyz = _temp_vec.xyz;

  /* Slot 9: 0x00000000 0x00A7E073 0x1D974DDC 0x77700800 */
    DP3(R7,yzw, c[63].ywxw, R10.wxzw);

  /* Slot 10: 0x00000000 0x0045D2A9 0x2635986D 0x3DA00800 */
    MUL(R10,xyw, R2.zzzy, -c[46].xyz);

  /* Slot 11: 0x00000000 0x0C768155 0x2A3EA86C 0x559F0800 */
    ADD(_temp_vec,yw, -v0.y, R1.x);
  LOG(R1,xyzw, R1.x);
  R9.yw = _temp_vec.yw;

  /* Slot 12: 0x00000000 0x0103C41C 0xAE371D6E 0x13B05820 */
    DST(oD1,yw, c[30].xywx, -c[30]);
  DST(R11,zw, c[30].xywx, -c[30]);

  /* Slot 13: 0x00000000 0x08530D18 0xC430AEAE 0xB98D3854 */
    MUL(_temp_vec,xw, -R12.xyzx, R5.xyzx);
  RSQ(oT1,zw, -c[152].z);
  RSQ(R1,xyw, -c[152].z);
  R8.xw = _temp_vec.xw;

  /* Slot 14: 0x00000000 0x01431608 0x3C56D46E 0xA9100800 */
    MAX(R1,xw, c[24].xxzx, v11.xzzw);

  /* Slot 15: 0x00000000 0x0483A427 0x6A27302E 0x2DAC0800 */
    MAD(_temp_vec,xyw, v2.xzyw, -v2.xyxw, v2.x);
  RCP(R1,xy, v2.x);
  R10.xyw = _temp_vec.xyw;

  /* Slot 16: 0x00000000 0x01A08597 0x0EB59409 0x10400800 */
    ARL(A0, -c[4].zyyw);

  /* Slot 17: 0x00000000 0x070A2E19 0x3A2EB4BC 0x16240800 */
    DST(_temp_vec,yz, v7.xyzy, -v7.xyyw);
  RCC(R1,y, -R0.x);
  R2.yz = _temp_vec.yz;

  /* Slot 18: 0x00000000 0x056308BF 0x97B6506D 0x5F31E84C */
    SLT(_temp_vec,xyzw, R9.zw, -v4.wyzw);
  RCP(oT0,xyz, R5.x);
  RCP(R1,w, R5.x);
  R3.xyzw = _temp_vec.xyzw;

  /* Slot 19: 0x00000000 0x00483613 0xA8467CAE 0xF8B03800 */
    MUL(_temp_r12,zw, v11.xyxw, c[65].xzxw);
  MUL(R11,x, v11.xyxw, c[65].xzxw);
  oPos.zw = _temp_r12.zw;

  /* Slot 20: 0x00000000 0x02F42308 0x0B575B7C 0x6DAB0800 */
    DP4(_temp_vec,xyw, -v1.xxzx, -c[161].zzzw);
  MOV(R1,xzw, v1.wyw);
  R10.xyw = _temp_vec.xyw;

  /* Slot 21: 0x00000000 0x00B0C65B 0x5F376D6C 0x6A000800 */
    DP3(R0,xz, c[134].yyzw, -R11.zyzw);

  /* Slot 22: 0x00000000 0x0C71E35B 0xAFC850EE 0xA6073850 */
    ADD(oT1,zw, -c[143].yyzw, v1.x);
  ADD(_temp_vec,yz, -c[143].yyzw, v1.x);
  LOG(R1,yzw, v1.x);
  R0.yz = _temp_vec.yz;

  /* Slot 23: 0x00000000 0x060437DA 0xB86E5364 0xF0B4C804 */
    RCC(_temp_r12,xy, c[33].w);
  RCC(R11,y, c[33].w);
  oPos.xy = _temp_r12.xy;

  /* Slot 24: 0x00000000 0x0815510B 0x05F60C5A 0xB0390802 */
    RSQ(R3,xw, -c[A0+170].x);

  /* Slot 25: 0x00000000 0x028E051B 0x265C182C 0x618D0800 */
    MAD(_temp_vec,w, -R2, -c[112].xzwz, v2.xxzw);
  MOV(R1,xyw, v2.xxzw);
  R8.w = _temp_vec.w;

  /* Slot 26: 0x00000000 0x05AB201A 0x8AAEAC78 0x106E0800 */
    ARL(_temp_addr, v0.xyz);
  RCP(R1,xyz, -R0.x);
  A0 = _temp_addr;

  /* Slot 27: 0x00000000 0x0181061B 0x3D3268E6 0x5690C840 */
    SGE(oB1,xy, c[8], R3.zyzy);
  SGE(R9,yz, c[8], R3.zyzy);

  /* Slot 28: 0x00000000 0x008DCD13 0x4B47906F 0x33A09848 */
    MAD(oT0,xw, -v6.xyxw, -v6.zzxw, c[110]);
  MAD(R10,zw, -v6.xyxw, -v6.zzxw, c[110]);

  /* Slot 29: 0x00000000 0x0805651B 0x6EF0087C 0xD0BB0800 */
    RSQ(R11,xzw, R3.x);

  /* Slot 30: 0x00000000 0x0EC54B8A 0x8656B07D 0xD92C0800 */
    DPH(_temp_vec,xw, -R8.zxz, -v5.xzzw);
  LIT(R1,xy, R7.xyw);
  R2.xw = _temp_vec.xw;

  /* Slot 31: 0x00000000 0x0413D5D0 0xAA362C2C 0xA06B0800 */
    RCP(R6,xzw, -v10.x);

  /* Slot 32: 0x00000000 0x01AD109C 0xCA67126C 0x20800800 */
    ARL(A0, v8.zywx);

  /* Slot 33: 0x00000000 0x0457C11B 0x98369BAE 0x110BD81C */
    MUL(_temp_vec,w, -v0, c[190]);
  RCP(oD0,xyw, R8.w);
  RCP(R1,xzw, R8.w);
  R0.w = _temp_vec.w;

  /* Slot 34: 0x00000000 0x01ACFC5B 0x26571836 0xA0500800 */
    ARL(A0, R2.yyzw);

  /* Slot 35: 0x00000000 0x090BCF0B 0x5C51705D 0x2C530800 */
    DST(_temp_vec,xy, -c[94].xxzw, v7.xzzx);
  RSQ(R1,zw, v7.x);
  R5.xy = _temp_vec.xy;

  /* Slot 36: 0x00000000 0x0C73FB18 0xB8163769 0xFD080800 */
    ADD(_temp_vec,xyw, -v13.xyzx, -c[159].w);
  LOG(R1,x, -c[159].w);
  R0.xyw = _temp_vec.xyw;

  /* Slot 37: 0x00000000 0x0C099F19 0x9C3C136D 0xD0BE0800 */
    LOG(R11,xyz, R7.w);

  /* Slot 38: 0x00000000 0x0185420A 0x8FB27456 0x1D900802 */
    SGE(R9,xyw, c[A0+42].xxz, -v1.wyzy);

  /* Slot 39: 0x00000000 0x0C91D03B 0x8436B86E 0x73520800 */
    MAD(_temp_vec,zw, R8.xwzw, c[142], c[142].x);
  LOG(R1,z, c[142].x);
  R5.zw = _temp_vec.zw;

  /* Slot 40: 0x00000000 0x080B091F 0x5C5C0C6C 0xE096C864 */
    RSQ(oT3,xy, -v4.x);
  RSQ(R9,yz, -v4.x);

  /* Slot 41: 0x00000000 0x0C24A31B 0x34B63C66 0x23A40800 */
    MOV(_temp_vec,zw, -R3);
  LOG(R1,y, -v1.x);
  R10.zw = _temp_vec.zw;

  /* Slot 42: 0x00000000 0x00D405AF 0x94329865 0x5980F802 */
    DPH(_temp_r12,xyzw, -R9.zzw, c[A0+160].xyzy);
  DPH(R8,xw, -R9.zzw, c[A0+160].xyzy);
  oPos.xyzw = _temp_r12.xyzw;

  /* Slot 43: 0x00000000 0x018CFE1B 0x9FD7106D 0xACA0485A */
    SGE(oT2,y, c[A0+103], -v15.wzzw);
  SGE(R10,xy, c[A0+103], -v15.wzzw);

  /* Slot 44: 0x00000000 0x0172321A 0x36D4106E 0x24900802 */
    SLT(R9,y, R3.xyz, -v9.yz);

  /* Slot 45: 0x00000000 0x01A8269B 0xA8776F59 0x20200800 */
    ARL(A0, v3.zyzw);

  /* Slot 46: 0x00000000 0x0B05141A 0x7A279C6C 0x38917820 */
    DST(oD1,yzw, v10.xyz, -c[40].xyxw);
  DST(_temp_vec,x, v10.xyz, -c[40].xyxw);
  EXP(R1,w, -c[40].x);
  R9.x = _temp_vec.x;

  /* Slot 47: 0x00000000 0x03336417 0xA6B73065 0xF7360800 */
    MIN(_temp_vec,yzw, R10.xyyw, -v2.yyzw);
  MOV(R1,yz, c[155].xyzy);
  R3.yzw = _temp_vec.yzw;

  /* Slot 48: 0x00000000 0x0720063D 0x1E475C41 0xF71B4844 */
    RCC(oB1,y, -c[0].x);
  RCC(R1,xzw, -c[0].x);

  /* Slot 49: 0x00000000 0x040F790A 0x3C17332E 0xE0BC184E */
    RCP(oT0,w, v12.w);
  RCP(R11,xy, v12.w);

  /* Slot 50: 0x00000000 0x0E131B1B 0x47357876 0x20130802 */
    LIT(R1,zw, v13.xywy);

  /* Slot 51: 0x00000000 0x070D4207 0x1EAED86C 0xA9930800 */
    DST(_temp_vec,xw, c[106].xxyw, -c[106].yyyw);
  RCC(R1,zw, v1.x);
  R9.xw = _temp_vec.xw;

  /* Slot 52: 0x00000000 0x0466481B 0x483F5F9D 0x32A19836 */
    ADD(_temp_vec,z, v4, -c[A0+50].w);
  RCP(oPts,xw, -c[A0+50].w);
  RCP(R1,w, -c[A0+50].w);
  R10.z = _temp_vec.z;

  /* Slot 53: 0x00000000 0x0CB7E433 0x9FB46E60 0x970E0800 */
    DP3(_temp_vec,yzw, c[191].xwxw, -R3.wyz);
  LOG(R1,xyz, -R2.z);
  R0.yzw = _temp_vec.yzw;

  /* Slot 54: 0x00000000 0x0063B138 0x5BF62C6C 0x3F500802 */
    ADD(R5,xyzw, -v8.xwzx, -c[A0+29]);

  /* Slot 55: 0x00000000 0x0B0FDF14 0x7C1F9E7F 0x35BA0800 */
    DST(_temp_vec,yw, -c[126].xyyx, c[126].xxw);
  EXP(R1,xz, -c[126].z);
  R11.yw = _temp_vec.yw;

  /* Slot 56: 0x00000000 0x00EAF19B 0x8B35146D 0xEC900800 */
    DP4(R9,xy, -v8.zyzw, -v8.zyz);

  /* Slot 57: 0x00000000 0x01494129 0xCA3E3B41 0xAE200800 */
    MAX(R2,xyz, -v0.xzzy, -c[74].xyw);

  /* Slot 58: 0x00000000 0x0190D3BB 0x64574C62 0x7A10183A */
    SGE(oB0,w, -R6.zwzw, R10.xzzw);
  SGE(R1,xz, -R6.zwzw, R10.xzzw);

  /* Slot 59: 0x00000000 0x02A22A2A 0xAF32714C 0xA9640802 */
    DP3(_temp_vec,xw, c[A0+17].xz, -v5.zyzy);
  MOV(R1,y, v5.yyxw);
  R6.xw = _temp_vec.xw;

  /* Slot 60: 0x00000000 0x01077F18 0x1C370C2C 0x58201832 */
    DST(oPts,w, -c[A0+59].xyzx, R8);
  DST(R2,x, -c[A0+59].xyzx, R8);

  /* Slot 61: 0x00000000 0x0A417513 0x5E30FC2F 0x1CA7482E */
    MUL(_temp_vec,xy, -c[A0+11].xyxw, -c[A0+11].xyzx);
  EXP(oFog,x, -R12.x);
  EXP(R1,yzw, -R12.x);
  R10.xy = _temp_vec.xy;

  /* Slot 62: 0x00000000 0x062EB213 0x2E562F5C 0xFFA50800 */
    MOV(_temp_vec,xyzw, c[117].xyxw);
  RCC(R1,yw, -c[117].w);
  R10.xyzw = _temp_vec.xyzw;

  /* Slot 63: 0x00000000 0x0201E58B 0x286F9069 0x20348804 */
    MOV(_temp_r12,x, v2.xyz);
  MOV(R3,y, v2.xyz);
  oPos.x = _temp_r12.x;

  /* Slot 64: 0x00000000 0x061256DB 0x46377EFE 0x30330800 */
    RCC(R3,zw, -c[146].z);

  /* Slot 65: 0x00000000 0x0F2AE693 0x2E373D26 0x6E2F0800 */
    MIN(_temp_vec,xyz, c[87].zyxw, -c[87]);
  LIT(R1,xyzw, -v3.yxzy);
  R2.xyz = _temp_vec.xyz;

  /* Slot 66: 0x00000000 0x01133529 0x14C4AA6C 0xBE300802 */
    DST(R3,xyz, -R1.xzzy, R5.yzxz);

  /* Slot 67: 0x00000000 0x02D1444C 0xC8543C6E 0xA3230802 */
    DPH(_temp_vec,zw, v2.yxwx, c[A0+138].xz);
  MOV(R1,zw, -v2);
  R2.zw = _temp_vec.zw;

  /* Slot 68: 0x00000000 0x01304B59 0x7B3E905E 0x63A0C828 */
    MIN(oFog,xy, -v5.yyzy, -v5.zyw);
  MIN(R10,zw, -v5.yyzy, -v5.zyw);

  /* Slot 69: 0x00000000 0x0A04EE5B 0x46B6CB6F 0x10880800 */
    EXP(R8,x, R12.w);

  /* Slot 70: 0x00000000 0x0122845C 0x8836F97E 0x19300800 */
    MIN(R3,xw, v2.yywx, c[20]);

  /* Slot 71: 0x00000000 0x045314F9 0xC432D32D 0x6226C848 */
    MUL(oT0,xy, R12.wwzy, v10.xyzy);
  MUL(_temp_vec,z, R12.wwzy, v10.xyzy);
  RCP(R1,yz, v10.w);
  R2.z = _temp_vec.z;

  /* Slot 72: 0x00000000 0x0ED6410B 0xA6363046 0x31080802 */
    DPH(_temp_vec,w, -R10.xxzw, -v0);
  LIT(R1,x, c[A0+178].xyxy);
  R0.w = _temp_vec.w;

  /* Slot 73: 0x00000000 0x0132D10F 0xCCB774A8 0x69200802 */
    MIN(R2,xw, -c[A0+150].xxw, v8.yyzw);

  /* Slot 74: 0x00000000 0x0107571B 0xCC1733AE 0x1D200800 */
    DST(R2,xyw, -c[58], v11.xxzw);

  /* Slot 75: 0x00000000 0x064A025B 0x46B6D86F 0x33610800 */
    MUL(_temp_vec,zw, R4.yyzw, -c[80].yyzw);
  RCC(R1,w, c[80].x);
  R6.zw = _temp_vec.zw;

  /* Slot 76: 0x00000000 0x0CB5C61A 0xC836CF6C 0xBD1B0800 */
    LOG(R1,xzw, -c[174].w);

  /* Slot 77: 0x00000000 0x0412A41A 0x1A5AFF4F 0x20120800 */
    RCP(R1,z, -v2.w);

  /* Slot 78: 0x00000000 0x00B0A5DC 0x16FD9BAC 0xA7600802 */
    DP3(R6,yzw, -R1.wywx, -c[A0+133].ywwz);

  /* Slot 79: 0x00000000 0x0F4A4F2B 0x8C1F307D 0x79733836 */
    MAX(_temp_vec,xw, -c[A0+82].xzzw, v7.xxw);
  LIT(oPts,zw, c[A0+82].xyw);
  LIT(R1,zw, c[A0+82].xyw);
  R7.xw = _temp_vec.xw;

  /* Slot 80: 0x00000000 0x0062BC32 0xC43F5025 0x3F300800 */
    ADD(R3,xyzw, R12.xwxz, c[21].xxzy);

  /* Slot 81: 0x00000000 0x0B6829F8 0x4C3988AD 0x68510800 */
    SLT(_temp_vec,x, -c[65].wwzx, R12.xywx);
  EXP(R1,w, v4.x);
  R5.x = _temp_vec.x;

  /* Slot 82: 0x00000000 0x004BDD1B 0x056F90CE 0x19400802 */
    MUL(R4,xw, -R0, v14.zwyw);

  /* Slot 83: 0x00000000 0x016C1B38 0x49F0CC6C 0x2A000800 */
    SLT(R0,xz, -v13.xwzx, R6.wwzx);

  /* Slot 84: 0x00000000 0x0603233B 0x7D36116C 0xB06B0800 */
    RCC(R6,xzw, c[25].y);

  /* Slot 85: 0x00000000 0x0EA2D01A 0x741F2864 0x9A1DB862 */
    DP3(oT3,xzw, R7.xyz, R9.xxw);
  LIT(R1,xyw, R2.xyzy);

  /* Slot 86: 0x00000000 0x06624413 0x0A69936D 0xA23C0802 */
    ADD(_temp_vec,z, v2.xyxw, v2.w);
  RCC(R1,xy, v2.w);
  R3.z = _temp_vec.z;

  /* Slot 87: 0x00000000 0x0547A74B 0xA836686E 0xA792881A */
    MAX(oD0,x, -v3.yxzw, R3);
  MAX(_temp_vec,yzw, -v3.yxzw, R3);
  RCP(R1,z, v3.x);
  R9.yzw = _temp_vec.yzw;

  /* Slot 88: 0x00000000 0x07B3509B 0xCE20086D 0x30940800 */
    ARL(_temp_addr, c[154].zyzw);
  RCC(R1,y, c[154].x);
  A0 = _temp_addr;

  /* Slot 89: 0x00000000 0x0C278E0B 0x7A77727E 0x1C2A0800 */
    MOV(_temp_vec,xy, v7.xxzw);
  LOG(R1,xz, R8.z);
  R2.xy = _temp_vec.xy;

  /* Slot 90: 0x00000000 0x0176FA31 0x9C238C2D 0xDE700800 */
    SLT(R7,xyz, c[183].xwxy, R12.xyxy);

  /* Slot 91: 0x00000000 0x09AF201B 0x65B0D0E9 0x30680800 */
    ARL(_temp_addr, R6);
  RSQ(R1,x, c[121].x);
  A0 = _temp_addr;

  /* Slot 92: 0x00000000 0x0095088B 0xB8161C22 0xE2000800 */
    MAD(R0,z, v4.zxzw, c[168].xxzw, -v4.xxzx);

  /* Slot 93: 0x00000000 0x02F0E02B 0x8F90542A 0xB346C82A */
    DP4(oFog,xy, c[A0+135].xzzw, -v0.wxzx);
  DP4(_temp_vec,zw, c[A0+135].xzzw, -v0.wxzx);
  MOV(R1,yz, -c[A0+135].xxz);
  R4.zw = _temp_vec.zw;

  /* Slot 94: 0x00000000 0x04249CFB 0xCE157F69 0x39920800 */
    MOV(_temp_vec,xw, c[36].wwzw);
  RCP(R1,z, -c[36].w);
  R9.xw = _temp_vec.xw;

  /* Slot 95: 0x00000000 0x008ED01B 0x663F6D06 0x9B30D848 */
    MAD(oT0,xyw, R6, -R11.xyw, -R10.yxxy);
  MAD(R3,xzw, R6, -R11.xyw, -R10.yxxy);

  /* Slot 96: 0x00000000 0x0721D217 0xB64E7F5D 0x2F0E0800 */
    MIN(_temp_vec,xyzw, R11.xyyw, -c[14].xzyw);
  RCC(R1,xyz, -v9.w);
  R0.xyzw = _temp_vec.xyzw;

  /* Slot 97: 0x00000000 0x006F9AD8 0x5A347469 0xB8409858 */
    ADD(oT2,xw, v13.wyzx, -c[124].xyz);
  ADD(R4,x, v13.wyzx, -c[124].xyz);

  /* Slot 98: 0x00000000 0x04371319 0xC436146E 0x676D0800 */
    MOV(_temp_vec,yzw, -R12.xyzy);
  RCP(R1,xyw, -v9.x);
  R6.yzw = _temp_vec.yzw;

  /* Slot 99: 0x00000000 0x00CBFF53 0x3DB6BB6A 0x19B00800 */
    DPH(R11,xw, -c[95].yyxw, c[95].wyzw);

  /* Slot 100: 0x00000000 0x00F5D91B 0x28BE086E 0xA2000802 */
    DP4(R0,z, -v12, R0.yyw);

  /* Slot 101: 0x00000000 0x01051F01 0x6FB23824 0x1D900802 */
    DST(R9,xyw, -c[A0+40].xxxy, -c[A0+40].wyzy);

  /* Slot 102: 0x00000000 0x0EC75DBB 0xBA357C9D 0x690FA854 */
    DPH(_temp_vec,xw, -v14.zwzw, -c[58].xyz);
  LIT(oT1,xz, -v14.xzyw);
  LIT(R1,xyzw, -v14.xzyw);
  R0.xw = _temp_vec.xw;

  /* Slot 103: 0x00000000 0x00A2FB1A 0x7C36CC7F 0x28200800 */
    DP3(R2,x, -c[23].xyz, R6);

  /* Slot 104: 0x00000000 0x018FB91B 0x7A316C6D 0x79500800 */
    SGE(R5,xw, -v12, -R11.xyzx);

  /* Slot 105: 0x00000000 0x0D067D9B 0x752F18AC 0xDDAA0800 */
    DST(_temp_vec,xyw, -R7.zyzw, c[51].zyyw);
  LOG(R1,xz, R3.x);
  R10.xyw = _temp_vec.xyw;

  /* Slot 106: 0x00000000 0x0313101C 0x5CB41C52 0x2E5C0800 */
    DST(_temp_vec,xyz, c[152].xywx, c[152].yyz);
  MOV(R1,xy, -v8.xyyx);
  R5.xyz = _temp_vec.xyz;

  /* Slot 107: 0x00000000 0x0A863177 0x2CBE506E 0x3A4A0800 */
    MAD(_temp_vec,xz, -c[49].ywyw, v8.yyw, c[49].x);
  EXP(R1,xz, c[49].x);
  R4.xz = _temp_vec.xz;

  /* Slot 108: 0x00000000 0x0380E318 0x07360D65 0x740B0800 */
    SGE(_temp_vec,y, -R0.xyzx, -R0.zyzw);
  MOV(R1,xzw, -c[7].yyzy);
  R0.y = _temp_vec.y;

  /* Slot 109: 0x00000000 0x00EC8219 0xC83F3C6F 0x15400800 */
    DP4(R4,yw, v1.xyzy, c[100].xyw);

  /* Slot 110: 0x00000000 0x0086B61B 0x9A2D2FF6 0x34400802 */
    MAD(R4,y, v11, -R9.xyyz, -c[A0+53].wwwy);

  /* Slot 111: 0x00000000 0x02532636 0x39487468 0x1D1BA840 */
    MUL(oB1,xz, v3.xwyz, v3.zzyx);
  MOV(R1,xzw, -R0.xyz);

  /* Slot 112: 0x00000000 0x0186949B 0x5C501C6D 0x57200800 */
    SGE(R2,yzw, c[52].zyzw, c[52].xzzx);

  /* Slot 113: 0x00000000 0x0F2F6F1B 0x889358EE 0xA9844820 */
    MIN(oD1,y, -v7, c[123].yxzy);
  MIN(_temp_vec,xw, -v7, c[123].yxzy);
  LIT(R1,y, v7.xwzw);
  R8.xw = _temp_vec.xw;

  /* Slot 114: 0x00000000 0x0026CDFF 0x2C16D42D 0x1CB00800 */
    MOV(R11,xy, -c[54].w);

  /* Slot 115: 0x00000000 0x00526D0F 0xB616BB6F 0x1B600802 */
    MUL(R6,xzw, -R11.xxw, -c[A0+147].xxzw);

  /* Slot 116: 0x00000000 0x028E9E13 0x46B6CC7D 0x26B30800 */
    MAD(_temp_vec,yz, R4.xyxw, -R6.yyzw, -v15.xyw);
  MOV(R1,zw, -v15.xyw);
  R11.yz = _temp_vec.yz;

  /* Slot 117: 0x00000000 0x0146231B 0xB4171279 0x95800802 */
    MAX(R8,yw, -R11, v1.xxzw);

  /* Slot 118: 0x00000000 0x00E4E10A 0x9E3ECF4C 0x6250A82A */
    DP4(oFog,xy, -c[A0+39].xxz, -R6.xyw);
  DP4(R5,z, -c[A0+39].xxz, -R6.xyw);

  /* Slot 119: 0x00000000 0x00F30B57 0x16B77C60 0xB760A860 */
    DP4(oT3,xz, -R1.yyyw, -c[152].yyzw);
  DP4(R6,yzw, -R1.yyyw, -c[152].yyzw);

  /* Slot 120: 0x00000000 0x0176F213 0x9736CC7D 0x7D300802 */
    SLT(R3,xyw, R9.xyxw, -R6.zyzw);

  /* Slot 121: 0x00000000 0x01436EC7 0xA66830AE 0xB4100800 */
    MAX(R1,y, R10.wxyw, -v7.xwyx);

  /* Slot 122: 0x00000000 0x0D09839B 0x6834EB2D 0x6C840800 */
    DST(_temp_vec,xy, -v1.zyzw, R7.xyz);
  LOG(R1,y, v1.w);
  R8.xy = _temp_vec.xy;

  /* Slot 123: 0x00000000 0x00A0409B 0x9D356E6C 0x3B700800 */
    DP3(R7,xzw, c[2].zyzw, R11.zyz);

  /* Slot 124: 0x00000000 0x0035153B 0x5437888D 0x9C501858 */
    MOV(oT2,w, -R5.xwzw);
  MOV(R5,xy, -R5.xwzw);

  /* Slot 125: 0x00000000 0x008A7213 0x2E37186C 0xF3000802 */
    MAD(R0,zw, c[A0+83].xyxw, -c[A0+83], c[A0+83]);

  /* Slot 126: 0x00000000 0x020DEA2B 0x2D162C6F 0x20430800 */
    MOV(R4,zw, -v5);

  /* Slot 127: 0x00000000 0x0422EAD7 0x4A56F99C 0xDB1A0800 */
    RCP(R1,xz, R3.y);

  /* Slot 128: 0x00000000 0x00E543F9 0x14D2946A 0x6BA00800 */
    DP4(R10,xzw, -R1.wwzy, v1.yzzy);

  /* Slot 129: 0x00000000 0x0A22180B 0x54B67161 0x2A76382E */
    MOV(_temp_vec,xz, R5.xxzw);
  EXP(oFog,xy, v12.y);
  EXP(R1,yz, v12.y);
  R7.xz = _temp_vec.xz;

  /* Slot 130: 0x00000000 0x0E724989 0x9A356C46 0x78B67858 */
    ADD(oT2,yzw, -v4.zxzy, -c[146].xyxy);
  ADD(_temp_vec,x, -v4.zxzy, -c[146].xyxy);
  LIT(R1,yz, -c[146].xyxy);
  R11.x = _temp_vec.x;

  /* Slot 131: 0x00000000 0x0125561D 0xCC3A306F 0x1D300800 */
    MIN(R3,xyw, c[42].xywy, v11.xywy);

  /* Slot 132: 0x00000000 0x0180AC92 0x6831286A 0x9940D840 */
    SGE(oB1,xyw, v6.zyxz, R9.xyzx);
  SGE(R4,xw, v6.zyxz, R9.xyzx);

  /* Slot 133: 0x00000000 0x09005159 0x5A769968 0x278D0802 */
    DST(_temp_vec,yzw, -v8.yyzy, -c[A0+2].xwzw);
  RSQ(R1,xyw, v8.y);
  R8.yzw = _temp_vec.yzw;

  /* Slot 134: 0x00000000 0x01969FE7 0x3CAE2E8E 0x1F500802 */
    SGE(R5,xyzw, -c[A0+180].wzyw, R1.yyyw);

  /* Slot 135: 0x00000000 0x00EC001B 0x0836186C 0x1000F801 */
    DP4(oPos,xyzw, v0, c[96]);

  oPos.xy = roundScreenCoords(oPos.xy);
  oPos.w = clampAwayZeroInf(oPos.w);
  vec4 vtxPos = oPos;
  oPos.xy = (2.0f * oPos.xy - surfaceSize) / surfaceSize;
  oPos.z = oPos.z / clipRange.y;
  oPos.xyz *= oPos.w;
  oPts.x = 1.000000 * 1;
  float fogDistance = oFog.x;
  float fogFactor = fogParam.x + exp2(fogDistance * fogParam.y * 16.0);
  fogFactor -= 1.5;
  if (isinf(fogDistance)) {
    oFog = vec4(1.000000);
  } else {
    oFog = clamp(NaNToValue(vec4(fogFactor), 1.000000), -FLOAT_MAX, FLOAT_MAX);
  }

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
