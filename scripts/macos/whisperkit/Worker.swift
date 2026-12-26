import CoreML
import Foundation
import WhisperKit

// One process per active model. Only mono 16 kHz PCM and JSON cross the pipes.
@main
struct VoiceWorker {
    static func readExactly(_ count: Int) throws -> Data {
        var result = Data()
        while result.count < count {
            guard let part = try FileHandle.standardInput.read(upToCount: count - result.count),
                  !part.isEmpty else { throw CocoaError(.fileReadCorruptFile) }
            result.append(part)
        }
        return result
    }

    static func main() async {
        guard CommandLine.arguments.count == 3 else { exit(2) }
        do {
            let config = WhisperKitConfig(
                modelFolder: CommandLine.arguments[1],
                tokenizerFolder: URL(fileURLWithPath: CommandLine.arguments[2]),
                computeOptions: ModelComputeOptions(
                    melCompute: .cpuOnly, audioEncoderCompute: .cpuAndNeuralEngine,
                    textDecoderCompute: .cpuAndNeuralEngine),
                verbose: false, prewarm: false, load: true, download: false)
            let kit = try await WhisperKit(config)
            let options = DecodingOptions(temperatureFallbackCount: 0, detectLanguage: true,
                                          skipSpecialTokens: true, withoutTimestamps: true, chunkingStrategy: .vad)
            while true {
                let header = try readExactly(4)
                let size = Int(header.withUnsafeBytes { $0.loadUnaligned(as: UInt32.self).littleEndian })
                guard size > 0, size <= 1920000, size % 2 == 0 else { exit(3) }
                let data = try readExactly(size)
                let audio = data.withUnsafeBytes { $0.bindMemory(to: Int16.self).map { Float($0) / 32768 } }
                let results: [TranscriptionResult] = try await kit.transcribe(audioArray: audio, decodeOptions: options)
                var response = try JSONEncoder().encode(results.map { $0.text }.joined(separator: " "))
                response.append(10)
                try FileHandle.standardOutput.write(contentsOf: response)
            }
        } catch { exit(1) }
    }
}
