// S2 (P4.2) — what the phone's own events do to playback: a call, the headphones coming out, the audio services
// resetting. Three questions here, and the answers are written down rather than assumed:
//
// 1. A CALL (or Siri, or another app taking the audio) arrives as an *interruption*. It began: pause. It ended: resume
//    ONLY when the system says `shouldResume` AND the pause was ours to undo -- an interruption that arrived while the
//    user had already paused must not start the music. That is the difference between "the phone took it" and "the user
//    stopped it", and it is the one bit of memory this layer keeps.
//
// 2. THE HEADPHONES COME OUT: iOS answers with a route change whose reason is `oldDeviceUnavailable`. Pause, and never
//    resume by itself: the sound was going into someone's ears and is now going into the room. This one IS decided
//    (decision 0031: "audio focus is asked for, and unplugged headphones pause"), and Android gets it free from Media3
//    (`setHandleAudioBecomingNoisy(true)`, PlayerService.kt:156) -- the same rule, arriving by another route.
//
// 3. A DUCK IS NOT AN EVENT WE GET. There is no iOS notification for "another app is lowering your volume"; what
//    exists is `AVAudioSession.CategoryOptions.duckOthers`, which makes US duck *them*, and we deliberately do not mix
//    (PlaybackModel's `DeviceAudioSession`: `.playback` without `.mixWithOthers`, so the app is the one thing making
//    sound). Ducking in the sense this row was written -- the app's own level following something else's -- is
//    therefore not implementable, and inventing a volume dip on an event that does not exist would be a lie in the
//    code. Decision recorded here and in the PR; P3.5's levelling gain is the only thing that moves our volume.
//
// Everything below the policy is a seam: `AudioSessionPolicy` is pure and unit-tested, `DeviceSessionEvents` is the
// notification plumbing a simulator cannot produce (a simulated phone call is still the owner's QA row).

import AVFoundation
import Foundation

/// One thing the phone told us about the audio session, in our own vocabulary.
public enum AudioSessionEvent: Equatable, Sendable {
    case interruptionBegan
    case interruptionEnded(shouldResume: Bool)
    /// The route we were playing into is gone (`oldDeviceUnavailable`: headphones unplugged, a car disconnected).
    case outputBecameUnavailable
    /// The audio services were reset: everything we scheduled is gone and the session must be set up again.
    case mediaServicesReset
}

/// What the player should do about it. Deliberately the page's own ops, so nothing here has a second way in.
public enum AudioSessionAction: Equatable, Sendable {
    case pause
    case resume
    case stop
}

/// The rules above, as a value: no notifications, no AVAudioSession, so a test decides thirty situations in
/// microseconds and the behaviour is not a hope about what iOS does.
public struct AudioSessionPolicy: Sendable {
    /// Whether the running pause was caused by an interruption -- the only case an interruption's end resumes.
    public private(set) var pausedForInterruption = false

    public init() {}

    /// The action for one event, given the state the player is in; nil means "nothing to do".
    public mutating func decide(_ event: AudioSessionEvent, state: PlayerState) -> AudioSessionAction? {
        switch event {
        case .interruptionBegan:
            guard !state.paused else {
                // Someone else's pause: remember nothing, so the interruption's end cannot undo it.
                pausedForInterruption = false
                return nil
            }
            pausedForInterruption = true
            return .pause

        case .interruptionEnded(let shouldResume):
            let owed = pausedForInterruption
            pausedForInterruption = false
            guard owed, shouldResume, state.paused else { return nil }
            return .resume

        case .outputBecameUnavailable:
            pausedForInterruption = false
            guard !state.paused else { return nil }
            return .pause

        case .mediaServicesReset:
            // Everything scheduled is gone with the old session; keeping a "playing" state over silence would be the
            // lie the reporter exists to prevent. Stop, and the page's next play starts a fresh session.
            pausedForInterruption = false
            return .stop
        }
    }
}

/// The notifications, translated into `AudioSessionEvent`s. Held by whoever owns playback, because a notification
/// observer that nobody holds is a closure the system forgets.
public final class DeviceSessionEvents {
    private let centre: NotificationCenter
    private let session: AVAudioSession
    private var tokens: [NSObjectProtocol] = []

    public init(centre: NotificationCenter = .default, session: AVAudioSession = .sharedInstance()) {
        self.centre = centre
        self.session = session
    }

    /// Starts observing. Idempotent: a second call replaces the first observer set, so a view being recreated cannot
    /// leave two of everything behind.
    public func start(_ handle: @escaping (AudioSessionEvent) -> Void) {
        stop()

        // The observers below are registered on the main queue and hand the event on synchronously: whoever receives it
        // decides, and starts the task that applies it. A notification's handler cannot `await`, so the async hop
        // belongs to the receiver, not here.

        tokens.append(centre.addObserver(forName: AVAudioSession.interruptionNotification,
                                         object: session, queue: .main) { note in
            let info = note.userInfo
            guard let raw = info?[AVAudioSessionInterruptionTypeKey] as? UInt,
                  let type = AVAudioSession.InterruptionType(rawValue: raw) else { return }
            switch type {
            case .began:
                handle(.interruptionBegan)
            case .ended:
                let options = AVAudioSession.InterruptionOptions(
                    rawValue: info?[AVAudioSessionInterruptionOptionKey] as? UInt ?? 0)
                handle(.interruptionEnded(shouldResume: options.contains(.shouldResume)))
            @unknown default:
                return
            }
        })

        tokens.append(centre.addObserver(forName: AVAudioSession.routeChangeNotification,
                                         object: session, queue: .main) { note in
            guard let raw = note.userInfo?[AVAudioSessionRouteChangeReasonKey] as? UInt,
                  let reason = AVAudioSession.RouteChangeReason(rawValue: raw) else { return }
            guard reason == .oldDeviceUnavailable else { return }
            handle(.outputBecameUnavailable)
        })

        tokens.append(centre.addObserver(forName: AVAudioSession.mediaServicesWereResetNotification,
                                         object: session, queue: .main) { _ in
            handle(.mediaServicesReset)
        })
    }

    public func stop() {
        for token in tokens { centre.removeObserver(token) }
        tokens.removeAll()
    }
}
