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
layout(location = 9) in vec4 v9;
layout(location = 10) in vec4 v10;
layout(location = 11) in vec4 v11;
layout(location = 12) in vec4 v12;
layout(location = 13) in vec4 v13;
layout(location = 14) in vec4 v14;
layout(location = 15) in vec4 v15;

#define position      v0
#define weight        v1
#define normal        v2.xyz
#define diffuse       v3
#define specular      v4
#define fogCoord      v5.x
#define pointSize     v6
#define backDiffuse   v7
#define backSpecular  v8
#define texture0      v9
#define texture1      v10
#define texture2      v11
#define texture3      v12
#define reserved1     v13
#define reserved2     v14
#define reserved3     v15


#define projectionMat mat4(c[0x04], c[0x04+1], c[0x04+2], c[0x04+3])
#define compositeMat mat4(c[0x00], c[0x00+1], c[0x00+2], c[0x00+3])

#define texPlaneS0 c[0x40 + 0]
#define texPlaneT0 c[0x40 + 1]
#define texPlaneR0 c[0x40 + 2]
#define texPlaneQ0 c[0x40 + 3]

#define texPlaneS1 c[0x48 + 0]
#define texPlaneT1 c[0x48 + 1]
#define texPlaneR1 c[0x48 + 2]
#define texPlaneQ1 c[0x48 + 3]

#define texPlaneS2 c[0x50 + 0]
#define texPlaneT2 c[0x50 + 1]
#define texPlaneR2 c[0x50 + 2]
#define texPlaneQ2 c[0x50 + 3]

#define texPlaneS3 c[0x58 + 0]
#define texPlaneT3 c[0x58 + 1]
#define texPlaneR3 c[0x58 + 2]
#define texPlaneQ3 c[0x58 + 3]

#define modelViewMat0 mat4(c[0x08], c[0x08+1], c[0x08+2], c[0x08+3])
#define modelViewMat1 mat4(c[0x10], c[0x10+1], c[0x10+2], c[0x10+3])
#define modelViewMat2 mat4(c[0x18], c[0x18+1], c[0x18+2], c[0x18+3])
#define modelViewMat3 mat4(c[0x20], c[0x20+1], c[0x20+2], c[0x20+3])

#define invModelViewMat0 mat4(c[0x0c], c[0x0c+1], c[0x0c+2], c[0x0c+3])
#define invModelViewMat1 mat4(c[0x14], c[0x14+1], c[0x14+2], c[0x14+3])
#define invModelViewMat2 mat4(c[0x1c], c[0x1c+1], c[0x1c+2], c[0x1c+3])
#define invModelViewMat3 mat4(c[0x24], c[0x24+1], c[0x24+2], c[0x24+3])

#define eyePosition c[0x38]

#define lightAmbientColor(i) ltctxb[0x00 + (i)*6].rgb
#define lightDiffuseColor(i) ltctxb[0x01 + (i)*6].rgb
#define lightSpecularColor(i) ltctxb[0x02 + (i)*6].rgb
#define lightBackAmbientColor(i) ltctxb[0x03 + (i)*6].rgb
#define lightBackDiffuseColor(i) ltctxb[0x04 + (i)*6].rgb
#define lightBackSpecularColor(i) ltctxb[0x05 + (i)*6].rgb

#define lightSpotFalloff(i) ltctxa[0x00 + (i)*2].xyz
#define lightSpotDirection(i) ltctxa[0x01 + (i)*2]

#define lightLocalRange(i) ltc1[0x04 + (i)].x

#define sceneAmbientColor ltctxa[0x11].rgb
#define materialEmissionColor ltctxa[0x13].rgb
#define materialAlpha ltctxa[0x13].a
#define backSceneAmbientColor ltctxa[0x12].rgb
#define backMaterialEmissionColor ltctxa[0x14].rgb
#define backMaterialAlpha ltctxa[0x14].a

void main() {
vec4 v2 = decompress_11_11_10(v2_cmp);
vec4 v3 = v3_sw.bgra;
/* Skinning mode 6 */
vec4 tPosition = vec4(0.0);
tPosition += (position * modelViewMat0).xyzw * weight.x;
tPosition += (position * modelViewMat1).xyzw * weight.y;
tPosition += (position * modelViewMat2).xyzw * weight.z;
tPosition += (position * modelViewMat3).xyzw * weight.w;
vec3 tNormal = vec3(0.0);
tNormal += (vec4(normal, 0.0) * invModelViewMat0).xyz * weight.x;
tNormal += (vec4(normal, 0.0) * invModelViewMat1).xyz * weight.y;
tNormal += (vec4(normal, 0.0) * invModelViewMat2).xyz * weight.z;
tNormal += (vec4(normal, 0.0) * invModelViewMat3).xyz * weight.w;
tNormal = normalize(tNormal);
/* Texgen for stage 0 */
{
  vec3 u = normalize(tPosition.xyz);
  vec3 r = reflect(u, tNormal);
  float invM = 1.0 / (2.0 * length(r + vec3(0.0, 0.0, 1.0)));
  oT0.x = r.x * invM + 0.5;
}
{
  vec3 u = normalize(tPosition.xyz);
  vec3 r = reflect(u, tNormal);
  float invM = 1.0 / (2.0 * length(r + vec3(0.0, 0.0, 1.0)));
  oT0.y = r.y * invM + 0.5;
}
{
  vec3 u = normalize(tPosition.xyz);
  vec3 r = reflect(u, tNormal);
  oT0.z = r.z;
}
oT0.w = dot(texPlaneQ0, tPosition);
/* Texgen for stage 1 */
{
  vec3 u = normalize(tPosition.xyz);
  vec3 r = reflect(u, tNormal);
  float invM = 1.0 / (2.0 * length(r + vec3(0.0, 0.0, 1.0)));
  oT1.x = r.x * invM + 0.5;
}
{
  vec3 u = normalize(tPosition.xyz);
  vec3 r = reflect(u, tNormal);
  float invM = 1.0 / (2.0 * length(r + vec3(0.0, 0.0, 1.0)));
  oT1.y = r.y * invM + 0.5;
}
{
  vec3 u = normalize(tPosition.xyz);
  vec3 r = reflect(u, tNormal);
  oT1.z = r.z;
}
oT1.w = dot(texPlaneQ1, tPosition);
/* Texgen for stage 2 */
{
  vec3 u = normalize(tPosition.xyz);
  vec3 r = reflect(u, tNormal);
  float invM = 1.0 / (2.0 * length(r + vec3(0.0, 0.0, 1.0)));
  oT2.x = r.x * invM + 0.5;
}
{
  vec3 u = normalize(tPosition.xyz);
  vec3 r = reflect(u, tNormal);
  float invM = 1.0 / (2.0 * length(r + vec3(0.0, 0.0, 1.0)));
  oT2.y = r.y * invM + 0.5;
}
{
  vec3 u = normalize(tPosition.xyz);
  vec3 r = reflect(u, tNormal);
  oT2.z = r.z;
}
oT2.w = dot(texPlaneQ2, tPosition);
/* Texgen for stage 3 */
{
  vec3 u = normalize(tPosition.xyz);
  vec3 r = reflect(u, tNormal);
  float invM = 1.0 / (2.0 * length(r + vec3(0.0, 0.0, 1.0)));
  oT3.x = r.x * invM + 0.5;
}
{
  vec3 u = normalize(tPosition.xyz);
  vec3 r = reflect(u, tNormal);
  float invM = 1.0 / (2.0 * length(r + vec3(0.0, 0.0, 1.0)));
  oT3.y = r.y * invM + 0.5;
}
{
  vec3 u = normalize(tPosition.xyz);
  vec3 r = reflect(u, tNormal);
  oT3.z = r.z;
}
oT3.w = dot(texPlaneQ3, tPosition);
oT0 = oT0 * texMat0;
oT1 = oT1 * texMat1;
oT2 = oT2 * texMat2;
oT3 = oT3 * texMat3;
oD0 = vec4(sceneAmbientColor, materialAlpha);
oD1 = vec4(0.0, 0.0, 0.0, specular.a);
oB0 = vec4(backSceneAmbientColor, backMaterialAlpha);
oB1 = vec4(0.0, 0.0, 0.0, specular.a);
vec3 VPeye = normalize(eyePosition.xyz / eyePosition.w - tPosition.xyz / tPosition.w);
/* Light 0 */ {
  vec3 tPos = tPosition.xyz/tPosition.w;
  vec3 VP = lightLocalPosition[0] - tPos;
  float d = length(VP);
  if (d <= lightLocalRange(0)) {
    VP = normalize(VP);
    float attenuation = 1.0 / (lightLocalAttenuation[0].x
                                 + lightLocalAttenuation[0].y * d
                                 + lightLocalAttenuation[0].z * d * d);
    vec3 halfVector = normalize(VP + VPeye);
    float nDotVP = max(0.0, dot(tNormal, VP));
    float nDotHV = max(0.0, dot(tNormal, halfVector));
    float bNDotVP = max(0.0, dot(-tNormal, VP));
    float bNDotHV = max(0.0, dot(-tNormal, halfVector));
    vec4 spotDir = lightSpotDirection(0);
    float spotDirDotVP = dot(spotDir.xyz, VP);
    float s = spotDirDotVP + spotDir.w;
    if (s <= 0.0) {
      attenuation = 0.0;
    } else if (s < 1.0) {
      vec3 spotFalloff = lightSpotFalloff(0);
      float spotFactor = 0.0;
      if (s > -spotFalloff.x) {
        float denom = spotFalloff.y * s + spotFalloff.z;
        if (denom == 0.0) {
          spotFactor = 1.0;
        } else if (denom > 0.0) {
          float num = s + spotFalloff.x;
          spotFactor = clamp(num / denom, 0.0, 1.0);
        }
      }
      attenuation *= spotFactor;
    }
    float pf = 0.0;
    if (nDotVP > 0.0 && nDotHV > -specularParams.x) {
      float denom = specularParams.y * nDotHV + specularParams.z;
      if (denom == 0.0) {
        pf = 10000.0;
      } else if (denom > 0.0) {
        pf = clamp((nDotHV + specularParams.x) / denom, 0.0, 10000.0);
      }
    }
    vec3 lightAmbient = lightAmbientColor(0) * attenuation;
    vec3 lightDiffuse = lightDiffuseColor(0) * attenuation * nDotVP;
    vec3 lightSpecular = lightSpecularColor(0) * attenuation * pf;
    oD0.rgb += lightAmbient;
    oD0.rgb += lightDiffuse;
    oD1.rgb += lightSpecular;
    float bPf = 0.0;
    if (bNDotVP > 0.0 && bNDotHV > -specularParamsBack.x) {
      float denom = specularParamsBack.y * bNDotHV + specularParamsBack.z;
      if (denom == 0.0) {
        bPf = 10000.0;
      } else if (denom > 0.0) {
        bPf = clamp((bNDotHV + specularParamsBack.x) / denom, 0.0, 10000.0);
      }
    }
    oB0.rgb += lightBackAmbientColor(0) * attenuation;
    oB0.rgb += lightBackDiffuseColor(0) * attenuation * bNDotVP;
    oB1.rgb += lightBackSpecularColor(0) * attenuation * bPf;
  }
}
/* Light 1 */ {
  vec3 tPos = tPosition.xyz/tPosition.w;
  vec3 VP = lightLocalPosition[1] - tPos;
  float d = length(VP);
  if (d <= lightLocalRange(1)) {
    VP = normalize(VP);
    float attenuation = 1.0 / (lightLocalAttenuation[1].x
                                 + lightLocalAttenuation[1].y * d
                                 + lightLocalAttenuation[1].z * d * d);
    vec3 halfVector = normalize(VP + VPeye);
    float nDotVP = max(0.0, dot(tNormal, VP));
    float nDotHV = max(0.0, dot(tNormal, halfVector));
    float bNDotVP = max(0.0, dot(-tNormal, VP));
    float bNDotHV = max(0.0, dot(-tNormal, halfVector));
    vec4 spotDir = lightSpotDirection(1);
    float spotDirDotVP = dot(spotDir.xyz, VP);
    float s = spotDirDotVP + spotDir.w;
    if (s <= 0.0) {
      attenuation = 0.0;
    } else if (s < 1.0) {
      vec3 spotFalloff = lightSpotFalloff(1);
      float spotFactor = 0.0;
      if (s > -spotFalloff.x) {
        float denom = spotFalloff.y * s + spotFalloff.z;
        if (denom == 0.0) {
          spotFactor = 1.0;
        } else if (denom > 0.0) {
          float num = s + spotFalloff.x;
          spotFactor = clamp(num / denom, 0.0, 1.0);
        }
      }
      attenuation *= spotFactor;
    }
    float pf = 0.0;
    if (nDotVP > 0.0 && nDotHV > -specularParams.x) {
      float denom = specularParams.y * nDotHV + specularParams.z;
      if (denom == 0.0) {
        pf = 10000.0;
      } else if (denom > 0.0) {
        pf = clamp((nDotHV + specularParams.x) / denom, 0.0, 10000.0);
      }
    }
    vec3 lightAmbient = lightAmbientColor(1) * attenuation;
    vec3 lightDiffuse = lightDiffuseColor(1) * attenuation * nDotVP;
    vec3 lightSpecular = lightSpecularColor(1) * attenuation * pf;
    oD0.rgb += lightAmbient;
    oD0.rgb += lightDiffuse;
    oD1.rgb += lightSpecular;
    float bPf = 0.0;
    if (bNDotVP > 0.0 && bNDotHV > -specularParamsBack.x) {
      float denom = specularParamsBack.y * bNDotHV + specularParamsBack.z;
      if (denom == 0.0) {
        bPf = 10000.0;
      } else if (denom > 0.0) {
        bPf = clamp((bNDotHV + specularParamsBack.x) / denom, 0.0, 10000.0);
      }
    }
    oB0.rgb += lightBackAmbientColor(1) * attenuation;
    oB0.rgb += lightBackDiffuseColor(1) * attenuation * bNDotVP;
    oB1.rgb += lightBackSpecularColor(1) * attenuation * bPf;
  }
}
/* Light 2 */ {
  vec3 tPos = tPosition.xyz/tPosition.w;
  vec3 VP = lightLocalPosition[2] - tPos;
  float d = length(VP);
  if (d <= lightLocalRange(2)) {
    VP = normalize(VP);
    float attenuation = 1.0 / (lightLocalAttenuation[2].x
                                 + lightLocalAttenuation[2].y * d
                                 + lightLocalAttenuation[2].z * d * d);
    vec3 halfVector = normalize(VP + VPeye);
    float nDotVP = max(0.0, dot(tNormal, VP));
    float nDotHV = max(0.0, dot(tNormal, halfVector));
    float bNDotVP = max(0.0, dot(-tNormal, VP));
    float bNDotHV = max(0.0, dot(-tNormal, halfVector));
    vec4 spotDir = lightSpotDirection(2);
    float spotDirDotVP = dot(spotDir.xyz, VP);
    float s = spotDirDotVP + spotDir.w;
    if (s <= 0.0) {
      attenuation = 0.0;
    } else if (s < 1.0) {
      vec3 spotFalloff = lightSpotFalloff(2);
      float spotFactor = 0.0;
      if (s > -spotFalloff.x) {
        float denom = spotFalloff.y * s + spotFalloff.z;
        if (denom == 0.0) {
          spotFactor = 1.0;
        } else if (denom > 0.0) {
          float num = s + spotFalloff.x;
          spotFactor = clamp(num / denom, 0.0, 1.0);
        }
      }
      attenuation *= spotFactor;
    }
    float pf = 0.0;
    if (nDotVP > 0.0 && nDotHV > -specularParams.x) {
      float denom = specularParams.y * nDotHV + specularParams.z;
      if (denom == 0.0) {
        pf = 10000.0;
      } else if (denom > 0.0) {
        pf = clamp((nDotHV + specularParams.x) / denom, 0.0, 10000.0);
      }
    }
    vec3 lightAmbient = lightAmbientColor(2) * attenuation;
    vec3 lightDiffuse = lightDiffuseColor(2) * attenuation * nDotVP;
    vec3 lightSpecular = lightSpecularColor(2) * attenuation * pf;
    oD0.rgb += lightAmbient;
    oD0.rgb += lightDiffuse;
    oD1.rgb += lightSpecular;
    float bPf = 0.0;
    if (bNDotVP > 0.0 && bNDotHV > -specularParamsBack.x) {
      float denom = specularParamsBack.y * bNDotHV + specularParamsBack.z;
      if (denom == 0.0) {
        bPf = 10000.0;
      } else if (denom > 0.0) {
        bPf = clamp((bNDotHV + specularParamsBack.x) / denom, 0.0, 10000.0);
      }
    }
    oB0.rgb += lightBackAmbientColor(2) * attenuation;
    oB0.rgb += lightBackDiffuseColor(2) * attenuation * bNDotVP;
    oB1.rgb += lightBackSpecularColor(2) * attenuation * bPf;
  }
}
/* Light 3 */ {
  vec3 tPos = tPosition.xyz/tPosition.w;
  vec3 VP = lightLocalPosition[3] - tPos;
  float d = length(VP);
  if (d <= lightLocalRange(3)) {
    VP = normalize(VP);
    float attenuation = 1.0 / (lightLocalAttenuation[3].x
                                 + lightLocalAttenuation[3].y * d
                                 + lightLocalAttenuation[3].z * d * d);
    vec3 halfVector = normalize(VP + VPeye);
    float nDotVP = max(0.0, dot(tNormal, VP));
    float nDotHV = max(0.0, dot(tNormal, halfVector));
    float bNDotVP = max(0.0, dot(-tNormal, VP));
    float bNDotHV = max(0.0, dot(-tNormal, halfVector));
    vec4 spotDir = lightSpotDirection(3);
    float spotDirDotVP = dot(spotDir.xyz, VP);
    float s = spotDirDotVP + spotDir.w;
    if (s <= 0.0) {
      attenuation = 0.0;
    } else if (s < 1.0) {
      vec3 spotFalloff = lightSpotFalloff(3);
      float spotFactor = 0.0;
      if (s > -spotFalloff.x) {
        float denom = spotFalloff.y * s + spotFalloff.z;
        if (denom == 0.0) {
          spotFactor = 1.0;
        } else if (denom > 0.0) {
          float num = s + spotFalloff.x;
          spotFactor = clamp(num / denom, 0.0, 1.0);
        }
      }
      attenuation *= spotFactor;
    }
    float pf = 0.0;
    if (nDotVP > 0.0 && nDotHV > -specularParams.x) {
      float denom = specularParams.y * nDotHV + specularParams.z;
      if (denom == 0.0) {
        pf = 10000.0;
      } else if (denom > 0.0) {
        pf = clamp((nDotHV + specularParams.x) / denom, 0.0, 10000.0);
      }
    }
    vec3 lightAmbient = lightAmbientColor(3) * attenuation;
    vec3 lightDiffuse = lightDiffuseColor(3) * attenuation * nDotVP;
    vec3 lightSpecular = lightSpecularColor(3) * attenuation * pf;
    oD0.rgb += lightAmbient;
    oD0.rgb += lightDiffuse;
    oD1.rgb += lightSpecular;
    float bPf = 0.0;
    if (bNDotVP > 0.0 && bNDotHV > -specularParamsBack.x) {
      float denom = specularParamsBack.y * bNDotHV + specularParamsBack.z;
      if (denom == 0.0) {
        bPf = 10000.0;
      } else if (denom > 0.0) {
        bPf = clamp((bNDotHV + specularParamsBack.x) / denom, 0.0, 10000.0);
      }
    }
    oB0.rgb += lightBackAmbientColor(3) * attenuation;
    oB0.rgb += lightBackDiffuseColor(3) * attenuation * bNDotVP;
    oB1.rgb += lightBackSpecularColor(3) * attenuation * bPf;
  }
}
/* Light 4 */ {
  vec3 tPos = tPosition.xyz/tPosition.w;
  vec3 VP = lightLocalPosition[4] - tPos;
  float d = length(VP);
  if (d <= lightLocalRange(4)) {
    VP = normalize(VP);
    float attenuation = 1.0 / (lightLocalAttenuation[4].x
                                 + lightLocalAttenuation[4].y * d
                                 + lightLocalAttenuation[4].z * d * d);
    vec3 halfVector = normalize(VP + VPeye);
    float nDotVP = max(0.0, dot(tNormal, VP));
    float nDotHV = max(0.0, dot(tNormal, halfVector));
    float bNDotVP = max(0.0, dot(-tNormal, VP));
    float bNDotHV = max(0.0, dot(-tNormal, halfVector));
    vec4 spotDir = lightSpotDirection(4);
    float spotDirDotVP = dot(spotDir.xyz, VP);
    float s = spotDirDotVP + spotDir.w;
    if (s <= 0.0) {
      attenuation = 0.0;
    } else if (s < 1.0) {
      vec3 spotFalloff = lightSpotFalloff(4);
      float spotFactor = 0.0;
      if (s > -spotFalloff.x) {
        float denom = spotFalloff.y * s + spotFalloff.z;
        if (denom == 0.0) {
          spotFactor = 1.0;
        } else if (denom > 0.0) {
          float num = s + spotFalloff.x;
          spotFactor = clamp(num / denom, 0.0, 1.0);
        }
      }
      attenuation *= spotFactor;
    }
    float pf = 0.0;
    if (nDotVP > 0.0 && nDotHV > -specularParams.x) {
      float denom = specularParams.y * nDotHV + specularParams.z;
      if (denom == 0.0) {
        pf = 10000.0;
      } else if (denom > 0.0) {
        pf = clamp((nDotHV + specularParams.x) / denom, 0.0, 10000.0);
      }
    }
    vec3 lightAmbient = lightAmbientColor(4) * attenuation;
    vec3 lightDiffuse = lightDiffuseColor(4) * attenuation * nDotVP;
    vec3 lightSpecular = lightSpecularColor(4) * attenuation * pf;
    oD0.rgb += lightAmbient;
    oD0.rgb += lightDiffuse;
    oD1.rgb += lightSpecular;
    float bPf = 0.0;
    if (bNDotVP > 0.0 && bNDotHV > -specularParamsBack.x) {
      float denom = specularParamsBack.y * bNDotHV + specularParamsBack.z;
      if (denom == 0.0) {
        bPf = 10000.0;
      } else if (denom > 0.0) {
        bPf = clamp((bNDotHV + specularParamsBack.x) / denom, 0.0, 10000.0);
      }
    }
    oB0.rgb += lightBackAmbientColor(4) * attenuation;
    oB0.rgb += lightBackDiffuseColor(4) * attenuation * bNDotVP;
    oB1.rgb += lightBackSpecularColor(4) * attenuation * bPf;
  }
}
/* Light 5 */ {
  vec3 tPos = tPosition.xyz/tPosition.w;
  vec3 VP = lightLocalPosition[5] - tPos;
  float d = length(VP);
  if (d <= lightLocalRange(5)) {
    VP = normalize(VP);
    float attenuation = 1.0 / (lightLocalAttenuation[5].x
                                 + lightLocalAttenuation[5].y * d
                                 + lightLocalAttenuation[5].z * d * d);
    vec3 halfVector = normalize(VP + VPeye);
    float nDotVP = max(0.0, dot(tNormal, VP));
    float nDotHV = max(0.0, dot(tNormal, halfVector));
    float bNDotVP = max(0.0, dot(-tNormal, VP));
    float bNDotHV = max(0.0, dot(-tNormal, halfVector));
    vec4 spotDir = lightSpotDirection(5);
    float spotDirDotVP = dot(spotDir.xyz, VP);
    float s = spotDirDotVP + spotDir.w;
    if (s <= 0.0) {
      attenuation = 0.0;
    } else if (s < 1.0) {
      vec3 spotFalloff = lightSpotFalloff(5);
      float spotFactor = 0.0;
      if (s > -spotFalloff.x) {
        float denom = spotFalloff.y * s + spotFalloff.z;
        if (denom == 0.0) {
          spotFactor = 1.0;
        } else if (denom > 0.0) {
          float num = s + spotFalloff.x;
          spotFactor = clamp(num / denom, 0.0, 1.0);
        }
      }
      attenuation *= spotFactor;
    }
    float pf = 0.0;
    if (nDotVP > 0.0 && nDotHV > -specularParams.x) {
      float denom = specularParams.y * nDotHV + specularParams.z;
      if (denom == 0.0) {
        pf = 10000.0;
      } else if (denom > 0.0) {
        pf = clamp((nDotHV + specularParams.x) / denom, 0.0, 10000.0);
      }
    }
    vec3 lightAmbient = lightAmbientColor(5) * attenuation;
    vec3 lightDiffuse = lightDiffuseColor(5) * attenuation * nDotVP;
    vec3 lightSpecular = lightSpecularColor(5) * attenuation * pf;
    oD0.rgb += lightAmbient;
    oD0.rgb += lightDiffuse;
    oD1.rgb += lightSpecular;
    float bPf = 0.0;
    if (bNDotVP > 0.0 && bNDotHV > -specularParamsBack.x) {
      float denom = specularParamsBack.y * bNDotHV + specularParamsBack.z;
      if (denom == 0.0) {
        bPf = 10000.0;
      } else if (denom > 0.0) {
        bPf = clamp((bNDotHV + specularParamsBack.x) / denom, 0.0, 10000.0);
      }
    }
    oB0.rgb += lightBackAmbientColor(5) * attenuation;
    oB0.rgb += lightBackDiffuseColor(5) * attenuation * bNDotVP;
    oB1.rgb += lightBackSpecularColor(5) * attenuation * bPf;
  }
}
/* Light 6 */ {
  vec3 tPos = tPosition.xyz/tPosition.w;
  vec3 VP = lightLocalPosition[6] - tPos;
  float d = length(VP);
  if (d <= lightLocalRange(6)) {
    VP = normalize(VP);
    float attenuation = 1.0 / (lightLocalAttenuation[6].x
                                 + lightLocalAttenuation[6].y * d
                                 + lightLocalAttenuation[6].z * d * d);
    vec3 halfVector = normalize(VP + VPeye);
    float nDotVP = max(0.0, dot(tNormal, VP));
    float nDotHV = max(0.0, dot(tNormal, halfVector));
    float bNDotVP = max(0.0, dot(-tNormal, VP));
    float bNDotHV = max(0.0, dot(-tNormal, halfVector));
    vec4 spotDir = lightSpotDirection(6);
    float spotDirDotVP = dot(spotDir.xyz, VP);
    float s = spotDirDotVP + spotDir.w;
    if (s <= 0.0) {
      attenuation = 0.0;
    } else if (s < 1.0) {
      vec3 spotFalloff = lightSpotFalloff(6);
      float spotFactor = 0.0;
      if (s > -spotFalloff.x) {
        float denom = spotFalloff.y * s + spotFalloff.z;
        if (denom == 0.0) {
          spotFactor = 1.0;
        } else if (denom > 0.0) {
          float num = s + spotFalloff.x;
          spotFactor = clamp(num / denom, 0.0, 1.0);
        }
      }
      attenuation *= spotFactor;
    }
    float pf = 0.0;
    if (nDotVP > 0.0 && nDotHV > -specularParams.x) {
      float denom = specularParams.y * nDotHV + specularParams.z;
      if (denom == 0.0) {
        pf = 10000.0;
      } else if (denom > 0.0) {
        pf = clamp((nDotHV + specularParams.x) / denom, 0.0, 10000.0);
      }
    }
    vec3 lightAmbient = lightAmbientColor(6) * attenuation;
    vec3 lightDiffuse = lightDiffuseColor(6) * attenuation * nDotVP;
    vec3 lightSpecular = lightSpecularColor(6) * attenuation * pf;
    oD0.rgb += lightAmbient;
    oD0.rgb += lightDiffuse;
    oD1.rgb += lightSpecular;
    float bPf = 0.0;
    if (bNDotVP > 0.0 && bNDotHV > -specularParamsBack.x) {
      float denom = specularParamsBack.y * bNDotHV + specularParamsBack.z;
      if (denom == 0.0) {
        bPf = 10000.0;
      } else if (denom > 0.0) {
        bPf = clamp((bNDotHV + specularParamsBack.x) / denom, 0.0, 10000.0);
      }
    }
    oB0.rgb += lightBackAmbientColor(6) * attenuation;
    oB0.rgb += lightBackDiffuseColor(6) * attenuation * bNDotVP;
    oB1.rgb += lightBackSpecularColor(6) * attenuation * bPf;
  }
}
/* Light 7 */ {
  vec3 tPos = tPosition.xyz/tPosition.w;
  vec3 VP = lightLocalPosition[7] - tPos;
  float d = length(VP);
  if (d <= lightLocalRange(7)) {
    VP = normalize(VP);
    float attenuation = 1.0 / (lightLocalAttenuation[7].x
                                 + lightLocalAttenuation[7].y * d
                                 + lightLocalAttenuation[7].z * d * d);
    vec3 halfVector = normalize(VP + VPeye);
    float nDotVP = max(0.0, dot(tNormal, VP));
    float nDotHV = max(0.0, dot(tNormal, halfVector));
    float bNDotVP = max(0.0, dot(-tNormal, VP));
    float bNDotHV = max(0.0, dot(-tNormal, halfVector));
    vec4 spotDir = lightSpotDirection(7);
    float spotDirDotVP = dot(spotDir.xyz, VP);
    float s = spotDirDotVP + spotDir.w;
    if (s <= 0.0) {
      attenuation = 0.0;
    } else if (s < 1.0) {
      vec3 spotFalloff = lightSpotFalloff(7);
      float spotFactor = 0.0;
      if (s > -spotFalloff.x) {
        float denom = spotFalloff.y * s + spotFalloff.z;
        if (denom == 0.0) {
          spotFactor = 1.0;
        } else if (denom > 0.0) {
          float num = s + spotFalloff.x;
          spotFactor = clamp(num / denom, 0.0, 1.0);
        }
      }
      attenuation *= spotFactor;
    }
    float pf = 0.0;
    if (nDotVP > 0.0 && nDotHV > -specularParams.x) {
      float denom = specularParams.y * nDotHV + specularParams.z;
      if (denom == 0.0) {
        pf = 10000.0;
      } else if (denom > 0.0) {
        pf = clamp((nDotHV + specularParams.x) / denom, 0.0, 10000.0);
      }
    }
    vec3 lightAmbient = lightAmbientColor(7) * attenuation;
    vec3 lightDiffuse = lightDiffuseColor(7) * attenuation * nDotVP;
    vec3 lightSpecular = lightSpecularColor(7) * attenuation * pf;
    oD0.rgb += lightAmbient;
    oD0.rgb += lightDiffuse;
    oD1.rgb += lightSpecular;
    float bPf = 0.0;
    if (bNDotVP > 0.0 && bNDotHV > -specularParamsBack.x) {
      float denom = specularParamsBack.y * bNDotHV + specularParamsBack.z;
      if (denom == 0.0) {
        bPf = 10000.0;
      } else if (denom > 0.0) {
        bPf = clamp((bNDotHV + specularParamsBack.x) / denom, 0.0, 10000.0);
      }
    }
    oB0.rgb += lightBackAmbientColor(7) * attenuation;
    oB0.rgb += lightBackDiffuseColor(7) * attenuation * bNDotVP;
    oB1.rgb += lightBackSpecularColor(7) * attenuation * bPf;
  }
}
  float fogDistance = length(tPosition.xyz);
  oPos = tPosition * compositeMat;
  oPos.w = clampAwayZeroInf(oPos.w);
  oPos.xy /= oPos.w;
  oPos.xy += c[0x3b].xy;
  oPos.xy = roundScreenCoords(oPos.xy);
  vec4 vtxPos = vec4(oPos.xy, oPos.z / oPos.w, oPos.w);
  oPos.z = oPos.z / clipRange.y;
  oPos.xy = (2.0f * oPos.xy - surfaceSize) / surfaceSize;
  oPos.xy *= oPos.w;
  float d_e = length(position * modelViewMat0);
  float ptMinSize = min(pointParams[7], 63.875);
  float ptMaxSize = min(pointParams[3] + ptMinSize, 63.875);
  oPts.x = 1/sqrt(pointParams[0] + pointParams[1] * d_e + pointParams[2] * d_e * d_e) + pointParams[6];
  oPts.x = clamp(oPts.x * pointParams[3] + pointParams[7], ptMinSize, ptMaxSize) * 1;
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
