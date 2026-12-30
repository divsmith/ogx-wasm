# Browser API probes (input to plans/research/browser-apis.md)

Synthetic data only. Needs the root `node_modules`, system Chrome, and `qemu-img` for
the validator.

    node scripts/probe-webgpu-capability.mjs   # adapter, features, limits, formats
    node scripts/probe-platform.mjs            # OPFS, qcow2 import, audio, gamepad, shared views (HEADED=0 to skip window)
    node scripts/validate-qcow2.mjs            # checks the synthetic qcow2 code against qemu-img

Format-probe limits: the probe shader writes `vec4f` and samples `texture_2d<f32>`, so
integer formats show as not renderable or sampleable, and `stencil8` shows no depth
target because the probe enables depth writes. Those are probe limits, not WebGPU ones.
