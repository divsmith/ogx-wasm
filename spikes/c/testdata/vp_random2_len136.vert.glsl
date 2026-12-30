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
  /* Slot 0: 0x00000000 0x00622E19 0x48B71868 0x54000800 */
    ADD(R0,y, v7.xyzy, R1.xyz);

  /* Slot 1: 0x00000000 0x0124ED17 0x0436B8EA 0x1A703800 */
    MIN(_temp_r12,zw, -R0.xyyw, c[39]);
  MIN(R7,xz, -R0.xyyw, c[39]);
  oPos.zw = _temp_r12.zw;

  /* Slot 2: 0x00000000 0x0F441A9B 0x6B32AC27 0x23120802 */
    LIT(R1,z, -v13.xxzy);

  /* Slot 3: 0x00000000 0x01A73914 0x0C1C1761 0xB0A00802 */
    ARL(A0, -c[A0+57].xyyx);

  /* Slot 4: 0x00000000 0x00C08D38 0x4636526D 0x73200802 */
    DPH(R2,zw, -R4.xwzx, -v6);

  /* Slot 5: 0x00000000 0x0083021D 0x3EC089B1 0x6BB00800 */
    MAD(R11,xzw, c[24].xywy, -R4.yzx, v1.yzwx);

  /* Slot 6: 0x00000000 0x00F050BB 0x9891194D 0xA1200800 */
    DP4(R2,w, v8.zwzw, c[130].yxzx);

  /* Slot 7: 0x00000000 0x0A219C0B 0x1936D8AA 0x11670800 */
    MOV(_temp_vec,w, v14.xxzw);
  EXP(R1,yzw, R8.x);
  R6.w = _temp_vec.w;

  /* Slot 8: 0x00000000 0x0E04F7A3 0x7B26484C 0xF0BD0800 */
    LIT(R11,xyw, c[39].xyxw);

  /* Slot 9: 0x00000000 0x0B228F2B 0x4E524F60 0x75920802 */
    MIN(_temp_vec,yw, -c[A0+20].xzzw, -R2.xzzy);
  EXP(R1,z, -c[A0+20].w);
  R9.yw = _temp_vec.yw;

  /* Slot 10: 0x00000000 0x062549DA 0x1A56FF20 0x79870800 */
    MOV(_temp_vec,xw, -v4.wyz);
  RCC(R1,yzw, -c[42].w);
  R8.xw = _temp_vec.xw;

  /* Slot 11: 0x00000000 0x05A3191D 0xAF36B89E 0xF0580800 */
    ARL(_temp_addr, -c[24].xywy);
  RCP(R1,x, c[24].x);
  A0 = _temp_addr;

  /* Slot 12: 0x00000000 0x0111901A 0xB4BE5062 0xD2400800 */
    DST(R4,z, R11.xyz, v8.yyw);

  /* Slot 13: 0x00000000 0x03563A0A 0x39B4EC8A 0x27B10800 */
    MAX(_temp_vec,yzw, v13.xxz, R7.wyz);
  MOV(R1,w, -v13.xzxz);
  R11.yzw = _temp_vec.yzw;

  /* Slot 14: 0x00000000 0x0126F12A 0x97B7906B 0x2840C82A */
    MIN(oFog,xy, -R9.xz, -v8.wyzw);
  MIN(R4,x, -R9.xz, -v8.wyzw);

  /* Slot 15: 0x00000000 0x0EA80918 0x3F364864 0xFA48E840 */
    DP3(oB1,xyz, -c[64].xyzx, -R2.zyzw);
  DP3(_temp_vec,xz, -c[64].xyzx, -R2.zyzw);
  LIT(R1,x, c[64].xyzy);
  R4.xz = _temp_vec.xz;

  /* Slot 16: 0x00000000 0x086515DB 0x2E36906E 0x6F290802 */
    ADD(_temp_vec,xyzw, -c[A0+40].wyzw, v10.x);
  RSQ(R1,xw, v10.x);
  R2.xyzw = _temp_vec.xyzw;

  /* Slot 17: 0x00000000 0x0106B01F 0x2FD6546A 0xDA100800 */
    DST(R1,xz, c[53].xyw, -v8.wzzw);

  /* Slot 18: 0x00000000 0x00814433 0x0826D858 0xA1A00802 */
    MAD(R10,w, v2.xwxw, c[A0+10].xyxw, v2.xyyz);

  /* Slot 19: 0x00000000 0x008CFD1C 0x2E11517E 0x59200800 */
    MAD(R2,xw, -c[103].xywx, -v14.xxzx, R9.yyw);

  /* Slot 20: 0x00000000 0x00F0692F 0xAA36AC1C 0x66200802 */
    DP4(R2,yz, -v4.xzw, -R5);

  /* Slot 21: 0x00000000 0x010BB019 0x8C72A9AE 0xA6B08822 */
    DST(oD1,x, c[A0+93].xyzy, R5.xwzy);
  DST(R11,yz, c[A0+93].xyzy, R5.xwzy);

  /* Slot 22: 0x00000000 0x0693F006 0x153F0FAC 0xEE050800 */
    MAD(_temp_vec,xyz, R1.xxyz, R8.zyw, -v8.w);
  RCC(R1,yw, -v8.w);
  R0.xyz = _temp_vec.xyz;

  /* Slot 23: 0x00000000 0x00F2D719 0x36640D6D 0xBD501830 */
    DP4(oPts,w, -R3.xyzy, -R0.xwxz);
  DP4(R5,xyw, -R3.xyzy, -R0.xwxz);

  /* Slot 24: 0x00000000 0x01AF9710 0x2F34D84E 0xA0000800 */
    ARL(A0, -c[124].xyx);

  /* Slot 25: 0x00000000 0x0032683A 0x8C3ECFE6 0x14507828 */
    MOV(oFog,xyz, c[147].xwz);
  MOV(R5,y, c[147].xwz);

  /* Slot 26: 0x00000000 0x04251B3B 0xBA57562D 0x6D590800 */
    MOV(_temp_vec,xyw, -v13.xwzw);
  RCP(R1,xw, -v13.z);
  R5.xyw = _temp_vec.xyw;

  /* Slot 27: 0x00000000 0x00B249D4 0xAC3753A1 0xB4308860 */
    DP3(oT3,x, -c[146].wyyx, v4);
  DP3(R3,y, -c[146].wyyx, v4);

  /* Slot 28: 0x00000000 0x08C98013 0x9FB88F5D 0x32040800 */
    DPH(_temp_vec,z, c[76].xyxw, -R4.wywx);
  RSQ(R1,y, -c[76].w);
  R0.z = _temp_vec.z;

  /* Slot 29: 0x00000000 0x0A44081B 0xBD2F14E6 0xF1950800 */
    MUL(_temp_vec,w, c[32], v4.zyyw);
  EXP(R1,yw, -c[32].x);
  R9.w = _temp_vec.w;

  /* Slot 30: 0x00000000 0x00C8361B 0xB7395C6D 0xD1B00800 */
    DPH(R11,w, R11, -c[65].zywx);

  /* Slot 31: 0x00000000 0x018EBF27 0xC85675AC 0x32800800 */
    SGE(R8,z, -v15.xzyw, v15.xzzw);

  /* Slot 32: 0x00000000 0x0210C62B 0x0836E92D 0x7078685E */
    MOV(oT2,yz, c[A0+134].yxzw);
  MOV(R7,x, c[A0+134].yxzw);

  /* Slot 33: 0x00000000 0x09A989F7 0x04340860 0x70060800 */
    ARL(_temp_addr, -R0.wwyw);
  RSQ(R1,yz, c[76].x);
  A0 = _temp_addr;

  /* Slot 34: 0x00000000 0x07954E9A 0x3830536A 0x173C0800 */
    SGE(_temp_vec,yzw, v7.zyz, v7.xyzx);
  RCC(R1,xy, R8.w);
  R3.yzw = _temp_vec.yzw;

  /* Slot 35: 0x00000000 0x0AA252DB 0x7C375062 0x72660802 */
    DP3(_temp_vec,z, c[A0+18].wyzw, v9);
  EXP(R1,yz, c[A0+18].x);
  R6.z = _temp_vec.z;

  /* Slot 36: 0x00000000 0x05259D0B 0xB83A52DC 0x73870802 */
    MIN(_temp_vec,zw, -v14.xxzw, v14.xywy);
  RCP(R1,yzw, c[A0+44].z);
  R8.zw = _temp_vec.zw;

  /* Slot 37: 0x00000000 0x0AD24227 0x0950686C 0x5B89E81C */
    DPH(_temp_vec,xzw, v1.xzyw, R3.zzzx);
  EXP(oD0,xyz, R1.x);
  EXP(R1,xw, R1.x);
  R8.xzw = _temp_vec.xzw;

  /* Slot 38: 0x00000000 0x006F684A 0x5B2F38A2 0xF2A00800 */
    ADD(R10,z, v4.yxz, c[123].xzzx);

  /* Slot 39: 0x00000000 0x00CA1303 0xBE370CA8 0x64600800 */
    DPH(R6,y, -c[80].xxxw, -R8);

  /* Slot 40: 0x00000000 0x0196131A 0x043C6C69 0x37500800 */
    SGE(R5,yzw, -R0.xyz, R3.xywz);

  /* Slot 41: 0x00000000 0x0068D35F 0xA4DE985D 0x6C300800 */
    ADD(R3,xy, -R10.yyw, v9.xyyw);

  /* Slot 42: 0x00000000 0x0714B13B 0x89C238D2 0x13030802 */
    DST(_temp_vec,zw, -v8.xwzw, c[A0+165].wzxy);
  RCC(R1,zw, R8.x);
  R0.zw = _temp_vec.zw;

  /* Slot 43: 0x00000000 0x0176D50F 0x5C3EEF2D 0x5DB0B830 */
    SLT(oPts,xzw, -c[182].xxw, R7.xyw);
  SLT(R11,xyw, -c[182].xxw, R7.xyw);

  /* Slot 44: 0x00000000 0x01500217 0x360EF31C 0x73B0A828 */
    MAX(oFog,xy, R3.xyyw, -v1.xxyw);
  MAX(R11,zw, R3.xyyw, -v1.xxyw);

  /* Slot 45: 0x00000000 0x0B6C1517 0x7B313467 0x2169B830 */
    SLT(oPts,xzw, -v10.xyyw, -v10.zyzx);
  SLT(_temp_vec,w, -v10.xyyw, -v10.zyzx);
  EXP(R1,xw, -v10.x);
  R6.w = _temp_vec.w;

  /* Slot 46: 0x00000000 0x0CA4748F 0x3456306F 0x2B5D0800 */
    DP3(_temp_vec,xzw, R3.zxw, v10.xzzw);
  LOG(R1,xyw, v10.x);
  R5.xzw = _temp_vec.xzw;

  /* Slot 47: 0x00000000 0x0AEC233F 0xCD161455 0xB7750800 */
    DP4(_temp_vec,yzw, -c[97].xw, v1.zxzw);
  EXP(R1,yw, -c[97].x);
  R7.yzw = _temp_vec.yzw;

  /* Slot 48: 0x00000000 0x01611619 0xAA369A25 0xAC900800 */
    SLT(R9,xy, v11.xyzy, -c[8]);

  /* Slot 49: 0x00000000 0x0CC89C1B 0x6E267E6D 0x9D610800 */
    DPH(_temp_vec,xyw, c[68], -c[68].xyxw);
  LOG(R1,w, -R6.z);
  R6.xyw = _temp_vec.xyw;

  /* Slot 50: 0x00000000 0x0E919E99 0x0E365C6F 0x36ABC856 */
    MAD(_temp_vec,yz, c[A0+140].zyzy, -c[A0+140], -c[A0+140]);
  LIT(oT1,xy, -c[A0+140]);
  LIT(R1,xzw, -c[A0+140]);
  R10.yz = _temp_vec.yz;

  /* Slot 51: 0x00000000 0x0C52365B 0x2927356D 0x55280800 */
    MUL(_temp_vec,yw, v11.yyzw, v11.zyxw);
  LOG(R1,x, -R5.y);
  R2.yw = _temp_vec.yw;

  /* Slot 52: 0x00000000 0x0F83DC19 0x4436BCEC 0xA72C283C */
    SGE(_temp_vec,yzw, R4.xyzy, c[30]);
  LIT(oB0,z, -v14.xwzw);
  LIT(R1,xy, -v14.xwzw);
  R2.yzw = _temp_vec.yzw;

  /* Slot 53: 0x00000000 0x0AF79B0E 0x1A6E7400 0x28010800 */
    DP4(_temp_vec,x, -v13.xxwz, -v13.xwyw);
  EXP(R1,w, -v13.x);
  R0.x = _temp_vec.x;

  /* Slot 54: 0x00000000 0x0A61B713 0x2A3F74ED 0xD16FA81C */
    ADD(_temp_vec,w, -v11.xyxw, -R7.x);
  EXP(oD0,xz, -R7.x);
  EXP(R1,xyzw, -R7.x);
  R6.w = _temp_vec.w;

  /* Slot 55: 0x00000000 0x00EB343B 0x7C127C6E 0xD5200800 */
    DP4(R2,yw, c[89].xwzw, c[89].xxzy);

  /* Slot 56: 0x00000000 0x00F30498 0x7AB65BAF 0x2B300802 */
    DP4(R3,xzw, v2.zyzx, -c[A0+152].yyzw);

  /* Slot 57: 0x00000000 0x0937CC18 0x2C57376C 0xA95CE83C */
    MIN(_temp_vec,xw, c[190].xyzx, v6.xzzw);
  RSQ(oB0,xyz, -v6.w);
  RSQ(R1,xy, -v6.w);
  R5.xw = _temp_vec.xw;

  /* Slot 58: 0x00000000 0x0923345B 0x9FB6DC5C 0x94490800 */
    MIN(_temp_vec,y, c[25].yyzw, -c[25].wyzw);
  RSQ(R1,xw, -R2.x);
  R4.y = _temp_vec.y;

  /* Slot 59: 0x00000000 0x0536611F 0x76B7196C 0xAB5D0800 */
    MIN(_temp_vec,xzw, -R7.xyw, -c[179].yyzw);
  RCP(R1,xyw, v0.y);
  R5.xzw = _temp_vec.xzw;

  /* Slot 60: 0x00000000 0x046109F9 0x882954ED 0x7A370800 */
    ADD(_temp_vec,xz, -v4.wwzy, -c[8].x);
  RCP(R1,yzw, -c[8].x);
  R3.xz = _temp_vec.xz;

  /* Slot 61: 0x00000000 0x0DB68C95 0x37CB30ED 0xB06A0800 */
    ARL(_temp_addr, R3.zy);
  LOG(R1,xz, c[180].x);
  A0 = _temp_addr;

  /* Slot 62: 0x00000000 0x016BB31B 0xA6373A5C 0xAF100802 */
    SLT(R1,xyzw, -R10, -c[A0+93]);

  /* Slot 63: 0x00000000 0x01B72F5B 0xAA37935C 0x30900802 */
    ARL(A0, -v7.yyzw);

  /* Slot 64: 0x00000000 0x004FDF06 0x68263F7B 0x2F100800 */
    MUL(R1,xyzw, -v15.xxyz, c[126].xyxw);

  /* Slot 65: 0x00000000 0x0085A916 0xB44090AC 0xB360983A */
    MAD(oB0,xw, -R11.xyyz, v4.xzx, c[A0+45].xzzw);
  MAD(R6,zw, -R11.xyyz, v4.xzx, c[A0+45].xzzw);

  /* Slot 66: 0x00000000 0x052FFA53 0x7BD20C6A 0xB686E822 */
    MIN(oD1,xyz, v13.yyxw, -R0.wzzy);
  MIN(_temp_vec,yz, v13.yyxw, -R0.wzzy);
  RCP(R1,yz, -c[A0+127].x);
  R8.yz = _temp_vec.yz;

  /* Slot 67: 0x00000000 0x01A5402B 0x3617136D 0x10B00802 */
    ARL(A0, R3.xzzw);

  /* Slot 68: 0x00000000 0x0668CF1B 0x8E760CED 0x75670800 */
    ADD(_temp_vec,yw, -c[70], -c[70].x);
  RCC(R1,yzw, -c[70].x);
  R6.yw = _temp_vec.yw;

  /* Slot 69: 0x00000000 0x0D2A790A 0x4C42C86D 0x34BEC806 */
    MIN(_temp_vec,y, -c[A0+83].xxz, R6.xzxy);
  LOG(_temp_r12,xy, c[A0+83].x);
  LOG(R1,xyz, c[A0+83].x);
  R11.y = _temp_vec.y;
  oPos.xy = _temp_r12.xy;

  /* Slot 70: 0x00000000 0x006F351A 0x8A941460 0xABA00800 */
    ADD(R10,xzw, -v10.xyz, -v10.xyzx);

  /* Slot 71: 0x00000000 0x0A115118 0x35F6EED8 0x702C0800 */
    EXP(R2,xy, -c[138].z);

  /* Slot 72: 0x00000000 0x0EE4A0DB 0x2BF75457 0x34090800 */
    DP4(_temp_vec,y, v0.wyzw, -v0.wwzw);
  LIT(R1,xw, -c[37].xy);
  R0.y = _temp_vec.y;

  /* Slot 73: 0x00000000 0x0176EB2B 0xC79770ED 0x1260D820 */
    SLT(oD1,xyw, -R12.xzzw, -v5.wxzw);
  SLT(R6,z, -R12.xzzw, -v5.wxzw);

  /* Slot 74: 0x00000000 0x01102FDB 0x2ED888CF 0x1770C822 */
    DST(oD1,xy, -c[A0+129].wyzw, -R4.yzwx);
  DST(R7,yzw, -c[A0+129].wyzw, -R4.yzwx);

  /* Slot 75: 0x00000000 0x0151B712 0x9836AF61 0x73100800 */
    MAX(R1,zw, -v11.xyxz, R5);

  /* Slot 76: 0x00000000 0x012C3D1B 0x6F361468 0xA7001828 */
    MIN(oFog,x, -c[97], -v14.zyzw);
  MIN(R0,yzw, -c[97], -v14.zyzw);

  /* Slot 77: 0x00000000 0x0E01ECD2 0xAA0F7004 0x50680800 */
    LIT(R6,x, R1.xxxy);

  /* Slot 78: 0x00000000 0x0632311B 0x3DBF394E 0x33490800 */
    MOV(_temp_vec,zw, -c[145]);
  RCC(R1,xw, c[145].y);
  R4.zw = _temp_vec.zw;

  /* Slot 79: 0x00000000 0x01112930 0x7C2EA8E0 0x36900800 */
    DST(R9,yz, -c[137].xwx, R5.xyyw);

  /* Slot 80: 0x00000000 0x0572023A 0x7E37486F 0x22442804 */
    SLT(_temp_vec,z, c[144].xwz, -R10);
  RCP(_temp_r12,z, v1.x);
  RCP(R1,y, v1.x);
  R4.z = _temp_vec.z;
  oPos.z = _temp_r12.z;

  /* Slot 81: 0x00000000 0x06D5E101 0xBF36305D 0xA5ABA804 */
    DPH(_temp_vec,yw, -c[175].xxxy, -v0.zyzw);
  RCC(_temp_r12,xz, v0.x);
  RCC(R1,xzw, v0.x);
  R10.yw = _temp_vec.yw;
  oPos.xz = _temp_r12.xz;

  /* Slot 82: 0x00000000 0x0303CD1B 0xB41E6892 0x2C8A0800 */
    DST(_temp_vec,xy, -R11, R3.xxw);
  MOV(R1,xz, v6.xzyx);
  R8.xy = _temp_vec.xy;

  /* Slot 83: 0x00000000 0x01344527 0x45B75CAD 0xA9200800 */
    MIN(R2,xw, -R4.xzyw, c[162].wyzw);

  /* Slot 84: 0x00000000 0x0081F35B 0x0B34B2E4 0x13500800 */
    MAD(R5,zw, -v9.yyzw, -v9.zyz, R0.zwzy);

  /* Slot 85: 0x00000000 0x02A6CB2A 0x4F338A6D 0xA841784C */
    DP3(_temp_vec,x, -c[54].xz, -R12.zyzy);
  MOV(oT0,yzw, v5.zyzw);
  MOV(R1,w, v5.zyzw);
  R4.x = _temp_vec.x;

  /* Slot 86: 0x00000000 0x0486FB19 0x2637086C 0xD10E0800 */
    MAD(_temp_vec,w, -R2.xyzy, -R8, R3.x);
  RCP(R1,xyz, R3.x);
  R0.w = _temp_vec.w;

  /* Slot 87: 0x00000000 0x07949215 0xAB177846 0x26B6A824 */
    SGE(_temp_vec,yz, v9.xy, -c[164].zxzw);
  RCC(oD1,xz, v9.x);
  RCC(R1,yz, v9.x);
  R11.yz = _temp_vec.yz;

  /* Slot 88: 0x00000000 0x0F609A28 0xA436DBA4 0x940D6818 */
    SLT(oD0,yz, R10.xzzx, c[4]);
  SLT(_temp_vec,y, R10.xzzx, c[4]);
  LIT(R1,xyw, R2.wzzy);
  R0.y = _temp_vec.y;

  /* Slot 89: 0x00000000 0x01685398 0x5E36746C 0xECA00800 */
    SLT(R10,xy, -c[66].zyzx, -v9);

  /* Slot 90: 0x00000000 0x02240D1B 0x1A274C64 0x699F0802 */
    MOV(_temp_vec,xw, -v6);
  MOV(R1,xyzw, -v6.xyzy);
  R9.xw = _temp_vec.xw;

  /* Slot 91: 0x00000000 0x0E1470D7 0x6E760A4D 0x3008F82C */
    LIT(oFog,xyzw, c[163].zyxw);
  LIT(R0,x, c[163].zyxw);

  /* Slot 92: 0x00000000 0x02717849 0x4C33086C 0xFE1B0800 */
    MOV(R1,xzw, c[139]);

  /* Slot 93: 0x00000000 0x01A84BDE 0x3A1ED415 0x30A00800 */
    ARL(A0, -v5.wywz);

  /* Slot 94: 0x00000000 0x0449201B 0x1B305862 0xD3360802 */
    MUL(_temp_vec,zw, v0, -c[A0+73].zyzx);
  RCP(R1,yz, R11.x);
  R3.zw = _temp_vec.zw;

  /* Slot 95: 0x00000000 0x00D3111F 0x343610A6 0xFD907800 */
    DPH(_temp_r12,yzw, -R3.xyw, v8);
  DPH(R9,xyw, -R3.xyw, v8);
  oPos.yzw = _temp_r12.yzw;

  /* Slot 96: 0x00000000 0x0402EA1B 0x9C569356 0x903D0800 */
    RCP(R3,xyw, R10.w);

  /* Slot 97: 0x00000000 0x0064CE1B 0x6E346A7E 0x1970784A */
    ADD(oT0,yzw, c[A0+38], R8.zyw);
  ADD(R7,xw, c[A0+38], R8.zyw);

  /* Slot 98: 0x00000000 0x0F57301A 0x5536A850 0xAFBBE802 */
    MAX(_temp_r12,xyz, R5.xyz, R5.zyzw);
  MAX(_temp_vec,xyzw, R5.xyz, R5.zyzw);
  LIT(R1,xzw, v8.xyyx);
  R11.xyzw = _temp_vec.xyzw;
  oPos.xyz = _temp_r12.xyz;

  /* Slot 99: 0x00000000 0x011255DB 0xBAB6D83E 0xE3400800 */
    DST(R4,zw, -v10.wyzw, -c[146].yyzw);

  /* Slot 100: 0x00000000 0x002E68D5 0x1634FC5E 0x6D500800 */
    MOV(R5,xyw, R1.wy);

  /* Slot 101: 0x00000000 0x077499DB 0x4C26FC6C 0x382CB81C */
    SLT(_temp_vec,x, -c[164].wyzw, c[164].xyxw);
  RCC(oD0,xzw, -c[164].x);
  RCC(R1,xy, -c[164].x);
  R2.x = _temp_vec.x;

  /* Slot 102: 0x00000000 0x0989FF58 0x4C36B455 0xB67A0800 */
    SGE(_temp_vec,yz, -c[79].yyzx, v15);
  RSQ(R1,xz, -c[79].x);
  R7.yz = _temp_vec.yz;

  /* Slot 103: 0x00000000 0x032E8E1B 0x6636D2AC 0xBB9AF818 */
    MIN(oD0,xyzw, R6, -v7);
  MIN(_temp_vec,xzw, R6, -v7);
  MOV(R1,xz, c[116].zzzw);
  R9.xzw = _temp_vec.xzw;

  /* Slot 104: 0x00000000 0x0A35B12B 0x5C32D774 0xA78A0800 */
    MOV(_temp_vec,yzw, -c[173].xzzw);
  EXP(R1,xz, -v8.w);
  R8.yzw = _temp_vec.yzw;

  /* Slot 105: 0x00000000 0x01AE6B2B 0x94368865 0xE0000802 */
    ARL(A0, -R9.xzzw);

  /* Slot 106: 0x00000000 0x0B10160F 0x7E16F37F 0x344E0800 */
    DST(_temp_vec,y, c[128].xxw, -v11.xxzw);
  EXP(R1,xyz, c[128].w);
  R4.y = _temp_vec.y;

  /* Slot 107: 0x00000000 0x0052561B 0x7CEE08E6 0x6F400800 */
    MUL(R4,xyzw, c[146], R0.ywyw);

  /* Slot 108: 0x00000000 0x00ABF4BB 0xA6379C3C 0xAB300800 */
    DP3(R3,xzw, R10.zwzw, -c[95]);

  /* Slot 109: 0x00000000 0x01AE109B 0x67A6ADED 0x20A00800 */
    ARL(A0, R6.zyzw);

  /* Slot 110: 0x00000000 0x0083995B 0x063A716C 0x96300802 */
    MAD(R3,yz, -R0.yyzw, -v12.xywy, R2.yyzw);

  /* Slot 111: 0x00000000 0x0125670B 0x98B5746E 0xFB80F838 */
    MIN(oB0,xyzw, -v3.xxzw, v3.yyz);
  MIN(R8,xzw, -v3.xxzw, v3.yyz);

  /* Slot 112: 0x00000000 0x098E139B 0x0C3D9B20 0x627A0800 */
    SGE(_temp_vec,z, -c[112].zyzw, c[112].xywz);
  RSQ(R1,xz, v9.w);
  R7.z = _temp_vec.z;

  /* Slot 113: 0x00000000 0x0125FB4F 0xB6339F6C 0x26300802 */
    MIN(R3,yz, -R11.yxw, -c[A0+47].xyzy);

  /* Slot 114: 0x00000000 0x0E816458 0xCCF70C4C 0x37550802 */
    MAD(_temp_vec,yzw, c[A0+11].yyzx, R8.ywzw, -c[A0+11].xyxw);
  LIT(R1,yw, -c[A0+11].xyxw);
  R5.yzw = _temp_vec.yzw;

  /* Slot 115: 0x00000000 0x01A00C86 0xB4357826 0xF0100800 */
    ARL(A0, R11.zxyz);

  /* Slot 116: 0x00000000 0x0F318815 0x4637706C 0xE5B80800 */
    MIN(_temp_vec,yw, R4.xy, -v4);
  LIT(R1,x, v4);
  R11.yw = _temp_vec.yw;

  /* Slot 117: 0x00000000 0x0205921B 0xCA36B84D 0xB0360800 */
    MOV(R3,yz, c[44].xyxw);

  /* Slot 118: 0x00000000 0x030861DB 0x3A2A5F6E 0xAF740800 */
    DST(_temp_vec,xyzw, -v0.wyzw, -c[67].xy);
  MOV(R1,y, -v0.wyzw);
  R7.xyzw = _temp_vec.xyzw;

  /* Slot 119: 0x00000000 0x00A290A3 0x282F71AD 0xDEA00800 */
    DP3(R10,xyz, v8.zzxw, v8.xyyw);

  /* Slot 120: 0x00000000 0x01689B19 0x4C369864 0xAA500800 */
    SLT(R5,xz, -c[68].xyzy, c[68]);

  /* Slot 121: 0x00000000 0x00833A2B 0x5C771CEC 0xF9406858 */
    MAD(oT2,yz, c[25].xzzw, c[25].xwzw, -c[25].xwzw);
  MAD(R4,xw, c[25].xzzw, c[25].xwzw, -c[25].xwzw);

  /* Slot 122: 0x00000000 0x0705A05B 0x5816F56F 0x318C0800 */
    DST(_temp_vec,w, v0.yyzw, v0.xxzw);
  RCC(R1,xy, -c[45].y);
  R8.w = _temp_vec.w;

  /* Slot 123: 0x00000000 0x018FAA16 0x84B61A68 0xEDB08820 */
    SGE(oD1,x, R8.xyyz, c[125].yyzw);
  SGE(R11,xyw, R8.xyyz, c[125].yyzw);

  /* Slot 124: 0x00000000 0x00AFFAD3 0x79177AAD 0x62800800 */
    DP3(R8,z, v13.wyxw, c[127].zxzw);

  /* Slot 125: 0x00000000 0x088BCD18 0x5F614CAC 0x13030800 */
    MAD(_temp_vec,zw, -c[94].xyzx, -R10.zwx, -R0.x);
  RSQ(R1,zw, -R0.x);
  R0.zw = _temp_vec.zw;

  /* Slot 126: 0x00000000 0x0F50BDDB 0xC8320CEC 0x52BCB850 */
    MAX(oT1,xzw, -v14.wyzw, R0.xyzy);
  MAX(_temp_vec,z, -v14.wyzw, R0.xyzy);
  LIT(R1,xy, -R1.xwzw);
  R11.z = _temp_vec.z;

  /* Slot 127: 0x00000000 0x0474F61B 0x35763769 0xD89C4800 */
    ADD(_temp_r12,y, R3, -R7.w);
  ADD(_temp_vec,x, R3, -R7.w);
  RCP(R1,xy, -R7.w);
  R9.x = _temp_vec.x;
  oPos.y = _temp_r12.y;

  /* Slot 128: 0x00000000 0x0A057303 0x2C1AC8AD 0x505A0800 */
    EXP(R5,xz, R5.x);

  /* Slot 129: 0x00000000 0x02826518 0xA8BAAC1F 0x34736818 */
    MAD(oD0,yz, -v2.xyzx, R5.yywy, -c[19].xxyw);
  MAD(_temp_vec,y, -v2.xyzx, R5.yywy, -c[19].xxyw);
  MOV(R1,zw, -c[19].xxyw);
  R7.y = _temp_vec.y;

  /* Slot 130: 0x00000000 0x08928507 0x34A0496C 0x7F5B0802 */
    MAD(_temp_vec,xyzw, -R3.xxyw, R2.yyx, c[A0+148].y);
  RSQ(R1,xzw, c[A0+148].y);
  R5.xyzw = _temp_vec.xyzw;

  /* Slot 131: 0x00000000 0x0AD757DB 0xADA6BCEF 0x33720800 */
    DPH(_temp_vec,zw, -c[186].wyzw, c[186].wyxw);
  EXP(R1,z, -c[186].x);
  R7.zw = _temp_vec.zw;

  /* Slot 132: 0x00000000 0x034B4C08 0xCF503D4D 0xB996582C */
    MAX(_temp_vec,xw, c[90].xxzx, -c[90].zzzx);
  MOV(oFog,xy, -c[90].yyxw);
  MOV(R1,yz, -c[90].yyxw);
  R9.xw = _temp_vec.xw;

  /* Slot 133: 0x00000000 0x03160D3B 0x4C36102F 0x3B825848 */
    DST(oT0,yw, -c[176].xwzw, v6);
  DST(_temp_vec,xzw, -c[176].xwzw, v6);
  MOV(R1,z, c[176].xxzw);
  R8.xzw = _temp_vec.xzw;

  /* Slot 134: 0x00000000 0x0313A717 0x2E12F33E 0x7216982E */
    MOV(oFog,xy, c[A0+157].wxw);
  MOV(R1,yz, c[A0+157].wxw);

  /* Slot 135: 0x00000000 0x00EC001B 0x0836186C 0x1000F801 */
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
