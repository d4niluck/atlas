use atlas_llama_probe::Encoder;

// Use the same explicit fixtures as semantic_rename_real. Missing setup must
// not turn a real-model check into a successful no-op.
pub fn start() -> Encoder {
    let exe = std::env::var("ATLAS_TEST_LLAMA").expect("Set ATLAS_TEST_LLAMA to llama-server");
    let model = std::env::var("ATLAS_TEST_EMBEDDER").expect("Set ATLAS_TEST_EMBEDDER to the embedding GGUF");
    Encoder::start(&exe, &model).expect("start test embedding server")
}
