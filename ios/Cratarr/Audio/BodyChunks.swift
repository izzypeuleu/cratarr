// The chunked half of the fetch: one URLSessionDataDelegate per request, handing back the
// response and the body as the Data chunks the session already produced — not as the
// byte-at-a-time `AsyncSequence of UInt8` that `URLSession.bytes(for:)` gives (that loop cost
// one async suspension per byte: minutes for a 50 MB FLAC; the same body through this delegate
// is the handful of chunks the session delivered).
//
// The lifecycle traps this class exists to get right:
//
// - The response continuation is registered BEFORE `task.resume()`, so a response that arrives
//   immediately still finds it stored.
// - A CheckedContinuation resumed twice crashes: every resume goes through the lock, and a
//   completion that lands with no response ever delivered resumes the pending continuation
//   with the error (or a "no response" error), never a second time.
// - URLSession retains its delegate: the session is invalidated when the task completes
//   (`finishTasksAndInvalidate`) and on cancel (`invalidateAndCancel`), or every fetch leaks
//   a session.
// - An `AsyncThrowingStream` does not observe task cancellation on its own: the reader wraps
//   its loop in `withTaskCancellationHandler` and calls `cancel()` from `onCancel`, so a
//   cancelled fetch wakes the loop instead of hanging on the next chunk.
//
// Memory shape: `AsyncThrowingStream.makeStream()` buffers unboundedly. That is bounded in
// practice here, because the consumer writes each chunk to disk immediately and so only the
// 256 KiB flush window is ever outstanding — noted so a later reader does not have to re-derive it.

import Foundation

/// Owns one delegate session for one request. Created through `BodyChunks.open(request:)`,
/// which returns the response, the body's chunk stream, and this handle (the caller needs it
/// to cancel the underlying task when its own Task is cancelled).
public final class BodyChunksHandle: @unchecked Sendable {
    private let lock = NSLock()
    private var session: URLSession?
    private var body: AsyncThrowingStream<Data, Error>.Continuation?
    private var responseContinuation: CheckedContinuation<URLResponse, Error>?
    private var responseSettled = false
    private var taskCancelled = false

    fileprivate func adopt(session: URLSession, body: AsyncThrowingStream<Data, Error>.Continuation) {
        lock.lock()
        self.session = session
        self.body = body
        lock.unlock()
    }

    /// The delegate's `didReceive response`: settle the continuation once.
    fileprivate func deliver(response: URLResponse) {
        lock.lock()
        guard !responseSettled else { lock.unlock(); return }
        responseSettled = true
        let cont = responseContinuation
        responseContinuation = nil
        lock.unlock()
        cont?.resume(returning: response)
    }

    /// The delegate's `didCompleteWithError`: settle a still-pending response continuation with
    /// the error (or a no-response error), finish the body stream, and invalidate the session
    /// so the delegate is released.
    fileprivate func complete(error: Error?) {
        lock.lock()
        var cont: CheckedContinuation<URLResponse, Error>?
        if !responseSettled {
            responseSettled = true
            cont = responseContinuation
            responseContinuation = nil
        }
        let session = self.session
        let body = self.body
        // Nil them out: teardown then happens exactly once, and the delegate session is released
        // now rather than whenever the caller's `fetch` returns.
        self.session = nil
        self.body = nil
        lock.unlock()
        if let cont {
            if let error {
                cont.resume(throwing: error)
            } else {
                // Completed with no error and no response ever delivered: nothing to fetch with.
                cont.resume(throwing: URLError(.badServerResponse))
            }
        }
        if let error {
            body?.finish(throwing: error)
        } else {
            body?.finish()
        }
        session?.finishTasksAndInvalidate()
    }

    /// Wakes the reader: cancels the data task, which surfaces as `URLError(.cancelled)` at the
    /// loop's next `next()`, and finishes the body stream as a backstop in case the session's
    /// own completion is on its way (finishing twice is harmless; a hung loop is not).
    public func cancel() {
        lock.lock()
        taskCancelled = true
        let session = self.session
        let body = self.body
        self.session = nil
        self.body = nil
        lock.unlock()
        session?.invalidateAndCancel()
        body?.finish(throwing: URLError(.cancelled))
    }
}

public enum BodyChunks {
    /// Opens `request` on a one-off delegate session copied from `configuration`, and returns
    /// (response, body-chunk stream, handle). The response is awaited before any body chunk is
    /// yielded, so the caller sees the status before the first byte.
    public static func open(request: URLRequest, configuration: URLSessionConfiguration) async throws
        -> (URLResponse, AsyncThrowingStream<Data, Error>, BodyChunksHandle) {
        let handle = BodyChunksHandle()
        let session = URLSession(configuration: configuration, delegate: SessionDelegate(handle: handle), delegateQueue: nil)
        let (stream, continuation) = AsyncThrowingStream<Data, Error>.makeStream()
        handle.adopt(session: session, body: continuation)
        let task = session.dataTask(with: request)
        do {
            let response = try await handle.awaitResponse(resuming: task)
            return (response, stream, handle)
        } catch {
            // The response never came (cancelled, failed): tear the session down here —
            // the delegate's completion may already have done it, invalidating twice is harmless.
            handle.cancel()
            throw error
        }
    }

    private final class SessionDelegate: NSObject, URLSessionDataDelegate, @unchecked Sendable {
        let handle: BodyChunksHandle
        init(handle: BodyChunksHandle) { self.handle = handle }

        func urlSession(_ session: URLSession, dataTask: URLSessionDataTask,
                        didReceive response: URLResponse,
                        completionHandler: @escaping @Sendable (URLSession.ResponseDisposition) -> Void) {
            // Settle the response before allowing the body: `.allow` lets `didReceive data` fire, and
            // a chunk must never reach the consumer ahead of the response that says what it is.
            handle.deliver(response: response)
            completionHandler(.allow)
        }

        func urlSession(_ session: URLSession, dataTask: URLSessionDataTask, didReceive data: Data) {
            handle.yield(data)
        }

        func urlSession(_ session: URLSession, task: URLSessionTask, didCompleteWithError error: Error?) {
            handle.complete(error: error)
        }
    }
}

private extension BodyChunksHandle {
    /// Registers the continuation, then resumes the task — the registration-before-resume order
    /// is the whole point (a response that races the registration must find it stored).
    func awaitResponse(resuming task: URLSessionTask) async throws -> URLResponse {
        let t = task
        return try await withTaskCancellationHandler {
            try await withCheckedThrowingContinuation { (cont: CheckedContinuation<URLResponse, Error>) in
                lock.lock()
                if taskCancelled, !responseSettled {
                    responseSettled = true
                    lock.unlock()
                    cont.resume(throwing: URLError(.cancelled))
                    return
                }
                responseContinuation = cont
                lock.unlock()
                t.resume()
            }
        } onCancel: {
            // A fetch cancelled while the response's HEADERS were still on their way goes through
            // the handle, not the task: that sets `taskCancelled` and tears the session down, so the
            // guard below can answer immediately instead of resuming a task that will never answer.
            self.cancel()
        }
    }

    func yield(_ data: Data) {
        lock.lock()
        let body = self.body
        lock.unlock()
        body?.yield(data)
    }
}
