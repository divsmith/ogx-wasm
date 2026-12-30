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
  /* Slot 0: 0x00000000 0x022EDB0B 0x8536556D 0x61853800 */
    MOV(_temp_r12,zw, -R8.xxzw);
  MOV(_temp_vec,w, -R8.xxzw);
  MOV(R1,yw, -v13.yyzw);
  R8.w = _temp_vec.w;
  oPos.zw = _temp_r12.zw;

  /* Slot 1: 0x00000000 0x0246E305 0x082AFC60 0xB8A6785C */
    MUL(_temp_vec,x, -v1.xxy, c[55].xy);
  MOV(oT2,yzw, -c[55].xyzx);
  MOV(R1,yz, -c[55].xyzx);
  R10.x = _temp_vec.x;

  /* Slot 2: 0x00000000 0x0277135F 0xCC08B1EE 0xFC6B7802 */
    ADD(_temp_r12,yzw, -c[A0+184].yyw, c[A0+184].ywzw);
  ADD(_temp_vec,xy, -c[A0+184].yyw, c[A0+184].ywzw);
  MOV(R1,xzw, c[A0+184].ywzw);
  R6.xy = _temp_vec.xy;
  oPos.yzw = _temp_r12.yzw;

  /* Slot 3: 0x00000000 0x02864F13 0xAA6770ED 0x7D56484C */
    MAD(_temp_vec,xyw, -v7.xyxw, -v7.xwxw, c[50].xwzw);
  MOV(oT0,y, c[50].xwzw);
  MOV(R1,yz, c[50].xwzw);
  R5.xyw = _temp_vec.xyw;

  /* Slot 4: 0x00000000 0x02AA9217 0x851F992D 0x9E8F8800 */
    DP3(_temp_r12,x, R8.xyyw, c[84].zxw);
  DP3(_temp_vec,xyz, R8.xyyw, c[84].zxw);
  MOV(R1,xyzw, R6.yxzw);
  R8.xyz = _temp_vec.xyz;
  oPos.x = _temp_r12.x;

  /* Slot 5: 0x00000000 0x02D6A7DB 0x7638086E 0x3949785C */
    DPH(_temp_vec,xw, -R7.wyzw, -R0.xywx);
  MOV(oT2,yzw, c[181]);
  MOV(R1,xw, c[181]);
  R4.xw = _temp_vec.xw;

  /* Slot 6: 0x00000000 0x02E59883 0x36596A60 0x955E5800 */
    DP4(_temp_r12,yw, R3.zxxw, -R11.xzwx);
  DP4(_temp_vec,yw, R3.zxxw, -R11.xzwx);
  MOV(R1,xyz, R2.zyzx);
  R5.yw = _temp_vec.yw;
  oPos.yw = _temp_r12.yw;

  /* Slot 7: 0x00000000 0x030BB5D8 0x96300A88 0xB689E84C */
    DST(_temp_vec,yz, -R9.wyzx, -R0.xyzx);
  MOV(oT0,xyz, c[93].zzxz);
  MOV(R1,xw, c[93].zzxz);
  R8.yz = _temp_vec.yz;

  /* Slot 8: 0x00000000 0x0330779B 0x0FB0DC6D 0x5F958802 */
    MIN(_temp_r12,x, -c[A0+131].zyzw, -c[A0+131].wyzx);
  MIN(_temp_vec,xyzw, -c[A0+131].zyzw, -c[A0+131].wyzx);
  MOV(R1,yw, -R5);
  R9.xyzw = _temp_vec.xyzw;
  oPos.x = _temp_r12.x;

  /* Slot 9: 0x00000000 0x03411858 0xA93EB4EA 0xF12E685C */
    MAX(_temp_vec,w, v12.yyzx, v12.zyw);
  MOV(oT2,yz, -c[8].xwz);
  MOV(R1,xyz, -c[8].xwz);
  R2.w = _temp_vec.w;

  /* Slot 10: 0x00000000 0x0374CA11 0x3A373469 0x6A53B800 */
    SLT(_temp_r12,xzw, v5.xyxy, -v5);
  SLT(_temp_vec,xz, v5.xyxy, -v5);
  MOV(R1,zw, -v5.xyz);
  R5.xz = _temp_vec.xz;
  oPos.xzw = _temp_r12.xzw;

  /* Slot 11: 0x00000000 0x03801113 0xBE33746C 0x1F8F284C */
    SGE(_temp_vec,xyzw, -c[0].xyxw, -v8.xyzy);
  MOV(oT0,z, -R0);
  MOV(R1,xyzw, -R0);
  R8.xyzw = _temp_vec.xyzw;

  /* Slot 12: 0x00000000 0x03B69C1B 0xB4B7286C 0x600E0800 */
    ARL(_temp_addr, R11);
  MOV(R1,xyz, v14);
  A0 = _temp_addr;

  /* Slot 13: 0x00000000 0x04229D51 0x47A3947E 0x6CB96806 */
    MOV(_temp_vec,xy, -R4.yyxy);
  RCP(_temp_r12,yz, -v14.x);
  RCP(R1,xw, -v14.x);
  R11.xy = _temp_vec.xy;
  oPos.yz = _temp_r12.yz;

  /* Slot 14: 0x00000000 0x044AC61F 0x4724326E 0xD733F858 */
    MUL(oT2,xyzw, R4.xyw, -v3.zyxz);
  MUL(_temp_vec,yzw, R4.xyw, -v3.zyxz);
  RCP(R1,zw, R11.z);
  R3.yzw = _temp_vec.yzw;

  /* Slot 15: 0x00000000 0x046D5816 0x1B258C5F 0x213CA804 */
    ADD(_temp_vec,w, v12.xyyz, -v12.x);
  RCP(_temp_r12,xz, -v12.x);
  RCP(R1,xy, -v12.x);
  R3.w = _temp_vec.w;
  oPos.xz = _temp_r12.xz;

  /* Slot 16: 0x00000000 0x048FA8A3 0x65B7307C 0x1627784A */
    MAD(oT0,yzw, R6.zzxw, v4.wyzw, R0.x);
  MAD(_temp_vec,yz, R6.zzxw, v4.wyzw, R0.x);
  RCP(R1,yzw, R0.x);
  R2.yz = _temp_vec.yz;

  /* Slot 17: 0x00000000 0x04A96E19 0x28360C4D 0x2AA31804 */
    DP3(_temp_vec,xz, v7.xyzy, R0);
  RCP(_temp_r12,w, -v7.x);
  RCP(R1,zw, -v7.x);
  R10.xz = _temp_vec.xz;
  oPos.w = _temp_r12.w;

  /* Slot 18: 0x00000000 0x04C1AF3A 0x97B78A7D 0x6874485A */
    DPH(oT2,y, -R9.xwz, -R12.wyzw);
  DPH(_temp_vec,x, -R9.xwz, -R12.wyzw);
  RCP(R1,y, v7.z);
  R7.x = _temp_vec.x;

  /* Slot 19: 0x00000000 0x04E32783 0x2FF71E7F 0x26224804 */
    DP4(_temp_vec,yz, -c[25].zxxw, -c[25].wwzw);
  RCP(_temp_r12,y, -v3.z);
  RCP(R1,z, -v3.z);
  R2.yz = _temp_vec.yz;
  oPos.y = _temp_r12.y;

  /* Slot 20: 0x00000000 0x0513A458 0x8A4E4C75 0xB941A84A */
    DST(oT0,xz, v2.yyzx, -R2.xzyw);
  DST(_temp_vec,xw, v2.yyzx, -R2.xzyw);
  RCP(R1,w, -c[A0+157].x);
  R4.xw = _temp_vec.xw;

  /* Slot 21: 0x00000000 0x0524E825 0x8E161C5D 0xE6652804 */
    MIN(_temp_vec,yz, c[39].xzy, -c[39].xxzw);
  RCP(_temp_r12,z, -v4.x);
  RCP(R1,yw, -v4.x);
  R6.yz = _temp_vec.yz;
  oPos.z = _temp_r12.z;

  /* Slot 22: 0x00000000 0x05525E1B 0x2A1E986F 0x1D4EA858 */
    MAX(oT2,xz, v15, -c[146].xxw);
  MAX(_temp_vec,xyw, v15, -c[146].xxw);
  RCP(R1,xyz, R12.x);
  R4.xyw = _temp_vec.xyw;

  /* Slot 23: 0x00000000 0x05707E10 0x44B1902F 0x2648A804 */
    SLT(_temp_vec,yz, R4.xyx, v15.yyzx);
  RCP(_temp_r12,xz, v15.x);
  RCP(R1,x, v15.x);
  R4.yz = _temp_vec.yz;
  oPos.xz = _temp_r12.xz;

  /* Slot 24: 0x00000000 0x0594775B 0x9A726CFE 0xB318C848 */
    SGE(oT0,xy, -v11.yyzw, -R3.xwzy);
  RCP(R1,x, -c[163].x);

  /* Slot 25: 0x00000000 0x05A5E8C8 0x4A569F5F 0x204D0800 */
    ARL(_temp_addr, v4.wxzx);
  RCP(R1,xyw, -v4.w);
  A0 = _temp_addr;

  /* Slot 26: 0x00000000 0x0625B29B 0xB67EDC6C 0x2C42B800 */
    MOV(_temp_r12,xzw, R11.zyzw);
  MOV(_temp_vec,xy, R11.zyzw);
  RCC(R1,z, -v9.x);
  R4.xy = _temp_vec.xy;
  oPos.xzw = _temp_r12.xzw;

  /* Slot 27: 0x00000000 0x0647DA9F 0xA614C84D 0xA887A85C */
    MUL(_temp_vec,x, R10.zyw, -R6.xxz);
  RCC(oT2,xz, v13.x);
  RCC(R1,yzw, v13.x);
  R8.x = _temp_vec.x;

  /* Slot 28: 0x00000000 0x066D8BBB 0x0638B82E 0xF343F800 */
    ADD(_temp_r12,xyzw, -R0.zwzw, c[108].x);
  ADD(_temp_vec,zw, -R0.zwzw, c[108].x);
  RCC(R1,zw, c[108].x);
  R4.zw = _temp_vec.zw;
  oPos.xyzw = _temp_r12.xyzw;

  /* Slot 29: 0x00000000 0x068A341C 0xAA260D6D 0xBE55284C */
    MAD(_temp_vec,xyz, v10.xywx, -R0.xyxw, -c[81].y);
  RCC(oT0,z, -c[81].y);
  RCC(R1,yw, -c[81].y);
  R5.xyz = _temp_vec.xyz;

  /* Slot 30: 0x00000000 0x06A9101B 0xAA37345A 0xB8681800 */
    DP3(_temp_r12,w, v8, -v8);
  DP3(_temp_vec,x, v8, -v8);
  RCC(R1,x, -c[72].x);
  R6.x = _temp_vec.x;
  oPos.w = _temp_r12.w;

  /* Slot 31: 0x00000000 0x06D03106 0x6416186E 0x54A8A85C */
    DPH(_temp_vec,y, -R6.xxyz, c[129].xxzw);
  RCC(oT2,xz, R9.x);
  RCC(R1,x, R9.x);
  R10.y = _temp_vec.y;

  /* Slot 32: 0x00000000 0x06E77927 0x5C3734BE 0xF5494800 */
    DP4(_temp_r12,y, -c[59].xzyw, v12);
  DP4(_temp_vec,yw, -c[59].xzyw, v12);
  RCC(R1,xw, -c[59].x);
  R4.yw = _temp_vec.yw;
  oPos.y = _temp_r12.y;

  /* Slot 33: 0x00000000 0x0704BA9B 0x16306EA1 0x7B5D784E */
    DST(_temp_vec,xzw, R1.zyzw, -R3.xyzx);
  RCC(oT0,yzw, -c[A0+37].z);
  RCC(R1,xyw, -c[A0+37].z);
  R5.xzw = _temp_vec.xzw;

  /* Slot 34: 0x00000000 0x072D7E21 0x88005C88 0x7A519802 */
    MIN(_temp_r12,xw, v15.xzxy, c[A0+107].x);
  MIN(_temp_vec,xz, v15.xzxy, c[A0+107].x);
  RCC(R1,w, -c[A0+107].x);
  R5.xz = _temp_vec.xz;
  oPos.xw = _temp_r12.xw;

  /* Slot 35: 0x00000000 0x07471C1F 0x2C3715AE 0x9336585C */
    MAX(_temp_vec,zw, c[56].xyw, v14);
  RCC(oT2,yw, -R10.y);
  RCC(R1,yz, -R10.y);
  R3.zw = _temp_vec.zw;

  /* Slot 36: 0x00000000 0x076208D8 0x5AB749EC 0xFC2BF800 */
    SLT(_temp_r12,xyzw, v4.wyzx, -R10.yyzw);
  SLT(_temp_vec,xy, v4.wyzx, -R10.yyzw);
  RCC(R1,xzw, c[16].y);
  R2.xy = _temp_vec.xy;
  oPos.xyzw = _temp_r12.xyzw;

  /* Slot 37: 0x00000000 0x0789851B 0xC6370EEF 0x132AB84E */
    SGE(_temp_vec,zw, -R12, -R8);
  RCC(oT0,xzw, -R12.z);
  RCC(R1,xz, -R12.z);
  R2.zw = _temp_vec.zw;

  /* Slot 38: 0x00000000 0x07A239D9 0x68B32A69 0x90BB0802 */
    ARL(_temp_addr, -v12.wyzy);
  RCC(R1,xzw, R6.z);
  A0 = _temp_addr;

  /* Slot 39: 0x00000000 0x08272C1B 0x5854760E 0x271FA806 */
    RSQ(_temp_r12,xz, -v6.z);
  RSQ(R1,xyzw, -v6.z);
  oPos.xz = _temp_r12.xz;

  /* Slot 40: 0x00000000 0x084F6E17 0x0C713098 0xE8B1C85A */
    MUL(oT2,xy, c[A0+123].xyyw, v7.xwzx);
  MUL(_temp_vec,x, c[A0+123].xyyw, v7.xwzx);
  RSQ(R1,w, v7.x);
  R11.x = _temp_vec.x;

  /* Slot 41: 0x00000000 0x086D3413 0xC83688FD 0x2276B804 */
    ADD(_temp_vec,z, v10.xyxw, v10.x);
  RSQ(_temp_r12,xzw, v10.x);
  RSQ(R1,yz, v10.x);
  R7.z = _temp_vec.z;
  oPos.xzw = _temp_r12.xzw;

  /* Slot 42: 0x00000000 0x088D4B09 0xA456CC21 0xDDB82848 */
    MAD(oT0,z, -R10.xxzy, R6.xzzw, -R7.x);
  MAD(_temp_vec,xyw, -R10.xxzy, R6.xzzw, -R7.x);
  RSQ(R1,x, -R7.x);
  R11.xyw = _temp_vec.xyw;

  /* Slot 43: 0x00000000 0x08B25597 0x3AAF98C9 0xA6512804 */
    DP3(_temp_vec,yz, -v10.zyyw, -c[146].yyyw);
  RSQ(_temp_r12,z, v10.x);
  RSQ(R1,w, v10.x);
  R5.yz = _temp_vec.yz;
  oPos.z = _temp_r12.z;

  /* Slot 44: 0x00000000 0x08CDCC1B 0x8736706E 0xD3AFC858 */
    DPH(oT2,xy, R8, -v6.zyzw);
  DPH(_temp_vec,zw, R8, -v6.zyzw);
  RSQ(R1,xyzw, R11.x);
  R10.zw = _temp_vec.zw;

  /* Slot 45: 0x00000000 0x08F1DC97 0xA429353E 0x9822F804 */
    DP4(_temp_vec,x, R10.zyyw, v14.xyyx);
  RSQ(_temp_r12,xyzw, -R10.y);
  RSQ(R1,z, -R10.y);
  R2.x = _temp_vec.x;
  oPos.xyzw = _temp_r12.xyzw;

  /* Slot 46: 0x00000000 0x0916CD05 0x682F3C6E 0x3B223848 */
    DST(oT0,zw, -v6.xxy, c[182].xyyw);
  DST(_temp_vec,xzw, -v6.xxy, c[182].xyyw);
  RSQ(R1,z, -c[182].x);
  R2.xzw = _temp_vec.xzw;

  /* Slot 47: 0x00000000 0x0931791B 0xAA27902D 0xB1811804 */
    MIN(_temp_vec,w, -v12, -v12.xyxw);
  RSQ(_temp_r12,w, c[139].x);
  RSQ(R1,w, c[139].x);
  R8.w = _temp_vec.w;
  oPos.w = _temp_r12.w;

  /* Slot 48: 0x00000000 0x0956B1D8 0x8E771056 0x121B6858 */
    MAX(oT2,yz, -c[181].wyzx, -v8.xwzw);
  RSQ(R1,xzw, R8.x);

  /* Slot 49: 0x00000000 0x096B699B 0x3BA77162 0x1E4B9804 */
    SLT(_temp_vec,xyz, -v4.zyzw, -v4.wyxw);
  RSQ(_temp_r12,xw, R8.y);
  RSQ(R1,xzw, R8.y);
  R4.xyz = _temp_vec.xyz;
  oPos.xw = _temp_r12.xw;

  /* Slot 50: 0x00000000 0x0981E218 0x98F67275 0xEAAAF848 */
    SGE(oT0,xyzw, v1.xyzx, v1.ywzw);
  SGE(_temp_vec,xz, v1.xyzx, v1.ywzw);
  RSQ(R1,xz, v1.z);
  R10.xz = _temp_vec.xz;

  /* Slot 51: 0x00000000 0x09A99BBB 0xAC351561 0x605B0800 */
    ARL(_temp_addr, -c[76].zwzw);
  RSQ(R1,xzw, -v13.y);
  A0 = _temp_addr;

  /* Slot 52: 0x00000000 0x0A20B72F 0xC63F7069 0x3B167802 */
    MOV(_temp_r12,yzw, -R12.xzw);
  EXP(R1,yz, c[A0+5].x);
  oPos.yzw = _temp_r12.yzw;

  /* Slot 53: 0x00000000 0x0A47D01B 0xB8D6A9AC 0x55BEB85C */
    MUL(_temp_vec,yw, v8, R5.yzzw);
  EXP(oT2,xzw, R1.y);
  EXP(R1,xyz, R1.y);
  R11.yw = _temp_vec.yw;

  /* Slot 54: 0x00000000 0x0A6E671C 0x4C31702C 0xB568C800 */
    ADD(_temp_r12,xy, -c[115].xywx, c[115].x);
  ADD(_temp_vec,yw, -c[115].xywx, c[115].x);
  EXP(R1,x, c[115].x);
  R6.yw = _temp_vec.yw;
  oPos.xy = _temp_r12.xy;

  /* Slot 55: 0x00000000 0x0A940C18 0xCE344863 0x294FE84C */
    MAD(_temp_vec,xw, c[160].xyzx, -R2.xyz, v6.x);
  EXP(oT0,xyz, v6.x);
  EXP(R1,xyzw, v6.x);
  R4.xw = _temp_vec.xw;

  /* Slot 56: 0x00000000 0x0AA98E2A 0x18B63869 0x74A57800 */
    DP3(_temp_r12,yzw, v7.xz, c[76].yyzw);
  DP3(_temp_vec,y, v7.xz, c[76].yyzw);
  EXP(R1,yw, c[76].x);
  R10.y = _temp_vec.y;
  oPos.yzw = _temp_r12.yzw;

  /* Slot 57: 0x00000000 0x0ACCCA13 0x94B53062 0x3A7F385C */
    DPH(_temp_vec,xz, R9.xyxw, v5.yyz);
  EXP(oT2,zw, c[102].x);
  EXP(R1,xyzw, c[102].x);
  R7.xz = _temp_vec.xz;

  /* Slot 58: 0x00000000 0x0AEC092F 0x8E375C7C 0x365B2800 */
    DP4(_temp_r12,z, -c[96].xzw, -c[96]);
  DP4(_temp_vec,yz, -c[96].xzw, -c[96]);
  EXP(R1,xzw, -c[96].x);
  R5.yz = _temp_vec.yz;
  oPos.z = _temp_r12.z;

  /* Slot 59: 0x00000000 0x0B070E3B 0x78513065 0x2A0F284C */
    DST(_temp_vec,xz, v7.xwzw, v7.xzzx);
  EXP(oT0,z, v7.x);
  EXP(R1,xyzw, v7.x);
  R0.xz = _temp_vec.xz;

  /* Slot 60: 0x00000000 0x0B2B4617 0x583E77A2 0x5A3F8800 */
    MIN(_temp_r12,x, v3.xyyw, v3.xyw);
  MIN(_temp_vec,xz, v3.xyyw, v3.xyw);
  EXP(R1,xyzw, -R9.w);
  R3.xz = _temp_vec.xz;
  oPos.x = _temp_r12.x;

  /* Slot 61: 0x00000000 0x0B48C13A 0xAA3EFC1E 0xE718B85C */
    EXP(oT2,xzw, -v0.x);
  EXP(R1,x, -v0.x);

  /* Slot 62: 0x00000000 0x0B6E6F38 0x84BF6865 0x14414802 */
    SLT(_temp_r12,y, -R8.xwzx, R11.yyw);
  SLT(_temp_vec,y, -R8.xwzx, R11.yyw);
  EXP(R1,w, R4.x);
  R4.y = _temp_vec.y;
  oPos.y = _temp_r12.y;

  /* Slot 63: 0x00000000 0x0B96EF17 0xB5BE3FAE 0x187D184C */
    SGE(_temp_vec,x, -R11.xyyw, c[183].wyw);
  EXP(oT0,w, -R8.w);
  EXP(R1,xyw, -R8.w);
  R7.x = _temp_vec.x;

  /* Slot 64: 0x00000000 0x0BA16BC7 0xA4244D4C 0xB0760802 */
    ARL(_temp_addr, -R10.wxyw);
  EXP(R1,yz, -c[A0+11].y);
  A0 = _temp_addr;

  /* Slot 65: 0x00000000 0x0C336918 0x2AF75CEC 0x2C98E804 */
    MOV(_temp_vec,xy, -v4.xyzx);
  LOG(_temp_r12,xyz, -v4.x);
  LOG(R1,x, -v4.x);
  R9.xy = _temp_vec.xy;
  oPos.xyz = _temp_r12.xyz;

  /* Slot 66: 0x00000000 0x0C51F8DF 0xA83F50EC 0x5351A858 */
    MUL(oT2,xz, v12.wyw, v12.xyw);
  MUL(_temp_vec,zw, v12.wyw, v12.xyw);
  LOG(R1,w, R1.x);
  R5.zw = _temp_vec.zw;

  /* Slot 67: 0x00000000 0x0C675D0F 0x0DC0AB6C 0x76388804 */
    ADD(_temp_vec,yz, -c[58].xxw, c[58].w);
  LOG(_temp_r12,x, c[58].w);
  LOG(R1,x, c[58].w);
  R3.yz = _temp_vec.yz;
  oPos.x = _temp_r12.x;

  /* Slot 68: 0x00000000 0x0C87DD1B 0x2E336CF6 0xACA7484A */
    MAD(oT0,y, -c[A0+62], -R11.xyzy, -v14.x);
  MAD(_temp_vec,xy, -c[A0+62], -R11.xyzy, -v14.x);
  LOG(R1,yzw, -v14.x);
  R10.xy = _temp_vec.xy;

  /* Slot 69: 0x00000000 0x0CAD57E1 0xCDB6CCEC 0xF5947804 */
    DP3(_temp_vec,yw, -c[106].wzxy, R6.wyzw);
  LOG(_temp_r12,yzw, -c[106].x);
  LOG(R1,y, -c[106].x);
  R9.yw = _temp_vec.yw;
  oPos.yzw = _temp_r12.yzw;

  /* Slot 70: 0x00000000 0x0CD2A637 0xA6B4196D 0x1A6AA858 */
    DPH(oT2,xz, R10.xwyw, -c[149].yyz);
  DPH(_temp_vec,xz, R10.xwyw, -c[149].yyz);
  LOG(R1,xz, R4.y);
  R6.xz = _temp_vec.xz;

  /* Slot 71: 0x00000000 0x0CF3DBDB 0x5E56587A 0x6D01B804 */
    DP4(_temp_vec,xyw, -c[158].wyzw, -c[158].xzzw);
  LOG(_temp_r12,xzw, v13.x);
  LOG(R1,w, v13.x);
  R0.xyw = _temp_vec.xyw;
  oPos.xzw = _temp_r12.xzw;

  /* Slot 72: 0x00000000 0x0D13B62B 0x6C90B468 0xE9077848 */
    DST(oT0,yzw, c[157].xzzw, v11.yxzx);
  DST(_temp_vec,xw, c[157].xzzw, v11.yxzx);
  LOG(R1,yzw, -v11.x);
  R0.xw = _temp_vec.xw;

  /* Slot 73: 0x00000000 0x0D2B480A 0x3D2E4DA2 0xF301B804 */
    MIN(_temp_vec,zw, c[90].xxz, R2.zyyw);
  LOG(_temp_r12,xzw, -c[90].y);
  LOG(R1,w, -c[90].y);
  R0.zw = _temp_vec.zw;
  oPos.xzw = _temp_r12.xzw;

  /* Slot 74: 0x00000000 0x0D52C708 0x263774CE 0xFE67C858 */
    MAX(oT2,xy, -R2.xxzx, -v3);
  MAX(_temp_vec,xyz, -R2.xxzx, -v3);
  LOG(R1,yzw, -c[150].x);
  R6.xyz = _temp_vec.xyz;

  /* Slot 75: 0x00000000 0x0D714429 0xBCD71A34 0x2F882806 */
    SLT(_temp_vec,xyzw, c[A0+138].xzzy, c[A0+138].yzzw);
  LOG(_temp_r12,z, v2.z);
  LOG(R1,x, v2.z);
  R8.xyzw = _temp_vec.xyzw;
  oPos.z = _temp_r12.z;

  /* Slot 76: 0x00000000 0x0D95622B 0x6C56904D 0x6B94B84A */
    SGE(oT0,xzw, c[A0+171].xzzw, v1.xzzw);
  SGE(_temp_vec,xzw, c[A0+171].xzzw, v1.xzzw);
  LOG(R1,y, v1.x);
  R9.xzw = _temp_vec.xzw;

  /* Slot 77: 0x00000000 0x0DAD3CAF 0x4A36A86D 0xE0590800 */
    ARL(_temp_addr, v14.zzw);
  LOG(R1,xw, v14.x);
  A0 = _temp_addr;

  /* Slot 78: 0x00000000 0x0E2805A3 0x2C232C4C 0x1972C802 */
    MOV(_temp_r12,xy, -c[A0+64].zzxw);
  MOV(_temp_vec,xw, -c[A0+64].zzxw);
  LIT(R1,z, -R0.xyxw);
  R7.xw = _temp_vec.xw;
  oPos.xy = _temp_r12.xy;

  /* Slot 79: 0x00000000 0x0E45C138 0x4C44140C 0x5236285E */
    MUL(_temp_vec,z, -c[A0+46].xwzx, v0.xzxz);
  LIT(oT2,z, -R1.xxxw);
  LIT(R1,yz, -R1.xxxw);
  R3.z = _temp_vec.z;

  /* Slot 80: 0x00000000 0x0E6ED1C4 0xB7775AF2 0x99631802 */
    ADD(_temp_r12,w, -R11.wxyx, R10.zwwx);
  ADD(_temp_vec,xw, -R11.wxyx, R10.zwwx);
  LIT(R1,zw, R10.zwwx);
  R6.xw = _temp_vec.xw;
  oPos.w = _temp_r12.w;

  /* Slot 81: 0x00000000 0x0E97181B 0x6E243C64 0x6477484E */
    MAD(_temp_vec,y, c[A0+184], -c[A0+184].xyxz, -v12.xyzy);
  LIT(oT0,y, -v12.xyzy);
  LIT(R1,yzw, -v12.xyzy);
  R7.y = _temp_vec.y;

  /* Slot 82: 0x00000000 0x0EA6D21B 0x25CF2C7D 0x99064800 */
    DP3(_temp_r12,y, R2, R9.wzyw);
  DP3(_temp_vec,xw, R2, R9.wzyw);
  LIT(R1,yz, -R6.xyw);
  R0.xw = _temp_vec.xw;
  oPos.y = _temp_r12.y;

  /* Slot 83: 0x00000000 0x0EC096AC 0x440F4D49 0x212C685E */
    DPH(_temp_vec,w, R4.zzwx, R10.xxyw);
  LIT(oT2,yz, -v11.yyxz);
  LIT(R1,xy, -v11.yyxz);
  R2.w = _temp_vec.w;

  /* Slot 84: 0x00000000 0x0EEF5213 0x5E373C6E 0xD779B800 */
    DP4(_temp_r12,xzw, c[122].xyxw, -c[122]);
  DP4(_temp_vec,yzw, c[122].xyxw, -c[122]);
  LIT(R1,xw, -R11);
  R7.yzw = _temp_vec.yzw;
  oPos.xzw = _temp_r12.xzw;

  /* Slot 85: 0x00000000 0x0F11C919 0x86179B4E 0x5AB3C84C */
    DST(_temp_vec,xz, -R8.xyzy, -c[142].xxzw);
  LIT(oT0,xy, R9.wyxw);
  LIT(R1,zw, R9.wyxw);
  R11.xz = _temp_vec.xz;

  /* Slot 86: 0x00000000 0x0F234637 0xA87454EE 0xA8AB6800 */
    MIN(_temp_r12,yz, v3.xwyw, v3.xwz);
  MIN(_temp_vec,x, v3.xwyw, v3.xwz);
  LIT(R1,xzw, -v3.xwzw);
  R10.x = _temp_vec.x;
  oPos.yz = _temp_r12.yz;

  /* Slot 87: 0x00000000 0x0F568C04 0x28B768A5 0x727D685C */
    MAX(_temp_vec,z, v6.xxyx, R11.yyzw);
  LIT(oT2,yz, c[180].xzzy);
  LIT(R1,xyw, c[180].xzzy);
  R7.z = _temp_vec.z;

  /* Slot 88: 0x00000000 0x0F6DE47B 0x0E3CB361 0xD9981802 */
    SLT(_temp_r12,w, c[A0+111].ywzw, -v2.xywz);
  SLT(_temp_vec,xw, c[A0+111].ywzw, -v2.xywz);
  LIT(R1,x, R7.wyzx);
  R9.xw = _temp_vec.xw;
  oPos.w = _temp_r12.w;

  /* Slot 89: 0x00000000 0x0F8B9E19 0x76179864 0x9304584C */
    SGE(_temp_vec,zw, R7.xyzy, -c[92].xxzw);
  LIT(oT0,yw, R2.xyzy);
  LIT(R1,y, R2.xyzy);
  R0.zw = _temp_vec.zw;

  /* Slot 90: 0x00000000 0x0FB64D9B 0x28018EAD 0xD0960800 */
    ARL(_temp_addr, -v6.zyzw);
  LIT(R1,yz, -R7.zzzw);
  A0 = _temp_addr;

  /* Slot 91: 0x00000000 0x00EC001B 0x0836186C 0x1000F801 */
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
