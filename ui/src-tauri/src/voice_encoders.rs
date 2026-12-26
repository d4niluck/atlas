// Verified artifacts from ggerganov/whisper.cpp at 5359861c739e955e79d9a303bcbc70fb988958b1
fn encoder(q:&str)->Result<Encoder,String>{match q {
"base"=>Ok(Encoder{archive:"ggml-base-encoder.mlmodelc.zip",sha:"7e6ab77041942572f239b5b602f8aaa1c3ed29d73e3d8f20abea03a773541089",size:37922638,files:&[
("analytics/coremldata.bin","2441ae34fc7d12946dba7b63379063e856ffc7c3e11ba5f7533efb1450562ca6",207),
("coremldata.bin","05fe28591b40616fa0c34ad7b853133623f5300923ec812acb11459c411acf3b",149),
("metadata.json","1d2afa28a74d56805ba370b19d64812f9bed73f57bbf90c8e599230e900eec0a",1483),
("model.mil","7df13096e03b3a71fb45112c55885642f1f7c84fba68c00aaf50249fe0b5fbfe",63236),
("weights/weight.bin","aa38c9d90f01effad1990d1f17e67cd8382c6486b8e5a4dbacf44439cd838a38",41193984),
]}),
"small"=>Ok(Encoder{archive:"ggml-small-encoder.mlmodelc.zip",sha:"de43fb9fed471e95c19e60ae67575c2bf09e8fb607016da171b06ddad313988b",size:163083239,files:&[
("analytics/coremldata.bin","18ad2072ae82872c2ba8a187071e1e7d6c1105253685e7aa95138adcf07874e0",207),
("coremldata.bin","05fe28591b40616fa0c34ad7b853133623f5300923ec812acb11459c411acf3b",149),
("metadata.json","5ea4ee5a7951b7c634c1f466e01f724a5c1d6518581897a9bc6ba9d29fd63c91",1486),
("model.mil","212803ac64bf486b70e50556fa77131dab1cd4a9a4d243edb0c700b222911aac",121816),
("weights/weight.bin","87eed4ae76f11a2d4a50786bc7423d4b45c2d0d9ca05577a3bd2557452072eaf",176339456),
]}),
"medium"=>Ok(Encoder{archive:"ggml-medium-encoder.mlmodelc.zip",sha:"79b0b8d436d47d3f24dd3afc91f19447dd686a4f37521b2f6d9c30a642133fbd",size:567829413,files:&[
("analytics/coremldata.bin","adbe456375e7eb3407732a426ecb65bbda86860e4aa801f3a696b70b8a533cdd",207),
("coremldata.bin","05fe28591b40616fa0c34ad7b853133623f5300923ec812acb11459c411acf3b",149),
("metadata.json","52d6c763e79c2c4063ca043673a4863b296271d1ea3ce31f7b2a968887582598",1488),
("model.mil","9d9a9fa802d224235532070b049482852a194d8bfeac7a0f194dfe54cebd4ff2",240936),
("weights/weight.bin","6a188b0e4e3109f28f38f1f47ea2497ffe623923419df8e1ae12cb5f809a1815",614507008),
]}),
_=>Err("Неизвестная модель распознавания".into())}}
