#include <stdio.h>
#include <dlfcn.h>
int main(void){ printf("%p\n", dlsym(RTLD_DEFAULT,"os_set_custom_x18_abi_enabled")); return 0; }
