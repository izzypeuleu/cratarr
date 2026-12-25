import Foundation

/// The length a container *declares*, which is the ground truth a gapless player must honour.
///
/// MP3: `frames * 1152 - encoderDelay - encoderPadding`, from the Xing/Info + LAME header.
/// FLAC: `total_samples` from STREAMINFO.
struct ContainerLength {
    let sampleRate: Double
    let channels: Int
    let declaredSamples: Int64
    /// "LAME 3.100", "Info (no LAME tag)", "STREAMINFO"
    let source: String
    /// True when the file states the exact length; a file without the metadata cannot be gapless.
    let exact: Bool

    var declaredSeconds: Double { Double(declaredSamples) / sampleRate }
}

enum ContainerLengthError: Error, CustomStringConvertible {
    case notFound(String)
    case malformed(String)

    var description: String {
        switch self {
        case .notFound(let m): return "not found: \(m)"
        case .malformed(let m): return "malformed: \(m)"
        }
    }
}

enum ContainerLengthReader {
    static func read(_ url: URL) throws -> ContainerLength {
        let head = try Data(contentsOf: url, options: [.mappedIfSafe]).prefix(96 * 1024)
        let bytes = [UInt8](head)
        if bytes.count >= 4, bytes[0] == 0x66, bytes[1] == 0x4C, bytes[2] == 0x61, bytes[3] == 0x43 {
            return try flac(bytes)
        }
        return try mp3(bytes)
    }

    // MARK: - FLAC

    private static func flac(_ b: [UInt8]) throws -> ContainerLength {
        guard b.count >= 42 else { throw ContainerLengthError.malformed("shorter than STREAMINFO") }
        guard b[4] & 0x7F == 0 else { throw ContainerLengthError.malformed("first block is not STREAMINFO") }
        let si = 8  // "fLaC" + 4-byte block header
        // STREAMINFO packs, from bit 80: 20 bits sample rate, 3 bits channels-1,
        // 5 bits bits-per-sample-1, 36 bits total samples.
        let sampleRate = (Int(b[si + 10]) << 12) | (Int(b[si + 11]) << 4) | (Int(b[si + 12]) >> 4)
        let channels = ((Int(b[si + 12]) >> 1) & 0x7) + 1
        let total = (Int64(b[si + 13] & 0x0F) << 32)
            | (Int64(b[si + 14]) << 24)
            | (Int64(b[si + 15]) << 16)
            | (Int64(b[si + 16]) << 8)
            | Int64(b[si + 17])
        guard sampleRate > 0, total > 0 else {
            throw ContainerLengthError.malformed("STREAMINFO without a sample count")
        }
        return ContainerLength(sampleRate: Double(sampleRate), channels: channels,
                               declaredSamples: total, source: "STREAMINFO", exact: true)
    }

    // MARK: - MP3

    private static let bitrates: [Int: [Int]] = [
        // (version << 4 | layer) -> kbps index table; kept small on purpose
        0x13: [0, 32, 64, 96, 128, 160, 192, 224, 256, 288, 320, 352, 384, 416, 448],  // MPEG1 L1
        0x12: [0, 32, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384],     // MPEG1 L2
        0x11: [0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320],       // MPEG1 L3
        0x23: [0, 32, 48, 56, 64, 80, 96, 112, 128, 144, 160, 176, 192, 224, 256],      // MPEG2 L1
        0x22: [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160],           // MPEG2 L2
        0x21: [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160],           // MPEG2 L3
    ]
    private static let sampleRates: [Int: [Int]] = [
        3: [44100, 48000, 32000, 0],   // MPEG1
        2: [22050, 24000, 16000, 0],   // MPEG2
        0: [11025, 12000, 8000, 0],    // MPEG2.5
    ]

    private struct FrameHeader {
        let version: Int      // 3 = MPEG1, 2 = MPEG2, 0 = MPEG2.5
        let layer: Int        // 1, 2, 3
        let sampleRate: Int
        let channelMode: Int  // 3 = mono
        var samplesPerFrame: Int {
            layer == 1 ? 384 : (layer == 2 ? 1152 : (version == 3 ? 1152 : 576))
        }
    }

    /// Parse a 4-byte MPEG audio frame header at `i`, or nil when it is not one.
    private static func frameHeader(_ b: [UInt8], _ i: Int) -> FrameHeader? {
        guard i + 4 <= b.count, b[i] == 0xFF, b[i + 1] & 0xE0 == 0xE0 else { return nil }
        let versionBits = Int((b[i + 1] >> 3) & 0x3)
        let layerBits = Int((b[i + 1] >> 1) & 0x3)
        guard versionBits != 1, layerBits != 0 else { return nil }  // reserved version, reserved layer
        let layer = 4 - layerBits
        let bitrateIndex = Int((b[i + 2] >> 4) & 0xF)
        let rateIndex = Int((b[i + 2] >> 2) & 0x3)
        guard bitrateIndex != 0, bitrateIndex != 15 else { return nil }  // free / bad
        // The bitrate table is keyed MPEG1 = 1, MPEG2 and MPEG2.5 = 2.
        let tableVersion = versionBits == 3 ? 1 : 2
        guard let table = bitrates[(tableVersion << 4) | layer],
              table[bitrateIndex] > 0,
              let rate = sampleRates[versionBits]?[rateIndex], rate > 0 else { return nil }
        return FrameHeader(version: versionBits, layer: layer, sampleRate: rate,
                           channelMode: Int(b[i + 3] >> 6))
    }

    private static func mp3(_ b: [UInt8]) throws -> ContainerLength {
        var i = 0
        if b.count > 10, b[0] == 0x49, b[1] == 0x44, b[2] == 0x33 {  // "ID3"
            let size = (Int(b[6] & 0x7F) << 21) | (Int(b[7] & 0x7F) << 14)
                | (Int(b[8] & 0x7F) << 7) | Int(b[9] & 0x7F)
            i = 10 + size + ((b[5] & 0x10) != 0 ? 10 : 0)
        }
        var header: FrameHeader?
        var frameStart = -1
        while i + 4 <= b.count {
            if let h = frameHeader(b, i) {
                header = h
                frameStart = i
                break
            }
            i += 1
        }
        guard let header, frameStart >= 0 else {
            throw ContainerLengthError.notFound("no MPEG frame header")
        }
        let sampleRate = header.sampleRate

        // Xing/Info sits after the side information.
        let sideInfo: Int
        if header.version == 3 {
            sideInfo = header.channelMode == 3 ? 17 : 32
        } else {
            sideInfo = header.channelMode == 3 ? 9 : 17
        }
        let tag = frameStart + 4 + sideInfo
        guard tag + 8 <= b.count else { throw ContainerLengthError.notFound("no Xing/Info tag") }
        let magic = String(decoding: b[tag..<(tag + 4)], as: UTF8.self)
        guard magic == "Xing" || magic == "Info" else {
            throw ContainerLengthError.notFound("first frame has no Xing/Info tag (\(magic))")
        }
        var flags: UInt32 = 0
        for k in 0..<4 { flags = (flags << 8) | UInt32(b[tag + 4 + k]) }
        var p = tag + 8
        var frames: Int64?
        if flags & 1 != 0 {
            guard p + 4 <= b.count else {
                throw ContainerLengthError.malformed("truncated Xing/Info header (no room for frame count)")
            }
            frames = (Int64(b[p]) << 24) | (Int64(b[p + 1]) << 16) | (Int64(b[p + 2]) << 8) | Int64(b[p + 3])
            p += 4
        }
        if flags & 2 != 0 { p += 4 }
        if flags & 4 != 0 { p += 100 }
        if flags & 8 != 0 { p += 4 }

        guard let frameCount = frames else {
            throw ContainerLengthError.malformed("Xing/Info tag without a frame count")
        }
        let channels = header.channelMode == 3 ? 1 : 2
        let encoder = p + 9 <= b.count ? String(decoding: b[p..<(p + 9)], as: UTF8.self) : ""
        guard encoder.hasPrefix("LAME"), p + 24 <= b.count else {
            // A frame count alone is not enough: without delay/padding the length is 576ish samples off.
            return ContainerLength(sampleRate: Double(sampleRate), channels: channels,
                                   declaredSamples: frameCount * Int64(header.samplesPerFrame),
                                   source: "Xing/Info without LAME tag", exact: false)
        }
        let delay = (Int64(b[p + 21]) << 4) | (Int64(b[p + 22]) >> 4)
        let padding = ((Int64(b[p + 22]) & 0x0F) << 8) | Int64(b[p + 23])
        let declared = frameCount * Int64(header.samplesPerFrame) - delay - padding
        return ContainerLength(sampleRate: Double(sampleRate), channels: channels,
                               declaredSamples: declared,
                               source: "\(encoder.replacingOccurrences(of: "\0", with: "")) delay \(delay) padding \(padding)",
                               exact: true)
    }
}
