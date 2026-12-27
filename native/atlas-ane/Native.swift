import Foundation
import CoreML

enum Failure: Error {case vocab, length, table, output, invalidNorm}
let warmSearch = CommandLine.arguments.count == 4 && CommandLine.arguments[3] == "--warm-search"
guard CommandLine.arguments.count == 3 || warmSearch else {exit(2)}
let root=URL(fileURLWithPath:CommandLine.arguments[1],isDirectory:true)
let path=CommandLine.arguments[2]
// Only the explicit startup warm-up knows the first graph in advance.
// Tokenizer initialization is independent of Core ML and finishes before encode.
final class VocabularyLoad {
    private let ready = DispatchSemaphore(value: 0)
    private var loaded = false
    init(_ file: String) {
        DispatchQueue.global(qos: .userInitiated).async {
            self.loaded = init_vocab(file) == 1
            self.ready.signal()
        }
    }
    func wait() -> Bool {
        ready.wait()
        return loaded
    }
}
let offset=Int(table_offset(path))
let table=try Data(contentsOf:URL(fileURLWithPath:path),options:.alwaysMapped)
guard offset>=0,offset<=table.count-262144*1024 else {throw Failure.table}

func loadModel(_ n: Int, from directory: URL) throws -> MLModel {
    let config = MLModelConfiguration()
    config.computeUnits = .cpuAndNeuralEngine
    config.functionName = "length\(n)"
    return try MLModel(contentsOf: directory.appendingPathComponent("AtlasANE.mlmodelc"), configuration: config)
}

// Each background load has exactly one consumer on the inference thread.
// A failed speculative load is retried normally if that shape is requested.
final class DocumentGraph {
    private let ready = DispatchSemaphore(value: 0)
    private var loaded: MLModel?

    init(_ n: Int, from directory: URL) {
        DispatchQueue.global(qos: .utility).async {
            self.loaded = try? loadModel(n, from: directory)
            self.ready.signal()
        }
    }

    func take() -> MLModel? {
        ready.wait()
        return loaded
    }
}

// Only the inference thread mutates these dictionaries or runs predictions.
var models = [Int: MLModel]()
var loading = [Int: DocumentGraph]()
func model(_ n: Int) throws -> MLModel {
    if let m = models[n] { return m }
    let m = try loading.removeValue(forKey: n)?.take() ?? loadModel(n, from: root)
    models[n] = m
    return m
}

if warmSearch {
    let vocabulary = VocabularyLoad(path)
    // The normal request path retries and reports any Core ML load failure.
    _ = try? model(32)
    guard vocabulary.wait() else { throw Failure.vocab }
} else {
    guard init_vocab(path)==1 else {throw Failure.vocab}
}
defer {release_vocab()}

struct Input {
    let n: Int
    let features: MLFeatureProvider
}

func prepare(_ text: String, force: Int? = nil) throws -> Input {
    guard text.utf8.count <= 4_194_304 else { throw Failure.length }
    var ids = [Int32](repeating: 0, count: 2048)
    let count = Int(encode(text, Int32(text.utf8.count), &ids, 2048))
    guard count > 0, let n = force ?? [32, 256, 416].first(where: { $0 >= count }),
          count <= n else { throw Failure.length }
    let dims = [NSNumber(value: n)]
    let x=try MLMultiArray(shape:dims+[512],dataType:.float32)
    let mask=try MLMultiArray(shape:dims,dataType:.float32)
    let a=x.dataPointer.assumingMemoryBound(to:Float.self)
    let b=mask.dataPointer.assumingMemoryBound(to:Float.self)
    a.initialize(repeating:0,count:n*512)
    b.initialize(repeating:0,count:n)
    try table.withUnsafeBytes { (bytes:UnsafeRawBufferPointer) in
        let src=bytes.baseAddress!.advanced(by:offset).assumingMemoryBound(to:UInt16.self)
        for t in 0..<count {
            let id=Int(ids[t])
            guard (0..<262144).contains(id) else {throw Failure.table}
            let pos=t
            b[pos]=1
            for j in 0..<512 {a[pos*512+j]=Float(bitPattern:UInt32(src[id*512+j])<<16)}
        }
    }
    return Input(n: n, features: try MLDictionaryFeatureProvider(dictionary: ["tokens":x, "valid":mask]))
}

func predict(_ input: Input) throws -> [Float] {
    let output = try model(input.n).prediction(from: input.features)
    guard let key=output.featureNames.first, let y=output.featureValue(for:key)?.multiArrayValue,y.count==512 else {throw Failure.output}
    let values=(0..<512).map{y[$0].floatValue}
    let norm=sqrt(values.reduce(0.0){$0+Double($1)*Double($1)})
    guard norm.isFinite,norm>0 else {throw Failure.invalidNorm}
    return values.map{Float(Double($0)/norm)}
}


// A single producer prepares at most one future input. On error drain that
// task before reading the next request (the tokenizer is shared).
final class Pending {
    private let ready = DispatchSemaphore(value: 0)
    private var result: Result<Input, Error>?
    init(_ text: String) {
        queue.async {
            autoreleasepool { self.result = Result { try prepare(text) } }
            self.ready.signal()
        }
    }
    func take() throws -> Input {
        ready.wait()
        return try result!.get()
    }
}
let queue = DispatchQueue(label: "atlas.ane.prepare", qos: .userInitiated)
let output = FileHandle.standardOutput

func process(_ texts: [String]) throws {
    guard (1...4).contains(texts.count) else { throw Failure.length }
    defer { if texts.count > 1 { queue.sync {} } }
    var pending: Pending?
    for i in texts.indices {
        let input = try pending?.take() ?? prepare(texts[i])
        if i+1 < texts.count { pending = Pending(texts[i+1]) }
        let values: [Float]
        do {
            values = try predict(input)
        } catch Failure.invalidNorm where input.n == 32 {
            // length32 sums in FP16. All other graphs use masked mean.
            let alternate = try queue.sync { try prepare(texts[i], force: 256) }
            values = try predict(alternate)
        }
        var reply = Data([0])
        values.withUnsafeBytes { reply.append(contentsOf: $0) }
        output.write(reply)
    }
}

// One JSON string (legacy single request) or up to four strings per line.
// Emit one status + vector per input, or a terminal error for the whole suffix.
var prepareDocuments = warmSearch
while let line = readLine() {
    autoreleasepool {
        do {
            let data = Data(line.utf8)
            let decoder = JSONDecoder()
            if data.first == Character("{").asciiValue {
                let request = try? decoder.decode([String:String].self, from:data)
                guard let text = request?["count"], text.utf8.count <= 12000 else {output.write(Data(repeating:0,count:4));return}
                // The same tokenizer and special tokens as prepare(). A negative
                // result indicates insufficient capacity, hence over the limit.
                var ids = [Int32](repeating:0,count:416)
                let n = Int(encode(text,Int32(text.utf8.count),&ids,416))
                guard n != 0 else {output.write(Data(repeating:0,count:4));return}
                var reply = UInt32(n < 0 ? 417 : n).littleEndian
                output.write(withUnsafeBytes(of:&reply) {Data($0)})
                return
            } else if data.first == Character("[").asciiValue {
                try process(decoder.decode([String].self, from: data))
            } else {
                try process([decoder.decode(String.self, from: data)])
            }
            // Deliver the short search reply first. Never wait for an
            // unrelated shape, and leave the longer graphs lazy.
            if prepareDocuments {
                prepareDocuments = false
                for n in [256, 416] where models[n] == nil {
                    loading[n] = DocumentGraph(n, from: root)
                }
            }
        } catch Failure.length {
            output.write(Data([1]))
        } catch {
            output.write(Data([2]))
        }
    }
}
