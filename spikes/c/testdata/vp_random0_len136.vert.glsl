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
  /* Slot 0: 0x00000000 0x010A545B 0x55B7786C 0xD9500800 */
    DST(R5,xw, R5.yyzw, c[82].wyzw);

  /* Slot 1: 0x00000000 0x0AD2D73A 0x143B7CEF 0x3471981C */
    DPH(_temp_vec,y, -R1.xwz, c[150].xywy);
  EXP(oD0,xw, -c[150].x);
  EXP(R1,w, -c[150].x);
  R7.y = _temp_vec.y;

  /* Slot 2: 0x00000000 0x00A12949 0x8E375C54 0x9E900800 */
    DP3(R9,xyz, -c[9].yxzy, -c[9]);

  /* Slot 3: 0x00000000 0x04ACC83B 0x8C562877 0x1D220800 */
    DP3(_temp_vec,xyw, c[102].xwzw, R1.xzzw);
  RCP(R1,z, R12.x);
  R2.xyw = _temp_vec.xyw;

  /* Slot 4: 0x00000000 0x0987975B 0xCE3630EE 0xE6690800 */
    SGE(_temp_vec,yz, -c[60].yyzw, -v11);
  RSQ(R1,xw, v11.x);
  R6.yz = _temp_vec.yz;

  /* Slot 5: 0x00000000 0x0925BE1B 0x3A2F386E 0xF8960802 */
    MIN(_temp_vec,x, v15, -c[A0+45].xyyw);
  RSQ(R1,yz, c[A0+45].x);
  R9.x = _temp_vec.x;

  /* Slot 6: 0x00000000 0x02133E1F 0x3DAF48DA 0x20952826 */
    MOV(oD1,z, v15.xwyz);
  MOV(R9,yw, v15.xwyz);

  /* Slot 7: 0x00000000 0x0A0627F3 0x77519E2F 0x107D484C */
    EXP(oT0,y, -R12.z);
  EXP(R7,xyw, -R12.z);

  /* Slot 8: 0x00000000 0x0957F70A 0x2A7734C2 0x2C8F0800 */
    MAX(_temp_vec,xy, -v11.xxz, -v11.xwzw);
  RSQ(R1,xyzw, -v11.x);
  R8.xy = _temp_vec.xy;

  /* Slot 9: 0x00000000 0x034689AB 0x8C301C2D 0xB6B10800 */
    MAX(_temp_vec,yz, -c[52].zzzw, c[52].xyzx);
  MOV(R1,w, -c[52].xxzw);
  R11.yz = _temp_vec.yz;

  /* Slot 10: 0x00000000 0x0B2B8C00 0x05B39CFF 0x3C79B81C */
    MIN(_temp_vec,xy, R0.x, c[92].wyzy);
  EXP(oD0,xzw, -c[92].x);
  EXP(R1,xw, -c[92].x);
  R7.xy = _temp_vec.xy;

  /* Slot 11: 0x00000000 0x008FC51B 0x4A2751CD 0x31000800 */
    MAD(R0,w, -v2, -v2.xyxw, c[126].ywxw);

  /* Slot 12: 0x00000000 0x0032ED39 0x2A253466 0xA4600800 */
    MOV(R6,y, -v6.xwzy);

  /* Slot 13: 0x00000000 0x0605851F 0x4B176C6A 0x700A0800 */
    RCC(R0,xz, -c[44].x);

  /* Slot 14: 0x00000000 0x00D73D5B 0x98B70869 0xAE800800 */
    DPH(R8,xyz, -v14.yyzw, R8.yyzw);

  /* Slot 15: 0x00000000 0x0128B117 0x7446CC6D 0xEE80A860 */
    MIN(oT3,xz, -R7.xyyw, R6.xzxw);
  MIN(R8,xyz, -R7.xyyw, R6.xzxw);

  /* Slot 16: 0x00000000 0x0517359A 0x74374861 0x59116838 */
    DST(oB0,yz, -R7.zyz, R10);
  RCP(R1,w, R5.x);

  /* Slot 17: 0x00000000 0x0685513A 0x06B69AEC 0x230A0802 */
    MAD(_temp_vec,zw, -R0.xwz, -c[A0+42].yyzw, v8.z);
  RCC(R1,xz, v8.z);
  R0.zw = _temp_vec.zw;

  /* Slot 18: 0x00000000 0x0D33AC03 0x9D273A6E 0xFDA2B834 */
    MIN(_temp_vec,xyw, c[157].xxxw, c[157].zyxw);
  LOG(oPts,xzw, c[157].z);
  LOG(R1,z, c[157].z);
  R10.xyw = _temp_vec.xyw;

  /* Slot 19: 0x00000000 0x00B16F1B 0x6A2794AC 0xF4000800 */
    DP3(R0,y, -v7, -v7.xyxw);

  /* Slot 20: 0x00000000 0x07ACC8D3 0x066ED44C 0xA07C0800 */
    ARL(_temp_addr, R0.wyxw);
  RCC(R1,xy, -v4.x);
  A0 = _temp_addr;

  /* Slot 21: 0x00000000 0x006BBF19 0xBB2A98AD 0x35200800 */
    ADD(R2,yw, -v15.xyzy, c[93].xzzw);

  /* Slot 22: 0x00000000 0x00A2391B 0x5E323C2D 0xB4500800 */
    DP3(R5,y, -c[17], -c[17].xyzy);

  /* Slot 23: 0x00000000 0x05930C1B 0x480ED46F 0x3B048858 */
    SGE(oT2,x, v6, v6.xxyw);
  SGE(_temp_vec,xzw, v6, v6.xxyw);
  RCP(R1,y, -c[152].x);
  R0.xzw = _temp_vec.xzw;

  /* Slot 24: 0x00000000 0x0492FAAB 0x152E90E5 0xDA64B854 */
    MAD(_temp_vec,xz, R1.zzzw, v13.zyyw, R7.x);
  RCP(oT1,xzw, R7.x);
  RCP(R1,y, R7.x);
  R6.xz = _temp_vec.xz;

  /* Slot 25: 0x00000000 0x00F12413 0x961A6864 0xB2800800 */
    DP4(R8,z, R9.xyxw, -R3.xxwy);

  /* Slot 26: 0x00000000 0x0065D213 0x7C36D061 0x29A00800 */
    ADD(R10,xw, c[46].xyxw, v9.xyzx);

  /* Slot 27: 0x00000000 0x00461A1F 0xCC36CDBC 0x28000800 */
    MUL(R0,x, c[48].xyw, R6);

  /* Slot 28: 0x00000000 0x00E73017 0x2E1650A3 0x14000800 */
    DP4(R0,y, c[57].xyyw, -v8.xxzw);

  /* Slot 29: 0x00000000 0x00F0D47F 0xA9277611 0x62500800 */
    DP4(R5,z, v10.yw, v10.zyxw);

  /* Slot 30: 0x00000000 0x0F40229F 0x1636AF66 0x5E4DA836 */
    MAX(_temp_vec,xyz, R1.zyw, -R5);
  LIT(oPts,xz, -R9.wyzy);
  LIT(R1,xyw, -R9.wyzy);
  R4.xyz = _temp_vec.xyz;

  /* Slot 31: 0x00000000 0x012E470B 0x0C366868 0x9F606830 */
    MIN(oPts,yz, -c[114].xxzw, R3);
  MIN(R6,xyzw, -c[114].xxzw, R3);

  /* Slot 32: 0x00000000 0x0C1100DB 0xA42D0C6E 0x50040802 */
    LOG(R0,y, -R9.x);

  /* Slot 33: 0x00000000 0x08E0E8BB 0x9836CCAA 0x3F339818 */
    DP4(oD0,xw, v4.zwzw, R6);
  DP4(_temp_vec,xyzw, v4.zwzw, R6);
  RSQ(R1,zw, -c[7].x);
  R3.xyzw = _temp_vec.xyzw;

  /* Slot 34: 0x00000000 0x0992CD56 0x8C371C6D 0x2F2D0800 */
    SGE(_temp_vec,xyzw, -c[150].yyyz, c[150]);
  RSQ(R1,xyw, -v6.x);
  R2.xyzw = _temp_vec.xyzw;

  /* Slot 35: 0x00000000 0x00A65017 0xC830176C 0x3A300800 */
    DP3(R3,xz, v8.xyyw, v8.xyzx);

  /* Slot 36: 0x00000000 0x084D981B 0x8A47791C 0x796F0800 */
    MUL(_temp_vec,xw, v12, -c[108].xzxw);
  RSQ(R1,xyzw, c[108].y);
  R6.xw = _temp_vec.xw;

  /* Slot 37: 0x00000000 0x02F68508 0xCE3AB36E 0x2A120800 */
    MOV(R1,z, v2.wyzw);

  /* Slot 38: 0x00000000 0x01696850 0x9C36C96E 0xBA000802 */
    SLT(R0,xz, c[A0+75].yyx, R6);

  /* Slot 39: 0x00000000 0x0400EC37 0xCA367C6E 0xD08C383C */
    RCP(oB0,zw, -R11.x);
  RCP(R8,xy, -R11.x);

  /* Slot 40: 0x00000000 0x0209E5DE 0x3CA4366D 0x7051C834 */
    MOV(oPts,xy, -c[79].zyzw);
  MOV(R5,w, -c[79].zyzw);

  /* Slot 41: 0x00000000 0x0A4606AB 0x5EC8316D 0x336AA82C */
    MUL(_temp_vec,zw, c[48].zzzw, -v3.yzyx);
  EXP(oFog,xy, c[48].y);
  EXP(R1,xz, c[48].y);
  R6.zw = _temp_vec.zw;

  /* Slot 42: 0x00000000 0x05315B19 0x28AF5065 0x390F0800 */
    MIN(_temp_vec,xw, -v13.xyzy, v13.yyyw);
  RCP(R1,xyzw, c[138].x);
  R0.xw = _temp_vec.xw;

  /* Slot 43: 0x00000000 0x010C3116 0x743E086D 0xB5A00802 */
    DST(R10,yw, -R7.xyyz, R0.xyw);

  /* Slot 44: 0x00000000 0x00B7FE3A 0x35B6DCAF 0x25A0F848 */
    DP3(oT0,xyzw, R3.xwz, c[191].wyzw);
  DP3(R10,yw, R3.xwz, c[191].wyzw);

  /* Slot 45: 0x00000000 0x0A250259 0xCE32B86D 0xD9997840 */
    MOV(oB1,yzw, c[40].yyzy);
  MOV(_temp_vec,xw, c[40].yyzy);
  EXP(R1,xw, R7.x);
  R9.xw = _temp_vec.xw;

  /* Slot 46: 0x00000000 0x0131251A 0xBB667C52 0x3B900802 */
    MIN(R9,xzw, -v2.xyz, -c[A0+137].zwxw);

  /* Slot 47: 0x00000000 0x0A23E41B 0x846EB8F5 0x1DA30800 */
    MOV(_temp_vec,xyw, R8);
  EXP(R1,zw, R4.x);
  R10.xyw = _temp_vec.xyw;

  /* Slot 48: 0x00000000 0x0417EB3B 0x5DB4ECFC 0xD0B10800 */
    RCP(R11,w, -R3.x);

  /* Slot 49: 0x00000000 0x014AD76C 0x36BE7CED 0x31400800 */
    MAX(R4,w, -R3.yzwx, -c[86].yyw);

  /* Slot 50: 0x00000000 0x07155300 0x8A360B45 0xA1AD5848 */
    DST(oT0,yw, -v9.x, -R0);
  DST(_temp_vec,w, -v9.x, -R0);
  RCC(R1,xyw, v9.w);
  R10.w = _temp_vec.w;

  /* Slot 51: 0x00000000 0x0E50821B 0x3DA2EC09 0x7714B850 */
    MUL(oT1,xzw, c[132], R7.wyxy);
  LIT(R1,y, -c[132].xxxz);

  /* Slot 52: 0x00000000 0x0102C01F 0x3E17102F 0x27600800 */
    DST(R6,yzw, c[22].xyw, -v0.xxzw);

  /* Slot 53: 0x00000000 0x0702781B 0x28977C64 0xF86F5828 */
    DST(oFog,xy, v12, c[19].yxzw);
  DST(_temp_vec,x, v12, c[19].yxzw);
  RCC(R1,xyzw, -c[19].x);
  R6.x = _temp_vec.x;

  /* Slot 54: 0x00000000 0x00CC5E1C 0x8B36686E 0xFC000800 */
    DPH(R0,xy, v15.xywx, -R3.zyzw);

  /* Slot 55: 0x00000000 0x0235733B 0x4836506A 0xE8AC7802 */
    MOV(_temp_r12,yzw, -v9.xwzw);
  MOV(_temp_vec,x, -v9.xwzw);
  MOV(R1,xy, v9.xyz);
  R10.x = _temp_vec.x;
  oPos.yzw = _temp_r12.yzw;

  /* Slot 56: 0x00000000 0x0556331B 0x28374B51 0xBDAF6840 */
    MAX(oB1,yz, -v9, R10);
  MAX(_temp_vec,xyw, -v9, R10);
  RCP(R1,xyzw, c[177].w);
  R10.xyw = _temp_vec.xyw;

  /* Slot 57: 0x00000000 0x006A243F 0xAE3019EC 0x52000802 */
    ADD(R0,z, c[A0+81].xw, R1.ywzw);

  /* Slot 58: 0x00000000 0x07A6F730 0x5D16507C 0xF02D0800 */
    ARL(_temp_addr, -c[55].xwx);
  RCC(R1,xyw, c[55].x);
  A0 = _temp_addr;

  /* Slot 59: 0x00000000 0x05747D93 0xB7FF5569 0xE2B20800 */
    SLT(_temp_vec,z, -R11.zyxw, -v14.w);
  RCP(R1,z, -v14.y);
  R11.z = _temp_vec.z;

  /* Slot 60: 0x00000000 0x08ED741A 0xCE16684C 0xA311183C */
    RSQ(oB0,w, v10.x);
  RSQ(R1,w, v10.x);

  /* Slot 61: 0x00000000 0x09AFD80B 0x4EB98E69 0x50740802 */
    ARL(_temp_addr, c[A0+126].xxzw);
  RSQ(R1,y, -R5.z);
  A0 = _temp_addr;

  /* Slot 62: 0x00000000 0x0D265D1B 0x447E2CDE 0x22090800 */
    MIN(_temp_vec,z, -R4, R1.xw);
  LOG(R1,xw, -v14.x);
  R0.z = _temp_vec.z;

  /* Slot 63: 0x00000000 0x092CF917 0xB637306F 0x1D9E0800 */
    MIN(_temp_vec,xyw, -R11.xyyw, -v12);
  RSQ(R1,xyz, R12.x);
  R9.xyw = _temp_vec.xyw;

  /* Slot 64: 0x00000000 0x00897817 0x4667944E 0xB8A05828 */
    MAD(oFog,xy, R4.xyyw, -v12.xwxw, -c[75].xyxw);
  MAD(R10,x, R4.xyyw, -v12.xwxw, -c[75].xyxw);

  /* Slot 65: 0x00000000 0x0D2619E8 0x2E16D8CF 0x2D9A0800 */
    MIN(_temp_vec,xyw, -c[48].wzzx, -c[48].xxzw);
  LOG(R1,xz, v12.x);
  R9.xyw = _temp_vec.xyw;

  /* Slot 66: 0x00000000 0x0062E41B 0x382F506C 0xFA90C860 */
    ADD(oT3,xy, v2, c[23]);
  ADD(R9,xz, v2, c[23]);

  /* Slot 67: 0x00000000 0x0AA961D8 0x7C379C6F 0x1C740800 */
    DP3(_temp_vec,xy, -c[75].wyzx, c[75]);
  EXP(R1,y, -R12.x);
  R7.xy = _temp_vec.xy;

  /* Slot 68: 0x00000000 0x0B27133B 0x5A37946C 0x1FB1584C */
    MIN(_temp_vec,xyzw, -v9.xwzw, -v9);
  EXP(oT0,yw, -R0.x);
  EXP(R1,w, -R0.x);
  R11.xyzw = _temp_vec.xyzw;

  /* Slot 69: 0x00000000 0x006BA057 0x3C2F148A 0xAD309802 */
    ADD(_temp_r12,xw, c[A0+93].yyyw, -v0.xzxz);
  ADD(R3,xyw, c[A0+93].yyyw, -v0.xzxz);
  oPos.xw = _temp_r12.xw;

  /* Slot 70: 0x00000000 0x0B93B620 0x5436E800 0x25320800 */
    SGE(_temp_vec,yw, R5.xzx, R7);
  EXP(R1,z, v11.x);
  R3.yw = _temp_vec.yw;

  /* Slot 71: 0x00000000 0x0961B3F8 0xB635506D 0x3849C848 */
    SLT(oT0,xy, -R11.wwzx, -v9.xyz);
  SLT(_temp_vec,x, -R11.wwzx, -v9.xyz);
  RSQ(R1,xw, c[13].x);
  R4.x = _temp_vec.x;

  /* Slot 72: 0x00000000 0x00302E3B 0xBC544CAF 0x31504860 */
    MOV(oT3,y, c[129].xwzw);
  MOV(R5,w, c[129].xwzw);

  /* Slot 73: 0x00000000 0x024D5014 0x38A534EF 0x26820802 */
    MUL(_temp_vec,yz, v8.xyyx, v8.yyxz);
  MOV(R1,z, -v8.xwzw);
  R8.yz = _temp_vec.yz;

  /* Slot 74: 0x00000000 0x0163B50F 0x44335C6D 0xD4B00802 */
    SLT(R11,y, -R4.xxw, c[A0+29].xyzy);

  /* Slot 75: 0x00000000 0x016AE6CB 0x66325068 0xF1B0A838 */
    SLT(oB0,xz, R6.wxzw, -v3.xyzy);
  SLT(R11,w, R6.wxzw, -v3.xyzy);

  /* Slot 76: 0x00000000 0x00D09E5C 0x547714B9 0x5D200800 */
    DPH(R2,xyw, R5.yywx, v15.xwzw);

  /* Slot 77: 0x00000000 0x0EB2FC55 0x442F946C 0x9D7B0802 */
    DP3(_temp_vec,xyw, R4.y, v14.xyyw);
  LIT(R1,xzw, -R2);
  R7.xyw = _temp_vec.xyw;

  /* Slot 78: 0x00000000 0x012D4527 0x582F346C 0x7780B800 */
    MIN(_temp_r12,xzw, -v2.xzyw, v2.xyyw);
  MIN(R8,yzw, -v2.xzyw, v2.xyyw);
  oPos.xzw = _temp_r12.xzw;

  /* Slot 79: 0x00000000 0x0C841329 0x6E30106C 0x717E3800 */
    MAD(_temp_r12,zw, -c[32].xzzy, -v9.xyzx, c[32].x);
  MAD(_temp_vec,w, -c[32].xzzy, -v9.xyzx, c[32].x);
  LOG(R1,xyz, c[32].x);
  R7.w = _temp_vec.w;
  oPos.zw = _temp_r12.zw;

  /* Slot 80: 0x00000000 0x006D4813 0x962F547E 0x6AB00802 */
    ADD(R11,xz, R9.xyxw, -v4.xyw);

  /* Slot 81: 0x00000000 0x06F45A3B 0x1633336B 0x1E5D1830 */
    DP4(oPts,w, R1.xwzw, -v13.xyzy);
  DP4(_temp_vec,xyz, R1.xwzw, -v13.xyzy);
  RCC(R1,xyw, R12.w);
  R5.xyz = _temp_vec.xyz;

  /* Slot 82: 0x00000000 0x014A113A 0x68312CEC 0x21705830 */
    MAX(oPts,yw, -v8.xwz, R9.xyzx);
  MAX(R7,w, -v8.xwz, R9.xyzx);

  /* Slot 83: 0x00000000 0x0C946E2A 0x5F326865 0xFD3FA834 */
    MAD(_temp_vec,xyw, c[163].xz, -R3.zyzy, c[163].x);
  LOG(oPts,xz, c[163].x);
  LOG(R1,xyzw, c[163].x);
  R3.xyw = _temp_vec.xyw;

  /* Slot 84: 0x00000000 0x04CC2388 0x96572865 0x6CB90800 */
    DPH(_temp_vec,xy, -R9.zxzx, -R9.xzzw);
  RCP(R1,xw, v1.x);
  R11.xy = _temp_vec.xy;

  /* Slot 85: 0x00000000 0x0654353B 0x0A310C76 0x1D470800 */
    MUL(_temp_vec,xyw, -v10.xwzw, -R8.xyzx);
  RCC(R1,yzw, -R8.x);
  R4.xyw = _temp_vec.xyw;

  /* Slot 86: 0x00000000 0x03A1FA1B 0x7826D468 0xB08F0800 */
    ARL(_temp_addr, v13);
  MOV(R1,xyzw, -c[15].xyz);
  A0 = _temp_addr;

  /* Slot 87: 0x00000000 0x03058E5F 0x6A2ED464 0x9B350802 */
    DST(_temp_vec,xzw, v7.yyw, -v7.xyyw);
  MOV(R1,yw, -R2.xyzy);
  R3.xzw = _temp_vec.xzw;

  /* Slot 88: 0x00000000 0x060FF699 0xACB0F76C 0xD08EA844 */
    RCC(oB1,xz, -R3.w);
  RCC(R8,xyz, -R3.w);

  /* Slot 89: 0x00000000 0x0884762B 0x74266C6D 0xE2153854 */
    RSQ(oT1,zw, -v11.x);
  RSQ(R1,yw, -v11.x);

  /* Slot 90: 0x00000000 0x0569E7D9 0x5A34BAA6 0xFB5D0800 */
    SLT(_temp_vec,xzw, -v3.wyzy, -c[79].xyz);
  RCP(R1,xyw, c[79].z);
  R5.xzw = _temp_vec.xzw;

  /* Slot 91: 0x00000000 0x0A408A39 0x7E0F6B0C 0xAD9CC826 */
    MUL(_temp_vec,xyw, c[A0+4].xwzy, -R11.xxyw);
  EXP(oD1,xy, v5.w);
  EXP(R1,xy, v5.w);
  R9.xyw = _temp_vec.xyw;

  /* Slot 92: 0x00000000 0x01A9291B 0x453AD4AA 0x90500800 */
    ARL(A0, -R4);

  /* Slot 93: 0x00000000 0x06461F3B 0x683279ED 0xE81E0800 */
    RCC(R1,xyz, v15.y);

  /* Slot 94: 0x00000000 0x018A071F 0xAC36D060 0xF4100800 */
    SGE(R1,y, -c[80].xyw, v3);

  /* Slot 95: 0x00000000 0x0B2CC17B 0xAB37914D 0xBAAB0800 */
    MIN(_temp_vec,xz, -v0.ywzw, -v0.zyzw);
  EXP(R1,xzw, c[102].y);
  R10.xz = _temp_vec.xz;

  /* Slot 96: 0x00000000 0x0020571B 0xC8B67F2E 0xF9300800 */
    MOV(R3,xw, -v11);

  /* Slot 97: 0x00000000 0x0671CBD7 0x15F4BC2C 0x1DBEE83A */
    ADD(oB0,xyz, -R1.wyyw, -R0.x);
  ADD(_temp_vec,xyw, -R1.wyyw, -R0.x);
  RCC(R1,xyz, -R0.x);
  R11.xyw = _temp_vec.xyw;

  /* Slot 98: 0x00000000 0x0A040099 0x94363862 0x10590802 */
    EXP(R5,xw, R8.x);

  /* Slot 99: 0x00000000 0x00E2B208 0x462E38B3 0x1610C81A */
    DP4(oD0,xy, R4.xxzx, -c[A0+21].xyyw);
  DP4(R1,yz, R4.xxzx, -c[A0+21].xyyw);

  /* Slot 100: 0x00000000 0x07B39D07 0x37B58C6D 0xB04C0802 */
    ARL(_temp_addr, -R3.xxyw);
  RCC(R1,xy, -c[A0+156].x);
  A0 = _temp_addr;

  /* Slot 101: 0x00000000 0x09871B05 0xABB6106E 0x7D460802 */
    SGE(_temp_vec,xyw, -v13.xxy, -v13.wyzw);
  RSQ(R1,yz, c[A0+56].x);
  R4.xyw = _temp_vec.xyw;

  /* Slot 102: 0x00000000 0x01854B1F 0x686178E9 0x6AA00800 */
    SGE(R10,xz, -v5.xyw, c[42].xwx);

  /* Slot 103: 0x00000000 0x0AAA9312 0x95060CAE 0xF7AD0800 */
    DP3(_temp_vec,yzw, -R9.xyxz, R0.zxxw);
  EXP(R1,xyw, -c[84].x);
  R10.yzw = _temp_vec.yzw;

  /* Slot 104: 0x00000000 0x08C70413 0x8E72936C 0x63AB0800 */
    DPH(_temp_vec,zw, c[56].xyxw, -v2.xwzy);
  RSQ(R1,xzw, v2.w);
  R10.zw = _temp_vec.zw;

  /* Slot 105: 0x00000000 0x012E5A5A 0x3C125F6C 0x35A00800 */
    MIN(R10,yw, c[114].yyz, c[114].xxzy);

  /* Slot 106: 0x00000000 0x00522ABB 0x08D1136C 0x39200800 */
    MUL(R2,xw, v5.zwzw, v5.yzzx);

  /* Slot 107: 0x00000000 0x056F771C 0x7677336E 0x96A80800 */
    SLT(_temp_vec,yz, -R7.xywx, -v11.xwzw);
  RCP(R1,x, R10.w);
  R10.yz = _temp_vec.yz;

  /* Slot 108: 0x00000000 0x090FF20B 0x3AB47F7E 0x134CB82C */
    DST(_temp_vec,zw, v9.xxzw, -c[127].yyz);
  RSQ(oFog,xyz, -R8.w);
  RSQ(R1,xy, -R8.w);
  R4.zw = _temp_vec.zw;

  /* Slot 109: 0x00000000 0x00B67BEB 0x0A32946C 0x7E700800 */
    DP3(R7,xyz, -v13.wzzw, -v13.xyzy);

  /* Slot 110: 0x00000000 0x07B5961F 0x3C275B6E 0x20930802 */
    ARL(_temp_addr, c[A0+172].xyw);
  RCC(R1,zw, v11.w);
  A0 = _temp_addr;

  /* Slot 111: 0x00000000 0x00221B4B 0x4BB72E66 0x6DB01828 */
    MOV(oFog,x, -v13.yxzw);
  MOV(R11,xyw, -v13.yxzw);

  /* Slot 112: 0x00000000 0x0BA60612 0x0850536D 0x708A0800 */
    ARL(_temp_addr, v3.xyxz);
  EXP(R1,xz, c[48].w);
  A0 = _temp_addr;

  /* Slot 113: 0x00000000 0x06CFDBEB 0x7C55325D 0xA20A0802 */
    DPH(_temp_vec,z, -c[A0+126].wzzw, v13.xz);
  RCC(R1,xz, v13.z);
  R0.z = _temp_vec.z;

  /* Slot 114: 0x00000000 0x078A3A17 0x7E30DC6C 0x7B2E0800 */
    SGE(_temp_vec,xzw, c[81].xyyw, -c[81].xyzx);
  RCC(R1,xyz, -c[81].x);
  R2.xzw = _temp_vec.xzw;

  /* Slot 115: 0x00000000 0x01B4761B 0xC6B0D27F 0x10200800 */
    ARL(A0, R12);

  /* Slot 116: 0x00000000 0x0AD1BA98 0x8444F55E 0x3E2C0800 */
    DPH(_temp_vec,xyz, R8.zyzx, v13.xzxz);
  EXP(R1,xy, -c[141].y);
  R2.xyz = _temp_vec.xyz;

  /* Slot 117: 0x00000000 0x01975513 0x8C342D6C 0x78700800 */
    SGE(R7,x, -c[186].xyxw, R1.xyz);

  /* Slot 118: 0x00000000 0x0190CF55 0x2C371375 0xA7005840 */
    SGE(oB1,yw, -c[134].y, v7);
  SGE(R0,yzw, -c[134].y, v7);

  /* Slot 119: 0x00000000 0x00C280CB 0x56377FF5 0x55107820 */
    DPH(oD1,yzw, R5.wxzw, -c[20]);
  DPH(R1,yw, R5.wxzw, -c[20]);

  /* Slot 120: 0x00000000 0x018137BB 0x0A38546C 0x19700800 */
    SGE(R7,xw, -v11.zwzw, -v11.xywx);

  /* Slot 121: 0x00000000 0x08366233 0x9B5E1CA0 0x71980800 */
    MOV(_temp_vec,w, v1.xwxw);
  RSQ(R1,x, -c[179].x);
  R9.w = _temp_vec.w;

  /* Slot 122: 0x00000000 0x0930443B 0x4E22EC53 0x3C580802 */
    MIN(_temp_vec,xy, c[A0+130].xwzw, -R7.xyxy);
  RSQ(R1,x, -c[A0+130].x);
  R5.xy = _temp_vec.xy;

  /* Slot 123: 0x00000000 0x0061C118 0x8B14FE44 0x3F100800 */
    ADD(R1,xyzw, -v0.xyzx, -c[14].zyxy);

  /* Slot 124: 0x00000000 0x062B381B 0x1D973C6F 0x23BC0802 */
    MOV(_temp_vec,zw, c[A0+89]);
  RCC(R1,xy, -v12.x);
  R11.zw = _temp_vec.zw;

  /* Slot 125: 0x00000000 0x00D75113 0xA8B7298A 0xF9500802 */
    DPH(R5,xw, -v8.xyxw, R9.yyzw);

  /* Slot 126: 0x00000000 0x0B56BE29 0xB5503752 0xA3718864 */
    MAX(_temp_vec,zw, R11.xzzy, v15.zzzx);
  EXP(oT3,x, -v15.w);
  EXP(R1,w, -v15.w);
  R7.zw = _temp_vec.zw;

  /* Slot 127: 0x00000000 0x0F87DD27 0x482F948C 0x5B220800 */
    SGE(_temp_vec,xzw, -v14.xzyw, v14.xyyw);
  LIT(R1,z, -R1.xzxw);
  R2.xzw = _temp_vec.xzw;

  /* Slot 128: 0x00000000 0x01B6311B 0x6623486E 0x90500800 */
    ARL(A0, -R6);

  /* Slot 129: 0x00000000 0x00C0619B 0xCA379D6C 0x13B00800 */
    DPH(R11,zw, -v0.zyzw, -c[3]);

  /* Slot 130: 0x00000000 0x0C892A51 0x86153162 0xB934D858 */
    MAD(oT2,xyw, R8.yyxy, -v5.xxz, c[73].y);
  MAD(_temp_vec,xw, R8.yyxy, -v5.xxz, c[73].y);
  LOG(R1,y, c[73].y);
  R3.xw = _temp_vec.xw;

  /* Slot 131: 0x00000000 0x01B5F419 0x4B3618B4 0xB0A00800 */
    ARL(A0, v10.xyzy);

  /* Slot 132: 0x00000000 0x06C68ECB 0x8C86106F 0x237B0802 */
    DPH(_temp_vec,zw, c[A0+52].wxzw, v7.yxxw);
  RCC(R1,xzw, v7.x);
  R7.zw = _temp_vec.zw;

  /* Slot 133: 0x00000000 0x0A223A23 0xBA533C94 0x973B9844 */
    MOV(_temp_vec,yzw, v13.xzxw);
  EXP(oB1,xw, -R2.x);
  EXP(R1,xzw, -R2.x);
  R3.yzw = _temp_vec.yzw;

  /* Slot 134: 0x00000000 0x0C453B1D 0x2657892C 0x6B560800 */
    MUL(_temp_vec,xzw, -R2.xywy, -R12.xzzw);
  LOG(R1,yz, v13.y);
  R5.xzw = _temp_vec.xzw;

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
