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
  /* Slot 0: 0x00000000 0x01AADE3B 0x5C268D6D 0x60B00802 */
    ARL(A0, c[A0+86].xwzw);

  /* Slot 1: 0x00000000 0x008F3B1B 0x4C3A9B4C 0x62900802 */
    MAD(R9,z, -c[A0+121], c[A0+121].xywy, v13.wyxw);

  /* Slot 2: 0x00000000 0x05A03A5B 0x29ACE86F 0x30360802 */
    ARL(_temp_addr, v13.yyzw);
  RCP(R1,yz, c[A0+1].x);
  A0 = _temp_addr;

  /* Slot 3: 0x00000000 0x00874E1F 0x2C221F64 0x12500802 */
    MAD(R5,z, c[A0+58].xyw, c[A0+58].xyxy, -R0.wyzy);

  /* Slot 4: 0x00000000 0x01AD72CF 0xAE378AE2 0x50400800 */
    ARL(A0, c[107].wxw);

  /* Slot 5: 0x00000000 0x0080A093 0x9E339C6E 0xFB106842 */
    MAD(oB1,yz, c[A0+5].zyxw, -c[A0+5].xyzy, -c[A0+5]);
  MAD(R1,xzw, c[A0+5].zyxw, -c[A0+5].xyzy, -c[A0+5]);

  /* Slot 6: 0x00000000 0x05A2311B 0xB600F46C 0x30810800 */
    ARL(_temp_addr, -R11);
  RCP(R1,w, -c[17].x);
  A0 = _temp_addr;

  /* Slot 7: 0x00000000 0x0094DA1A 0x9E58C868 0xD9900802 */
    MAD(R9,xw, c[A0+166].xyz, -R6.xzwx, R3.xyz);

  /* Slot 8: 0x00000000 0x01AFF71B 0x361ED05C 0x50400800 */
    ARL(A0, -R3);

  /* Slot 9: 0x00000000 0x008D3A3B 0x5A2D1CA9 0x11300802 */
    MAD(R3,w, v13.xwzw, -c[A0+105].xyyz, -R4.xz);

  /* Slot 10: 0x00000000 0x05B7801F 0xA4AE584C 0x50650802 */
    ARL(_temp_addr, R10.xyw);
  RCP(R1,yw, R1.x);
  A0 = _temp_addr;

  /* Slot 11: 0x00000000 0x00936E11 0x483273FC 0xF6700802 */
    MAD(R7,yz, v7.xyxy, v7.xyzy, c[A0+155].w);

  /* Slot 12: 0x00000000 0x01A9B4BB 0x1437186D 0xA0400802 */
    ARL(A0, R1.zwzw);

  /* Slot 13: 0x00000000 0x0091801E 0x9E376C3D 0xED50D822 */
    MAD(oD1,xyw, c[A0+140].xywz, -R11, -v0.xxw);
  MAD(R5,xyw, c[A0+140].xywz, -R11, -v0.xxw);

  /* Slot 14: 0x00000000 0x05AC47DB 0x6CB08B6C 0x10490800 */
    ARL(_temp_addr, -c[98].wyzw);
  RCP(R1,xw, R0.w);
  A0 = _temp_addr;

  /* Slot 15: 0x00000000 0x0089F91B 0xBC375CA0 0x7E700802 */
    MAD(R7,xyz, -c[A0+79], c[A0+79], -c[A0+79].xzzx);

  /* Slot 16: 0x00000000 0x01B1CC1B 0x66B07F66 0x90800802 */
    ARL(A0, R6);

  /* Slot 17: 0x00000000 0x00855AF7 0xA4367863 0x3A600802 */
    MAD(R6,xz, R10.wwyw, c[A0+42], c[A0+42].xyzx);

  /* Slot 18: 0x00000000 0x05AE5318 0x0C6F926D 0xA0790802 */
    ARL(_temp_addr, -c[A0+114].xyzx);
  RCP(R1,xw, v9.z);
  A0 = _temp_addr;

  /* Slot 19: 0x00000000 0x008FAF1B 0x4D7668D9 0x62400802 */
    MAD(R4,z, -c[A0+125], R3.zwzw, v7.xwyz);

  /* Slot 20: 0x00000000 0x01A8FE03 0x082E167E 0x70200800 */
    ARL(A0, v15.xxxw);

  /* Slot 21: 0x00000000 0x0094F85B 0x6A163872 0x75800802 */
    MAD(R8,yw, v12.yyzw, -c[A0+167].xxzw, c[A0+167].xywx);

  /* Slot 22: 0x00000000 0x05AC821B 0x4A2788ED 0xE0590800 */
    ARL(_temp_addr, v1);
  RCP(R1,xw, v1.x);
  A0 = _temp_addr;

  /* Slot 23: 0x00000000 0x00946E0A 0x54367C5C 0x7220A802 */
    MAD(_temp_r12,xz, R5.xxz, c[A0+163], -c[A0+163].xyyw);
  MAD(R2,z, R5.xxz, c[A0+163], -c[A0+163].xyyw);
  oPos.xz = _temp_r12.xz;

  /* Slot 24: 0x00000000 0x01B6AE1B 0xAC50B95D 0xB0000800 */
    ARL(A0, c[181]);

  /* Slot 25: 0x00000000 0x008F6C1F 0x1C3E086E 0xD7B0D832 */
    MAD(oPts,xyw, c[A0+123].xyw, R0.xyw, R11);
  MAD(R11,yzw, c[A0+123].xyw, R0.xyw, R11);

  /* Slot 26: 0x00000000 0x05B7DF39 0x15D70862 0x604D0802 */
    ARL(_temp_addr, -R1.xwzy);
  RCP(R1,xyw, v15.x);
  A0 = _temp_addr;

  /* Slot 27: 0x00000000 0x00802D53 0x9CBD1C28 0x6C900802 */
    MAD(R9,xy, -c[A0+1].yyxw, c[A0+1].yywz, -v6.xxz);

  /* Slot 28: 0x00000000 0x01B6BF1B 0x7D98346D 0xD0100800 */
    ARL(A0, -c[181]);

  /* Slot 29: 0x00000000 0x00950F1B 0x0B96D867 0x31A0E842 */
    MAD(oB1,xyz, -v7, -c[A0+168].wxzw, c[A0+168].xyzy);
  MAD(R10,w, -v7, -c[A0+168].wxzw, c[A0+168].xyzy);

  /* Slot 30: 0x00000000 0x05AF781F 0xAA2F0C7D 0x301B0802 */
    ARL(_temp_addr, v12.xyw);
  RCP(R1,xzw, -c[A0+123].x);
  A0 = _temp_addr;

  /* Slot 31: 0x00000000 0x008DF11B 0x1E940C7E 0x53303842 */
    MAD(oB1,zw, -c[A0+111], -R0.yxz, -R9.xyw);
  MAD(R3,zw, -c[A0+111], -R0.yxz, -R9.xyw);

  /* Slot 32: 0x00000000 0x01AE231B 0x26331C6C 0x50A00800 */
    ARL(A0, -R2);

  /* Slot 33: 0x00000000 0x0089043B 0x4FB63B49 0x9A800802 */
    MAD(R8,xz, c[A0+72].xwzw, -c[A0+72].wyzw, R6.wyxz);

  /* Slot 34: 0x00000000 0x05A6639B 0x59917068 0x50770800 */
    ARL(_temp_addr, -v1.zyzw);
  RCP(R1,yzw, R1.x);
  A0 = _temp_addr;

  /* Slot 35: 0x00000000 0x0080799B 0x4EBF1C5C 0x74000802 */
    MAD(R0,y, -c[A0+3].zyzw, -c[A0+3].yyw, -c[A0+3].xyyw);

  /* Slot 36: 0x00000000 0x01A49D17 0x99AC0C47 0x30700800 */
    ARL(A0, -v14.xyyw);

  /* Slot 37: 0x00000000 0x008FAE1B 0x5C3752ED 0xA530A862 */
    MAD(oT3,xz, c[A0+125], v7, v7.zwzw);
  MAD(R3,yw, c[A0+125], v7, v7.zwzw);

  /* Slot 38: 0x00000000 0x05B52CEC 0x5B36F76D 0x700F0800 */
    ARL(_temp_addr, v6.wzwx);
  RCP(R1,xyzw, -c[169].w);
  A0 = _temp_addr;

  /* Slot 39: 0x00000000 0x0095A31B 0x883F5C4E 0xDD300802 */
    MAD(R3,xyw, -v1, c[A0+173].xyw, -R11.xyxw);

  /* Slot 40: 0x00000000 0x01B27713 0x8C367400 0x70000800 */
    ARL(A0, -c[147].xyxw);

  /* Slot 41: 0x00000000 0x0088DE5B 0x8A74B4E0 0xB710585A */
    MAD(oT2,yw, v15.yyzw, -v15.xwz, -c[A0+70].xwzx);
  MAD(R1,yzw, v15.yyzw, -v15.xwz, -c[A0+70].xwzx);

  /* Slot 42: 0x00000000 0x05A24A1B 0xA7AE381E 0x10350802 */
    ARL(_temp_addr, R10);
  RCP(R1,yw, R8.x);
  A0 = _temp_addr;

  /* Slot 43: 0x00000000 0x00949903 0x7E12DF0C 0xE5700802 */
    MAD(R7,yw, -c[A0+164].xxxw, -c[A0+164].xxzy, -v12.wxxw);

  /* Slot 44: 0x00000000 0x01B66D2A 0x243EB06D 0xA0200800 */
    ARL(A0, -R2.xz);

  /* Slot 45: 0x00000000 0x0085FD1B 0x947F586E 0x1DA00802 */
    MAD(R10,xyw, -R9, c[A0+47].xw, R8);

  /* Slot 46: 0x00000000 0x05AAF127 0x94563C6E 0xB0A40800 */
    ARL(_temp_addr, -R9.xzyw);
  RCP(R1,y, -c[87].x);
  A0 = _temp_addr;

  /* Slot 47: 0x00000000 0x008A5917 0x2F9E3D5C 0x7F000802 */
    MAD(R0,xyzw, -c[A0+82].xyyw, -c[A0+82].wxw, -c[A0+82].yyyw);

  /* Slot 48: 0x00000000 0x00EC001B 0x0836186C 0x1000F801 */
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
