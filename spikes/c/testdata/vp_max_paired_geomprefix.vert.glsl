#version 450

layout(binding = 0, std140) uniform VshUniforms {
vec4 c[192];
vec4 clipRange;
vec2 fogParam;
vec4 inlineValue[16];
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
layout(location = 0) out vec4 v_vtxD0;
layout(location = 1) out vec4 v_vtxD1;
layout(location = 2) out vec4 v_vtxB0;
layout(location = 3) out vec4 v_vtxB1;
layout(location = 4) out float v_vtxFog;
layout(location = 5) out vec4 v_vtxT0;
layout(location = 6) out vec4 v_vtxT1;
layout(location = 7) out vec4 v_vtxT2;
layout(location = 8) out vec4 v_vtxT3;
layout(location = 9) flat out vec4 v_vtxPos0;
layout(location = 10) flat out vec4 v_vtxPos1;
layout(location = 11) flat out vec4 v_vtxPos2;
layout(location = 12) flat out float v_triMZ;
#define vtxD0 v_vtxD0
#define vtxD1 v_vtxD1
#define vtxB0 v_vtxB0
#define vtxB1 v_vtxB1
#define vtxFog v_vtxFog
#define vtxT0 v_vtxT0
#define vtxT1 v_vtxT1
#define vtxT2 v_vtxT2
#define vtxT3 v_vtxT3
#define vtxPos0 v_vtxPos0
#define vtxPos1 v_vtxPos1
#define vtxPos2 v_vtxPos2
#define triMZ v_triMZ

layout(location = 0) in vec4 v0;
layout(location = 1) in vec4 v1;
layout(location = 2) in int v2_cmp;
layout(location = 3) in vec4 v3_sw;
layout(location = 4) in vec4 v4;
layout(location = 5) in vec4 v5;
layout(location = 6) in vec4 v6;
layout(location = 7) in vec4 v7;
layout(location = 8) in vec4 v8;
vec4 v9 = inlineValue[0];
vec4 v10 = inlineValue[1];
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
vec4 v2 = decompress_11_11_10(v2_cmp);
vec4 v3 = v3_sw.bgra;
  oFog = vshCarryFog;
  /* Slot 0: 0x00000000 0x0E82C7D8 0xC456385C 0x3F5FF862 */
    MAD(oT3,xyzw, -R12.wyzx, c[A0+22].xzzw, c[A0+22].xyyw);
  MAD(_temp_vec,xyzw, -R12.wyzx, c[A0+22].xzzw, c[A0+22].xyyw);
  LIT(R1,xyzw, c[A0+22].xyyw);
  R5.xyzw = _temp_vec.xyzw;

  /* Slot 1: 0x00000000 0x0E888758 0x64D65C5E 0xEF6FF85E */
    MAD(_temp_vec,xyzw, -R6.yyzx, c[A0+68].yzzw, -v3.xyyw);
  LIT(oT2,xyzw, -v3.xyyw);
  LIT(R1,xyzw, -v3.xyyw);
  R6.xyzw = _temp_vec.xyzw;

  /* Slot 2: 0x00000000 0x0C8D08A6 0x1CBA5BAE 0x1F0FF862 */
    MAD(oT3,xyzw, c[A0+104].zzyz, c[A0+104].yywy, R8.w);
  MAD(_temp_vec,xyzw, c[A0+104].zzyz, c[A0+104].yywy, R8.w);
  LOG(R1,xyzw, R8.w);
  R0.xyzw = _temp_vec.xyzw;

  /* Slot 3: 0x00000000 0x0E8D022B 0xA9396A65 0xDF9FF84A */
    MAD(oT0,xyzw, v1.xzzw, R11.zywx, R7.zyzy);
  MAD(_temp_vec,xyzw, v1.xzzw, R11.zywx, R7.zyzy);
  LIT(R1,xyzw, R7.zyzy);
  R9.xyzw = _temp_vec.xyzw;

  /* Slot 4: 0x00000000 0x0E8BA63B 0x5A30331E 0x6FAFF84A */
    MAD(oT0,xyzw, v3.xwzw, -v3.xyzx, v3.wxyw);
  MAD(_temp_vec,xyzw, v3.xwzw, -v3.xyzx, v3.wxyw);
  LIT(R1,xyzw, v3.wxyw);
  R10.xyzw = _temp_vec.xyzw;

  /* Slot 5: 0x00000000 0x0E8DFD1E 0x1C36B84D 0x5F0FF852 */
    MAD(oT1,xyzw, -c[A0+111].xywz, c[A0+111], R5.xyxw);
  MAD(_temp_vec,xyzw, -c[A0+111].xywz, c[A0+111], R5.xyxw);
  LIT(R1,xyzw, R5.xyxw);
  R0.xyzw = _temp_vec.xyzw;

  /* Slot 6: 0x00000000 0x0C977A1B 0xB65714B1 0xEF2FF85A */
    MAD(oT2,xyzw, R11, -v13.xzzw, -v13.x);
  MAD(_temp_vec,xyzw, R11, -v13.xzzw, -v13.x);
  LOG(R1,xyzw, -v13.x);
  R2.xyzw = _temp_vec.xyzw;

  /* Slot 7: 0x00000000 0x0C92FD37 0x0CB13365 0xBFBFF85E */
    MAD(_temp_vec,xyzw, -c[A0+151].xwyw, v14.yyzx, c[A0+151].w);
  LOG(oT2,xyzw, c[A0+151].w);
  LOG(R1,xyzw, c[A0+151].w);
  R11.xyzw = _temp_vec.xyzw;

  /* Slot 8: 0x00000000 0x0E88943B 0xAC2797AD 0x2F9FF852 */
    MAD(oT1,xyzw, c[A0+68].xwzw, v10.xyxw, -v10.wzzw);
  MAD(_temp_vec,xyzw, c[A0+68].xwzw, v10.xyxw, -v10.wzzw);
  LIT(R1,xyzw, -v10.wzzw);
  R9.xyzw = _temp_vec.xyzw;

  /* Slot 9: 0x00000000 0x0E8DD62B 0x6A36CCCC 0xAF2FF866 */
    MAD(_temp_vec,xyzw, v11.xzzw, -R6, -v11.xwxw);
  LIT(oT3,xyzw, -v11.xwxw);
  LIT(R1,xyzw, -v11.xwxw);
  R2.xyzw = _temp_vec.xyzw;

  /* Slot 10: 0x00000000 0x0E88EC1B 0xB6269026 0x1F8FF852 */
    MAD(oT1,xyzw, R11, -v6.xyxw, R8.xxzy);
  MAD(_temp_vec,xyzw, R11, -v6.xyxw, R8.xxzy);
  LIT(R1,xyzw, R8.xxzy);
  R8.xyzw = _temp_vec.xyzw;

  /* Slot 11: 0x00000000 0x0C80EE3A 0x183E776D 0x9FBFF84E */
    MAD(_temp_vec,xyzw, v7.xwz, v7.xyw, -R6.w);
  LOG(oT0,xyzw, -R6.w);
  LOG(R1,xyzw, -R6.w);
  R11.xyzw = _temp_vec.xyzw;

  /* Slot 12: 0x00000000 0x0C943259 0x6E774866 0xAFAFF856 */
    MAD(_temp_vec,xyzw, c[A0+161].yyzy, -R10.xwzw, v9.x);
  LOG(oT1,xyzw, v9.x);
  LOG(R1,xyzw, v9.x);
  R10.xyzw = _temp_vec.xyzw;

  /* Slot 13: 0x00000000 0x0E8CADAB 0xAC32B562 0xEF8FF866 */
    MAD(_temp_vec,xyzw, -c[A0+101].zzzw, v6.xyzy, -v6.yyzx);
  LIT(oT3,xyzw, -v6.yyzx);
  LIT(R1,xyzw, -v6.yyzx);
  R8.xyzw = _temp_vec.xyzw;

  /* Slot 14: 0x00000000 0x0C83320B 0x1A36E87D 0x5F8FF862 */
    MAD(oT3,xyzw, v9.xxzw, -R7, R5.x);
  MAD(_temp_vec,xyzw, v9.xxzw, -R7, R5.x);
  LOG(R1,xyzw, R5.x);
  R8.xyzw = _temp_vec.xyzw;

  /* Slot 15: 0x00000000 0x0E866A18 0x3B2F30A4 0xBF2FF856 */
    MAD(_temp_vec,xyzw, v5.xyzx, -v5.zyyw, c[A0+51].xzzy);
  LIT(oT1,xyzw, c[A0+51].xzzy);
  LIT(R1,xyzw, c[A0+51].xzzy);
  R2.xyzw = _temp_vec.xyzw;

  /* Slot 16: 0x00000000 0x0E8696CE 0xBC5A2C6A 0x2FBFF85A */
    MAD(oT2,xyzw, c[A0+52].wxwz, R1.xzwy, -v11.xyz);
  MAD(_temp_vec,xyzw, c[A0+52].wxwz, R1.xzwy, -v11.xyz);
  LIT(R1,xyzw, -v11.xyz);
  R11.xyzw = _temp_vec.xyzw;

  /* Slot 17: 0x00000000 0x0C80F1E8 0xA63D6CA6 0xAF6FF84E */
    MAD(_temp_vec,xyzw, -R10.wzzx, -R11.xywz, -v8.x);
  LOG(oT0,xyzw, -v8.x);
  LOG(R1,xyzw, -v8.x);
  R6.xyzw = _temp_vec.xyzw;

  /* Slot 18: 0x00000000 0x0E88097B 0xAA176CEA 0x6FBFF856 */
    MAD(_temp_vec,xyzw, -v4.ywzw, -R11.xxzw, -v4.xwz);
  LIT(oT1,xyzw, -v4.xwz);
  LIT(R1,xyzw, -v4.xwz);
  R11.xyzw = _temp_vec.xyzw;

  /* Slot 19: 0x00000000 0x0E815AFA 0x9E3E303C 0xDF1FF862 */
    MAD(oT3,xyzw, c[A0+10].wwz, -v13.xyw, R3.xxw);
  LIT(R1,xyzw, R3.xxw);

  /* Slot 20: 0x00000000 0x0E944317 0xA836F8DC 0x6F9FF866 */
    MAD(_temp_vec,xyzw, -v1.xyyw, c[A0+162], v1.xwyw);
  LIT(oT3,xyzw, v1.xwyw);
  LIT(R1,xyzw, v1.xwyw);
  R9.xyzw = _temp_vec.xyzw;

  /* Slot 21: 0x00000000 0x0E903B17 0xCA235026 0x5F7FF866 */
    MAD(_temp_vec,xyzw, -v13.xyyw, -v13.xyxy, R9.xxzy);
  LIT(oT3,xyzw, R9.xxzy);
  LIT(R1,xyzw, R9.xxzy);
  R7.xyzw = _temp_vec.xyzw;

  /* Slot 22: 0x00000000 0x0E83E31B 0xA43D7F7F 0x3F1FF866 */
    LIT(oT3,xyzw, -c[A0+31].wyw);
  LIT(R1,xyzw, -c[A0+31].wyw);

  /* Slot 23: 0x00000000 0x0E81A510 0x94AF5A69 0xBF3FF856 */
    MAD(_temp_vec,xyzw, -R9.xyx, c[A0+13].yyyw, c[A0+13].zyz);
  LIT(oT1,xyzw, c[A0+13].zyz);
  LIT(R1,xyzw, c[A0+13].zyz);
  R3.xyzw = _temp_vec.xyzw;

  /* Slot 24: 0x00000000 0x0E9022D9 0x57B6B069 0x3F6FF866 */
    MAD(_temp_vec,xyzw, R5.wyzy, -v1.wyzw, c[A0+129].xyz);
  LIT(oT3,xyzw, c[A0+129].xyz);
  LIT(R1,xyzw, c[A0+129].xyz);
  R6.xyzw = _temp_vec.xyzw;

  /* Slot 25: 0x00000000 0x0C849B82 0x999E4C5C 0x2F9FF84E */
    MAD(_temp_vec,xyzw, -v13.zxxz, R2.wxw, -v13.x);
  LOG(oT0,xyzw, -v13.x);
  LOG(R1,xyzw, -v13.x);
  R9.xyzw = _temp_vec.xyzw;

  /* Slot 26: 0x00000000 0x0E8D1C23 0x6A6E70FE 0xEF4FF862 */
    MAD(oT3,xyzw, v14.xzxw, -v14.xwyw, v14.xw);
  MAD(_temp_vec,xyzw, v14.xzxw, -v14.xwyw, v14.xw);
  LIT(R1,xyzw, v14.xw);
  R4.xyzw = _temp_vec.xyzw;

  /* Slot 27: 0x00000000 0x0E8EA83B 0x1CB6B46C 0x9FBFF862 */
    MAD(oT3,xyzw, c[A0+117].xwzw, v4.yyzw, -R2);
  MAD(_temp_vec,xyzw, c[A0+117].xwzw, v4.yyzw, -R2);
  LIT(R1,xyzw, -R2);
  R11.xyzw = _temp_vec.xyzw;

  /* Slot 28: 0x00000000 0x0C89D14F 0x4430944B 0x2F6FF856 */
    MAD(_temp_vec,xyzw, -R4.yxw, v8.xyzx, -v8.x);
  LOG(oT1,xyzw, -v8.x);
  LOG(R1,xyzw, -v8.x);
  R6.xyzw = _temp_vec.xyzw;

  /* Slot 29: 0x00000000 0x0C96211D 0xBB3790AF 0x3F2FF84A */
    MAD(oT0,xyzw, -v0.xywy, -v0.zyzw, c[A0+177].x);
  MAD(_temp_vec,xyzw, -v0.xywy, -v0.zyzw, c[A0+177].x);
  LOG(R1,xyzw, c[A0+177].x);
  R2.xyzw = _temp_vec.xyzw;

  /* Slot 30: 0x00000000 0x0C8E2F31 0x2C372CFA 0x9F4FF85E */
    MAD(_temp_vec,xyzw, -c[A0+113].xwxy, R9, -R10.x);
  LOG(oT2,xyzw, -R10.x);
  LOG(R1,xyzw, -R10.x);
  R4.xyzw = _temp_vec.xyzw;

  /* Slot 31: 0x00000000 0x0C8E3A15 0x5E36FFA5 0x9F8FF852 */
    MAD(oT1,xyzw, c[A0+113].xy, -c[A0+113], -R6.w);
  MAD(_temp_vec,xyzw, c[A0+113].xy, -c[A0+113], -R6.w);
  LOG(R1,xyzw, -R6.w);
  R8.xyzw = _temp_vec.xyzw;

  /* Slot 32: 0x00000000 0x0E854C2B 0x9F5EF86C 0x7F2FF852 */
    MAD(oT1,xyzw, c[A0+42].xzzw, -c[A0+42].zzw, c[A0+42]);
  MAD(_temp_vec,xyzw, c[A0+42].xzzw, -c[A0+42].zzw, c[A0+42]);
  LIT(R1,xyzw, c[A0+42]);
  R2.xyzw = _temp_vec.xyzw;

  /* Slot 33: 0x00000000 0x0E85578E 0x5CB7306E 0x2F6FF862 */
    MAD(oT3,xyzw, -c[A0+42].zxwz, v11.yyzw, v11);
  MAD(_temp_vec,xyzw, -c[A0+42].zxwz, v11.yyzw, v11);
  LIT(R1,xyzw, v11);
  R6.xyzw = _temp_vec.xyzw;

  /* Slot 34: 0x00000000 0x0E8146FB 0x3C561A60 0x7F3FF84E */
    MAD(_temp_vec,xyzw, c[A0+10].wwzw, c[A0+10].xzzw, c[A0+10].zyzx);
  LIT(oT0,xyzw, c[A0+10].zyzx);
  LIT(R1,xyzw, c[A0+10].zyzx);
  R3.xyzw = _temp_vec.xyzw;

  /* Slot 35: 0x00000000 0x0E8F571B 0x7E36FB2E 0xBF8FF85E */
    MAD(_temp_vec,xyzw, -c[A0+122], -c[A0+122], c[A0+122].wxzw);
  LIT(oT2,xyzw, c[A0+122].wxzw);
  LIT(R1,xyzw, c[A0+122].wxzw);
  R8.xyzw = _temp_vec.xyzw;

  /* Slot 36: 0x00000000 0x0C89E02F 0x98772829 0x7FBFF856 */
    MAD(_temp_vec,xyzw, v0.xzw, R9.xwzw, c[A0+79].x);
  LOG(oT1,xyzw, c[A0+79].x);
  LOG(R1,xyzw, c[A0+79].x);
  R11.xyzw = _temp_vec.xyzw;

  /* Slot 37: 0x00000000 0x0E82C92B 0xC732AC6D 0xDFBFF84E */
    MAD(_temp_vec,xyzw, -R12.xzzw, -R5.zyzy, -R7);
  LIT(oT0,xyzw, -R7);
  LIT(R1,xyzw, -R7);
  R11.xyzw = _temp_vec.xyzw;

  /* Slot 38: 0x00000000 0x0C97E902 0x8C2CF43D 0xBFBFF862 */
    MAD(oT3,xyzw, -c[A0+191].xxxz, v4.xyyz, -c[A0+191].x);
  MAD(_temp_vec,xyzw, -c[A0+191].xxxz, v4.xyyz, -c[A0+191].x);
  LOG(R1,xyzw, -c[A0+191].x);
  R11.xyzw = _temp_vec.xyzw;

  /* Slot 39: 0x00000000 0x0C85F71B 0x4E76B841 0x3F3FF85E */
    MAD(_temp_vec,xyzw, -c[A0+47], -c[A0+47].xwzw, c[A0+47].x);
  LOG(oT2,xyzw, c[A0+47].x);
  LOG(R1,xyzw, c[A0+47].x);
  R3.xyzw = _temp_vec.xyzw;

  /* Slot 40: 0x00000000 0x0E93F69B 0x1777986C 0xFF7FF84E */
    MAD(_temp_vec,xyzw, R1.zyzw, -c[A0+159].zwzw, c[A0+159]);
  LIT(oT0,xyzw, c[A0+159]);
  LIT(R1,xyzw, c[A0+159]);
  R7.xyzw = _temp_vec.xyzw;

  /* Slot 41: 0x00000000 0x0E85D4DF 0xBC369845 0xBF3FF852 */
    MAD(oT1,xyzw, c[A0+46].wyw, c[A0+46], c[A0+46].xyxy);
  MAD(_temp_vec,xyzw, c[A0+46].wyw, c[A0+46], c[A0+46].xyxy);
  LIT(R1,xyzw, c[A0+46].xyxy);
  R3.xyzw = _temp_vec.xyzw;

  /* Slot 42: 0x00000000 0x0C85A4D8 0x3857686D 0xEFBFF852 */
    MAD(oT1,xyzw, v2.wyzx, R11.xzzw, v2.x);
  MAD(_temp_vec,xyzw, v2.wyzx, R11.xzzw, v2.x);
  LOG(R1,xyzw, v2.x);
  R11.xyzw = _temp_vec.xyzw;

  /* Slot 43: 0x00000000 0x0C93131F 0x2E12186D 0x1F8FF862 */
    MAD(oT3,xyzw, -c[A0+152].xyw, -c[A0+152].xxzy, R4.x);
  MAD(_temp_vec,xyzw, -c[A0+152].xyw, -c[A0+152].xxzy, R4.x);
  LOG(R1,xyzw, R4.x);
  R8.xyzw = _temp_vec.xyzw;

  /* Slot 44: 0x00000000 0x0E922669 0x5CA6916C 0xBF5FF856 */
    MAD(_temp_vec,xyzw, c[A0+145].yzzy, v3.yyxw, c[A0+145].yyzw);
  LIT(oT1,xyzw, c[A0+145].yyzw);
  LIT(R1,xyzw, c[A0+145].yyzw);
  R5.xyzw = _temp_vec.xyzw;

  /* Slot 45: 0x00000000 0x0C93C25B 0xC4F62AEF 0x2F9FF866 */
    MAD(_temp_vec,xyzw, R12.yyzw, R1.ywzw, v1.z);
  LOG(oT3,xyzw, v1.z);
  LOG(R1,xyzw, v1.z);
  R9.xyzw = _temp_vec.xyzw;

  /* Slot 46: 0x00000000 0x0C84A71B 0x1834286E 0x5F3FF84E */
    MAD(_temp_vec,xyzw, -v3, R1.xyz, R9.x);
  LOG(oT0,xyzw, R9.x);
  LOG(R1,xyzw, R9.x);
  R3.xyzw = _temp_vec.xyzw;

  /* Slot 47: 0x00000000 0x0C89561B 0x6C44905D 0xAF1FF85E */
    LOG(oT2,xyzw, v11.x);
  LOG(R1,xyzw, v11.x);

  /* Slot 48: 0x00000000 0x0E8DFF28 0x9820D85C 0x1F8FF84E */
    MAD(_temp_vec,xyzw, -v15.xzzx, c[A0+111].xyx, R0.xyyw);
  LIT(oT0,xyzw, R0.xyyw);
  LIT(R1,xyzw, R0.xyyw);
  R8.xyzw = _temp_vec.xyzw;

  /* Slot 49: 0x00000000 0x0E954BDB 0x893B989D 0x2F3FF85A */
    MAD(oT2,xyzw, -v5.wyzw, c[A0+170].zywy, v5.xzyw);
  MAD(_temp_vec,xyzw, -v5.wyzw, c[A0+170].zywy, v5.xzyw);
  LIT(R1,xyzw, v5.xzyw);
  R3.xyzw = _temp_vec.xyzw;

  /* Slot 50: 0x00000000 0x0E86A813 0x861E684D 0x3FAFF862 */
    MAD(oT3,xyzw, R8.xyxw, -R3.xxw, c[A0+53].xyxw);
  MAD(_temp_vec,xyzw, R8.xyxw, -R3.xxw, c[A0+53].xyxw);
  LIT(R1,xyzw, c[A0+53].xyxw);
  R10.xyzw = _temp_vec.xyzw;

  /* Slot 51: 0x00000000 0x0E882D9F 0x2BB6082D 0x5FAFF862 */
    MAD(oT3,xyzw, -v6.zyw, -R0.wyzw, R5.xxzw);
  MAD(_temp_vec,xyzw, -v6.zyw, -R0.wyzw, R5.xxzw);
  LIT(R1,xyzw, R5.xxzw);
  R10.xyzw = _temp_vec.xyzw;

  /* Slot 52: 0x00000000 0x0C80179B 0x4CAF7A50 0xAFBFF85A */
    MAD(oT2,xyzw, -c[A0+0].zyzw, c[A0+0].yyyw, v11.z);
  MAD(_temp_vec,xyzw, -c[A0+0].zyzw, c[A0+0].yyyw, v11.z);
  LOG(R1,xyzw, v11.z);
  R11.xyzw = _temp_vec.xyzw;

  /* Slot 53: 0x00000000 0x0C856E0A 0x9416526C 0xFFBFF852 */
    MAD(oT1,xyzw, R9.xxz, v7.xxzw, c[A0+43].z);
  MAD(_temp_vec,xyzw, R9.xxz, v7.xxzw, c[A0+43].z);
  LOG(R1,xyzw, c[A0+43].z);
  R11.xyzw = _temp_vec.xyzw;

  /* Slot 54: 0x00000000 0x0E804018 0x69B4C83C 0x7F3FF862 */
    MAD(oT3,xyzw, v0.xyzx, R6.wyz, c[A0+2].xxw);
  MAD(_temp_vec,xyzw, v0.xyzx, R6.wyz, c[A0+2].xxw);
  LIT(R1,xyzw, c[A0+2].xxw);
  R3.xyzw = _temp_vec.xyzw;

  /* Slot 55: 0x00000000 0x0E86249B 0xAC912C65 0xDF6FF85E */
    MAD(_temp_vec,xyzw, c[A0+49].zyzw, R9.yxzx, -R7.xyzy);
  LIT(oT2,xyzw, -R7.xyzy);
  LIT(R1,xyzw, -R7.xyzy);
  R6.xyzw = _temp_vec.xyzw;

  /* Slot 56: 0x00000000 0x0E92F0DB 0xC4770C7C 0xFF9FF84A */
    MAD(oT0,xyzw, R12.wyzw, R8.xwzw, -c[A0+151].xyw);
  MAD(_temp_vec,xyzw, R12.wyzw, R8.xwzw, -c[A0+151].xyw);
  LIT(R1,xyzw, -c[A0+151].xyw);
  R9.xyzw = _temp_vec.xyzw;

  /* Slot 57: 0x00000000 0x0C917339 0x4620ED6C 0xAF1FF862 */
    MAD(oT3,xyzw, -R4.xwzy, -R7.xyx, -v9.y);
  LOG(R1,xyzw, -v9.y);

  /* Slot 58: 0x00000000 0x0C87F4C7 0xC6BED46D 0xFF4FF866 */
    MAD(_temp_vec,xyzw, R12.wxyw, -v10.yyw, -c[A0+63].x);
  LOG(oT3,xyzw, -c[A0+63].x);
  LOG(R1,xyzw, -c[A0+63].x);
  R4.xyzw = _temp_vec.xyzw;

  /* Slot 59: 0x00000000 0x0E8C1D39 0x9E35722C 0x1F4FF856 */
    MAD(_temp_vec,xyzw, -c[A0+96].xwzy, -v14.xyz, R0.zxzw);
  LIT(oT1,xyzw, R0.zxzw);
  LIT(R1,xyzw, R0.zxzw);
  R4.xyzw = _temp_vec.xyzw;

  /* Slot 60: 0x00000000 0x0E82239B 0x9634ECAE 0x3FAFF852 */
    MAD(oT1,xyzw, -R9.zyzw, -R7.xyz, -c[A0+17].xzzw);
  MAD(_temp_vec,xyzw, -R9.zyzw, -R7.xyz, -c[A0+17].xzzw);
  LIT(R1,xyzw, -c[A0+17].xzzw);
  R10.xyzw = _temp_vec.xyzw;

  /* Slot 61: 0x00000000 0x0E8E5817 0xBAAF4C6E 0x1F3FF862 */
    MAD(oT3,xyzw, v12.xyyw, -R10.yyyw, -R8);
  MAD(_temp_vec,xyzw, v12.xyyw, -R10.yyyw, -R8);
  LIT(R1,xyzw, -R8);
  R3.xyzw = _temp_vec.xyzw;

  /* Slot 62: 0x00000000 0x0C86B31B 0x447E9460 0xEF1FF84A */
    MAD(oT0,xyzw, -R4, v9.xw, -v9.x);
  LOG(R1,xyzw, -v9.x);

  /* Slot 63: 0x00000000 0x0E877A5B 0xA6170C6D 0x6F3FF84A */
    MAD(oT0,xyzw, R10.yyzw, -R8.xxzw, -v13);
  MAD(_temp_vec,xyzw, R10.yyzw, -R8.xxzw, -v13);
  LIT(R1,xyzw, -v13);
  R3.xyzw = _temp_vec.xyzw;

  /* Slot 64: 0x00000000 0x0E8989D5 0x4B375B4D 0xBF6FF85A */
    MAD(oT2,xyzw, -v4.wy, -c[A0+76].zyzw, c[A0+76].wyxw);
  MAD(_temp_vec,xyzw, -v4.wy, -c[A0+76].zyzw, c[A0+76].wyxw);
  LIT(R1,xyzw, c[A0+76].wyxw);
  R6.xyzw = _temp_vec.xyzw;

  /* Slot 65: 0x00000000 0x0C944019 0x2F375421 0xEF9FF852 */
    MAD(oT1,xyzw, c[A0+162].xyzy, -v0.zyzw, -v0.x);
  MAD(_temp_vec,xyzw, c[A0+162].xyzy, -v0.zyzw, -v0.x);
  LOG(R1,xyzw, -v0.x);
  R9.xyzw = _temp_vec.xyzw;

  /* Slot 66: 0x00000000 0x0C949814 0x19B7144B 0x3F9FF84A */
    MAD(oT0,xyzw, v12.xyyx, v12.wyzw, -c[A0+164].x);
  MAD(_temp_vec,xyzw, v12.xyyx, v12.wyzw, -c[A0+164].x);
  LOG(R1,xyzw, -c[A0+164].x);
  R9.xyzw = _temp_vec.xyzw;

  /* Slot 67: 0x00000000 0x0C970B17 0x2B948F0D 0x9F2FF84E */
    MAD(_temp_vec,xyzw, -v5.xyyw, -R4.wxz, -R6.w);
  LOG(oT0,xyzw, -R6.w);
  LOG(R1,xyzw, -R6.w);
  R2.xyzw = _temp_vec.xyzw;

  /* Slot 68: 0x00000000 0x0C85D12B 0x1436105C 0x3FAFF84E */
    MAD(_temp_vec,xyzw, -R1.xzzw, v8, c[A0+46].x);
  LOG(oT0,xyzw, c[A0+46].x);
  LOG(R1,xyzw, c[A0+46].x);
  R10.xyzw = _temp_vec.xyzw;

  /* Slot 69: 0x00000000 0x0C85644B 0x08269562 0xBF9FF85E */
    MAD(_temp_vec,xyzw, v2.yxzw, v2.xyxw, -c[A0+43].y);
  LOG(oT2,xyzw, -c[A0+43].y);
  LOG(R1,xyzw, -c[A0+43].y);
  R9.xyzw = _temp_vec.xyzw;

  /* Slot 70: 0x00000000 0x0E886B17 0x68226AED 0xAFBFF85A */
    MAD(oT2,xyzw, -v5.xyyw, R3.xyxy, v5.zwzw);
  MAD(_temp_vec,xyzw, -v5.xyyw, R3.xyxy, v5.zwzw);
  LIT(R1,xyzw, v5.zwzw);
  R11.xyzw = _temp_vec.xyzw;

  /* Slot 71: 0x00000000 0x0C947B5A 0xCE46F470 0xEFBFF84A */
    MAD(oT0,xyzw, -c[A0+163].yyz, -v13.xzxw, -v13.x);
  MAD(_temp_vec,xyzw, -c[A0+163].yyz, -v13.xzxw, -v13.x);
  LOG(R1,xyzw, -v13.x);
  R11.xyzw = _temp_vec.xyzw;

  /* Slot 72: 0x00000000 0x0C97E31A 0xC8B63CAC 0xDF9FF85E */
    MAD(_temp_vec,xyzw, -v1.xyz, c[A0+191].yyzw, -R3.x);
  LOG(oT2,xyzw, -R3.x);
  LOG(R1,xyzw, -R3.x);
  R9.xyzw = _temp_vec.xyzw;

  /* Slot 73: 0x00000000 0x0C957199 0x6A56086C 0x3F6FF856 */
    MAD(_temp_vec,xyzw, -v8.zyzy, -R0.xzzw, c[A0+171].x);
  LOG(oT1,xyzw, c[A0+171].x);
  LOG(R1,xyzw, c[A0+171].x);
  R6.xyzw = _temp_vec.xyzw;

  /* Slot 74: 0x00000000 0x0C94C33A 0x25B20B48 0x9F8FF852 */
    MAD(oT1,xyzw, -R2.xwz, R0.wyzy, R2.w);
  MAD(_temp_vec,xyzw, -R2.xwz, R0.wyzy, R2.w);
  LOG(R1,xyzw, R2.w);
  R8.xyzw = _temp_vec.xyzw;

  /* Slot 75: 0x00000000 0x0C8429FD 0x08366E2A 0x1F8FF866 */
    MAD(_temp_vec,xyzw, -v4.wwwy, R3, -R8.z);
  LOG(oT3,xyzw, -R8.z);
  LOG(R1,xyzw, -R8.z);
  R8.xyzw = _temp_vec.xyzw;

  /* Slot 76: 0x00000000 0x0C81411A 0xAE36FCEE 0xAF3FF84A */
    MAD(oT0,xyzw, -c[A0+10].xyz, -c[A0+10], -v0.x);
  MAD(_temp_vec,xyzw, -c[A0+10].xyz, -c[A0+10], -v0.x);
  LOG(R1,xyzw, -v0.x);
  R3.xyzw = _temp_vec.xyzw;

  /* Slot 77: 0x00000000 0x0E889BA9 0x2D76306D 0x1F4FF856 */
    MAD(_temp_vec,xyzw, -c[A0+68].zzzy, v13.zwzw, R4);
  LIT(oT1,xyzw, R4);
  LIT(R1,xyzw, R4);
  R4.xyzw = _temp_vec.xyzw;

  /* Slot 78: 0x00000000 0x0E8FBBEB 0x3A770B74 0xDF0FF85E */
    MAD(_temp_vec,xyzw, -v13.wzzw, -R8.xwzw, R3.wywy);
  LIT(oT2,xyzw, R3.wywy);
  LIT(R1,xyzw, R3.wywy);
  R0.xyzw = _temp_vec.xyzw;

  /* Slot 79: 0x00000000 0x0E97CC03 0x85A7706A 0xBFBFF866 */
    MAD(_temp_vec,xyzw, R8.xxxw, v6.wyxw, c[A0+190].xyz);
  LIT(oT3,xyzw, c[A0+190].xyz);
  LIT(R1,xyzw, c[A0+190].xyz);
  R11.xyzw = _temp_vec.xyzw;

  /* Slot 80: 0x00000000 0x0C8F1A2B 0xABA31E6A 0xEF8FF862 */
    MAD(oT3,xyzw, v13.xzzw, -c[A0+120].wyxy, -v13.z);
  MAD(_temp_vec,xyzw, v13.xzzw, -c[A0+120].wyxy, -v13.z);
  LOG(R1,xyzw, -v13.z);
  R8.xyzw = _temp_vec.xyzw;

  /* Slot 81: 0x00000000 0x0C82B02B 0x1C2EB46C 0xFF0FF84E */
    MAD(_temp_vec,xyzw, c[A0+21].xzzw, v8.xyyw, -c[A0+21].x);
  LOG(oT0,xyzw, -c[A0+21].x);
  LOG(R1,xyzw, -c[A0+21].x);
  R0.xyzw = _temp_vec.xyzw;

  /* Slot 82: 0x00000000 0x0E909528 0x6407502D 0xFF5FF84A */
    MAD(oT0,xyzw, -R6.xzzx, v10.xxxw, c[A0+132].xxzw);
  MAD(_temp_vec,xyzw, -R6.xzzx, v10.xxxw, c[A0+132].xxzw);
  LIT(R1,xyzw, c[A0+132].xxzw);
  R5.xyzw = _temp_vec.xyzw;

  /* Slot 83: 0x00000000 0x0E8F615B 0x1636583A 0x6FBFF84E */
    MAD(_temp_vec,xyzw, -R1.yyzw, -c[A0+123], v0.xxwz);
  LIT(oT0,xyzw, v0.xxwz);
  LIT(R1,xyzw, v0.xxwz);
  R11.xyzw = _temp_vec.xyzw;

  /* Slot 84: 0x00000000 0x0C88881F 0x2476284D 0x3F7FF866 */
    MAD(_temp_vec,xyzw, R2.xyw, R1.xwzw, c[A0+68].x);
  LOG(oT3,xyzw, c[A0+68].x);
  LOG(R1,xyzw, c[A0+68].x);
  R7.xyzw = _temp_vec.xyzw;

  /* Slot 85: 0x00000000 0x0E90B417 0xCCF6FC7E 0xFF6FF866 */
    MAD(_temp_vec,xyzw, c[A0+133].xyyw, c[A0+133].ywzw, -c[A0+133].xyw);
  LIT(oT3,xyzw, -c[A0+133].xyw);
  LIT(R1,xyzw, -c[A0+133].xyw);
  R6.xyzw = _temp_vec.xyzw;

  /* Slot 86: 0x00000000 0x0C864E2A 0xAA775CAC 0xBF2FF856 */
    MAD(_temp_vec,xyzw, v7.xz, -c[A0+50].xwzw, -c[A0+50].x);
  LOG(oT1,xyzw, -c[A0+50].x);
  LOG(R1,xyzw, -c[A0+50].x);
  R2.xyzw = _temp_vec.xyzw;

  /* Slot 87: 0x00000000 0x0C96973B 0x0636746E 0xDFBFF856 */
    MAD(_temp_vec,xyzw, -R0.xwzw, -v11, -R11.x);
  LOG(oT1,xyzw, -R11.x);
  LOG(R1,xyzw, -R11.x);
  R11.xyzw = _temp_vec.xyzw;

  /* Slot 88: 0x00000000 0x0E91A41D 0xB40E185F 0x3F8FF85A */
    MAD(oT2,xyzw, R11.xywy, c[A0+141].xxyw, c[A0+141].xyyw);
  MAD(_temp_vec,xyzw, R11.xywy, c[A0+141].xxyw, c[A0+141].xyyw);
  LIT(R1,xyzw, c[A0+141].xyyw);
  R8.xyzw = _temp_vec.xyzw;

  /* Slot 89: 0x00000000 0x0E94D497 0xC75EF452 0xBF8FF84E */
    MAD(_temp_vec,xyzw, R12.zyyw, -v10.zzw, -c[A0+166].xyyx);
  LIT(oT0,xyzw, -c[A0+166].xyyx);
  LIT(R1,xyzw, -c[A0+166].xyyx);
  R8.xyzw = _temp_vec.xyzw;

  /* Slot 90: 0x00000000 0x0C800BBA 0x4A365C61 0x5FAFF852 */
    MAD(oT1,xyzw, -v5.zwz, -c[A0+0], -R5.x);
  MAD(_temp_vec,xyzw, -v5.zwz, -c[A0+0], -R5.x);
  LOG(R1,xyzw, -R5.x);
  R10.xyzw = _temp_vec.xyzw;

  /* Slot 91: 0x00000000 0x0E82088B 0xC43F4870 0x9F7FF84A */
    MAD(oT0,xyzw, R12.zxzw, R10.xyw, R2.xywx);
  MAD(_temp_vec,xyzw, R12.zxzw, R10.xyw, R2.xywx);
  LIT(R1,xyzw, R2.xywx);
  R7.xyzw = _temp_vec.xyzw;

  /* Slot 92: 0x00000000 0x0C825655 0x16B22C6D 0x1F3FF856 */
    MAD(_temp_vec,xyzw, R1.y, -R1.yyzy, -R4.x);
  LOG(oT1,xyzw, -R4.x);
  LOG(R1,xyzw, -R4.x);
  R3.xyzw = _temp_vec.xyzw;

  /* Slot 93: 0x00000000 0x0C8A673B 0x2A133A4C 0xEFBFF862 */
    MAD(oT3,xyzw, -v3.xwzw, -c[A0+83].xxzy, v3.z);
  MAD(_temp_vec,xyzw, -v3.xwzw, -c[A0+83].xxzy, v3.z);
  LOG(R1,xyzw, v3.z);
  R11.xyzw = _temp_vec.xyzw;

  /* Slot 94: 0x00000000 0x0C8C6017 0x7E070E2D 0x9F4FF84A */
    MAD(oT0,xyzw, c[A0+99].xyyw, -R8.xxxw, -R6.z);
  MAD(_temp_vec,xyzw, c[A0+99].xyyw, -R8.xxxw, -R6.z);
  LOG(R1,xyzw, -R6.z);
  R4.xyzw = _temp_vec.xyzw;

  /* Slot 95: 0x00000000 0x0C8BE03B 0x0A3ED4EC 0x9F0FF85E */
    MAD(_temp_vec,xyzw, v0.xwzw, -v0.xyw, -R2.x);
  LOG(oT2,xyzw, -R2.x);
  LOG(R1,xyzw, -R2.x);
  R0.xyzw = _temp_vec.xyzw;

  /* Slot 96: 0x00000000 0x0E94FB14 0x38104BAF 0x3F4FF852 */
    MAD(oT1,xyzw, -v13.xyyx, R2.xxzx, c[A0+167].wzzw);
  MAD(_temp_vec,xyzw, -v13.xyyx, R2.xxzx, c[A0+167].wzzw);
  LIT(R1,xyzw, c[A0+167].wzzw);
  R4.xyzw = _temp_vec.xyzw;

  /* Slot 97: 0x00000000 0x0E846334 0x143EDF6D 0x6F4FF852 */
    MAD(oT1,xyzw, -R1.xwyx, c[A0+35].xyw, -v1.wyzw);
  MAD(_temp_vec,xyzw, -R1.xwyx, c[A0+35].xyw, -v1.wyzw);
  LIT(R1,xyzw, -v1.wyzw);
  R4.xyzw = _temp_vec.xyzw;

  /* Slot 98: 0x00000000 0x0C8A9137 0x16461849 0x6F1FF852 */
    MAD(oT1,xyzw, -R1.xwyw, -c[A0+84].xzxw, v8.x);
  LOG(R1,xyzw, v8.x);

  /* Slot 99: 0x00000000 0x0E85A203 0x1A276E70 0x6FAFF84E */
    MAD(_temp_vec,xyzw, v1.xxxw, -R11.xyxw, -v1.zywx);
  LIT(oT0,xyzw, -v1.zywx);
  LIT(R1,xyzw, -v1.zywx);
  R10.xyzw = _temp_vec.xyzw;

  /* Slot 100: 0x00000000 0x0E8F32CB 0x8C1648A1 0xAFAFF852 */
    MAD(oT1,xyzw, c[A0+121].wxzw, R2.xxzw, v9.xzzx);
  MAD(_temp_vec,xyzw, c[A0+121].wxzw, R2.xxzw, v9.xzzx);
  LIT(R1,xyzw, v9.xzzx);
  R10.xyzw = _temp_vec.xyzw;

  /* Slot 101: 0x00000000 0x0C84825B 0xA62AA861 0xAF7FF866 */
    MAD(_temp_vec,xyzw, R10.yyzw, -R5.xy, v1.x);
  LOG(oT3,xyzw, v1.x);
  LOG(R1,xyzw, v1.x);
  R7.xyzw = _temp_vec.xyzw;

  /* Slot 102: 0x00000000 0x0C88BA18 0x8533686C 0x7F5FF84A */
    MAD(oT0,xyzw, R8.xyzx, R11.zyzy, c[A0+69].x);
  MAD(_temp_vec,xyzw, R8.xyzx, R11.zyzy, c[A0+69].x);
  LOG(R1,xyzw, c[A0+69].x);
  R5.xyzw = _temp_vec.xyzw;

  /* Slot 103: 0x00000000 0x0C8DDE9B 0x39CE74AE 0x9F6FF85A */
    MAD(oT2,xyzw, v15.zyzw, v15.wzyw, -R10.x);
  MAD(_temp_vec,xyzw, v15.zyzw, v15.wzyw, -R10.x);
  LOG(R1,xyzw, -R10.x);
  R6.xyzw = _temp_vec.xyzw;

  /* Slot 104: 0x00000000 0x0C8EEABB 0x2A359420 0x9F6FF85A */
    MAD(oT2,xyzw, v5.zwzw, -v5.xyz, -R2.x);
  MAD(_temp_vec,xyzw, v5.zwzw, -v5.xyz, -R2.x);
  LOG(R1,xyzw, -R2.x);
  R6.xyzw = _temp_vec.xyzw;

  /* Slot 105: 0x00000000 0x0E966F9B 0x0436B451 0x3F0FF862 */
    MAD(oT3,xyzw, -R0.zyzw, v7, -c[A0+179].xyyx);
  MAD(_temp_vec,xyzw, -R0.zyzw, v7, -c[A0+179].xyyx);
  LIT(R1,xyzw, -c[A0+179].xyyx);
  R0.xyzw = _temp_vec.xyzw;

  /* Slot 106: 0x00000000 0x0E83CE13 0x5997916D 0x2FBFF852 */
    MAD(oT1,xyzw, v7.xyxw, v7.wxzw, v7.yyzw);
  MAD(_temp_vec,xyzw, v7.xyxw, v7.wxzw, v7.yyzw);
  LIT(R1,xyzw, v7.yyzw);
  R11.xyzw = _temp_vec.xyzw;

  /* Slot 107: 0x00000000 0x0C90220B 0xB6172C6D 0x7F2FF866 */
    MAD(_temp_vec,xyzw, R11.xxzw, -R9.xxzw, -c[A0+129].x);
  LOG(oT3,xyzw, -c[A0+129].x);
  LOG(R1,xyzw, -c[A0+129].x);
  R2.xyzw = _temp_vec.xyzw;

  /* Slot 108: 0x00000000 0x0E95ED08 0x7C59146A 0xAF6FF852 */
    MAD(oT1,xyzw, -c[A0+175].xxzx, v6.xzwx, -v6.xyz);
  MAD(_temp_vec,xyzw, -c[A0+175].xxzx, v6.xzwx, -v6.xyz);
  LIT(R1,xyzw, -v6.xyz);
  R6.xyzw = _temp_vec.xyzw;

  /* Slot 109: 0x00000000 0x0E91CF1B 0x0A375C2E 0x9FBFF862 */
    MAD(oT3,xyzw, -v7, -c[A0+142], -R10.xxzw);
  MAD(_temp_vec,xyzw, -v7, -c[A0+142], -R10.xxzw);
  LIT(R1,xyzw, -R10.xxzw);
  R11.xyzw = _temp_vec.xyzw;

  /* Slot 110: 0x00000000 0x0E86E519 0x3E26EF6E 0xDFBFF84A */
    MAD(oT0,xyzw, -c[A0+55].xyzy, -R7.xyxw, -R11.wyzw);
  MAD(_temp_vec,xyzw, -c[A0+55].xyzy, -R7.xyxw, -R11.wyzw);
  LIT(R1,xyzw, -R11.wyzw);
  R11.xyzw = _temp_vec.xyzw;

  /* Slot 111: 0x00000000 0x0C881783 0x883A5C6C 0xFFAFF862 */
    MAD(oT3,xyzw, -v11.zxxw, c[A0+64].xywy, -c[A0+64].x);
  MAD(_temp_vec,xyzw, -v11.zxxw, c[A0+64].xywy, -c[A0+64].x);
  LOG(R1,xyzw, -c[A0+64].x);
  R10.xyzw = _temp_vec.xyzw;

  /* Slot 112: 0x00000000 0x0E92D4BF 0x9AA8D81E 0x6F4FF85E */
    MAD(_temp_vec,xyzw, v10.zw, -c[A0+150].yyyx, v10.xxyw);
  LIT(oT2,xyzw, v10.xxyw);
  LIT(R1,xyzw, v10.xxyw);
  R4.xyzw = _temp_vec.xyzw;

  /* Slot 113: 0x00000000 0x0E92B42B 0x4C3E90E5 0xAF0FF85A */
    MAD(oT2,xyzw, c[A0+149].xzzw, v10.xyw, v10.xwzy);
  MAD(_temp_vec,xyzw, c[A0+149].xzzw, v10.xyw, v10.xwzy);
  LIT(R1,xyzw, v10.xwzy);
  R0.xyzw = _temp_vec.xyzw;

  /* Slot 114: 0x00000000 0x0C8F8DCB 0x18325469 0xBF0FF866 */
    MAD(_temp_vec,xyzw, -v6.wxzw, v6.xyzy, -c[A0+124].x);
  LOG(oT3,xyzw, -c[A0+124].x);
  LOG(R1,xyzw, -c[A0+124].x);
  R0.xyzw = _temp_vec.xyzw;

  /* Slot 115: 0x00000000 0x0C8639DB 0x1DA71C1B 0x3F7FF866 */
    MAD(_temp_vec,xyzw, -c[A0+49].wyzw, c[A0+49].wyxw, -c[A0+49].x);
  LOG(oT3,xyzw, -c[A0+49].x);
  LOG(R1,xyzw, -c[A0+49].x);
  R7.xyzw = _temp_vec.xyzw;

  /* Slot 116: 0x00000000 0x0E8FDD10 0x786AD86E 0x6FAFF866 */
    MAD(_temp_vec,xyzw, -v14.xyx, c[A0+126].xwy, v14);
  LIT(oT3,xyzw, v14);
  LIT(R1,xyzw, v14);
  R10.xyzw = _temp_vec.xyzw;

  /* Slot 117: 0x00000000 0x0C868E17 0x34163E4E 0x9F3FF84E */
    MAD(_temp_vec,xyzw, R3.xyyw, c[A0+52].xxzw, -R10.z);
  LOG(oT0,xyzw, -R10.z);
  LOG(R1,xyzw, -R10.z);
  R3.xyzw = _temp_vec.xyzw;

  /* Slot 118: 0x00000000 0x0E94659F 0x7AB0B96C 0x6F1FF85A */
    MAD(oT2,xyzw, -v2.zyw, -c[A0+163].yyzx, v2.yyzw);
  LIT(R1,xyzw, v2.yyzw);

  /* Slot 119: 0x00000000 0x0E827418 0x8410FF66 0x3F1FF85A */
    MAD(oT2,xyzw, R8.xyzx, c[A0+19].xxzx, -c[A0+19].wyzy);
  LIT(R1,xyzw, -c[A0+19].wyzy);

  /* Slot 120: 0x00000000 0x0C97451B 0x9A292AEF 0x3F4FF862 */
    MAD(oT3,xyzw, -v2, -R9.xyyx, c[A0+186].z);
  MAD(_temp_vec,xyzw, -v2, -R9.xyyx, c[A0+186].z);
  LOG(R1,xyzw, c[A0+186].z);
  R4.xyzw = _temp_vec.xyzw;

  /* Slot 121: 0x00000000 0x0C9643DB 0x7C362C64 0x1F1FF84A */
    MAD(oT0,xyzw, -c[A0+178].wyzw, R1, -R0.x);
  LOG(R1,xyzw, -R0.x);

  /* Slot 122: 0x00000000 0x0C8F3B9B 0x46374CE0 0x6F3FF862 */
    MAD(oT3,xyzw, -R4.zyzw, -R10, -v13.x);
  MAD(_temp_vec,xyzw, -R4.zyzw, -R10, -v13.x);
  LOG(R1,xyzw, -v13.x);
  R3.xyzw = _temp_vec.xyzw;

  /* Slot 123: 0x00000000 0x0E910653 0x386128AE 0x9F2FF84A */
    MAD(oT0,xyzw, v3.yyxw, R9.xwx, R10.xzzw);
  MAD(_temp_vec,xyzw, v3.yyxw, R9.xwx, R10.xzzw);
  LIT(R1,xyzw, R10.xzzw);
  R2.xyzw = _temp_vec.xyzw;

  /* Slot 124: 0x00000000 0x0E90BBDA 0x6830994E 0xAFBFF866 */
    MAD(_temp_vec,xyzw, -v13.wyz, c[A0+133].xyzx, v13.yyxw);
  LIT(oT3,xyzw, v13.yyxw);
  LIT(R1,xyzw, v13.yyxw);
  R11.xyzw = _temp_vec.xyzw;

  /* Slot 125: 0x00000000 0x0E97425A 0xC644B13F 0x1F3FF852 */
    MAD(oT1,xyzw, R12.yyz, -v1.xzxz, R12.yxw);
  MAD(_temp_vec,xyzw, R12.yyz, -v1.xzxz, R12.yxw);
  LIT(R1,xyzw, R12.yxw);
  R3.xyzw = _temp_vec.xyzw;

  /* Slot 126: 0x00000000 0x0E820C0D 0x993F303E 0x3F7FF85E */
    MAD(_temp_vec,xyzw, v6.xxwy, v6.zyw, c[A0+16].xxw);
  LIT(oT2,xyzw, c[A0+16].xxw);
  LIT(R1,xyzw, c[A0+16].xxw);
  R7.xyzw = _temp_vec.xyzw;

  /* Slot 127: 0x00000000 0x0E95652B 0x48F53461 0xEF8FF84A */
    MAD(oT0,xyzw, -v2.xzzw, v2.ywz, -v2.xyzx);
  MAD(_temp_vec,xyzw, -v2.xzzw, v2.ywz, -v2.xyzx);
  LIT(R1,xyzw, -v2.xyzx);
  R8.xyzw = _temp_vec.xyzw;

  /* Slot 128: 0x00000000 0x0C854A10 0xC832C825 0x5F0FF84A */
    MAD(oT0,xyzw, v5.xyx, R6.xyzy, R5.x);
  MAD(_temp_vec,xyzw, v5.xyx, R6.xyzy, R5.x);
  LOG(R1,xyzw, R5.x);
  R0.xyzw = _temp_vec.xyzw;

  /* Slot 129: 0x00000000 0x0E8C491B 0xA7DF3CAA 0x9F8FF84A */
    MAD(oT0,xyzw, -R10, -c[A0+98].wzw, -R10.xz);
  MAD(_temp_vec,xyzw, -R10, -c[A0+98].wzw, -R10.xz);
  LIT(R1,xyzw, -R10.xz);
  R8.xyzw = _temp_vec.xyzw;

  /* Slot 130: 0x00000000 0x0E8DB21B 0x8C367A20 0x7F9FF84A */
    MAD(oT0,xyzw, c[A0+109], c[A0+109], c[A0+109].zxzx);
  MAD(_temp_vec,xyzw, c[A0+109], c[A0+109], c[A0+109].zxzx);
  LIT(R1,xyzw, c[A0+109].zxzx);
  R9.xyzw = _temp_vec.xyzw;

  /* Slot 131: 0x00000000 0x0E8D0232 0x6C2734BC 0x7F5FF866 */
    MAD(_temp_vec,xyzw, c[A0+104].xwxz, v1.xyxw, -c[A0+104].xzw);
  LIT(oT3,xyzw, -c[A0+104].xzw);
  LIT(R1,xyzw, -c[A0+104].xzw);
  R5.xyzw = _temp_vec.xyzw;

  /* Slot 132: 0x00000000 0x0C93B33B 0x8E37195D 0xEF9FF856 */
    MAD(_temp_vec,xyzw, -c[A0+157].xwzw, -c[A0+157], v9.y);
  LOG(oT1,xyzw, v9.y);
  LOG(R1,xyzw, v9.y);
  R9.xyzw = _temp_vec.xyzw;

  /* Slot 133: 0x00000000 0x0C88A5E9 0x2B3228A4 0x6F8FF856 */
    MAD(_temp_vec,xyzw, -v2.wzzy, -R1.zyzy, v2.x);
  LOG(oT1,xyzw, v2.x);
  LOG(R1,xyzw, v2.x);
  R8.xyzw = _temp_vec.xyzw;

  /* Slot 134: 0x00000000 0x0C825D1B 0x8DBEDE7D 0x7FBFF866 */
    MAD(_temp_vec,xyzw, -c[A0+18], c[A0+18].wyw, -c[A0+18].z);
  LOG(oT3,xyzw, -c[A0+18].z);
  LOG(R1,xyzw, -c[A0+18].z);
  R11.xyzw = _temp_vec.xyzw;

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
  float fogFactor = fogParam.x + exp2(-fogDistance * fogDistance * fogParam.y * fogParam.y * 32.0);
  fogFactor -= 1.5;
  fogFactor = abs(fogFactor);
  if (isinf(fogDistance)) {
    oFog = vec4(0.000000);
  } else {
    oFog = clamp(NaNToValue(vec4(fogFactor), 0.000000), -FLOAT_MAX, FLOAT_MAX);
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
