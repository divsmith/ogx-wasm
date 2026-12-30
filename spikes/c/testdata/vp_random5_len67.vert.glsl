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
  /* Slot 0: 0x00000000 0x0416961B 0x1ED0942C 0x9073381C */
    RCP(oD0,zw, -R2.x);
  RCP(R7,zw, -R2.x);

  /* Slot 1: 0x00000000 0x003689EA 0x2E561264 0x59B03800 */
    MOV(_temp_r12,zw, -c[180].wz);
  MOV(R11,xw, -c[180].wz);
  oPos.zw = _temp_r12.zw;

  /* Slot 2: 0x00000000 0x058BD31B 0x8874336A 0xA39A0800 */
    SGE(_temp_vec,zw, -v9, v9.xwz);
  RCP(R1,xz, v9.w);
  R9.zw = _temp_vec.zw;

  /* Slot 3: 0x00000000 0x0161FD12 0x7E36EC7E 0x6F10A800 */
    SLT(_temp_r12,xz, -c[15].xyxz, -R7);
  SLT(R1,xyzw, -c[15].xyxz, -R7);
  oPos.xz = _temp_r12.xz;

  /* Slot 4: 0x00000000 0x016500D7 0x788F1F62 0x33000800 */
    SLT(R0,zw, v0.wyyw, c[40].yxyw);

  /* Slot 5: 0x00000000 0x0323422A 0x1A16FADD 0x38B60800 */
    MIN(_temp_vec,x, v1.xz, -c[26].xxzw);
  MOV(R1,yz, c[26].zwyw);
  R11.x = _temp_vec.x;

  /* Slot 6: 0x00000000 0x01B30033 0x3A17886E 0x30900802 */
    ARL(A0, v0.xwxw);

  /* Slot 7: 0x00000000 0x08EF6B33 0x3DD47EEC 0x35390800 */
    DP4(_temp_vec,yw, -c[123].xwxw, c[123].wz);
  RSQ(R1,xw, -c[123].z);
  R3.yw = _temp_vec.yw;

  /* Slot 8: 0x00000000 0x0D27D083 0x6EEE3E6E 0x642C0802 */
    MIN(_temp_vec,y, c[A0+62].zxxw, -c[A0+62].ywyw);
  LOG(R1,xy, -v8.z);
  R2.y = _temp_vec.y;

  /* Slot 9: 0x00000000 0x02F5C81B 0xB8253C6E 0xB1545858 */
    DP4(oT2,yw, v4, c[174].xyxz);
  DP4(_temp_vec,w, v4, c[174].xyxz);
  MOV(R1,y, -c[174]);
  R5.w = _temp_vec.w;

  /* Slot 10: 0x00000000 0x0B27920D 0x9FB77DAC 0x63830800 */
    MIN(_temp_vec,zw, c[60].xxwy, -c[60].wyzw);
  EXP(R1,zw, -v9.y);
  R8.zw = _temp_vec.zw;

  /* Slot 11: 0x00000000 0x08C64CA9 0x2E348A64 0xD39CC82A */
    DPH(oFog,xy, c[A0+50].zzzy, -R4.xyz);
  DPH(_temp_vec,zw, c[A0+50].zzzy, -R4.xyz);
  RSQ(R1,xy, R3.z);
  R9.zw = _temp_vec.zw;

  /* Slot 12: 0x00000000 0x00B6831B 0x4A369066 0x31600802 */
    DP3(R6,w, -v1, -v1);

  /* Slot 13: 0x00000000 0x01138784 0xC8AA08BC 0x55100800 */
    DST(R1,yw, -v3.zxyx, R0.y);

  /* Slot 14: 0x00000000 0x0535F658 0xC6672C6D 0x35AF0802 */
    MIN(_temp_vec,yw, R12.yyzx, -R9.xwxw);
  RCP(R1,xyzw, -c[A0+175].x);
  R10.yw = _temp_vec.yw;

  /* Slot 15: 0x00000000 0x08EC88DB 0x7C74906C 0x394F0802 */
    DP4(_temp_vec,xw, c[A0+100].wyzw, v4.xwz);
  RSQ(R1,xyzw, c[A0+100].x);
  R4.xw = _temp_vec.xw;

  /* Slot 16: 0x00000000 0x0C34A0B7 0x782E77AC 0x59A90800 */
    MOV(_temp_vec,xw, v0.zwyw);
  LOG(R1,xw, -R1.w);
  R10.xw = _temp_vec.xw;

  /* Slot 17: 0x00000000 0x0183ED1B 0x0CAE8A7C 0xD1A00800 */
    SGE(R10,w, -c[31], R4.yyyw);

  /* Slot 18: 0x00000000 0x0054A21A 0x3F56D02C 0xD4900800 */
    MUL(R9,y, c[165].xyz, -v1.zzzw);

  /* Slot 19: 0x00000000 0x00E9DFDB 0xBBB6F4AE 0xAC20C838 */
    DP4(oB0,xy, -v15.wyzw, -v15.wyzw);
  DP4(R2,xy, -v15.wyzw, -v15.wyzw);

  /* Slot 20: 0x00000000 0x0C212A3B 0x6E36C8ED 0x63283828 */
    MOV(oFog,xy, c[9].xwzw);
  MOV(_temp_vec,zw, c[9].xwzw);
  LOG(R1,x, v5.x);
  R2.zw = _temp_vec.zw;

  /* Slot 21: 0x00000000 0x01931A1B 0x54639CAA 0xF4A06822 */
    SGE(oD1,yz, R5, c[A0+152].xwxy);
  SGE(R10,y, R5, c[A0+152].xwxy);

  /* Slot 22: 0x00000000 0x05A7D30B 0x5C6C486E 0xD0480800 */
    ARL(_temp_addr, -c[62].xxzw);
  RCP(R1,x, R11.x);
  A0 = _temp_addr;

  /* Slot 23: 0x00000000 0x0849961B 0x0C379C64 0xDB9D5824 */
    MUL(_temp_vec,xzw, c[76], c[76]);
  RSQ(oD1,yw, -R3.x);
  RSQ(R1,xyw, -R3.x);
  R9.xzw = _temp_vec.xzw;

  /* Slot 24: 0x00000000 0x0156779B 0xC4375071 0x68A09840 */
    MAX(oB1,xw, -R12.zyzw, v11);
  MAX(R10,x, -R12.zyzw, v11);

  /* Slot 25: 0x00000000 0x07613F19 0x092F582E 0xBF380802 */
    SLT(_temp_vec,xyzw, -v15.xyzy, c[A0+9].zyyw);
  RCC(R1,x, c[A0+9].x);
  R3.xyzw = _temp_vec.xyzw;

  /* Slot 26: 0x00000000 0x0142C81B 0x0A35546C 0x2A201820 */
    MAX(oD1,w, v4, -v4.xyz);
  MAX(R2,xz, v4, -v4.xyz);

  /* Slot 27: 0x00000000 0x084143BB 0x7736966C 0xEE180800 */
    RSQ(R1,x, -v1.z);

  /* Slot 28: 0x00000000 0x0F6B911B 0x39B01CEA 0x63710800 */
    SLT(_temp_vec,zw, -v8, c[92].wyzx);
  LIT(R1,w, -v8.xwz);
  R7.zw = _temp_vec.zw;

  /* Slot 29: 0x00000000 0x002F3A3B 0xB837746D 0x96800802 */
    MOV(R8,yz, v13.xwzw);

  /* Slot 30: 0x00000000 0x00EB773A 0x1875585C 0x78000802 */
    DP4(R0,x, -v11.xwz, c[A0+91].xwz);

  /* Slot 31: 0x00000000 0x002FAC33 0xC9A6EAE0 0x1C20A828 */
    MOV(oFog,xy, v6.xwxw);
  MOV(R2,xy, v6.xwxw);

  /* Slot 32: 0x00000000 0x010DA41A 0x4D2C982C 0xBA10F82A */
    DST(oFog,xyzw, c[A0+109].xyz, c[A0+109].zyyz);
  DST(R1,xz, c[A0+109].xyz, c[A0+109].zyyz);

  /* Slot 33: 0x00000000 0x0D742309 0x5FBEFD57 0x138F1848 */
    SLT(oT0,w, -c[161].xxzy, -c[161].wyw);
  SLT(_temp_vec,zw, -c[161].xxzy, -c[161].wyw);
  LOG(R1,xyzw, -R12.y);
  R8.zw = _temp_vec.zw;

  /* Slot 34: 0x00000000 0x01703ADB 0x94BF5068 0x79900800 */
    SLT(R9,xw, R9.wyzw, v13.yyw);

  /* Slot 35: 0x00000000 0x0B0A6E5A 0x2D74D462 0x65060800 */
    DST(_temp_vec,yw, c[83].yyz, v7.zwz);
  EXP(R1,yz, -v7.x);
  R0.yw = _temp_vec.yw;

  /* Slot 36: 0x00000000 0x01260ADB 0xAC271CA6 0xF2503800 */
    MIN(_temp_r12,zw, c[48].wyzw, c[48].xyxw);
  MIN(R5,z, c[48].wyzw, c[48].xyxw);
  oPos.zw = _temp_r12.zw;

  /* Slot 37: 0x00000000 0x0F9686CB 0x54EE4C3E 0xF102781E */
    SGE(_temp_vec,w, R5.wxzw, R2.ywyw);
  LIT(oD0,yzw, -c[A0+180].xxw);
  LIT(R1,z, -c[A0+180].xxw);
  R0.w = _temp_vec.w;

  /* Slot 38: 0x00000000 0x00ABD90B 0xAA60B4D4 0x7A505820 */
    DP3(oD1,yw, -v12.xxzw, -v12.xwx);
  DP3(R5,xz, -v12.xxzw, -v12.xwx);

  /* Slot 39: 0x00000000 0x018FB53B 0xAA57143E 0xAAA0C862 */
    SGE(oT3,xy, -v10.xwzw, -v10.xzzw);
  SGE(R10,xz, -v10.xwzw, -v10.xzzw);

  /* Slot 40: 0x00000000 0x0F774B5B 0xACB79C69 0x51730800 */
    SLT(_temp_vec,w, -c[186].yyzw, c[186].yyzw);
  LIT(R1,zw, -R5.xyz);
  R7.w = _temp_vec.w;

  /* Slot 41: 0x00000000 0x06693B25 0x6AAA0C2F 0x34080800 */
    ADD(_temp_vec,y, -v13.xzy, -c[73].x);
  RCC(R1,x, -c[73].x);
  R0.y = _temp_vec.y;

  /* Slot 42: 0x00000000 0x057603C7 0x461168EA 0x7158C84E */
    SLT(_temp_vec,w, -R4.wxyw, -R11.xxzx);
  RCP(oT0,xy, c[A0+176].x);
  RCP(R1,x, c[A0+176].x);
  R5.w = _temp_vec.w;

  /* Slot 43: 0x00000000 0x09760917 0x5E90FC61 0xF4560800 */
    SLT(_temp_vec,y, -c[176].xyyw, -c[176].yxzx);
  RSQ(R1,yz, -c[176].x);
  R5.y = _temp_vec.y;

  /* Slot 44: 0x00000000 0x0050932F 0x3CB654AC 0xE6A01820 */
    MUL(oD1,w, -c[132].xzw, v9.yyzw);
  MUL(R10,yz, -c[132].xzw, v9.yyzw);

  /* Slot 45: 0x00000000 0x07716B1B 0x440F9E6D 0x7F56D852 */
    SLT(oT1,xyw, -R4, c[A0+139].xxyw);
  SLT(_temp_vec,xyzw, -R4, c[A0+139].xxyw);
  RCC(R1,yz, -c[A0+139].z);
  R5.xyzw = _temp_vec.xyzw;

  /* Slot 46: 0x00000000 0x0101C90B 0x1850F77E 0x68400800 */
    DST(R4,x, -v4.xxzw, v4.xzzx);

  /* Slot 47: 0x00000000 0x07132009 0x0D20B06E 0xAD110800 */
    RCC(R1,w, v0.x);

  /* Slot 48: 0x00000000 0x05B4581B 0x783E756C 0xB0190800 */
    ARL(_temp_addr, v12);
  RCP(R1,xw, -c[162].y);
  A0 = _temp_addr;

  /* Slot 49: 0x00000000 0x00C15836 0x4CEE487D 0x75A00800 */
    DPH(R10,yw, c[10].xwyz, R2.ywyw);

  /* Slot 50: 0x00000000 0x02F55493 0xC62E6B6C 0xE38B0800 */
    DP4(_temp_vec,zw, R12.zyxw, -R3.xyyw);
  MOV(R1,xzw, v10.wyzw);
  R8.zw = _temp_vec.zw;

  /* Slot 51: 0x00000000 0x02B0A45B 0xBB762C60 0x1ABC3824 */
    DP3(_temp_vec,xz, v2.yyzw, -R1.zwzw);
  MOV(oD1,zw, -R0.xyzx);
  MOV(R1,xy, -R0.xyzx);
  R11.xz = _temp_vec.xz;

  /* Slot 52: 0x00000000 0x0A772F57 0x1E3778EE 0x63BF0800 */
    ADD(_temp_vec,zw, -c[185].yyyw, v7.x);
  EXP(R1,xyzw, v7.x);
  R11.zw = _temp_vec.zw;

  /* Slot 53: 0x00000000 0x00E7E69B 0x8E361486 0x3B605840 */
    DP4(oB1,yw, c[63].zyzw, -v3);
  DP4(R6,xzw, c[63].zyzw, -v3);

  /* Slot 54: 0x00000000 0x014BAA1B 0x1A2E5474 0x5B700800 */
    MAX(R7,xzw, v5, -v5.xyyw);

  /* Slot 55: 0x00000000 0x0BB5618C 0x5BF6792E 0x70180800 */
    ARL(_temp_addr, -v0.zxwx);
  EXP(R1,x, c[171].y);
  A0 = _temp_addr;

  /* Slot 56: 0x00000000 0x0417FDEB 0x6632505A 0x206A0800 */
    RCP(R6,xz, v14.x);

  /* Slot 57: 0x00000000 0x00A94543 0x482C705F 0x33A00802 */
    DP3(R10,zw, -v2.yxxw, v2.xyyz);

  /* Slot 58: 0x00000000 0x01874AE3 0x586E144E 0x7C000800 */
    SGE(R0,xy, v5.wzxw, v5.xwyw);

  /* Slot 59: 0x00000000 0x08135717 0x9636886E 0x1085E83C */
    RSQ(oB0,xyz, R8.x);
  RSQ(R8,yw, R8.x);

  /* Slot 60: 0x00000000 0x0414D11F 0x3C90709C 0xD0430802 */
    RCP(R4,zw, R3.x);

  /* Slot 61: 0x00000000 0x0EE2DA2B 0x0B0F0CAC 0x5F2FC860 */
    DP4(oT3,xy, v13.xzzw, -R8.zxyw);
  DP4(_temp_vec,xyzw, v13.xzzw, -R8.zxyw);
  LIT(R1,xyzw, -R1.xzzw);
  R2.xyzw = _temp_vec.xyzw;

  /* Slot 62: 0x00000000 0x00C1611B 0x1436399D 0xE7800800 */
    DPH(R8,yzw, -R1, c[11]);

  /* Slot 63: 0x00000000 0x050A181F 0x5A371251 0xF3450800 */
    DST(_temp_vec,zw, v12.xyw, -v12);
  RCP(R1,yw, c[80].z);
  R4.zw = _temp_vec.zw;

  /* Slot 64: 0x00000000 0x0074D919 0x2837344A 0x14100802 */
    ADD(R1,y, -v12.xyzy, -R8.xyxz);

  /* Slot 65: 0x00000000 0x012E0A93 0x0EBF146F 0x28B00800 */
    MIN(R11,x, c[112].zyxw, -v5.yyw);

  /* Slot 66: 0x00000000 0x00EC001B 0x0836186C 0x1000F801 */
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
