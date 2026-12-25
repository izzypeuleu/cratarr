import AVFoundation
import XCTest

/// Wiring check for the probe: every step is printed and every failure is caught, so a broken
/// setup reports its cause in the log instead of throwing. A thrown error on the simulator goes
/// through CoreSymbolication, which has been seen to hang the whole run for minutes.
final class ProbeDiagnosticsTests: XCTestCase {

    func testDiagnostics() async {
        let fm = FileManager.default
        let env = ProcessInfo.processInfo.environment["GAPLESS_FIXTURES"]
        let plist = Bundle(for: Self.self).object(forInfoDictionaryKey: "GaplessFixtures") as? String
        print("DIAG env=\(env ?? "(unset)") plist=\(plist ?? "(unset)")")
        let root = URL(fileURLWithPath: env ?? plist ?? ".", isDirectory: true)
        print("DIAG root=\(root.path) exists=\(fm.fileExists(atPath: root.path))")

        let manifest = root.appendingPathComponent("manifest_full.json")
        guard let data = try? Data(contentsOf: manifest) else {
            print("DIAG FAIL cannot read \(manifest.path)")
            return
        }
        print("DIAG manifest bytes=\(data.count)")

        struct Fixture: Decodable { let album: String; let format: String; let a: String; let b: String }
        guard let fixtures = try? JSONDecoder().decode([Fixture].self, from: data),
              let first = fixtures.first else {
            print("DIAG FAIL cannot decode manifest")
            return
        }
        print("DIAG fixtures=\(fixtures.count) first=\(first.album)/\(first.format)")

        let file = URL(fileURLWithPath: first.a)
        print("DIAG file=\(file.path) exists=\(fm.fileExists(atPath: file.path))")
        if let attrs = try? fm.attributesOfItem(atPath: file.path) {
            print("DIAG size=\(attrs[.size] ?? "-")")
        }

        do {
            let parsed = try ContainerLengthReader.read(file)
            print("DIAG parse declared=\(parsed.declaredSamples) rate=\(parsed.sampleRate) src=\(parsed.source)")
        } catch {
            print("DIAG FAIL parse \(error)")
            return
        }

        let asset = AVURLAsset(url: file)
        do {
            guard let track = try await asset.loadTracks(withMediaType: .audio).first else {
                print("DIAG FAIL no audio track")
                return
            }
            let range = try await track.load(.timeRange)
            print("DIAG track duration=\(range.duration.seconds)")

            let reader = try AVAssetReader(asset: asset)
            let output = AVAssetReaderTrackOutput(track: track, outputSettings: [
                AVFormatIDKey: kAudioFormatLinearPCM,
                AVLinearPCMBitDepthKey: 16,
                AVLinearPCMIsFloatKey: false,
                AVLinearPCMIsNonInterleaved: false,
                AVLinearPCMIsBigEndianKey: false,
            ])
            print("DIAG canAdd=\(reader.canAdd(output))")
            reader.add(output)
            print("DIAG startReading=\(reader.startReading())")
            var frames: Int64 = 0
            while let sample = output.copyNextSampleBuffer() {
                frames += Int64(CMSampleBufferGetNumSamples(sample))
            }
            print("DIAG decoded frames=\(frames) status=\(reader.status.rawValue)")
            if let error = reader.error {
                print("DIAG reader error=\(error)")
            }
        } catch {
            print("DIAG FAIL asset \(error)")
        }
    }
}
