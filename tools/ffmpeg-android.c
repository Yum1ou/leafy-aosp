
/* LeafyAOSP: Android's coders answer over Binder; a program of its own has nobody listening there. */
#include <dlfcn.h>
__attribute__((constructor)) static void leafy_binder(void)
{
    void *lib = dlopen("libbinder_ndk.so", RTLD_NOW);
    void (*start)(void) = lib ? (void (*)(void))dlsym(lib, "ABinderProcess_startThreadPool") : 0;
    if (start)
        start();
}
