// DSL-Lang Garbage Collector Runtime
//
// Mark-and-sweep GC with conservative stack scanning.
// All heap allocations go through gc_alloc() which tracks them in a linked list.
// Collection scans the stack conservatively (treating every aligned word as a
// potential pointer) to find roots, then sweeps unmarked objects.

#include <stdio.h>
#include <stdlib.h>
#include <stdint.h>
#include <string.h>

// ─── Object header ──────────────────────────────────────────────────────

typedef struct GCObject {
    struct GCObject* next;
    size_t size;
    uint8_t marked;
} GCObject;

// ─── Global state ───────────────────────────────────────────────────────

static GCObject* all_objects = NULL;
static size_t total_allocated = 0;
static size_t gc_threshold = 256 * 1024;  // 256KB initial threshold
static int gc_enabled = 0;
static int gc_collecting = 0;  // re-entrancy guard

// Stack base recorded at gc_init() time
static uintptr_t stack_base = 0;

// ─── GC API ─────────────────────────────────────────────────────────────

void gc_init(void) {
    // Record the stack base (top of stack at program start)
    volatile int dummy;
    stack_base = (uintptr_t)&dummy;
    gc_enabled = 1;
}

// Find the GCObject header for a user pointer (conservative: any interior pointer matches)
static GCObject* find_object(uintptr_t val) {
    GCObject* obj = all_objects;
    while (obj) {
        uintptr_t obj_start = (uintptr_t)(obj + 1);
        uintptr_t obj_end = obj_start + obj->size;
        if (val >= obj_start && val < obj_end) {
            return obj;
        }
        obj = obj->next;
    }
    return NULL;
}

static void gc_mark_from_range(uintptr_t lo, uintptr_t hi) {
    // Ensure lo < hi
    if (lo > hi) {
        uintptr_t tmp = lo;
        lo = hi;
        hi = tmp;
    }
    // Scan every aligned word in the range
    for (uintptr_t addr = lo; addr + sizeof(uintptr_t) <= hi; addr += sizeof(uintptr_t)) {
        uintptr_t val = *(uintptr_t*)addr;
        GCObject* obj = find_object(val);
        if (obj && !obj->marked) {
            obj->marked = 1;
            // Also scan inside the object for interior pointers (arrays holding string ptrs, etc.)
            uintptr_t obj_start = (uintptr_t)(obj + 1);
            gc_mark_from_range(obj_start, obj_start + obj->size);
        }
    }
}

void gc_collect(void) {
    if (!gc_enabled || gc_collecting) return;
    gc_collecting = 1;

    // Mark phase: conservative stack scan
    volatile int dummy;
    uintptr_t stack_top = (uintptr_t)&dummy;
    gc_mark_from_range(stack_top, stack_base);

    // Sweep phase: free unmarked objects
    GCObject** obj = &all_objects;
    while (*obj) {
        if (!(*obj)->marked) {
            GCObject* unreached = *obj;
            *obj = unreached->next;
            total_allocated -= unreached->size + sizeof(GCObject);
            free(unreached);
        } else {
            (*obj)->marked = 0;  // reset for next cycle
            obj = &(*obj)->next;
        }
    }

    // Grow threshold to avoid excessive collections
    if (gc_threshold < 64 * 1024 * 1024) {  // cap at 64MB
        gc_threshold *= 2;
    }

    gc_collecting = 0;
}

void* gc_alloc(size_t size) {
    // Trigger collection if above threshold
    if (gc_enabled && !gc_collecting && total_allocated + size > gc_threshold) {
        gc_collect();
    }

    GCObject* obj = (GCObject*)malloc(sizeof(GCObject) + size);
    if (!obj) {
        // Try collecting and retrying
        gc_collect();
        obj = (GCObject*)malloc(sizeof(GCObject) + size);
        if (!obj) {
            fprintf(stderr, "gc_alloc: out of memory\n");
            exit(1);
        }
    }

    obj->size = size;
    obj->marked = 0;
    obj->next = all_objects;
    all_objects = obj;
    total_allocated += size + sizeof(GCObject);

    void* ptr = (void*)(obj + 1);
    memset(ptr, 0, size);
    return ptr;
}

void gc_shutdown(void) {
    // Free all remaining objects
    GCObject* obj = all_objects;
    while (obj) {
        GCObject* next = obj->next;
        free(obj);
        obj = next;
    }
    all_objects = NULL;
    total_allocated = 0;
    gc_enabled = 0;
}
