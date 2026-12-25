#include "llama.h"
#include <string.h>
static struct llama_model *model;
int init_vocab(const char *path) {
    if(model)return 1;
    struct llama_model_params params = llama_model_default_params();
    params.vocab_only = true;
    params.n_gpu_layers = 0;
    model = llama_model_load_from_file(path, params);
    return model != NULL;
}
int encode(const char *s, int len, int *out, int cap) {
    return llama_tokenize(llama_model_get_vocab(model),s,len,out,cap,true,true);
}
void release_vocab(void) { if(model)llama_model_free(model); model=NULL; }
