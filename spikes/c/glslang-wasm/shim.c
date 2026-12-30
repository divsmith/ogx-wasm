/*
 * WASM shim around the glslang C API, mirroring pgraph_vk_compile_glsl_to_spv()
 * in xemu's pgraph/vk/glsl.c (same input struct, messages, resource limits and
 * SPIR-V options; optimizer not built, as in xemu's meson.build subproject).
 * The resource_limits table is extracted from that file by build.sh.
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <glslang/Include/glslang_c_interface.h>
#include "resource_limits.inc"

static char *result;
static size_t result_len;

static void set_result(const void *data, size_t len)
{
    free(result);
    result = malloc(len + 1);
    memcpy(result, data, len);
    result[len] = 0;
    result_len = len;
}

static int fail(const char *what, const char *log)
{
    char buf[4096];
    snprintf(buf, sizeof(buf), "%s: %s", what, log ? log : "");
    set_result(buf, strlen(buf));
    return 1;
}

void glslang_shim_init(void) { glslang_initialize_process(); }
const char *glslang_shim_result(void) { return result; }
size_t glslang_shim_result_len(void) { return result_len; }

/* vk_minor: 1..4, the Vulkan 1.x branch xemu would take on the host. */
int glslang_shim_compile(int stage, int vk_minor, const char *source)
{
    glslang_target_client_version_t client_version = GLSLANG_TARGET_VULKAN_1_1;
    glslang_target_language_version_t target_spv = GLSLANG_TARGET_SPV_1_3;
    if (vk_minor >= 3) {
        client_version = vk_minor >= 4 ? GLSLANG_TARGET_VULKAN_1_4
                                       : GLSLANG_TARGET_VULKAN_1_3;
        target_spv = GLSLANG_TARGET_SPV_1_6;
    } else if (vk_minor == 2) {
        client_version = GLSLANG_TARGET_VULKAN_1_2;
        target_spv = GLSLANG_TARGET_SPV_1_5;
    }

    const glslang_input_t input = {
        .language = GLSLANG_SOURCE_GLSL,
        .stage = stage,
        .client = GLSLANG_CLIENT_VULKAN,
        .client_version = client_version,
        .target_language = GLSLANG_TARGET_SPV,
        .target_language_version = target_spv,
        .code = source,
        .default_version = 460,
        .default_profile = GLSLANG_NO_PROFILE,
        .force_default_version_and_profile = false,
        .forward_compatible = false,
        .messages = GLSLANG_MSG_DEFAULT_BIT,
        .resource = &resource_limits,
    };

    glslang_shader_t *shader = glslang_shader_create(&input);
    if (!glslang_shader_preprocess(shader, &input)) {
        int r = fail("preprocess", glslang_shader_get_info_log(shader));
        glslang_shader_delete(shader);
        return r;
    }
    if (!glslang_shader_parse(shader, &input)) {
        int r = fail("parse", glslang_shader_get_info_log(shader));
        glslang_shader_delete(shader);
        return r;
    }
    glslang_program_t *program = glslang_program_create();
    glslang_program_add_shader(program, shader);
    if (!glslang_program_link(program, GLSLANG_MSG_SPV_RULES_BIT |
                                           GLSLANG_MSG_VULKAN_RULES_BIT)) {
        int r = fail("link", glslang_program_get_info_log(program));
        glslang_program_delete(program);
        glslang_shader_delete(shader);
        return r;
    }
    glslang_spv_options_t spv_options = { .validate = true };
    glslang_program_SPIRV_generate_with_options(program, stage, &spv_options);
    set_result(glslang_program_SPIRV_get_ptr(program),
               glslang_program_SPIRV_get_size(program) * sizeof(unsigned int));
    glslang_program_delete(program);
    glslang_shader_delete(shader);
    return 0;
}
