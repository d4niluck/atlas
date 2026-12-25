#include "gguf.h"
#include "native.h"
int64_t table_offset(const char *path) {
    struct gguf_context *g=gguf_init_from_file(path,(struct gguf_init_params){.no_alloc=true,.ctx=NULL});
    if(!g)return -1;
    int64_t i=gguf_find_tensor(g,"token_embd.weight"),offset=-1;
    if(i>=0 && gguf_get_tensor_type(g,i)==GGML_TYPE_BF16 &&
       gguf_get_tensor_ne(g,i)[0]==512 && gguf_get_tensor_ne(g,i)[1]==262144)
        offset=gguf_get_data_offset(g)+gguf_get_tensor_offset(g,i);
    gguf_free(g);
    return offset;
}
