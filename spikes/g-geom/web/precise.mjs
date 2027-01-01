// Keeps the meaning of GLSL `precise` in WGSL, which has no such qualifier.
//
// Chrome compiles WGSL with Metal's fast-math, which folds xemu's error terms to zero:
// fma(-a, b, a * b) and fma(1 / x, x, -1). xeKeep() passes a value through an XOR with a zero
// that only exists at run time, so the compiler cannot look through it.

const helpers = (zero) => `
float xeKeep(float x) { return uintBitsToFloat(floatBitsToUint(x) ^ (${zero})); }
`;

const plane = (c) => [
  `precise float zvalue = vtxPos0.${c} + (bc1*(vtxPos1.${c} - vtxPos0.${c}) + bc2*(vtxPos2.${c} - vtxPos0.${c}));`,
  `float zvalue = xeKeep(vtxPos0.${c} + xeKeep(xeKeep(bc1*xeKeep(vtxPos1.${c} - vtxPos0.${c})) + xeKeep(bc2*xeKeep(vtxPos2.${c} - vtxPos0.${c}))));`];

export function keepPrecise(source, zero) {
  let src = source;
  if (!/\bprecise\b/.test(src)) return src;
  const [zFrom, zTo] = src.includes('vtxPos0.w + (bc1') ? plane('w') : plane('z');
  src = src.replace(zFrom, zTo)
    .replace('float zslopeofs = depthFactor*triMZ*zvalue*zvalue;',
      'float zslopeofs = xeKeep(xeKeep(xeKeep(depthFactor*triMZ)*zvalue)*zvalue);') // left to right, as OpenGL does
    .replace('precise float r = 1.0 / src;', 'float r = xeKeep(1.0 / src);')
    .replace(/precise float (\w+) = (.*);/g, 'float $1 = xeKeep($2);')
    .replace(/^(bc\d) \/= (.*);$/gm, '$1 = xeKeep($1 / $2);')
    .replace(/^(bc\d) \*= (.*);$/gm, '$1 = xeKeep($1 * $2);')
    .replace('zvalue += depthFactor*triMZ;', 'zvalue = xeKeep(fma(depthFactor, triMZ, zvalue));') // fused in OpenGL
    .replace(/^( *)zvalue \+= (\w+);$/gm, '$1zvalue = xeKeep(zvalue + $2);');
  if (/\bprecise\b/.test(src)) throw new Error('a precise statement was not handled');
  // After the last declaration the helpers could need, before the first function.
  const at = src.search(/^(?:float|vec\d|void|int|bool) \w+\(.*\)\s*\{?$/m);
  return src.slice(0, at) + helpers(zero) + src.slice(at);
}
