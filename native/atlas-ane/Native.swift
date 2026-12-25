import Foundation
import CoreML

enum Failure: Error {case vocab, length, table, output, invalidNorm}
guard CommandLine.arguments.count == 3 else {exit(2)}
let root=URL(fileURLWithPath:CommandLine.arguments[1],isDirectory:true)
let path=CommandLine.arguments[2]
let offset=Int(table_offset(path))
let table=try Data(contentsOf:URL(fileURLWithPath:path),options:.alwaysMapped)
guard offset>=0,offset<=table.count-262144*1024 else {throw Failure.table}
guard init_vocab(path)==1 else {throw Failure.vocab}
defer {release_vocab()}
let config=MLModelConfiguration()
config.computeUnits = .cpuAndNeuralEngine
var models=[Int:MLModel]()
var recent=[Int]()
func predict(_ text:String)throws->[Float] {
    var ids=[Int32](repeating:0,count:2048)
    let len=text.utf8.count
    guard len<=4_194_304 else {throw Failure.length}
    let count=Int(encode(text,Int32(len),&ids,2048))
    guard count>0,let n=[32, 192, 256, 416, 480, 576, 672, 800, 960, 1120, 1248, 1408, 1568, 1728, 1888, 2048].first(where:{$0>=count}) else {throw Failure.length}
    do {
        return try embedding(ids, count: count, length: n)
    } catch Failure.invalidNorm where n == 32 || n == 192 || n == 416 {
        // These graphs sum in FP16 before projection, which can overflow.
        // Retry once with masked mean pooling over the same tokens. Final
        // L2 normalization removes the constant scale from padding.
        return try embedding(ids, count: count, length: n <= 192 ? 256 : 480)
    }
}

func embedding(_ ids: [Int32], count: Int, length n: Int) throws -> [Float] {
    if models[n]==nil {
        let package=root.appendingPathComponent("AtlasANE.mlmodelc")
        config.functionName="length\(n)"
        models[n]=try MLModel(contentsOf:package,configuration:config)
        if recent.count == 3 {models.removeValue(forKey:recent.removeFirst())}
    }
    recent.removeAll{$0==n}
    recent.append(n)
    let x=try MLMultiArray(shape:[NSNumber(value:n),512],dataType:.float32)
    let mask=try MLMultiArray(shape:[NSNumber(value:n)],dataType:.float32)
    let a=x.dataPointer.assumingMemoryBound(to:Float.self)
    let b=mask.dataPointer.assumingMemoryBound(to:Float.self)
    a.initialize(repeating:0,count:n*512)
    b.initialize(repeating:0,count:n)
    try table.withUnsafeBytes { (bytes:UnsafeRawBufferPointer) in
        let src=bytes.baseAddress!.advanced(by:offset).assumingMemoryBound(to:UInt16.self)
        for t in 0..<count {
            let id=Int(ids[t])
            guard (0..<262144).contains(id) else {throw Failure.table}
            b[t]=1
            for j in 0..<512 {a[t*512+j]=Float(bitPattern:UInt32(src[id*512+j])<<16)}
        }
    }
    let input=try MLDictionaryFeatureProvider(dictionary:["tokens":x,"valid":mask])
    let output=try models[n]!.prediction(from:input)
    guard let key=output.featureNames.first, let y=output.featureValue(for:key)?.multiArrayValue,y.count==512 else {throw Failure.output}
    let values=(0..<512).map{y[$0].floatValue}
    let norm=sqrt(values.reduce(0.0){$0+Double($1)*Double($1)})
    guard norm.isFinite,norm>0 else {throw Failure.invalidNorm}
    return values.map{Float(Double($0)/norm)}
}

// One JSON string per request. Each reply is one status byte followed by
// 512 little-endian Float32 values on success. The private channel has one caller.
let output = FileHandle.standardOutput
while let line = readLine() {
    autoreleasepool {
        do {
            let text = try JSONDecoder().decode(String.self, from: Data(line.utf8))
            let values = try predict(text)
            var reply = Data([0])
            values.withUnsafeBytes { reply.append(contentsOf: $0) }
            output.write(reply)
        } catch Failure.length {
            output.write(Data([1]))
        } catch {
            output.write(Data([2]))
        }
    }
}
