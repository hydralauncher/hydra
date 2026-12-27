/* Writes to a page that is not there. With winedbg attached, the program must still end with the code of that. */
int main( void ) { *(volatile int *)(volatile long long)0x10 = 1; return 77; }
