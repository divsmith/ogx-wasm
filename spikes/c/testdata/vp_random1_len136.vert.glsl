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
  /* Slot 0: 0x00000000 0x0A93A210 0x1636394C 0x64672800 */
    MAD(_temp_r12,z, R1.xyx, -c[157], v1.y);
  MAD(_temp_vec,y, R1.xyx, -c[157], v1.y);
  EXP(R1,yzw, v1.y);
  R6.y = _temp_vec.y;
  oPos.z = _temp_r12.z;

  /* Slot 1: 0x00000000 0x01B6CF39 0x482968AE 0xE0A00802 */
    ARL(A0, -v7.xwzy);

  /* Slot 2: 0x00000000 0x01832510 0x9BB79C7F 0x2E902848 */
    SGE(oT0,z, -v2.xyx, -c[25].wyzw);
  SGE(R9,xyz, -v2.xyx, -c[25].wyzw);

  /* Slot 3: 0x00000000 0x00EC6636 0x6C3F715E 0x98800800 */
    DP4(R8,x, c[99].xwyz, v3.xyw);

  /* Slot 4: 0x00000000 0x0D926EDE 0xAC37704C 0x5C3BF806 */
    SGE(_temp_vec,xy, c[A0+147].wywz, v7);
  LOG(_temp_r12,xyzw, R1.x);
  LOG(R1,xzw, R1.x);
  R3.xy = _temp_vec.xy;
  oPos.xyzw = _temp_r12.xyzw;

  /* Slot 5: 0x00000000 0x0112D11F 0x86372964 0x6E800802 */
    DST(R8,xyz, -R8.xyw, -R9);

  /* Slot 6: 0x00000000 0x01535A3A 0xADD150EE 0x7D004828 */
    MAX(oFog,x, c[154].xwz, v13.wzzx);
  MAX(R0,xyw, c[154].xwz, v13.wzzx);

  /* Slot 7: 0x00000000 0x00C5AB1B 0x886F5C2D 0xFE600802 */
    DPH(R6,xyz, -v5, c[A0+45].xwyw);

  /* Slot 8: 0x00000000 0x0142D99B 0x0A368852 0x14500802 */
    MAX(R5,y, -v12.zyzw, -R4);

  /* Slot 9: 0x00000000 0x07AF922B 0x9C17689C 0xE02E0800 */
    ARL(_temp_addr, c[124].xzzw);
  RCC(R1,xyz, v9.x);
  A0 = _temp_addr;

  /* Slot 10: 0x00000000 0x0E14E005 0x86B794ED 0xE03A2806 */
    LIT(_temp_r12,z, -v0.xwzw);
  LIT(R3,xz, -v0.xwzw);
  oPos.z = _temp_r12.z;

  /* Slot 11: 0x00000000 0x0ECD532B 0x6637147C 0x298D0800 */
    DPH(_temp_vec,xw, -R6.xzzw, -v9);
  LIT(R1,xyw, -v9.xyw);
  R8.xw = _temp_vec.xw;

  /* Slot 12: 0x00000000 0x09021D9A 0x7E372F49 0xB3733832 */
    DST(oPts,zw, -c[A0+16].zyz, -R9);
  DST(_temp_vec,zw, -c[A0+16].zyz, -R9);
  RSQ(R1,zw, -c[A0+16].w);
  R7.zw = _temp_vec.zw;

  /* Slot 13: 0x00000000 0x01AD945B 0x9A31706E 0xF0500800 */
    ARL(A0, v10.yyzw);

  /* Slot 14: 0x00000000 0x0D839EDB 0x0C295D2D 0x9D650800 */
    SGE(_temp_vec,xyw, c[28].wyzw, c[28].xyyx);
  LOG(R1,yw, -R6.y);
  R6.xyw = _temp_vec.xyw;

  /* Slot 15: 0x00000000 0x0B071D1B 0xADEE9C38 0x627D0800 */
    DST(_temp_vec,z, -c[56], c[56].wwyw);
  EXP(R1,xyw, -v14.x);
  R7.z = _temp_vec.z;

  /* Slot 16: 0x00000000 0x01710557 0x882E6CFC 0x2E702802 */
    SLT(_temp_r12,z, -v2.yyyw, R3.xyyw);
  SLT(R7,xyz, -v2.yyyw, R3.xyyw);
  oPos.z = _temp_r12.z;

  /* Slot 17: 0x00000000 0x01AA5318 0xA536959E 0x90700802 */
    ARL(A0, -R10.xyzx);

  /* Slot 18: 0x00000000 0x0531001F 0xCA06CCCD 0x1D950800 */
    MIN(_temp_vec,xyw, v0.xyw, -R6.xxxw);
  RCP(R1,yw, -R4.x);
  R9.xyw = _temp_vec.xyw;

  /* Slot 19: 0x00000000 0x00679D1F 0xA8128DAE 0xBB600800 */
    ADD(R6,xzw, -v14.xyw, -c[60].yzzw);

  /* Slot 20: 0x00000000 0x0763B129 0x4436ACAD 0x157A884E */
    SLT(_temp_vec,yw, -R4.xzzy, R5);
  RCC(oT0,x, -R4.x);
  RCC(R1,xz, -R4.x);
  R7.yw = _temp_vec.yw;

  /* Slot 21: 0x00000000 0x02205A89 0x84319803 0x2469B862 */
    MOV(oT3,xzw, R8.zxzy);
  MOV(_temp_vec,y, R8.zxzy);
  MOV(R1,xw, v13.x);
  R6.y = _temp_vec.y;

  /* Slot 22: 0x00000000 0x0ECD756A 0x663596EC 0x22684834 */
    DPH(_temp_vec,z, -R6.yz, -v10.xyz);
  LIT(oPts,y, -v10.zwzw);
  LIT(R1,x, -v10.zwzw);
  R6.z = _temp_vec.z;

  /* Slot 23: 0x00000000 0x0154EB98 0x1617286E 0x92B00800 */
    MAX(R11,z, -R1.zyzx, -R9.xxzw);

  /* Slot 24: 0x00000000 0x0A46559B 0xAC37584E 0x6D590800 */
    MUL(_temp_vec,xyw, -c[50].zyzw, c[50]);
  EXP(R1,xw, v10.x);
  R5.xyw = _temp_vec.xyw;

  /* Slot 25: 0x00000000 0x05082E0B 0x38B71232 0xD58F0800 */
    DST(_temp_vec,yw, v7.xxzw, v7.yyzw);
  RCP(R1,xyzw, R11.z);
  R8.yw = _temp_vec.yw;

  /* Slot 26: 0x00000000 0x0E5449DB 0x1A2EBC5D 0xA79D0802 */
    MUL(_temp_vec,yzw, -v4.wyzw, -c[A0+162].xyyw);
  LIT(R1,xyw, -v4.xyyw);
  R9.yzw = _temp_vec.yzw;

  /* Slot 27: 0x00000000 0x084AC81B 0x5C34B42C 0x54A10802 */
    MUL(_temp_vec,y, c[A0+86], v4.xyz);
  RSQ(R1,w, -R1.x);
  R10.y = _temp_vec.y;

  /* Slot 28: 0x00000000 0x0E418ADB 0x2C37305D 0xBA880800 */
    MUL(_temp_vec,xz, c[12].wyzw, v5);
  LIT(R1,x, c[12].xyyw);
  R8.xz = _temp_vec.xz;

  /* Slot 29: 0x00000000 0x0196BD1B 0x3E364B60 0x51500800 */
    SGE(R5,w, -c[181], -R2);

  /* Slot 30: 0x00000000 0x01506C8C 0x4EB05A4C 0xFF900800 */
    MAX(R9,xyzw, c[131].zxwx, -c[131].yyzx);

  /* Slot 31: 0x00000000 0x0B60E34F 0x0804346E 0x9FB40800 */
    SLT(_temp_vec,xyzw, -v1.yxw, v1.xxxz);
  EXP(R1,y, -R10.x);
  R11.xyzw = _temp_vec.xyzw;

  /* Slot 32: 0x00000000 0x02098CCB 0x3635486E 0x50650800 */
    MOV(R6,yw, R9);

  /* Slot 33: 0x00000000 0x00AFDA1B 0x98AF785C 0xE6500802 */
    DP3(R5,yz, v13, c[A0+126].yyyw);

  /* Slot 34: 0x00000000 0x022D6EDB 0x74867B22 0xF8510800 */
    MOV(_temp_vec,x, R7.wyzw);
  MOV(R1,w, c[107].wxzx);
  R5.x = _temp_vec.x;

  /* Slot 35: 0x00000000 0x0F68861D 0x7A35762D 0x75570800 */
    SLT(_temp_vec,yw, v3.xywy, -v3.xyz);
  LIT(R1,yzw, -c[68].zxzw);
  R5.yw = _temp_vec.yw;

  /* Slot 36: 0x00000000 0x020D8C09 0x8C14BC60 0xD0110800 */
    MOV(R1,w, -R3.xyzx);

  /* Slot 37: 0x00000000 0x02A59F99 0xB7363FAD 0xEB950802 */
    DP3(_temp_vec,xzw, -R11.zyzy, -c[A0+44].zyzw);
  MOV(R1,yw, -v15.wzzw);
  R9.xzw = _temp_vec.xzw;

  /* Slot 38: 0x00000000 0x0311975F 0x46362EB4 0xDB7FE864 */
    DST(_temp_vec,xzw, -R4.yyw, -R1);
  MOV(oT3,xyz, -R3.zzwy);
  MOV(R1,xyzw, -R3.zzwy);
  R7.xzw = _temp_vec.xzw;

  /* Slot 39: 0x00000000 0x03298D0B 0x3FB68C4E 0x6E6E0802 */
    MIN(_temp_vec,xyz, -c[A0+76].xxzw, -R4.wyzw);
  MOV(R1,xyz, -v6.xyxw);
  R6.xyz = _temp_vec.xyz;

  /* Slot 40: 0x00000000 0x0175329B 0x16377071 0x32902840 */
    SLT(oB1,z, R1.zyzw, -v9);
  SLT(R9,z, R1.zyzw, -v9);

  /* Slot 41: 0x00000000 0x0917A30C 0x4836AC5E 0x6F4E0800 */
    DST(_temp_vec,xyzw, -v1.xxwx, R5);
  RSQ(R1,xyz, -v1.x);
  R4.xyzw = _temp_vec.xyzw;

  /* Slot 42: 0x00000000 0x01A42D04 0xA9B68CD5 0xE0800802 */
    ARL(A0, -v6.xxyx);

  /* Slot 43: 0x00000000 0x0143BD3F 0x2C36B82D 0xD6000800 */
    MAX(R0,yz, -c[29].xw, c[29]);

  /* Slot 44: 0x00000000 0x00A17028 0xB466B25E 0x7630C820 */
    DP3(oD1,xy, R11.xzzx, v8.xwxw);
  DP3(R3,yz, R11.xzzx, v8.xwxw);

  /* Slot 45: 0x00000000 0x0F8B2C59 0x2C353460 0x1C4D0800 */
    SGE(_temp_vec,xy, c[89].yyzy, v6.xyz);
  LIT(R1,xyw, -R0.xyzx);
  R4.xy = _temp_vec.xy;

  /* Slot 46: 0x00000000 0x0820D71B 0x9B572C69 0xE7B30802 */
    MOV(_temp_vec,yzw, -v11);
  RSQ(R1,zw, -v11.x);
  R11.yzw = _temp_vec.yzw;

  /* Slot 47: 0x00000000 0x05436A24 0x1C36F8BE 0x7C920802 */
    MAX(_temp_vec,xy, c[A0+27].xzyx, c[A0+27]);
  RCP(R1,z, c[A0+27].x);
  R9.xy = _temp_vec.xy;

  /* Slot 48: 0x00000000 0x08429D18 0x1C0ED89C 0x5D870800 */
    MUL(_temp_vec,xyw, -c[20].xyzx, c[20].xxyw);
  RSQ(R1,yzw, R1.x);
  R8.xyw = _temp_vec.xyw;

  /* Slot 49: 0x00000000 0x00B5D59B 0x6AB4CFAD 0xB1800800 */
    DP3(R8,w, -v10.zyzw, -R6.yyz);

  /* Slot 50: 0x00000000 0x0A88D81B 0x35AF383F 0x23BEB844 */
    MAD(_temp_vec,zw, R3, c[70].wyyw, v12.x);
  EXP(oB1,xzw, v12.x);
  EXP(R1,xyz, v12.x);
  R11.zw = _temp_vec.zw;

  /* Slot 51: 0x00000000 0x01120E18 0x2C365C2F 0x32300800 */
    DST(R3,z, c[144].xyzx, c[144]);

  /* Slot 52: 0x00000000 0x0333D10B 0x6BB6DC29 0xE4010800 */
    MIN(_temp_vec,y, -v8.xxzw, -c[158].wyzw);
  MOV(R1,w, -v8.xxz);
  R0.y = _temp_vec.y;

  /* Slot 53: 0x00000000 0x0E23DE1B 0x2EB64D66 0x58360800 */
    MOV(_temp_vec,x, c[30]);
  LIT(R1,yz, -R9.yyzy);
  R3.x = _temp_vec.x;

  /* Slot 54: 0x00000000 0x0848CC5B 0x0668E862 0x774B0802 */
    MUL(_temp_vec,yzw, R0.yyzw, -R7.xwyx);
  RSQ(R1,xzw, c[A0+70].x);
  R4.yzw = _temp_vec.yzw;

  /* Slot 55: 0x00000000 0x0AE58A5B 0x4A7A892E 0x5E060800 */
    DP4(_temp_vec,xyz, v5.yyzw, -R4.xwwy);
  EXP(R1,yz, R9.y);
  R0.xyz = _temp_vec.xyz;

  /* Slot 56: 0x00000000 0x0E95BC1B 0x4E0F7CAD 0xBC470800 */
    MAD(_temp_vec,xy, c[173], -c[173].xxyw, -c[173].xzzw);
  LIT(R1,yzw, -c[173].xzzw);
  R4.xy = _temp_vec.xy;

  /* Slot 57: 0x00000000 0x05509C1B 0x9DB6786E 0xA4590800 */
    MAX(_temp_vec,y, c[132], c[132].wyzw);
  RCP(R1,xw, v14.x);
  R5.y = _temp_vec.y;

  /* Slot 58: 0x00000000 0x014CCA33 0xCCB0AC5E 0xB2200802 */
    MAX(R2,z, c[A0+102].xwxw, R5.yyzx);

  /* Slot 59: 0x00000000 0x0087D72B 0x0E979CDD 0xEB500802 */
    MAD(R5,xzw, -c[A0+62].xzzw, -c[A0+62].yxzw, -v11.xwyw);

  /* Slot 60: 0x00000000 0x0C04807F 0x0A177BED 0xB0B50800 */
    LOG(R11,yw, c[36].w);

  /* Slot 61: 0x00000000 0x0444882F 0x8E387B6F 0x159F0800 */
    MUL(_temp_vec,yw, c[36].xzw, -c[36].xywx);
  RCP(R1,xyzw, R12.w);
  R9.yw = _temp_vec.yw;

  /* Slot 62: 0x00000000 0x0190A4BB 0xBE36E846 0xA8800800 */
    SGE(R8,x, c[133].zwzw, -R7);

  /* Slot 63: 0x00000000 0x03499CB8 0x2C36086E 0x1B19E850 */
    MAX(oT1,xyz, c[76].zwzx, R0);
  MOV(R1,xw, R8);

  /* Slot 64: 0x00000000 0x01291C1B 0xAC2C5062 0x94606850 */
    MIN(oT1,yz, c[72], v14.xyyz);
  MIN(R6,y, c[72], v14.xyyz);

  /* Slot 65: 0x00000000 0x008ACE1D 0xAA6ED3AC 0xF4B00800 */
    MAD(R11,y, v7.xywy, -v7.xwyw, c[86].wzzw);

  /* Slot 66: 0x00000000 0x084F6D1E 0x4C28BC4C 0x1C940802 */
    MUL(_temp_vec,xy, -c[A0+123].xywz, c[A0+123].xyyx);
  RSQ(R1,y, -R0.x);
  R9.xy = _temp_vec.xy;

  /* Slot 67: 0x00000000 0x06B4DF5F 0x0AD66C34 0xD89D0800 */
    DP3(_temp_vec,x, -v15.yyw, -R3.yzzw);
  RCC(R1,xyw, -R3.x);
  R9.x = _temp_vec.x;

  /* Slot 68: 0x00000000 0x0077B71B 0x8656496C 0x7B60284A */
    ADD(oT0,z, -R8, c[A0+189].yyzw);
  ADD(R6,xzw, -R8, c[A0+189].yyzw);

  /* Slot 69: 0x00000000 0x0B215F5B 0x3E36D869 0xE5220800 */
    MIN(_temp_vec,yw, -c[10].yyzw, -c[10]);
  EXP(R1,z, v15.x);
  R2.yw = _temp_vec.yw;

  /* Slot 70: 0x00000000 0x0EB3E398 0x3C57372F 0x143D2800 */
    DP3(_temp_r12,z, -c[159].zyzx, v1.xzzw);
  DP3(_temp_vec,y, -c[159].zyzx, v1.xzzw);
  LIT(R1,xyw, -R12.wxzw);
  R3.y = _temp_vec.y;
  oPos.z = _temp_r12.z;

  /* Slot 71: 0x00000000 0x0D64DDD0 0xBCD15C6F 0x24850802 */
    SLT(_temp_vec,y, -c[A0+38].wyx, c[A0+38].yzzx);
  LOG(R1,yw, -v14.x);
  R8.y = _temp_vec.y;

  /* Slot 72: 0x00000000 0x0080473B 0x9D135DC6 0xEB300802 */
    MAD(R3,xzw, -c[A0+2].xwzw, c[A0+2].zxzy, -v3.ywxy);

  /* Slot 73: 0x00000000 0x0B47AA39 0x1D02344E 0xAA6C4824 */
    MAX(_temp_vec,xz, c[61].xwzy, v5.zxxy);
  EXP(oD1,y, -v5.x);
  EXP(R1,xy, -v5.x);
  R6.xz = _temp_vec.xz;

  /* Slot 74: 0x00000000 0x00B2C05B 0x5E3F2D5C 0x93109858 */
    DP3(oT2,xw, c[150].yyzw, -R9.xyw);
  DP3(R1,zw, c[150].yyzw, -R9.xyw);

  /* Slot 75: 0x00000000 0x0C36A91C 0x45959A6E 0x2E140802 */
    LOG(R1,y, v4.z);

  /* Slot 76: 0x00000000 0x0149B347 0x8844B06D 0xB9200800 */
    MAX(R2,xw, -v9.yxyw, v9.xzxz);

  /* Slot 77: 0x00000000 0x0C25DE1B 0x042F6AAF 0x12050800 */
    MOV(_temp_vec,z, R0);
  LOG(R1,yw, R12.z);
  R0.z = _temp_vec.z;

  /* Slot 78: 0x00000000 0x00CF2EFF 0xA6319864 0x9CB00800 */
    DPH(R11,xy, R10.w, -c[121].xyzx);

  /* Slot 79: 0x00000000 0x01A19F07 0x186668AD 0x50800802 */
    ARL(A0, -v15.xxyw);

  /* Slot 80: 0x00000000 0x0030613B 0xC7340E2D 0x18600800 */
    MOV(R6,x, -R12.xwzw);

  /* Slot 81: 0x00000000 0x0AA6E51B 0x65CF57AE 0x3C7D0802 */
    DP3(_temp_vec,xy, -R6, v2.wzyw);
  EXP(R1,xyw, -c[A0+55].w);
  R7.xy = _temp_vec.xy;

  /* Slot 82: 0x00000000 0x04692117 0x5E50E882 0x24620800 */
    ADD(_temp_vec,y, -c[73].xyyw, v0.x);
  RCP(R1,z, v0.x);
  R6.y = _temp_vec.y;

  /* Slot 83: 0x00000000 0x06570D9B 0x1736D0A5 0x32B88822 */
    MUL(oD1,x, -R1.zyzw, -v6.zyzw);
  MUL(_temp_vec,z, -R1.zyzw, -v6.zyzw);
  RCC(R1,x, c[A0+184].x);
  R11.z = _temp_vec.z;

  /* Slot 84: 0x00000000 0x0343345F 0x5E761861 0x612F2860 */
    MAX(oT3,z, c[25].yyw, -c[25].xwzw);
  MAX(_temp_vec,w, c[25].yyw, -c[25].xwzw);
  MOV(R1,xyzw, v10.xyzx);
  R2.w = _temp_vec.w;

  /* Slot 85: 0x00000000 0x0B430611 0x2F9F947B 0x2E5AF844 */
    MAX(_temp_vec,xyz, c[24].xyxy, -v3.wxw);
  EXP(oB1,xyzw, -v3.x);
  EXP(R1,xz, -v3.x);
  R5.xyz = _temp_vec.xyz;

  /* Slot 86: 0x00000000 0x0E0F9657 0x0D76105C 0x60A60800 */
    LIT(R10,yz, v11.xyyw);

  /* Slot 87: 0x00000000 0x0045361B 0xCDF53E4D 0x6B90A83A */
    MUL(oB0,xz, c[A0+41], c[A0+41].wwz);
  MUL(R9,xzw, c[A0+41], c[A0+41].wwz);

  /* Slot 88: 0x00000000 0x0F0A11D8 0x37AEB047 0x25778852 */
    DST(oT1,x, -R3.wyzx, -v8.wyyw);
  DST(_temp_vec,yw, -R3.wyzx, -v8.wyyw);
  LIT(R1,yzw, v8.xyxy);
  R7.yw = _temp_vec.yw;

  /* Slot 89: 0x00000000 0x01456394 0x65245961 0x28100800 */
    MAX(R1,x, -R6.zyyx, c[43].zyxz);

  /* Slot 90: 0x00000000 0x00F6C910 0xAC2E9C5D 0x3A204800 */
    DP4(_temp_r12,y, -c[182].xyx, c[182].xyyw);
  DP4(R2,xz, -c[182].xyx, c[182].xyyw);
  oPos.y = _temp_r12.y;

  /* Slot 91: 0x00000000 0x012200F5 0x0D3489AD 0x12100800 */
    MIN(R1,z, c[16].wwy, R4.zyz);

  /* Slot 92: 0x00000000 0x0D636CCB 0x26326CE4 0xD1180800 */
    LOG(R1,x, -R3.x);

  /* Slot 93: 0x00000000 0x0A54C62E 0x7C318862 0x264E0800 */
    MUL(_temp_vec,yz, c[166].xzwz, R12.xyzx);
  EXP(R1,xyz, v3.x);
  R4.yz = _temp_vec.yz;

  /* Slot 94: 0x00000000 0x0E500840 0x7436D765 0x5E530802 */
    MUL(_temp_vec,xyz, R7.yx, v4);
  LIT(R1,zw, -R5.wyzy);
  R5.xyz = _temp_vec.xyz;

  /* Slot 95: 0x00000000 0x0D6FB458 0x3ABB6B72 0xF99E0800 */
    SLT(_temp_vec,xw, v10.yyzx, -R11.yywy);
  LOG(R1,xyz, c[125].w);
  R9.xw = _temp_vec.xw;

  /* Slot 96: 0x00000000 0x01B4D729 0x2F369061 0xA0700800 */
    ARL(A0, -c[166].xzzy);

  /* Slot 97: 0x00000000 0x02755013 0x2A366C69 0x35580800 */
    ADD(_temp_vec,yw, v8.xyxw, -c[170].xyz);
  MOV(R1,x, -c[170].xyz);
  R5.yw = _temp_vec.yw;

  /* Slot 98: 0x00000000 0x03AAB62B 0x4A4E145E 0xB00D0802 */
    ARL(_temp_addr, v11.xzzw);
  MOV(R1,xyw, -c[A0+85].xyyw);
  A0 = _temp_addr;

  /* Slot 99: 0x00000000 0x0896DF1B 0xC456F4AE 0xB8870800 */
    MAD(_temp_vec,x, -R12, v15.xzzw, -c[182].x);
  RSQ(R1,yzw, -c[182].x);
  R8.x = _temp_vec.x;

  /* Slot 100: 0x00000000 0x0037439B 0xA436B86C 0x6B400800 */
    MOV(R4,xzw, -R10.zyzw);

  /* Slot 101: 0x00000000 0x0ECD631A 0xCB98F56C 0x76560800 */
    DPH(_temp_vec,yz, -v1.xyz, -v1.wxwx);
  LIT(R1,yz, -c[107].yyzw);
  R5.yz = _temp_vec.yz;

  /* Slot 102: 0x00000000 0x0435540B 0xB8378C6C 0x6D621828 */
    MOV(oFog,x, v10.xxzw);
  MOV(_temp_vec,xyw, v10.xxzw);
  RCP(R1,z, -v10.x);
  R6.xyw = _temp_vec.xyw;

  /* Slot 103: 0x00000000 0x0021401B 0x5BBF6D5E 0x2EA00800 */
    MOV(R10,xyz, v0);

  /* Slot 104: 0x00000000 0x0CB1DB1B 0x887E1E60 0x96AA0800 */
    DP3(_temp_vec,yz, -v13, c[142].xw);
  LOG(R1,xz, -R2.z);
  R10.yz = _temp_vec.yz;

  /* Slot 105: 0x00000000 0x0F503DEA 0xC434106D 0x557E0800 */
    MAX(_temp_vec,yw, -R12.wz, v14.xyz);
  LIT(R1,xyz, R5);
  R7.yw = _temp_vec.yw;

  /* Slot 106: 0x00000000 0x0A90E02E 0x8F899869 0x350DD800 */
    MAD(_temp_r12,xyw, c[135].xzwz, -c[135].wxyx, c[135].x);
  MAD(_temp_vec,yw, c[135].xzwz, -c[135].wxyx, c[135].x);
  EXP(R1,xyw, c[135].x);
  R0.yw = _temp_vec.yw;
  oPos.xyw = _temp_r12.xyw;

  /* Slot 107: 0x00000000 0x00A9F71F 0x9B36E86D 0x9A900800 */
    DP3(R9,xz, -v11.xyw, -R7.zyzw);

  /* Slot 108: 0x00000000 0x0F0ED813 0x34B674ED 0xF1AA385A */
    DST(oT2,zw, R3.xyxw, v12.yyzw);
  DST(_temp_vec,w, R3.xyxw, v12.yyzw);
  LIT(R1,xz, -c[A0+118].xwzw);
  R10.w = _temp_vec.w;

  /* Slot 109: 0x00000000 0x0C8A289B 0x1BBF346C 0xE7320800 */
    MAD(_temp_vec,yzw, v4.zyzw, -v4.wyw, -v4.x);
  LOG(R1,z, -v4.x);
  R3.yzw = _temp_vec.yzw;

  /* Slot 110: 0x00000000 0x0051B037 0x4F32554A 0x96400800 */
    MUL(R4,yz, c[141].xwyw, -v8.zyzy);

  /* Slot 111: 0x00000000 0x004BDD18 0x7E3EB06E 0x34200800 */
    MUL(R2,y, -c[94].xyzx, -v14.xyw);

  /* Slot 112: 0x00000000 0x052FC63B 0x6E460D7E 0x628B782C */
    MIN(_temp_vec,z, c[126].xwzw, -R0.xzxw);
  RCP(oFog,xyz, -v3.y);
  RCP(R1,xzw, -v3.y);
  R8.z = _temp_vec.z;

  /* Slot 113: 0x00000000 0x00AA370B 0xAA1D725C 0x3DB0E820 */
    DP3(oD1,xyz, -v11.xxzw, -v11.xxwz);
  DP3(R11,xyw, -v11.xxzw, -v11.xxwz);

  /* Slot 114: 0x00000000 0x024E201B 0xA834989C 0xFFA60800 */
    MUL(_temp_vec,xyzw, v0, c[113].xyz);
  MOV(R1,yz, c[113].xzyw);
  R10.xyzw = _temp_vec.xyzw;

  /* Slot 115: 0x00000000 0x0AAA569B 0x6C36346D 0x7D510802 */
    DP3(_temp_vec,xyw, c[A0+82].zyzw, v11);
  EXP(R1,w, -c[A0+82].x);
  R5.xyw = _temp_vec.xyw;

  /* Slot 116: 0x00000000 0x00F14E0E 0x9A34DF2C 0x35902848 */
    DP4(oT0,z, v7.xxwz, -c[138].xyz);
  DP4(R9,yw, v7.xxwz, -c[138].xyz);

  /* Slot 117: 0x00000000 0x0B2FEC1B 0x3E36FC6E 0xA8A68848 */
    MIN(oT0,x, c[127], -c[127]);
  MIN(_temp_vec,x, c[127], -c[127]);
  EXP(R1,yz, -v6.x);
  R10.x = _temp_vec.x;

  /* Slot 118: 0x00000000 0x05B6DDD7 0x86575F4C 0xD0AC0800 */
    ARL(_temp_addr, -R8.wyyw);
  RCP(R1,xy, -R3.w);
  A0 = _temp_addr;

  /* Slot 119: 0x00000000 0x004E9118 0xCA383C5E 0x91900800 */
    MUL(R9,w, -v8.xyzx, -c[116].xywx);

  /* Slot 120: 0x00000000 0x01A5E31F 0xAC5692A5 0x50100800 */
    ARL(A0, -c[47].xyw);

  /* Slot 121: 0x00000000 0x01131E07 0x58371569 0x56900800 */
    DST(R9,yz, v15.xxyw, v15);

  /* Slot 122: 0x00000000 0x0086F253 0x0C2AACE5 0xEA105848 */
    MAD(oT0,yw, c[55].yyxw, R5.xy, -v9.xwzy);
  MAD(R1,xz, c[55].yyxw, R5.xy, -v9.xwzy);

  /* Slot 123: 0x00000000 0x038BB93B 0x44675829 0x141C7858 */
    SGE(oT2,yzw, -R4.xwzw, c[93].xwxw);
  MOV(R1,xy, R4.xxz);

  /* Slot 124: 0x00000000 0x09AA7D17 0x4FD6ACAE 0x70530800 */
    ARL(_temp_addr, -c[83].xyyw);
  RSQ(R1,zw, -c[83].x);
  A0 = _temp_addr;

  /* Slot 125: 0x00000000 0x004C2E19 0x1E2615EA 0xBC700800 */
    MUL(R7,xy, c[97].xyzy, -v7.xyxw);

  /* Slot 126: 0x00000000 0x0C7131C8 0x3A2F1CA0 0xD1B2A862 */
    ADD(oT3,xz, -v8.wxzx, -R3.x);
  ADD(_temp_vec,w, -v8.wxzx, -R3.x);
  LOG(R1,z, -R3.x);
  R11.w = _temp_vec.w;

  /* Slot 127: 0x00000000 0x0365FD36 0xC4515669 0x16636844 */
    SLT(_temp_vec,yz, -R12.xwyz, v14.xzzx);
  MOV(oB1,yz, -R4.zyz);
  MOV(R1,zw, -R4.zyz);
  R6.yz = _temp_vec.yz;

  /* Slot 128: 0x00000000 0x07B1122A 0x5A36ACFC 0x709E0802 */
    ARL(_temp_addr, v9.xz);
  RCC(R1,xyz, -c[A0+136].x);
  A0 = _temp_addr;

  /* Slot 129: 0x00000000 0x01B12D18 0x9C26AD7E 0x10000800 */
    ARL(A0, -c[137].xyzx);

  /* Slot 130: 0x00000000 0x0088664D 0x2B14BA7E 0xAC90E820 */
    MAD(oD1,xyz, v3.yxwy, -c[67].zxz, v3.zyw);
  MAD(R9,xy, v3.yxwy, -c[67].zxz, v3.zyw);

  /* Slot 131: 0x00000000 0x0A052E13 0x846218A6 0xD0990802 */
    EXP(R9,xw, R11.x);

  /* Slot 132: 0x00000000 0x00D01C5B 0x5D6E9C6E 0x75500802 */
    DPH(R5,yw, c[A0+128].yyzw, c[A0+128].zwyw);

  /* Slot 133: 0x00000000 0x040D7E8C 0xAA1F48B4 0xB055C83C */
    RCP(oB0,xy, c[107].x);
  RCP(R5,yw, c[107].x);

  /* Slot 134: 0x00000000 0x036FABDB 0x46365C64 0xE6070800 */
    SLT(_temp_vec,yz, -R4.wyzw, -c[125]);
  MOV(R1,yzw, -v5.xyzy);
  R0.yz = _temp_vec.yz;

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
  float fogFactor = fogParam.x + fogDistance * fogParam.y;
  fogFactor -= 1.0;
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
