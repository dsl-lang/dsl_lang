// DSL-Lang CUDA Launch Runtime
//
// Provides dsl_cuda_launch_f64() — loads a PTX file at runtime via the CUDA
// Driver API (dynamically linked so the binary runs on non-CUDA hosts), copies
// a double-precision array to the GPU, launches the named kernel, and copies
// results back.
//
// Design goals:
//   - Zero CUDA SDK dependency at compile time: libcuda is dlopen'd at runtime.
//   - Falls back gracefully (returns 1) when CUDA is not installed.
//   - Grid/block dimensions are derived automatically from the array length.
//   - The PTX path is recorded at compile time (embedded as a string literal in
//     the generated host code) and resolved relative to the binary at runtime.
//
// API:
//   int dsl_cuda_launch_f64(
//       const char* ptx_path,     // path to .ptx file (absolute or relative)
//       const char* kernel_name,  // name of the PTX .entry function
//       double*     host_in,      // input array (read-only on device)
//       double*     host_out,     // output array (device writes, copied back)
//       int         n             // number of elements
//   );
//   Returns 0 on success, non-zero on any CUDA error or if CUDA is unavailable.

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

// ─── CUDA Driver API types (subset, redefined to avoid SDK dependency) ────────

typedef int           CUresult;
typedef void*         CUdevice_ptr_raw;
typedef unsigned long long CUdeviceptr;
typedef void*         CUcontext;
typedef void*         CUmodule;
typedef void*         CUfunction;
typedef void*         CUstream;

#define CUDA_SUCCESS 0
#define CU_JIT_MAX_REGISTERS      ((int)0)
#define CU_JIT_THREADS_PER_BLOCK  ((int)1)

// Function pointer typedefs for the driver API functions we need
typedef CUresult (*pfn_cuInit)(unsigned int);
typedef CUresult (*pfn_cuDeviceGet)(int*, int);
typedef CUresult (*pfn_cuCtxCreate)(CUcontext*, unsigned int, int);
typedef CUresult (*pfn_cuCtxDestroy)(CUcontext);
typedef CUresult (*pfn_cuModuleLoadData)(CUmodule*, const void*);
typedef CUresult (*pfn_cuModuleUnload)(CUmodule);
typedef CUresult (*pfn_cuModuleGetFunction)(CUfunction*, CUmodule, const char*);
typedef CUresult (*pfn_cuMemAlloc)(CUdeviceptr*, size_t);
typedef CUresult (*pfn_cuMemFree)(CUdeviceptr);
typedef CUresult (*pfn_cuMemcpyHtoD)(CUdeviceptr, const void*, size_t);
typedef CUresult (*pfn_cuMemcpyDtoH)(void*, CUdeviceptr, size_t);
typedef CUresult (*pfn_cuLaunchKernel)(CUfunction,
    unsigned int, unsigned int, unsigned int,   // grid  x/y/z
    unsigned int, unsigned int, unsigned int,   // block x/y/z
    unsigned int, CUstream, void**, void**);
typedef CUresult (*pfn_cuCtxSynchronize)(void);
typedef CUresult (*pfn_cuGetErrorString)(CUresult, const char**);

// ─── Dynamic loader ──────────────────────────────────────────────────────────

#if defined(_WIN32)
#  include <windows.h>
#  define DSL_DLOPEN(name)      LoadLibraryA(name)
#  define DSL_DLSYM(h, sym)     ((void*)GetProcAddress((HMODULE)(h), sym))
#  define DSL_DLCLOSE(h)        FreeLibrary((HMODULE)(h))
typedef HMODULE dsl_lib_t;
#else
#  include <dlfcn.h>
#  define DSL_DLOPEN(name)      dlopen(name, RTLD_LAZY | RTLD_GLOBAL)
#  define DSL_DLSYM(h, sym)     dlsym(h, sym)
#  define DSL_DLCLOSE(h)        dlclose(h)
typedef void* dsl_lib_t;
#endif

// ─── Resolve libcuda ─────────────────────────────────────────────────────────

static dsl_lib_t load_cuda_driver(void) {
#if defined(_WIN32)
    const char* candidates[] = { "nvcuda.dll", NULL };
#elif defined(__APPLE__)
    // macOS ships libcuda via CUDA toolkit; not present on most Macs
    const char* candidates[] = { "libcuda.dylib", "/usr/local/cuda/lib/libcuda.dylib", NULL };
#else
    // Linux: libcuda.so.1 is installed by the NVIDIA driver
    const char* candidates[] = { "libcuda.so", "libcuda.so.1", NULL };
#endif
    for (int i = 0; candidates[i]; i++) {
        dsl_lib_t h = DSL_DLOPEN(candidates[i]);
        if (h) return h;
    }
    return NULL;
}

#define LOAD_SYM(h, T, name, var) \
    T var = (T)DSL_DLSYM(h, #name); \
    if (!var) { \
        fprintf(stderr, "[dsl-gpu] symbol not found: %s\n", #name); \
        DSL_DLCLOSE(h); return 1; \
    }

// ─── Public API ──────────────────────────────────────────────────────────────

int dsl_cuda_launch_f64(const char* ptx_path,
                        const char* kernel_name,
                        double*     host_in,
                        double*     host_out,
                        int         n) {
    // 1. Load the CUDA driver library dynamically
    dsl_lib_t cuda_lib = load_cuda_driver();
    if (!cuda_lib) {
        fprintf(stderr,
            "[dsl-gpu] CUDA driver not found. Install NVIDIA drivers to run @gpu kernels.\n"
            "          Falling back to CPU execution.\n");
        return 1;
    }

    // 2. Resolve the driver API symbols we need
    LOAD_SYM(cuda_lib, pfn_cuInit,              cuInit,              cu_init);
    LOAD_SYM(cuda_lib, pfn_cuDeviceGet,         cuDeviceGet,         cu_device_get);
    LOAD_SYM(cuda_lib, pfn_cuCtxCreate,         cuCtxCreate_v2,      cu_ctx_create);
    LOAD_SYM(cuda_lib, pfn_cuCtxDestroy,        cuCtxDestroy_v2,     cu_ctx_destroy);
    LOAD_SYM(cuda_lib, pfn_cuModuleLoadData,    cuModuleLoadData,    cu_module_load_data);
    LOAD_SYM(cuda_lib, pfn_cuModuleUnload,      cuModuleUnload,      cu_module_unload);
    LOAD_SYM(cuda_lib, pfn_cuModuleGetFunction, cuModuleGetFunction, cu_module_get_fn);
    LOAD_SYM(cuda_lib, pfn_cuMemAlloc,          cuMemAlloc_v2,       cu_mem_alloc);
    LOAD_SYM(cuda_lib, pfn_cuMemFree,           cuMemFree_v2,        cu_mem_free);
    LOAD_SYM(cuda_lib, pfn_cuMemcpyHtoD,        cuMemcpyHtoD_v2,     cu_memcpy_htod);
    LOAD_SYM(cuda_lib, pfn_cuMemcpyDtoH,        cuMemcpyDtoH_v2,     cu_memcpy_dtoh);
    LOAD_SYM(cuda_lib, pfn_cuLaunchKernel,      cuLaunchKernel,      cu_launch_kernel);
    LOAD_SYM(cuda_lib, pfn_cuCtxSynchronize,    cuCtxSynchronize,    cu_ctx_sync);

    CUresult res;
    CUcontext ctx = NULL;
    CUmodule  mod = NULL;
    int       dev = 0;
    int       ret = 0;

    // 3. Init driver and create context on device 0
    if ((res = cu_init(0)) != CUDA_SUCCESS) {
        fprintf(stderr, "[dsl-gpu] cuInit failed (%d) — no CUDA device?\n", res);
        DSL_DLCLOSE(cuda_lib);
        return 1;
    }
    cu_device_get(&dev, 0);
    if ((res = cu_ctx_create(&ctx, 0, dev)) != CUDA_SUCCESS) {
        fprintf(stderr, "[dsl-gpu] cuCtxCreate failed (%d)\n", res);
        DSL_DLCLOSE(cuda_lib);
        return 1;
    }

    // 4. Read the PTX file from disk
    FILE* f = fopen(ptx_path, "rb");
    if (!f) {
        fprintf(stderr, "[dsl-gpu] cannot open PTX file: %s\n", ptx_path);
        ret = 1; goto cleanup_ctx;
    }
    fseek(f, 0, SEEK_END);
    long ptx_size = ftell(f);
    rewind(f);
    char* ptx_src = (char*)malloc((size_t)ptx_size + 1);
    if (!ptx_src) { fclose(f); ret = 1; goto cleanup_ctx; }
    fread(ptx_src, 1, (size_t)ptx_size, f);
    ptx_src[ptx_size] = '\0';
    fclose(f);

    // 5. JIT-compile the PTX into a CUDA module
    if ((res = cu_module_load_data(&mod, ptx_src)) != CUDA_SUCCESS) {
        fprintf(stderr, "[dsl-gpu] cuModuleLoadData failed (%d) — PTX JIT error\n", res);
        free(ptx_src); ret = 1; goto cleanup_ctx;
    }
    free(ptx_src);

    // 6. Get the kernel function handle
    CUfunction kernel;
    if ((res = cu_module_get_fn(&kernel, mod, kernel_name)) != CUDA_SUCCESS) {
        fprintf(stderr, "[dsl-gpu] cuModuleGetFunction('%s') failed (%d)\n", kernel_name, res);
        ret = 1; goto cleanup_mod;
    }

    // 7. Allocate device memory and copy inputs
    size_t bytes = (size_t)n * sizeof(double);
    CUdeviceptr d_in, d_out;
    if (cu_mem_alloc(&d_in,  bytes) != CUDA_SUCCESS ||
        cu_mem_alloc(&d_out, bytes) != CUDA_SUCCESS) {
        fprintf(stderr, "[dsl-gpu] cuMemAlloc failed\n");
        ret = 1; goto cleanup_mod;
    }
    cu_memcpy_htod(d_in, host_in, bytes);

    // 8. Launch: 1-D grid; 256 threads per block
    int block = 256;
    int grid  = (n + block - 1) / block;
    void* args[] = { &d_in, &d_out, &n };
    if ((res = cu_launch_kernel(kernel,
            (unsigned)grid, 1, 1,
            (unsigned)block, 1, 1,
            0, NULL, args, NULL)) != CUDA_SUCCESS) {
        fprintf(stderr, "[dsl-gpu] cuLaunchKernel failed (%d)\n", res);
        ret = 1; goto cleanup_mem;
    }

    // 9. Synchronize and copy results back
    cu_ctx_sync();
    cu_memcpy_dtoh(host_out, d_out, bytes);

cleanup_mem:
    cu_mem_free(d_in);
    cu_mem_free(d_out);
cleanup_mod:
    cu_module_unload(mod);
cleanup_ctx:
    cu_ctx_destroy(ctx);
    DSL_DLCLOSE(cuda_lib);
    return ret;
}
