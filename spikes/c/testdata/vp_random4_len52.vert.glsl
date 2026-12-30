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
  /* Slot 0: 0x00000000 0x0F36F93A 0xB5D0386F 0x1D1F0802 */
    LIT(R1,xyzw, R12);

  /* Slot 1: 0x00000000 0x026CBB19 0x77F7546C 0x791C0800 */
    MOV(R1,xy, -c[101]);

  /* Slot 2: 0x00000000 0x012A943B 0x8E567499 0x53300800 */
    MIN(R3,zw, c[84].xwzw, -v10.xzzw);

  /* Slot 3: 0x00000000 0x014BD81D 0x6E36080D 0x5BA00802 */
    MAX(R10,xzw, c[A0+94].xywy, -R0);

  /* Slot 4: 0x00000000 0x010F0D09 0x963B884C 0x69501800 */
    DST(_temp_r12,w, -R9.xxzy, -R12.xywy);
  DST(R5,xw, -R9.xxzy, -R12.xywy);
  oPos.w = _temp_r12.w;

  /* Slot 5: 0x00000000 0x00B0B3EF 0x65B0A884 0x2CA07858 */
    DP3(oT2,yzw, -R6.wzw, R5.wyzx);
  DP3(R10,xy, -R6.wzw, R5.wyzx);

  /* Slot 6: 0x00000000 0x0AAE90B7 0x3766F56E 0xD75AC83C */
    DP3(_temp_vec,yzw, R3.zwyw, -v8.zwxw);
  EXP(oB0,xy, -R11.y);
  EXP(R1,xz, -R11.y);
  R5.yzw = _temp_vec.yzw;

  /* Slot 7: 0x00000000 0x018E871B 0xC5362D2E 0xD6100802 */
    SGE(R1,yz, -R12, R1.zyzw);

  /* Slot 8: 0x00000000 0x04113B12 0x8426CCD5 0xA0760802 */
    RCP(R7,yz, -v13.x);

  /* Slot 9: 0x00000000 0x010D9B07 0x6EA058A6 0xF5707820 */
    DST(oD1,yzw, -c[108].xxyw, -c[108].yyx);
  DST(R7,yw, -c[108].xxyw, -c[108].yyx);

  /* Slot 10: 0x00000000 0x0C8E4EE9 0x48281CE0 0x358C0800 */
    MAD(_temp_vec,yw, v7.wzzy, c[114].xyyx, -c[114].x);
  LOG(R1,xy, -c[114].x);
  R8.yw = _temp_vec.yw;

  /* Slot 11: 0x00000000 0x0026C01B 0x9E166CE1 0xE2800800 */
    MOV(R8,z, c[54]);

  /* Slot 12: 0x00000000 0x0A06F4CF 0xA5B494E8 0x107F0802 */
    EXP(R7,xyzw, -R0.x);

  /* Slot 13: 0x00000000 0x00A9C41B 0x3437386C 0xE370B818 */
    DP3(oD0,xzw, R3, c[78]);
  DP3(R7,zw, R3, c[78]);

  /* Slot 14: 0x00000000 0x0084B329 0x9E7F3261 0xA4600800 */
    MAD(R6,y, -c[37].xzzy, -v9.xw, v9.zyzx);

  /* Slot 15: 0x00000000 0x0047AE28 0x9CF148EC 0xF990F860 */
    MUL(oT3,xyzw, c[61].xzzx, R10.ywzx);
  MUL(R9,xw, c[61].xzzx, R10.ywzx);

  /* Slot 16: 0x00000000 0x0176101B 0x6C16DA95 0x9890B800 */
    SLT(_temp_r12,xzw, c[176], c[176].xxzw);
  SLT(R9,x, c[176], c[176].xxzw);
  oPos.xzw = _temp_r12.xzw;

  /* Slot 17: 0x00000000 0x0343105B 0x086F1040 0xA7B46828 */
    MAX(oFog,xy, v8.yyzw, v8.xwyw);
  MAX(_temp_vec,yzw, v8.yyzw, v8.xwyw);
  MOV(R1,y, v8.xyx);
  R11.yzw = _temp_vec.yzw;

  /* Slot 18: 0x00000000 0x002E395B 0x9A28F84B 0x1E200800 */
    MOV(R2,xyz, -v12.yyzw);

  /* Slot 19: 0x00000000 0x008F21D3 0xB9318C70 0xDA306828 */
    MAD(oFog,xy, -v0.wyxw, R12.zyzx, -R3.xywx);
  MAD(R3,xz, -v0.wyxw, R12.zyzx, -R3.xywx);

  /* Slot 20: 0x00000000 0x0483E617 0xB796116C 0xE5240800 */
    MAD(_temp_vec,yw, R11.xyyw, -v3.wxzw, v3.y);
  RCP(R1,y, v3.y);
  R2.yw = _temp_vec.yw;

  /* Slot 21: 0x00000000 0x00CDC313 0x6C0E2C2D 0x7E305838 */
    DPH(oB0,yw, -c[110].xyxw, R1.xxyw);
  DPH(R3,xyz, -c[110].xyxw, R1.xxyw);

  /* Slot 22: 0x00000000 0x05846619 0x78369456 0x227A6860 */
    SGE(oT3,yz, v3.xyzy, v3);
  SGE(_temp_vec,z, v3.xyzy, v3);
  RCP(R1,xz, -v3.x);
  R7.z = _temp_vec.z;

  /* Slot 23: 0x00000000 0x01849E08 0x1E3EF642 0xD6A00800 */
    SGE(R10,yz, c[36].xxzx, -v15.xyw);

  /* Slot 24: 0x00000000 0x026DE41B 0xB6362AEC 0x13B10800 */
    ADD(_temp_vec,zw, R11, R0.zwzw);
  MOV(R1,w, R0.zwzw);
  R11.zw = _temp_vec.zw;

  /* Slot 25: 0x00000000 0x0F6CBF6A 0x542EB040 0x72280800 */
    SLT(_temp_vec,z, -R5.yz, v15.xyyw);
  LIT(R1,x, c[101].xyx);
  R2.z = _temp_vec.z;

  /* Slot 26: 0x00000000 0x01A05B33 0xC872E86D 0x20400800 */
    ARL(A0, -v13.xwxw);

  /* Slot 27: 0x00000000 0x0EC8E553 0x88279D6C 0x113C0802 */
    DPH(_temp_vec,w, -v2.yyxw, c[A0+71].xyxw);
  LIT(R1,xy, -R0.yyzw);
  R3.w = _temp_vec.w;

  /* Slot 28: 0x00000000 0x06051F0B 0x2B412821 0x607F483E */
    RCC(oB0,y, v15.x);
  RCC(R7,xyzw, v15.x);

  /* Slot 29: 0x00000000 0x04D1C7D3 0x682E8C47 0x299F0800 */
    DPH(_temp_vec,xw, -v3.wyxw, R4.xyyw);
  RCP(R1,xyzw, -v3.x);
  R9.xw = _temp_vec.xw;

  /* Slot 30: 0x00000000 0x05A3939B 0xCE32EE9C 0xD0580800 */
    ARL(_temp_addr, -c[28].zyzw);
  RCP(R1,x, -R3.z);
  A0 = _temp_addr;

  /* Slot 31: 0x00000000 0x0032B11A 0x0EA6706D 0x54700800 */
    MOV(R7,y, -c[149].xyz);

  /* Slot 32: 0x00000000 0x0583EAD9 0xBB16946D 0xFB9A0800 */
    SGE(_temp_vec,xzw, v5.wyzy, -v5.zxzw);
  RCP(R1,xz, -c[31].x);
  R9.xzw = _temp_vec.xzw;

  /* Slot 33: 0x00000000 0x017095EE 0x0D3618A1 0x12200800 */
    SLT(R2,z, -c[132].wzwz, c[132].zyzw);

  /* Slot 34: 0x00000000 0x0C116224 0x1A26C96E 0xE032C834 */
    LOG(oPts,xy, v1.y);
  LOG(R3,z, v1.y);

  /* Slot 35: 0x00000000 0x0051EA5F 0xC61052AD 0xB4600800 */
    MUL(R6,y, R12.yyw, -v5.xxzx);

  /* Slot 36: 0x00000000 0x0D90E29B 0xBC037D61 0xA1B10800 */
    SGE(_temp_vec,w, c[135].zyzw, c[135].xxxy);
  LOG(R1,w, -v1.y);
  R11.w = _temp_vec.w;

  /* Slot 37: 0x00000000 0x0089630A 0x8D80D82D 0xB6A00800 */
    MAD(R10,yz, -c[75].xxz, c[75].wx, c[75].xxzw);

  /* Slot 38: 0x00000000 0x0A29511B 0xC43913B5 0x63660800 */
    MOV(_temp_vec,zw, -R12);
  EXP(R1,yz, v8.w);
  R6.zw = _temp_vec.zw;

  /* Slot 39: 0x00000000 0x0A91B01B 0x66310E0D 0xD473483A */
    MAD(oB0,y, R6, -R8.xyzx, -R7.z);
  MAD(_temp_vec,y, R6, -R8.xyzx, -R7.z);
  EXP(R1,zw, -R7.z);
  R7.y = _temp_vec.y;

  /* Slot 40: 0x00000000 0x0572A63B 0xCC4E484E 0xF55B985E */
    SLT(_temp_vec,yw, c[A0+149].xwzw, R2.xzyw);
  RCP(oT2,xw, c[A0+149].x);
  RCP(R1,xzw, c[A0+149].x);
  R5.yw = _temp_vec.yw;

  /* Slot 41: 0x00000000 0x003450D4 0x3C36096E 0x52300802 */
    MOV(R3,z, c[A0+162].wyyx);

  /* Slot 42: 0x00000000 0x02AE9B0B 0x3DBA536C 0x5D37985E */
    DP3(_temp_vec,xyw, -c[A0+116].xxzw, v13.wywy);
  MOV(oT2,xw, R1.wyzw);
  MOV(R1,yzw, R1.wyzw);
  R3.xyw = _temp_vec.xyw;

  /* Slot 43: 0x00000000 0x08B48459 0x98F6DC6C 0x260D0800 */
    DP3(_temp_vec,yz, v2.yyzy, c[164].ywzw);
  RSQ(R1,xyw, -v2.x);
  R0.yz = _temp_vec.yz;

  /* Slot 44: 0x00000000 0x08287217 0x3E26E80A 0x960A0800 */
    MOV(_temp_vec,yz, c[67].xyyw);
  RSQ(R1,xz, R10.x);
  R0.yz = _temp_vec.yz;

  /* Slot 45: 0x00000000 0x00E31A11 0x0C422E6E 0x6DB00800 */
    DP4(R11,xyw, c[24].xyxy, R1.xzxy);

  /* Slot 46: 0x00000000 0x0083E293 0x3AD7182E 0x24900800 */
    MAD(R9,y, v1.zyxw, -c[31].yzzw, v1.xxzw);

  /* Slot 47: 0x00000000 0x004BE81A 0x5C31107C 0x3A10A828 */
    MUL(oFog,xy, c[95].xyz, v4.xyzx);
  MUL(R1,xz, c[95].xyz, v4.xyzx);

  /* Slot 48: 0x00000000 0x036E7915 0x66373AE5 0x19A90800 */
    SLT(_temp_vec,xw, -R6.xy, -c[115]);
  MOV(R1,xw, R4.zwzy);
  R10.xw = _temp_vec.xw;

  /* Slot 49: 0x00000000 0x04844312 0x2B325A6F 0x1677F824 */
    MAD(_temp_vec,yz, -v1.xyxz, -c[34].zyzy, R12.z);
  RCP(oD1,xyzw, R12.z);
  RCP(R1,yzw, R12.z);
  R7.yz = _temp_vec.yz;

  /* Slot 50: 0x00000000 0x0C76A395 0x96BD54E8 0x39850800 */
    ADD(_temp_vec,xw, -R9.zy, -c[181].x);
  LOG(R1,yw, -c[181].x);
  R8.xw = _temp_vec.xw;

  /* Slot 51: 0x00000000 0x00EC001B 0x0836186C 0x1000F801 */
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
