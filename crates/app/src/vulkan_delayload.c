/* Safe delay-load hook for vulkan-1.dll on Windows x86_64.
 *
 * whisper.cpp's ggml-vulkan backend imports vkGetInstanceProcAddr from
 * vulkan-1.dll, which ships with graphics drivers rather than Windows.
 * Linking with /DELAYLOAD:vulkan-1.dll prevents missing-DLL startup dialogs,
 * and this hook intercepts missing, Vulkan < 1.2, or crash-disabled loaders so
 * ggml_vk_instance_init() cleanly sees VK_API_VERSION_1_0, catches
 * vk::SystemError in ggml_backend_vk_reg(), and falls back to AVX2 CPU.
 */

#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <delayimp.h>
#include <stdint.h>
#include <string.h>

typedef int32_t(__stdcall *pfn_vk_enumerate_instance_version)(uint32_t *);

static volatile LONG g_force_disable = 0;
/* 0 = unprobed, 1 = Vulkan 1.2+ available, -1 = unavailable/stubbed */
static volatile LONG g_probe_state = 0;

static int32_t __stdcall stub_vkEnumerateInstanceVersion(uint32_t *api_version) {
    if (api_version != NULL) {
        /* VK_API_VERSION_1_0 (< 1.2) triggers ggml_vulkan's clean CPU fallback. */
        *api_version = (1u << 22);
    }
    return 0; /* VK_SUCCESS */
}

static void *__stdcall stub_vkGetInstanceProcAddr(void *instance, const char *name) {
    (void)instance;
    if (name != NULL && strcmp(name, "vkEnumerateInstanceVersion") == 0) {
        return (void *)&stub_vkEnumerateInstanceVersion;
    }
    return NULL;
}

static int probe_vulkan_1_2(void) {
    HMODULE module = LoadLibraryW(L"vulkan-1.dll");
    if (module == NULL) {
        return 0;
    }
    if (GetProcAddress(module, "vkGetPhysicalDeviceFeatures2") == NULL) {
        FreeLibrary(module);
        return 0;
    }
    pfn_vk_enumerate_instance_version enumerate =
        (pfn_vk_enumerate_instance_version)GetProcAddress(module, "vkEnumerateInstanceVersion");
    if (enumerate == NULL) {
        FreeLibrary(module);
        return 0;
    }
    uint32_t version = 0;
    if (enumerate(&version) != 0) {
        FreeLibrary(module);
        return 0;
    }
    uint32_t major = (version >> 22) & 0x7fu;
    uint32_t minor = (version >> 12) & 0x3ffu;
    if (major > 1 || (major == 1 && minor >= 2)) {
        /* Leave vulkan-1.dll mapped for ggml-vulkan. */
        return 1;
    }
    FreeLibrary(module);
    return 0;
}

static int should_stub_vulkan(void) {
    if (InterlockedCompareExchange(&g_force_disable, 0, 0) != 0) {
        return 1;
    }
    LONG state = InterlockedCompareExchange(&g_probe_state, 0, 0);
    if (state == 0) {
        state = probe_vulkan_1_2() ? 1 : -1;
        InterlockedExchange(&g_probe_state, state);
    }
    return state < 0;
}

static int is_vulkan_dll(const char *dll) {
    return dll != NULL && _stricmp(dll, "vulkan-1.dll") == 0;
}

static FARPROC WINAPI stub_for_proc(PDelayLoadInfo info) {
    if (info->dlp.fImportByName && info->dlp.szProcName != NULL &&
        strcmp(info->dlp.szProcName, "vkEnumerateInstanceVersion") == 0) {
        return (FARPROC)&stub_vkEnumerateInstanceVersion;
    }
    return (FARPROC)&stub_vkGetInstanceProcAddr;
}

static FARPROC WINAPI vulkan_notify_hook(unsigned notify, PDelayLoadInfo info) {
    if (info == NULL || !is_vulkan_dll(info->szDll)) {
        return NULL;
    }
    if (notify == dliNotePreLoadLibrary && should_stub_vulkan()) {
        return (FARPROC)GetModuleHandleW(NULL);
    }
    if (notify == dliNotePreGetProcAddress && should_stub_vulkan()) {
        return stub_for_proc(info);
    }
    return NULL;
}

static FARPROC WINAPI vulkan_failure_hook(unsigned notify, PDelayLoadInfo info) {
    if (info == NULL || !is_vulkan_dll(info->szDll)) {
        return NULL;
    }
    if (notify == dliFailLoadLib) {
        InterlockedExchange(&g_probe_state, -1);
        return (FARPROC)GetModuleHandleW(NULL);
    }
    if (notify == dliFailGetProc) {
        InterlockedExchange(&g_probe_state, -1);
        return stub_for_proc(info);
    }
    return NULL;
}

/* Called from Rust so the linker always keeps this object and its hooks. */
void unabridged_disable_vulkan(void) {
    InterlockedExchange(&g_force_disable, 1);
}

int unabridged_vulkan_available(void) {
    return should_stub_vulkan() ? 0 : 1;
}

const PfnDliHook __pfnDliNotifyHook2 = vulkan_notify_hook;
const PfnDliHook __pfnDliFailureHook2 = vulkan_failure_hook;
