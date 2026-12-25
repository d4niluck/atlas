#include <stdint.h>
int init_vocab(const char *);
void release_vocab(void);
int encode(const char *,int,int *,int);
int64_t table_offset(const char *);
